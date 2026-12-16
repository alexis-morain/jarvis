
const fs = require("fs");
const path = require("path");

let MEETINGS_DIR = null;   // folder actually used for the notes (chosen folder, or the default one)
let DEFAULT_DIR = null;    // <data>/reunions
let CONF_FILE = null;      // <data>/dossier-notes.json : { "dir": "<chosen folder>" }
let customDir = "";        // folder chosen by the user ("" = default)
const recorderClients = new Set();
let notifyPage = () => {};
let onChunk = () => {};
let onEnded = () => {};
let liveMode = () => false;
// True live stream (#159): whether it can run now (Gemini chosen for meetings, key, WebSocket), and its switch.
let streamReady = () => false;
let onStream = () => {};
let onPcm = () => {};

let current = null;

// Listening left on for nothing (#477): a chunk whose loudest 100 ms frame stays under IDLE_PEAK on both tracks counts as
// silence (speech measures 0.01 to 0.1, a quiet room 0.0001 to 0.002). After IDLE_WARN seconds of it in a row the page
// asks "Toujours là ?", after IDLE_STOP the recording stops by itself. Any sound, or "Continuer", starts the count again.
const IDLE_PEAK = 0.003, IDLE_WARN = 5 * 60, IDLE_STOP = 15 * 60;

function init(dataDir, hooks = {}) {
  DEFAULT_DIR = path.join(dataDir, "reunions");
  CONF_FILE = path.join(dataDir, "dossier-notes.json");
  try { customDir = String(JSON.parse(fs.readFileSync(CONF_FILE, "utf8")).dir || ""); } catch (_) { customDir = ""; }
  resolveDir();
  if (hooks.notifyPage) notifyPage = hooks.notifyPage;
  if (hooks.onChunk) onChunk = hooks.onChunk;
  if (hooks.onEnded) onEnded = hooks.onEnded;
  if (hooks.liveMode) liveMode = hooks.liveMode;
  if (hooks.streamReady) streamReady = hooks.streamReady;
  if (hooks.onStream) onStream = hooks.onStream;
  if (hooks.onPcm) onPcm = hooks.onPcm;
  setInterval(() => {
    if (current && current.recording && Date.now() - current.lastBeat > 6000) {
      current.error = "L'enregistrement s'est interrompu (Jarvis.exe ne répond plus).";
      finish();
    }
  }, 2000).unref();
}

// ---- notes folder (chosen by the user, with the default folder as fallback) ----
const isDir = (d) => { try { return fs.statSync(d).isDirectory(); } catch (_) { return false; } };
// If the chosen folder is missing (unplugged drive, deleted folder…), notes go to the default folder until it comes back.
function resolveDir() {
  MEETINGS_DIR = customDir && path.isAbsolute(customDir) && isDir(customDir) ? customDir : DEFAULT_DIR;
  return MEETINGS_DIR;
}
function folderInfo() {
  resolveDir();
  let count = 0;
  try { count = fs.readdirSync(MEETINGS_DIR).filter((id) => ID_RE.test(id) && fs.existsSync(fileOf(id))).length; } catch (_) {}
  return { dir: MEETINGS_DIR, defaultDir: DEFAULT_DIR, custom: customDir, isDefault: MEETINGS_DIR === DEFAULT_DIR, missing: !!customDir && MEETINGS_DIR !== customDir, count };
}
function busy() { return !!(current && (current.recording || current.stopping)); }
function moveNote(from, to) {
  try { fs.renameSync(from, to); }
  catch (e) {   // another drive: copy, then delete
    fs.cpSync(from, to, { recursive: true, errorOnExist: true, force: false });
    fs.rmSync(from, { recursive: true, force: true });
  }
}
// dir "" = back to the default folder. move: bring the existing notes along.
function setFolder({ dir, move } = {}) {
  if (busy()) return { error: "Arrête d'abord l'enregistrement." };
  let target = String(dir || "").trim().replace(/^"(.*)"$/, "$1");
  if (target && !path.isAbsolute(target)) return { error: "Indique le chemin complet du dossier." };
  target = target ? path.resolve(target) : "";
  const dest = target || DEFAULT_DIR;
  try {
    fs.mkdirSync(dest, { recursive: true });
    const probe = path.join(dest, ".jarvis-test-" + process.pid);
    fs.writeFileSync(probe, "ok");
    fs.rmSync(probe, { force: true });
  } catch (_) { return { error: "Jarvis ne peut pas écrire dans ce dossier. Choisis-en un autre." }; }
  const from = resolveDir();
  let moved = 0, skipped = 0;
  if (move && path.resolve(from) !== path.resolve(dest)) {
    let ids = [];
    try { ids = fs.readdirSync(from).filter((id) => ID_RE.test(id) && fs.existsSync(path.join(from, id, "reunion.json"))); } catch (_) {}
    for (const id of ids) {
      const to = path.join(dest, id);
      if (fs.existsSync(to)) { skipped++; continue; }
      try { moveNote(path.join(from, id), to); moved++; } catch (_) { skipped++; }
    }
  }
  customDir = target && path.resolve(target) !== path.resolve(DEFAULT_DIR) ? target : "";
  try {
    fs.mkdirSync(path.dirname(CONF_FILE), { recursive: true });
    fs.writeFileSync(CONF_FILE, JSON.stringify({ dir: customDir }, null, 2), "utf8");
  } catch (_) { return { error: "Impossible d'enregistrer ce réglage." }; }
  return { ok: true, moved, skipped, ...folderInfo() };
}

const ID_RE = /^[0-9A-Za-z-]{5,60}$/;
const dirOf = (id) => path.join(MEETINGS_DIR, id);
const fileOf = (id) => path.join(dirOf(id), "reunion.json");

function read(id) {
  if (!ID_RE.test(String(id || ""))) return null;
  try { return JSON.parse(fs.readFileSync(fileOf(id), "utf8")); } catch (_) { return null; }
}
function write(m) {
  fs.mkdirSync(dirOf(m.id), { recursive: true });
  const tmp = fileOf(m.id) + ".tmp";
  fs.writeFileSync(tmp, JSON.stringify(m, null, 2), "utf8");
  fs.renameSync(tmp, fileOf(m.id));
}

function newId() {
  const d = new Date(), p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}-${Math.random().toString(36).slice(2, 6)}`;
}

// live: "En direct" is on for this recording. stream: the audio goes to a live transcription stream as well
// (normal chunks still written and transcribed); live without stream: the recorder cuts short chunks (5 to 10 s).
// liveFallback says why it went back to chunks ("slow", "error", "stream").
function publicState() {
  const mode = { liveMode: !!liveMode(), streamReady: !!streamReady(), recorderReady: recorderClients.size > 0 };
  if (!current) return { active: false, ...mode };
  const { id, title, startedAt, recording, stopping, mic, sys, elapsed, error, micError, sysError, live, stream, liveFallback, idleSeconds, idleStopped } = current;
  return { active: true, id, title, startedAt, recording, stopping, mic, sys, elapsed, error, micError, sysError, live: !!live, stream: !!stream, liveFallback: liveFallback || "",
    idleSeconds: Math.round(idleSeconds || 0), idleWarn: recording && !stopping && (idleSeconds || 0) >= IDLE_WARN, idleStopAt: IDLE_STOP, idleStopped: !!idleStopped, ...mode };
}
const push = () => notifyPage(publicState());

function sendRecorder(cmd) {
  for (const res of recorderClients) res.write(`data: ${JSON.stringify(cmd)}\n\n`);
}

function create({ title, eventId, attendees, eventStart, eventEnd, meetLink } = {}) {
  resolveDir();
  const m = {
    id: newId(),
    title: String(title || "").slice(0, 200),
    eventId: eventId ? String(eventId).slice(0, 300) : null,
    eventStart: eventStart || null,
    eventEnd: eventEnd || null,
    meetLink: /^https:\/\/[^\s"'<>]{4,500}$/i.test(String(meetLink || "")) ? String(meetLink) : null,
    attendees: Array.isArray(attendees) ? attendees.slice(0, 50).map((a) => ({ name: String(a.name || ""), email: String(a.email || "") })) : [],
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
    startedAt: null,
    endedAt: null,
    status: "note",
    recordings: [],
    chunks: [],
    transcript: [],
    notes: "",
  };
  write(m);
  return m;
}

function start(body = {}) {
  if (current && (current.recording || current.stopping)) return { error: "Une réunion est déjà en cours d'enregistrement." };
  if (!recorderClients.size)
    return { error: "L'enregistrement passe par l'application Jarvis (icône près de l'horloge). Lance Jarvis depuis le Bureau, puis réessaie." };
  let m = body.id ? read(body.id) : null;
  if (body.id && !m) return { error: "Note introuvable." };
  if (!m) m = create(body);
  const rec = (m.recordings.length ? Math.max(...m.recordings.map((r) => r.rec)) : 0) + 1;
  const now = new Date().toISOString();
  m.recordings.push({ rec, startedAt: now, endedAt: null });
  m.startedAt = m.startedAt || now;
  m.status = "enregistrement";
  m.transcriptFinal = false;
  write(m);
  const audioDir = path.join(dirOf(m.id), "audio", "r" + rec);
  fs.mkdirSync(audioDir, { recursive: true });
  const live = !!liveMode();
  const stream = live && !!streamReady();
  current = { id: m.id, rec, title: m.title, startedAt: now, recording: true, stopping: false, mic: 0, sys: 0, elapsed: 0, error: "", lastBeat: Date.now(), live, stream, liveFallback: "" };
  // With a stream, chunks keep their normal length: the stream shows the text, the chunks make the transcript.
  // An older Jarvis.exe ignores "stream" and sends no audio: the stream then gives up and calls streamFailed.
  sendRecorder({ cmd: "start", id: m.id, dir: audioDir, live: live && !stream, stream });
  if (stream) try { onStream(m.id, rec, true); } catch (_) {}
  push();
  return { ok: true, meeting: publicState(), id: m.id };
}

function stop() {
  if (!current || !current.recording) return { error: "Aucun enregistrement en cours." };
  current.stopping = true;
  sendRecorder({ cmd: "stop", id: current.id });
  push();
  return { ok: true };
}

// Switches "En direct" on or off for the current recording: a stream when one can run, short chunks otherwise.
// reason ("slow", "error", "stream") = Jarvis fell back by itself.
// A recorder that ignores the "chunking" or "stream" command (older Jarvis.exe) keeps its chunk length: nothing breaks.
function setLive(on, reason = "") {
  if (!current || !current.recording || current.stopping || !!current.live === !!on) return false;
  const stream = !!on && !!streamReady();
  if (current.stream && !stream) {
    sendRecorder({ cmd: "stream", id: current.id, on: false });
    try { onStream(current.id, current.rec, false); } catch (_) {}
  }
  current.live = !!on;
  current.stream = stream;
  current.liveFallback = on ? "" : reason;
  sendRecorder({ cmd: "chunking", id: current.id, live: !!on && !stream });
  if (stream) {
    sendRecorder({ cmd: "stream", id: current.id, on: true });
    try { onStream(current.id, current.rec, true); } catch (_) {}
  }
  push();
  return true;
}
// Short chunks only: the backlog and failure checks of transcribe.js apply to them, never to a stream.
const isLive = (id) => !!(current && current.id === id && current.recording && current.live && !current.stream);

// The stream gave up (refused key, quota, no audio from an older recorder, too many failed connections):
// back to normal chunks, which were being written all along, so no audio is lost.
function streamFailed(id, reason = "stream") {
  if (!current || current.id !== id || !current.stream) return false;
  current.stream = false;
  current.live = false;
  current.liveFallback = reason;
  sendRecorder({ cmd: "stream", id, on: false });
  push();
  return true;
}

// Raw audio from the recorder (Jarvis.exe or recorder.js) for the stream: 16 kHz mono 16-bit, both tracks.
// at = position of the first sample since the start of this recording, in samples.
function pcm(id, at, mic, sys) {
  if (!current || current.id !== id || !current.recording || !current.stream) return false;
  try { onPcm(id, current.rec, +at || 0, mic, sys); } catch (_) {}
  return true;
}

function finish() {
  if (!current) return;
  const m = read(current.id);
  if (m) {
    const now = new Date().toISOString();
    const r = m.recordings.find((x) => x.rec === current.rec);
    if (r && !r.endedAt) r.endedAt = now;
    m.endedAt = now;
    m.status = "enregistrée";
    if (current.idleStopped && r) r.stoppedBy = "silence";
    write(m);
  }
  current.recording = false;
  current.stopping = false;
  if (current.stream) { current.stream = false; try { onStream(current.id, current.rec, false); } catch (_) {} }
  push();
  try { onEnded(current.id); } catch (_) {}
  const done = current;
  setTimeout(() => { if (current === done) { current = null; push(); } }, 8000);
}

function status(s) {
  if (!current || s.id !== current.id) return;
  current.lastBeat = Date.now();
  current.mic = Math.max(0, Math.min(1, +s.mic || 0));
  current.sys = Math.max(0, Math.min(1, +s.sys || 0));
  current.elapsed = +s.elapsed || 0;
  current.micError = String(s.micError || "");
  current.sysError = String(s.sysError || "");
  // Chunks Jarvis.exe could not write to disk (#89): the audio of that passage is lost, recording goes on.
  const writeError = String(s.writeError || ""), lost = Math.round(+s.lostSeconds || 0);
  if (writeError) current.error = `L'audio n'a pas pu être enregistré sur le disque (${writeError}). Ce passage de la réunion est perdu.`;
  else if (lost > 0) current.error = `${lost} s d'audio n'ont pas pu être enregistrées sur le disque.`;
  if (s.recording === false && current.recording) finish();
  else push();
}

function chunk(c) {
  const m = read(String(c.id || ""));
  if (!m) return { error: "Réunion inconnue." };
  const audioRoot = path.join(dirOf(m.id), "audio");
  const inside = (f) => f && path.resolve(f).startsWith(audioRoot + path.sep) && fs.existsSync(f);
  const rel = (f) => path.relative(audioRoot, path.resolve(f)).split(path.sep).join("/");
  const recDir = c.mic ? path.basename(path.dirname(String(c.mic))) : "";
  const rec = /^r\d+$/.test(recDir) ? +recDir.slice(1) : (current && current.id === m.id ? current.rec : 1);
  const entry = {
    rec,
    index: +c.index || 0,
    offset: +c.offset || 0,
    duration: +c.duration || 0,
    // seconds of this chunk already heard by the previous one (#363), 0 for an older recorder
    overlap: +c.overlap || 0,
    micPeak: +c.micPeak || 0,
    sysPeak: +c.sysPeak || 0,
    mic: inside(c.mic) ? rel(c.mic) : null,
    sys: inside(c.sys) ? rel(c.sys) : null,
    audio: true,
    transcribed: false,
  };
  m.chunks = m.chunks
    .filter((x) => !((x.rec || 1) === rec && x.index === entry.index))
    .concat(entry)
    .sort((a, b) => (a.rec || 1) - (b.rec || 1) || a.index - b.index);
  write(m);
  if (current && current.id === m.id && current.recording && !current.stopping) idle(entry);
  try { onChunk(m, entry); } catch (_) {}
  return { ok: true };
}

// Counts the silence of the current recording, chunk by chunk (#477). Returns what happened, for the tests.
function idle(entry) {
  const quiet = Math.max(entry.micPeak, entry.sysPeak) < IDLE_PEAK;
  const before = current.idleSeconds || 0;
  current.idleSeconds = quiet ? before + Math.max(0, entry.duration - entry.overlap) : 0;
  if (current.idleSeconds >= IDLE_STOP) {
    current.idleStopped = true;
    stop();
    return "stop";
  }
  // the page shows or hides "Toujours là ?" when the count crosses the threshold, either way
  if ((before >= IDLE_WARN) !== (current.idleSeconds >= IDLE_WARN)) push();
  // the user may be away from the page: a Windows notification too, once per stretch of silence
  if (before < IDLE_WARN && current.idleSeconds >= IDLE_WARN) {
    const left = Math.max(1, Math.round((IDLE_STOP - current.idleSeconds) / 60));
    sendRecorder({ cmd: "notify", title: "Toujours là ?", titleEn: "Still there?",
      text: `La réunion n'entend plus rien depuis ${Math.round(current.idleSeconds / 60)} min : l'écoute s'arrête dans ${left} min. Clique pour ouvrir Jarvis et continuer.`,
      textEn: `The meeting has heard nothing for ${Math.round(current.idleSeconds / 60)} min: listening stops in ${left} min. Click to open Jarvis and keep going.` });
  }
  return current.idleSeconds >= IDLE_WARN ? "warn" : quiet ? "quiet" : "sound";
}

// "Continuer" under "Toujours là ?": the user is there, the count starts again.
function keepListening() {
  if (!current || !current.recording) return { error: "Aucun enregistrement en cours." };
  current.idleSeconds = 0;
  push();
  return { ok: true };
}

function list() {
  resolveDir();
  if (!MEETINGS_DIR || !fs.existsSync(MEETINGS_DIR)) return [];
  return fs.readdirSync(MEETINGS_DIR)
    .map((id) => read(id))
    .filter(Boolean)
    .map((m) => ({
      id: m.id, title: m.title, eventId: m.eventId, createdAt: m.createdAt || m.startedAt, startedAt: m.startedAt, endedAt: m.endedAt,
      status: m.status, engines: m.engines || [], engineHosts: m.engineHosts || [], chunks: m.chunks.length, hasSummary: !!m.summary, attendees: m.attendees || [], eventStart: m.eventStart,
      preview: String(m.notes || "").replace(/[#*`>_-]+/g, " ").replace(/\s+/g, " ").trim().slice(0, 120),
    }))
    .sort((a, b) => String(b.createdAt).localeCompare(String(a.createdAt)));
}

// Chunks whose audio is kept but not transcribed yet: the page shows a marker for each one.
function missingChunks(m) {
  return m.chunks.filter((c) => c.audio && !c.transcribed).map((c) => ({ rec: c.rec || 1, index: c.index, offset: c.offset || 0, duration: c.duration || 30 }));
}

function get(id) {
  const m = read(id);
  if (!m) return null;
  const { chunks, ...rest } = m;
  return { ...rest, chunks: chunks.length, pending: chunks.filter((c) => c.audio && !c.transcribed).length, missing: missingChunks(m), recording: !!(current && current.id === id && current.recording) };
}

function save(id, { title, notes } = {}) {
  const m = read(id);
  if (!m) return { error: "Note introuvable." };
  if (typeof title === "string") m.title = title.slice(0, 200);
  if (typeof notes === "string") m.notes = notes.slice(0, 500000);
  m.updatedAt = new Date().toISOString();
  write(m);
  if (current && current.id === id) { current.title = m.title; push(); }
  return { ok: true, updatedAt: m.updatedAt };
}

// Match on both position and time so a concurrent change cannot remove the wrong block.
function removeSegment(id, index, at) {
  const m = read(id);
  if (!m) return { error: "Note introuvable." };
  const list = m.transcript || [];
  let i = Number(index);
  if (!(list[i] && list[i].at === at)) i = list.findIndex((x) => x.at === at);
  if (i < 0) return { error: "Ce bloc n'existe plus." };
  list.splice(i, 1);
  m.transcript = list;
  write(m);
  return { ok: true, transcript: list };
}

function remove(id) {
  const m = read(id);
  if (!m) return { error: "Note introuvable." };
  if (current && current.id === id && (current.recording || current.stopping)) return { error: "Arrête d'abord l'enregistrement." };
  fs.rmSync(dirOf(id), { recursive: true, force: true });
  return { ok: true };
}

function addRecorderClient(res) { recorderClients.add(res); push(); }
function removeRecorderClient(res) { recorderClients.delete(res); push(); }

module.exports = {
  keepListening, IDLE_PEAK, IDLE_WARN, IDLE_STOP, _idle: idle,
  init, folderInfo, setFolder, busy, create, start, stop, status, chunk, list, get, save, remove, removeSegment, missingChunks, read, write, dirOf, publicState, setLive, isLive, streamFailed, pcm,
  addRecorderClient, removeRecorderClient, sendRecorder, ID_RE,
};
