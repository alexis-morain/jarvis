// Plain node check of live transcription (short chunks): too many chunks waiting, or a failed chunk,
// sends the recorder back to 15-30 s chunks, and meetings.setLive tells the recorder with a "chunking" command.
// Run: node test/transcribe-live.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const real = require("../meetings");
const stt = require("../stt");
const transcribe = require("../transcribe");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-test-live-"));

process.on("exit", () => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });   // no jarvis-* folder left in %TEMP% (#409)
fs.mkdirSync(path.join(tmp, "audio", "r1"), { recursive: true });

let fail = false;
stt.transcribeChunk = async () => {
  await new Promise((r) => setTimeout(r, 30));
  if (fail) return { retry: true, error: "overloaded", code: "geminiDown" };
  return { segments: [{ track: "mic", start_time: 0, end_time: 2, text: "bonjour" }], used: { engine: "gemini", host: "" } };
};

const chunk = (i) => {
  fs.writeFileSync(path.join(tmp, "audio", "r1", i + "-mic.wav"), Buffer.alloc(64));
  return { rec: 1, index: i, offset: (i - 1) * 6, duration: 6, micPeak: 0.01, sysPeak: 0, mic: "r1/" + i + "-mic.wav", sys: null, audio: true, transcribed: false };
};
const m = { id: "test-0003", status: "enregistrement", transcript: [], recordings: [], startedAt: new Date().toISOString(), chunks: [] };
let live = true;
const offs = [];
const meetings = {
  read: (id) => (id === m.id ? JSON.parse(JSON.stringify(m)) : null),
  write: (x) => Object.assign(m, JSON.parse(JSON.stringify(x))),
  list: () => [{ id: m.id }],
  dirOf: () => tmp,
  missingChunks: real.missingChunks,
  isLive: () => live,
  setLive: (on, reason) => { if (live === on) return false; live = on; offs.push(reason); return true; },
};
transcribe.init({ meetings, dataDir: tmp });

(async () => {
  // Five chunks arrive faster than they are transcribed: the backlog switches live off once.
  for (let i = 1; i <= 5; i++) { const c = chunk(i); m.chunks.push(c); transcribe.enqueue(m.id, c); }
  assert.deepStrictEqual(offs, ["slow"]);
  assert.strictEqual(live, false);
  await new Promise((r) => setTimeout(r, 400));
  assert.ok(m.chunks.every((c) => c.transcribed), "the backlog is still transcribed");

  // Live again, then a failed chunk: back to normal chunks at once.
  live = true; fail = true;
  const c = chunk(6); m.chunks.push(c); transcribe.enqueue(m.id, c);
  await new Promise((r) => setTimeout(r, 150));
  assert.deepStrictEqual(offs, ["slow", "error"]);
  assert.ok(/live-off .*reason=error/.test(fs.readFileSync(path.join(tmp, "transcription.log"), "utf8")));

  // The real meetings.setLive sends nothing without a recording in progress.
  assert.strictEqual(real.setLive(true, ""), false);
  assert.strictEqual(real.isLive("test-0003"), false);
  console.log("ok");
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
