#!/usr/bin/env node
// Latency measures anyone can redo: `npm run bench -- --server <nemos-server> ...`, see docs/benchmarks/README.md.
// Starts its own nemos-server on a free port with an empty data folder, removed at the end: the notes, the
// settings and the keys of an installed Nemos are never read nor changed.
const fs = require("fs"), net = require("net"), os = require("os"), path = require("path"), crypto = require("crypto");
const { spawn, spawnSync } = require("child_process");

const RATE = 16000, CHUNK_SECONDS = 30;
// Public domain (Kennedy, 1961), pinned: every run transcribes the same words.
const SAMPLE = {
  url: "https://raw.githubusercontent.com/ggml-org/whisper.cpp/8a9ad7844d6e2a10cddf4b92de4089d7ac2b14a9/samples/jfk.wav",
  sha256: "59dfb9a4acb36fe2a2affc14bacbee2920ff435cb13cc314a08c13f66ba7860e",
};
const QUESTION = "Explique en deux phrases pourquoi le ciel est bleu.";
const LABELS = {
  "server-start": "Server ready",
  "note-create": "New note",
  "transcribe-60s": "One minute of audio transcribed",
  summary: "Meeting summary",
  reply: "Dialogue answer",
};
const HELP = `usage: npm run bench -- --server <path of nemos-server> [options]
  --stt <provider[:model]>    engine of the transcription, e.g. groq:whisper-large-v3-turbo or local:small
  --chat <provider[:model]>   model of the summary and the answers, e.g. ollama:gemma4
  --keys <MES_CLES.txt>       keys of the online services, copied for the time of the run
  --whisper <folder>          "whisper" folder of a Nemos data folder, for --stt local
  --audio <file.wav>          another sample than the default one (16 kHz, mono, 16 bits)
  --runs <n>                  measures of each kind (3)
  --out <file.jsonl>          where to write the raw data`;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const now = () => performance.now();

function engine(text) {
  const i = text.indexOf(":");
  return i < 0 ? { provider: text, model: "" } : { provider: text.slice(0, i), model: text.slice(i + 1) };
}

function parseArgs(argv) {
  const o = { runs: 3 };
  for (let i = 0; i < argv.length; i += 2) {
    const name = argv[i].replace(/^--/, ""), value = argv[i + 1];
    if (!argv[i].startsWith("--") || !["server", "stt", "chat", "keys", "whisper", "audio", "runs", "out"].includes(name)) throw new Error("Unknown option " + argv[i]);
    if (!value || value.startsWith("--")) throw new Error(`--${name} needs a value`);
    o[name] = value;
  }
  if (!o.server) throw new Error("--server is required");
  o.runs = Number(o.runs);
  if (!Number.isInteger(o.runs) || o.runs < 1 || o.runs > 50) throw new Error("--runs goes from 1 to 50");
  for (const k of ["stt", "chat"]) if (o[k]) o[k] = engine(o[k]);
  if (o.stt?.provider === "local" && !(o.stt.model && o.whisper)) throw new Error("this computer's engine needs --stt local:<model> and --whisper <folder>");
  return o;
}

/** Stable: three runs at least, all within 20 % of the median. */
function stats(list) {
  if (!list.length) return null;
  const s = [...list].sort((a, b) => a - b), mid = s.length >> 1;
  const median = s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2;
  const min = s[0], max = s[s.length - 1];
  return { median, min, max, stable: s.length >= 3 && max - median <= median * 0.2 && median - min <= median * 0.2 };
}

/** The sample repeated up to one minute, cut in chunks of 30 s like the recorder's. */
function minuteOfAudio(wav) {
  if (wav.toString("latin1", 0, 4) !== "RIFF" || wav.toString("latin1", 8, 12) !== "WAVE") throw new Error("The sample is not a WAV file");
  let fmt = null, pcm = null;
  for (let at = 12; at + 8 <= wav.length && !pcm;) {
    const id = wav.toString("latin1", at, at + 4), size = wav.readUInt32LE(at + 4), body = wav.subarray(at + 8, at + 8 + size);
    if (id === "fmt ") fmt = body;
    if (id === "data") pcm = body;
    at += 8 + size + (size % 2);
  }
  if (!fmt || !pcm || fmt.readUInt16LE(0) !== 1 || fmt.readUInt16LE(2) !== 1 || fmt.readUInt32LE(4) !== RATE || fmt.readUInt16LE(14) !== 16 || pcm.length < 2)
    throw new Error("The sample must be 16 kHz, mono, 16 bits");
  pcm = pcm.subarray(0, pcm.length - (pcm.length % 2));
  const bytes = RATE * 2 * CHUNK_SECONDS;
  const minute = Buffer.alloc(bytes * 2);
  for (let at = 0; at < minute.length; at += pcm.length) pcm.copy(minute, at);
  return [0, 1].map((i) => {
    const h = Buffer.alloc(44);
    h.write("RIFF", 0); h.writeUInt32LE(36 + bytes, 4); h.write("WAVEfmt ", 8); h.writeUInt32LE(16, 16);
    h.writeUInt16LE(1, 20); h.writeUInt16LE(1, 22); h.writeUInt32LE(RATE, 24); h.writeUInt32LE(RATE * 2, 28);
    h.writeUInt16LE(2, 32); h.writeUInt16LE(16, 34); h.write("data", 36); h.writeUInt32LE(bytes, 40);
    return Buffer.concat([h, minute.subarray(i * bytes, (i + 1) * bytes)]);
  });
}

async function sample(file) {
  if (file) return fs.readFileSync(file);
  const r = await fetch(SAMPLE.url);
  if (!r.ok) throw new Error(`The audio sample could not be downloaded (HTTP ${r.status}): give one with --audio`);
  const wav = Buffer.from(await r.arrayBuffer());
  if (crypto.createHash("sha256").update(wav).digest("hex") !== SAMPLE.sha256) throw new Error("The audio sample is not the expected one");
  return wav;
}

const freePort = () => new Promise((resolve, reject) => {
  const s = net.createServer().once("error", reject);
  s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => resolve(port)); });
});

class Nemos {
  constructor(program, data) { this.program = path.resolve(program); this.data = data; }

  /** Milliseconds from the launch of the program to its first answer. */
  async start() {
    this.port = await freePort();
    let failure = "";
    const t = now();
    this.child = spawn(this.program, [], { stdio: "ignore", detached: process.platform !== "win32", env: { ...process.env, NEMOS_PORT: String(this.port), NEMOS_DATA: this.data } });
    this.gone = new Promise((r) => {
      this.child.once("error", (e) => { failure = e.message; r(); });
      this.child.once("exit", (code) => { failure ||= "exit code " + code; r(); });
    });
    while (now() - t < 30000) {
      if (failure) throw new Error("nemos-server did not start: " + failure);
      try { this.status = await this.call("GET", "/api/status"); return now() - t; } catch { await sleep(5); }
    }
    throw new Error("nemos-server did not answer within 30 s");
  }

  /** The server and the engines it started: whisper-server would stay behind. Nothing here is worth a clean stop. */
  kill() {
    if (!this.child?.pid) return;
    if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(this.child.pid), "/T", "/F"], { stdio: "ignore" });
    else try { process.kill(-this.child.pid, "SIGKILL"); } catch {} // already gone
    this.child = null;
  }

  async stop() { this.kill(); await this.gone; }

  async call(method, route, body) {
    const origin = `http://localhost:${this.port}`;
    const r = await fetch(`http://127.0.0.1:${this.port}${route}`, {
      method,
      headers: { "content-type": "application/json", "x-nemos": "1", origin },
      body: body && JSON.stringify(body),
      signal: AbortSignal.timeout(method === "GET" ? 5000 : 310000),
    });
    const value = await r.json();
    if (!r.ok || value.error) throw new Error(value.error || "HTTP " + r.status);
    return value;
  }

  file(id) { return path.join(this.data, "reunions", id, "reunion.json"); }
  read(id) { return JSON.parse(fs.readFileSync(this.file(id), "utf8")); }
  async note(extra = {}) {
    const { id } = await this.call("POST", "/api/meeting/new", { title: "Mesure" });
    fs.writeFileSync(this.file(id), JSON.stringify({ ...this.read(id), ...extra }));
    return id;
  }
}

async function transcribe(nemos, chunks) {
  const started = new Date().toISOString();
  const id = await nemos.note({
    status: "enregistrée", startedAt: started, recordings: [{ rec: 1, startedAt: started }],
    chunks: chunks.map((_, index) => ({
      rec: 1, index, offset: index * CHUNK_SECONDS, duration: CHUNK_SECONDS, overlap: 0,
      micPeak: 0, sysPeak: 0.5, mic: null, sys: `r1/sys-${index}.wav`, audio: true, transcribed: false,
    })),
  });
  const audio = path.join(path.dirname(nemos.file(id)), "audio", "r1");
  fs.mkdirSync(audio, { recursive: true });
  chunks.forEach((c, i) => fs.writeFileSync(path.join(audio, `sys-${i}.wav`), c));
  const t = now();
  await nemos.call("POST", "/api/meeting/retry-transcription", { id });
  while (now() - t < 300000) {
    await sleep(20);
    let m;
    try { m = nemos.read(id); } catch { continue; } // being written
    if (!m.chunks.every((c) => c.transcribed)) continue;
    const ms = now() - t;
    if (!m.transcript?.length) throw new Error("the transcription is empty");
    return ms;
  }
  throw new Error("no transcription after 5 minutes, see --stt");
}

const seconds = (ms) => (ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(2)} s`);

function table(rows) {
  const lines = ["| Measure | Engine | Median | Min | Max | Stable |", "|---|---|---|---|---|---|"];
  for (const measure of Object.keys(LABELS)) {
    const mine = rows.filter((r) => r.measure === measure);
    if (!mine.length) continue;
    const s = stats(mine.filter((r) => r.ok).map((r) => r.ms));
    const failed = mine.filter((r) => !r.ok).length;
    const cells = s ? [seconds(s.median), seconds(s.min), seconds(s.max), s.stable && !failed ? "yes" : "no"] : ["failed", "", "", "no"];
    lines.push(`| ${[LABELS[measure], mine[0].engine || "none", ...cells].join(" | ")} |`);
  }
  return lines.join("\n");
}

async function main(argv) {
  const o = parseArgs(argv);
  const chunks = o.stt ? minuteOfAudio(await sample(o.audio)) : [];
  if (o.out) {
    fs.mkdirSync(path.dirname(path.resolve(o.out)), { recursive: true });
    fs.closeSync(fs.openSync(o.out, "a")); // refused now rather than after the measures
  }
  const data = fs.mkdtempSync(path.join(os.tmpdir(), "nemos-bench-"));
  const nemos = new Nemos(o.server, data);
  const rows = [];
  // the folder may hold a copy of the keys: removed however the script ends
  process.on("exit", () => { nemos.kill(); fs.rmSync(data, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); });
  for (const s of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(s, () => process.exit(130));

  const measure = async (name, by, run) => {
    for (let i = 1; i <= o.runs; i++) {
      let ms = null;
      try { ms = Math.round((await run()) * 10) / 10; } catch (e) { console.error(`${name} #${i}: ${e.message}`); }
      rows.push({ type: "measure", measure: name, engine: by ? [by.provider, by.model].filter(Boolean).join(":") : "", run: i, ok: ms !== null, ms });
      if (ms !== null) console.error(`${name} #${i}: ${seconds(ms)}`);
    }
  };
  const timed = (work) => async () => { const t = now(); await work(); return now() - t; };

  try {
    if (o.keys) {
      fs.copyFileSync(o.keys, path.join(data, "MES_CLES.txt"));
      fs.chmodSync(path.join(data, "MES_CLES.txt"), 0o600);
    }
    if (o.whisper) fs.symlinkSync(path.resolve(o.whisper), path.join(data, "whisper"), "junction");

    await measure("server-start", null, async () => { await nemos.stop(); return nemos.start(); });
    if (!nemos.status) throw new Error("nemos-server never answered");
    const head = {
      type: "run", date: new Date().toISOString(), version: nemos.status.version || "",
      os: `${os.platform()} ${os.release()} ${os.arch()}`, cpu: os.cpus()[0]?.model.trim() || "", cores: os.cpus().length,
      ramGb: Math.round(os.totalmem() / 2 ** 30), load: os.loadavg()[0], runs: o.runs,
    };
    rows.unshift(head);

    const local = o.stt?.provider === "local" ? o.stt.model : "";
    // without the clean-up by the chat model that follows a transcription: another call, and the next one waits for it
    await nemos.call("PUT", "/api/settings", { prompts: { cleanMeeting: false }, localModel: local });
    if (local) {
      const { model } = (await nemos.call("GET", "/api/machine")).local;
      if (model !== local) throw new Error(`The model ${local} is not in the --whisper folder`);
    }
    const lists = {};
    if (o.stt) lists.transcription = [local ? { provider: "local", model: "" } : o.stt];
    if (o.chat) lists.chat = lists.dialogue = [o.chat];
    if (o.stt || o.chat) await nemos.call("PUT", "/api/ai/chains", lists);

    await measure("note-create", null, timed(() => nemos.call("POST", "/api/meeting/new", { title: "Mesure" })));
    if (o.chat) {
      const meeting = JSON.parse(fs.readFileSync(path.join(__dirname, "bench-meeting.json"), "utf8"));
      await measure("summary", o.chat, async () => {
        const id = await nemos.note(meeting);
        return timed(() => nemos.call("POST", `/api/meeting/${id}/summary`, { template: "reunion" }))();
      });
      await measure("reply", o.chat, timed(() => nemos.call("POST", "/api/chat", { history: [{ role: "user", text: QUESTION }] })));
    }
    if (o.stt) await measure("transcribe-60s", o.stt, () => transcribe(nemos, chunks));
  } finally {
    await nemos.stop();
    if (o.out && rows.length) fs.writeFileSync(o.out, rows.map((r) => JSON.stringify(r)).join("\n") + "\n");
  }
  const measures = rows.filter((r) => r.type === "measure");
  console.log(table(measures));
  return measures.every((r) => r.ok) ? 0 : 1;
}

module.exports = { stats, minuteOfAudio, parseArgs, table };
if (require.main === module) {
  if (process.argv.includes("--help")) console.log(HELP);
  else main(process.argv.slice(2)).then((code) => { process.exitCode = code; }, (e) => { console.error(e.message); process.exitCode = 1; });
}
