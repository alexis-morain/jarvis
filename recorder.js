// Meeting recorder for macOS and Linux: does what Jarvis.exe does on Windows (mic and computer sound,
// 60-second WAV chunks) by running a command-line recorder per track that writes 16 kHz mono PCM to stdout.
const fs = require("fs");
const path = require("path");
const { spawn } = require("child_process");

const RATE = 16000;
// The last seconds of a chunk are written again at the head of the next one (#363): a word cut at the
// boundary is then heard whole by at least one of the two chunks. transcribe.js drops the repeated
// segments at assembly (chunk.overlap says how much of the chunk was already in the previous one).
const OVERLAP_SECONDS = 1.5;
const TAIL_BYTES = Math.round(RATE * OVERLAP_SECONDS) * 2;

let meetings = null;
let chunkSeconds = 60;
const LIVE_SECONDS = 10;   // "En direct": shorter chunks, so the text follows the conversation more closely
let session = null;
let platform = process.platform;
let helperPath = "";
let noticeFile = "";

// A launcher started from the desktop may have a short PATH, so look in the usual places too.
function which(cmd) {
  const dirs = String(process.env.PATH || "").split(path.delimiter).concat(["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"]);
  for (const d of dirs) {
    if (!d) continue;
    const f = path.join(d, cmd);
    try { fs.accessSync(f, fs.constants.X_OK); if (fs.statSync(f).isFile()) return f; } catch (_) {}
  }
  return "";
}

// One recorder per track, first one found wins. "@DEFAULT_MONITOR@" is the sound going to the speakers.
function linuxCommand(track) {
  const parec = which("parec");
  if (parec) {
    const device = track === "mic" ? "@DEFAULT_SOURCE@" : "@DEFAULT_MONITOR@";
    return { cmd: parec, args: ["--raw", "--format=s16le", "--rate=" + RATE, "--channels=1", "--latency-msec=200", "--client-name=Jarvis", "--device=" + device] };
  }
  const pw = which("pw-record");
  if (pw) {
    const args = ["--raw", "--rate=" + RATE, "--channels=1", "--format=s16"];
    if (track === "sys") args.push("-P", "{ stream.capture.sink=true }");
    return { cmd: pw, args: args.concat("-") };
  }
  const arecord = track === "mic" && which("arecord");
  if (arecord) return { cmd: arecord, args: ["-q", "-t", "raw", "-f", "S16_LE", "-r", String(RATE), "-c", "1"] };
  return null;
}

function macHelper() {
  const candidates = [process.env.JARVIS_AUDIO_HELPER, path.join(__dirname, "jarvis-audio")].filter(Boolean);
  return candidates.find((f) => { try { fs.accessSync(f, fs.constants.X_OK); return true; } catch (_) { return false; } }) || "";
}

function commandFor(track) {
  if (platform === "linux") return linuxCommand(track);
  if (platform === "darwin") return helperPath ? { cmd: helperPath, args: [track === "mic" ? "mic" : "system"] } : null;
  return null;
}

function available() { return platform !== "win32" && !!commandFor("mic"); }

// French like the other engine messages: the page translates them.
function unavailableMessage() {
  if (platform === "linux")
    return "Pour enregistrer les réunions, Jarvis a besoin du paquet « pulseaudio-utils ». Installe-le (sudo apt install pulseaudio-utils), puis réessaie.";
  if (platform === "darwin")
    return "Pour enregistrer les réunions sur Mac, installe Jarvis avec le fichier Jarvis-macOS.dmg.";
  return "";
}

// The macOS helper reports problems as one line on stderr: "<code>: <details>".
function errorMessage(track, stderr) {
  const code = (String(stderr).match(/^(permission-microphone|permission-screen|unsupported-system|no-microphone)\b/m) || [])[1];
  if (code === "permission-microphone")
    return "Jarvis n'a pas le droit d'utiliser le micro. Ouvre Réglages Système > Confidentialité et sécurité > Micro, active Jarvis, puis relance l'enregistrement.";
  if (code === "permission-screen")
    return "Pour entendre les autres, autorise Jarvis dans Réglages Système > Confidentialité et sécurité > Enregistrement de l'écran, puis relance l'enregistrement. En attendant, seul ton micro est enregistré.";
  if (code === "unsupported-system")
    return "Le son de l'ordinateur ne s'enregistre qu'à partir de macOS 13. Seul ton micro est enregistré.";
  if (code === "no-microphone") return "Aucun micro trouvé. Branche un micro, puis relance l'enregistrement.";
  if (track === "mic") return "Jarvis n'arrive pas à utiliser le micro.";
  return platform === "linux"
    ? "Jarvis n'arrive pas à capter le son de l'ordinateur. Seul ton micro est enregistré."
    : "Jarvis n'arrive pas à capter le son de l'ordinateur.";
}

class Track {
  constructor(name) {
    this.name = name;
    this.parts = [];
    this.bytes = 0;
    this.level = 0;
    this.error = "";
    this.stderr = "";
    this.proc = null;
    this.stopping = false;
    this.live = null;   // copy of the new audio for the live stream (#159), null when off
    this.tail = null;   // end of the previous chunk, prepended to the next one (#363)
  }

  start() {
    const c = commandFor(this.name);
    if (!c) { this.error = this.name === "sys" ? errorMessage("sys", "") : unavailableMessage(); return; }
    let proc;
    try { proc = spawn(c.cmd, c.args, { stdio: ["ignore", "pipe", "pipe"] }); }
    catch (_) { this.error = errorMessage(this.name, ""); return; }
    this.proc = proc;
    let odd = null;
    proc.stdout.on("data", (b) => {
      if (odd) { b = Buffer.concat([odd, b]); odd = null; }
      if (b.length % 2) { odd = b.subarray(b.length - 1); b = b.subarray(0, b.length - 1); }
      if (!b.length) return;
      this.parts.push(b);
      this.bytes += b.length;
      if (this.live) this.live.push(b);
      this.level = Math.max(rms(b), this.level * 0.85);
    });
    proc.stderr.on("data", (b) => { this.stderr = (this.stderr + b).slice(-2000); });
    proc.on("error", () => { if (!this.stopping) this.error = errorMessage(this.name, this.stderr); });
    proc.on("exit", () => {
      this.proc = null;
      this.level = 0;
      if (!this.stopping) this.error = errorMessage(this.name, this.stderr);
    });
  }

  takeLive() {
    const b = this.live && this.live.length ? Buffer.concat(this.live) : Buffer.alloc(0);
    if (this.live) this.live = [];
    return b;
  }

  take() {
    const b = Buffer.concat(this.parts, this.bytes);
    this.parts = [];
    this.bytes = 0;
    return b;
  }

  stop() {
    this.stopping = true;
    if (this.proc) try { this.proc.kill("SIGTERM"); } catch (_) {}
  }
}

function rms(b) {
  const n = b.length >> 1;
  if (!n) return 0;
  let sum = 0;
  for (let i = 0; i < n; i++) { const v = b.readInt16LE(i * 2) / 32768; sum += v * v; }
  return Math.sqrt(sum / n);
}

function writeWav(file, pcm, len) {
  const h = Buffer.alloc(44);
  h.write("RIFF", 0); h.writeUInt32LE(36 + len * 2, 4); h.write("WAVE", 8);
  h.write("fmt ", 12); h.writeUInt32LE(16, 16); h.writeUInt16LE(1, 20); h.writeUInt16LE(1, 22);
  h.writeUInt32LE(RATE, 24); h.writeUInt32LE(RATE * 2, 28); h.writeUInt16LE(2, 32); h.writeUInt16LE(16, 34);
  h.write("data", 36); h.writeUInt32LE(len * 2, 40);
  const body = Buffer.alloc(len * 2);
  pcm.copy(body, 0, 0, Math.min(pcm.length, len * 2));
  fs.writeFileSync(file, Buffer.concat([h, body]));
}

// Live stream (#159): every 250 ms, the new audio of both tracks goes to meetings.pcm.
function setStream(s, on) {
  s.stream = !!on;
  s.mic.live = on ? [] : null;
  s.sys.live = on ? [] : null;
  s.streamAt = Math.round(elapsed(s) * RATE);
}
function sendLive(s) {
  if (!s.stream) return;
  const a = s.mic.takeLive(), b = s.sys.takeLive();
  const n = Math.max(a.length, b.length) >> 1;
  if (!n) return;
  meetings.pcm(s.id, s.streamAt, a, b);
  s.streamAt += n;
}

function start(id, dir, live, stream) {
  if (session) stop();
  // Only accept folders inside the notes folder, like Jarvis.exe.
  const full = path.resolve(String(dir || ""));
  const root = path.resolve(meetings.folderInfo().dir);
  if (!full.startsWith(root + path.sep)) return;
  fs.mkdirSync(full, { recursive: true });
  const s = { id, dir: full, index: 1, chunkStart: 0, t0: Date.now(), mic: new Track("mic"), sys: new Track("sys"), live: !!live };
  session = s;
  s.mic.start();
  s.sys.start();
  setStream(s, stream);
  s.timer = setInterval(() => {
    sendStatus(s, true);
    sendLive(s);
    if (elapsed(s) - s.chunkStart >= (s.live ? Math.min(LIVE_SECONDS, chunkSeconds) : chunkSeconds)) flush(s, false);
  }, 250);
}

const elapsed = (s) => (Date.now() - s.t0) / 1000;

function stop() {
  const s = session;
  if (!s) return;
  session = null;
  clearInterval(s.timer);
  s.mic.stop();
  s.sys.stop();
  // Let the recorders hand over what they still hold before writing the last chunk.
  setTimeout(() => { flush(s, true); sendStatus(s, false); }, 300);
}

function sendStatus(s, recording) {
  meetings.status({
    id: s.id, recording,
    mic: Math.round(s.mic.level * 1000) / 1000, sys: Math.round(s.sys.level * 1000) / 1000,
    elapsed: Math.round(elapsed(s) * 10) / 10,
    micError: s.mic.error, sysError: s.sys.error,
  });
}

function flush(s, last) {
  const a0 = s.mic.take(), b0 = s.sys.take();
  const a = s.mic.tail ? Buffer.concat([s.mic.tail, a0]) : a0;
  const b = s.sys.tail ? Buffer.concat([s.sys.tail, b0]) : b0;
  // How much of this chunk was already heard by the previous one (its tail), in seconds.
  const overlap = Math.round((Math.max(s.mic.tail ? s.mic.tail.length : 0, s.sys.tail ? s.sys.tail.length : 0) / 2 / RATE) * 100) / 100;
  s.mic.tail = null;
  s.sys.tail = null;
  const len = Math.max(a.length, b.length) >> 1;
  if (!len && !last) return;
  const now = elapsed(s);
  const n = String(s.index).padStart(4, "0");
  const micFile = path.join(s.dir, "mic-" + n + ".wav");
  const sysFile = path.join(s.dir, "sys-" + n + ".wav");
  // transcribe.js removes the audio folder once it has emptied it, possibly between two chunks.
  try { fs.mkdirSync(s.dir, { recursive: true }); writeWav(micFile, a, len); writeWav(sysFile, b, len); }
  catch (e) { console.error("Écriture audio :", e.message); return; }
  // The file starts `overlap` before the logical boundary: the segments' absolute times stay right.
  const c = {
    id: s.id, index: s.index, offset: Math.round((s.chunkStart - overlap) * 100) / 100,
    duration: Math.round((len / RATE) * 100) / 100,
    ...(overlap > 0 ? { overlap } : {}),
    micPeak: Math.round(rms(a) * 10000) / 10000, sysPeak: Math.round(rms(b) * 10000) / 10000,
    mic: micFile, sys: sysFile, last,
  };
  s.index++;
  s.chunkStart = now;
  // Keep the end of this chunk for the head of the next one (nothing kept on the very last chunk).
  if (!last) {
    if (a.length) s.mic.tail = a.subarray(Math.max(0, a.length - TAIL_BYTES));
    if (b.length) s.sys.tail = b.subarray(Math.max(0, b.length - TAIL_BYTES));
  }
  // Registered before the final status, so the end of the meeting already sees its last chunk.
  try { meetings.chunk(c); } catch (e) { console.error("Morceau audio :", e.message); }
}

// meetings.js talks to recorders through server-sent events; this stands in for the Jarvis.exe connection.
const client = {
  write(text) {
    const line = String(text).split("\n").find((l) => l.startsWith("data: "));
    if (!line) return;
    let msg;
    try { msg = JSON.parse(line.slice(6)); } catch (_) { return; }
    if (msg.cmd === "start") start(String(msg.id || ""), String(msg.dir || ""), msg.live === true, msg.stream === true);
    else if (msg.cmd === "stream" && session && session.id === msg.id) setStream(session, msg.on === true);
    else if (msg.cmd === "stop") stop();
    else if (msg.cmd === "chunking" && session && session.id === msg.id) session.live = msg.live === true;
  },
};

// macOS asks for two permissions the first time; say why beforehand, once.
function firstUseNotice() {
  if (platform !== "darwin" || !noticeFile || fs.existsSync(noticeFile)) return "";
  try { fs.writeFileSync(noticeFile, JSON.stringify({ shown: new Date().toISOString() })); } catch (_) {}
  return "macOS va te demander deux autorisations pour Jarvis : le micro, et l'enregistrement de l'écran. Accepte les deux : l'écran sert seulement à entendre les autres, Jarvis ne filme rien.";
}

function init(opts = {}) {
  meetings = opts.meetings;
  if (opts.platform) platform = opts.platform;
  if (opts.chunkSeconds) chunkSeconds = opts.chunkSeconds;
  if (opts.dataDir) noticeFile = path.join(opts.dataDir, "enregistrement-mac.json");
  if (platform === "win32") return false;
  helperPath = platform === "darwin" ? macHelper() : "";
  if (!available()) return false;
  meetings.addRecorderClient(client);
  return true;
}

module.exports = { init, available, unavailableMessage, firstUseNotice, _test: { linuxCommand, errorMessage, writeWav, rms, flush, OVERLAP_SECONDS } };
