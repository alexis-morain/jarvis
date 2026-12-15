// Plain node check of the true live stream (#159): the Gemini Live client (stt-live.js) with a fake WebSocket and
// fake timers, the recorder commands of meetings.js, and the live text pruned once the chunks cover it (transcribe.js).
// Run: node test/live-stream.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const live = require("../stt-live");

// ---- fake WebSocket and timers ----
const sockets = [];
class FakeWS {
  constructor(url, opts) { this.url = url; this.opts = opts; this.sent = []; this.closed = false; sockets.push(this); }
  send(s) { this.sent.push(JSON.parse(s)); }
  close() { this.closed = true; }
  open() { this.onopen && this.onopen(); }
  msg(o, binary) { const s = JSON.stringify(o); this.onmessage({ data: binary ? new TextEncoder().encode(s).buffer : s }); }
  shut(code, reason) { this.onclose({ code, reason }); }
}
const timers = (() => {
  let list = [], id = 0;
  return {
    setTimeout: (fn, ms) => { list.push({ id: ++id, fn, ms }); return id; },
    clearTimeout: (t) => { list = list.filter((x) => x.id !== t); },
    // runs the pending timers whose delay matches
    run: (pred = () => true) => { const due = list.filter((x) => pred(x.ms)); list = list.filter((x) => !due.includes(x)); due.forEach((x) => x.fn()); return due.length; },
  };
})();
const pcm = (n) => Buffer.alloc(n * 2, 1);

{
  // Setup, audio buffered until setupComplete, text in text and binary frames.
  const texts = [], interims = [], ends = [];
  const s = live.createStream({ apiKey: "k", language: "fr", words: ["Jarvis"], onText: (t) => texts.push(t), onInterim: (t) => interims.push(t), onEnd: (r) => ends.push(r), WS: FakeWS, timers });
  const ws = sockets[0];
  assert.strictEqual(ws.opts.headers["x-goog-api-key"], "k", "key in a header, not in the URL");
  assert.ok(!/key=/.test(ws.url));
  ws.open();
  const setup = ws.sent[0].setup;
  assert.strictEqual(setup.model, "models/gemini-3.5-transcribe-live");
  assert.deepStrictEqual(setup.generationConfig.responseModalities, ["TEXT"]);
  assert.deepStrictEqual(setup.inputAudioTranscription, { languageCodes: ["fr-FR"], customVocabulary: ["Jarvis"] });
  s.push(pcm(1600));
  assert.strictEqual(ws.sent.length, 1, "no audio before setupComplete");
  ws.msg({ setupComplete: {} }, true);
  assert.strictEqual(ws.sent.length, 2);
  assert.strictEqual(ws.sent[1].realtimeInput.audio.mimeType, "audio/pcm;rate=16000");
  assert.strictEqual(Buffer.from(ws.sent[1].realtimeInput.audio.data, "base64").length, 3200);
  ws.msg({ serverContent: { interimInputTranscription: { text: "bonj" } } });
  ws.msg({ serverContent: { inputTranscription: { text: " Bonjour à tous. " } } }, true);
  assert.deepStrictEqual(texts, ["Bonjour à tous."]);
  assert.deepStrictEqual(interims, ["bonj", ""]);

  // goAway: a new session opens; the old one is retired (audioStreamEnd) once the new one is ready. No failure counted.
  ws.msg({ goAway: { timeLeft: "10s" } });
  const ws2 = sockets[1];
  ws2.open();
  s.push(pcm(160));
  assert.strictEqual(ws2.sent.length, 1, "audio waits for the new session");
  ws2.msg({ setupComplete: {} });
  assert.ok(ws.sent.some((m) => m.realtimeInput && m.realtimeInput.audioStreamEnd), "old session retired");
  assert.ok(ws2.sent.some((m) => m.realtimeInput && m.realtimeInput.audio), "buffered audio sent to the new session");
  ws.shut(1000, "");                 // the retired session closing is not a failure
  assert.deepStrictEqual(ends, []);

  // Transient drops: bounded reconnections, then onEnd once.
  for (let i = 0; i < live._test.MAX_FAILS; i++) {
    sockets[sockets.length - 1].shut(1011, "internal");
    assert.strictEqual(timers.run((ms) => [1000, 3000, 9000].includes(ms)), 1, "one retry scheduled");
  }
  sockets[sockets.length - 1].shut(1011, "internal");
  assert.strictEqual(ends.length, 1, "gives up after " + live._test.MAX_FAILS + " retries");
  s.stop();
  assert.strictEqual(ends.length, 1);
}

{
  // A refused key or quota ends at once, without retrying.
  sockets.length = 0;
  const ends = [];
  live.createStream({ apiKey: "bad", onEnd: (r) => ends.push(r), WS: FakeWS, timers });
  sockets[0].open();
  sockets[0].shut(1007, "API key not valid. Please pass a valid API key.");
  assert.strictEqual(ends.length, 1);
  assert.strictEqual(sockets.length, 1);
  assert.ok(live._test.fatal(1011, "You exceeded your current quota"));
  assert.ok(!live._test.fatal(1011, "Internal error"));

  // No setupComplete in time: counted as a failure, retried.
  sockets.length = 0;
  const s = live.createStream({ apiKey: "k", WS: FakeWS, timers });
  assert.strictEqual(timers.run((ms) => ms === 10000), 1);
  assert.ok(sockets[0].closed);
  assert.strictEqual(timers.run((ms) => ms === 1000), 1);
  assert.strictEqual(sockets.length, 2);
  // stop() after setupComplete sends audioStreamEnd, then closes.
  sockets[1].open(); sockets[1].msg({ setupComplete: {} });
  s.stop();
  assert.ok(sockets[1].sent.some((m) => m.realtimeInput && m.realtimeInput.audioStreamEnd));
  timers.run();
  assert.ok(sockets[1].closed);

  // Without WebSocket (old Node), the stream ends with "unsupported".
  const e2 = [];
  live.createStream({ apiKey: "k", WS: null, onEnd: (r) => e2.push(r), timers });
  assert.deepStrictEqual(e2, ["unsupported"]);
}

{
  // Mixing both tracks: summed, clipped, the shorter one padded with silence.
  const a = Buffer.alloc(6), b = Buffer.alloc(4);
  a.writeInt16LE(30000, 0); b.writeInt16LE(10000, 0);
  a.writeInt16LE(-5, 2); b.writeInt16LE(7, 2);
  a.writeInt16LE(9, 4);
  const m = live.mix(a, b);
  assert.deepStrictEqual([m.readInt16LE(0), m.readInt16LE(2), m.readInt16LE(4)], [32767, 2, 9]);
}

// ---- meetings.js: recorder commands ----
const meetings = require("../meetings");
const stt = require("../stt");
const transcribe = require("../transcribe");
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-test-stream-"));
process.on("exit", () => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });   // no jarvis-* folder left in %TEMP% (#409)
const cmds = [];
let ready = true;
const streamCalls = [], pcmCalls = [];
meetings.init(tmp, { liveMode: () => true, streamReady: () => ready, onStream: (id, rec, on) => streamCalls.push(on), onPcm: (id, rec, at, mic, sys) => pcmCalls.push(at) });
meetings.addRecorderClient({ write: (t) => cmds.push(JSON.parse(t.slice(6))) });
const r = meetings.start({ title: "Test" });
assert.ok(r.ok);
const start = cmds.find((c) => c.cmd === "start");
assert.strictEqual(start.stream, true);
assert.strictEqual(start.live, false, "normal chunks while streaming");
assert.deepStrictEqual(streamCalls, [true]);
assert.strictEqual(meetings.isLive(r.id), false, "backlog checks never apply to a stream");
assert.strictEqual(meetings.pcm(r.id, 1600, Buffer.alloc(4), Buffer.alloc(4)), true);
assert.strictEqual(meetings.pcm("other", 0, Buffer.alloc(4), Buffer.alloc(4)), false);
assert.deepStrictEqual(pcmCalls, [1600]);
// The stream gives up: back to chunks, recorder told, no more audio forwarded.
assert.strictEqual(meetings.streamFailed(r.id, "stream"), true);
assert.deepStrictEqual(cmds[cmds.length - 1], { cmd: "stream", id: r.id, on: false });
const st = meetings.publicState();
assert.strictEqual(st.stream, false);
assert.strictEqual(st.live, false);
assert.strictEqual(st.liveFallback, "stream");
assert.strictEqual(meetings.pcm(r.id, 3200, Buffer.alloc(4), Buffer.alloc(4)), false);
// "En direct" again without a stream available: short chunks, as before #159.
ready = false;
assert.strictEqual(meetings.setLive(true, ""), true);
assert.deepStrictEqual(cmds[cmds.length - 1], { cmd: "chunking", id: r.id, live: true });
assert.strictEqual(meetings.isLive(r.id), true);
meetings.setLive(false, "");
// And with a stream available: stream on, normal chunks.
ready = true;
meetings.setLive(true, "");
assert.deepStrictEqual(cmds.slice(-2), [{ cmd: "chunking", id: r.id, live: false }, { cmd: "stream", id: r.id, on: true }]);
assert.deepStrictEqual(streamCalls, [true, true]);

// ---- transcribe.js: live text shown until the chunks cover it ----
let handlers = null, pushed = [], stopped = 0;
stt.openLive = (h) => { handlers = h; return { push: (b) => pushed.push(b.length), stop: () => { stopped++; } }; };
const notes = [];
const m = { id: "test-0159", status: "enregistrement", transcript: [], recordings: [{ rec: 1, startedAt: new Date().toISOString() }], chunks: [] };
const fakeMeetings = {
  read: (id) => (id === m.id ? JSON.parse(JSON.stringify(m)) : null), write: () => {}, list: () => [], dirOf: () => tmp,
  missingChunks: () => [], isLive: () => false, setLive: () => false, streamFailed: (id, reason) => { notes.push("failed:" + reason); return true; },
};
transcribe.init({ meetings: fakeMeetings, dataDir: tmp, notify: (id, p) => { if (p.live) notes.push(p.live); } });
transcribe.onStream(m.id, 1, true);
assert.strictEqual(transcribe.livePcm(m.id, 1, 0, pcm(16000 * 4), pcm(16000 * 4)), true);   // 4 s of audio
handlers.onText("Première phrase.");
assert.strictEqual(transcribe.livePcm(m.id, 1, 16000 * 4, pcm(16000 * 8), null), true);     // up to 12 s
handlers.onText("Deuxième phrase.");
assert.deepStrictEqual(transcribe.liveView(m.id).text, ["Première phrase.", "Deuxième phrase."]);
// A first chunk (0-6 s) transcribed: the first sentence (heard by 4 s) goes, the second stays.
m.chunks.push({ rec: 1, index: 1, offset: 0, duration: 6, audio: false, transcribed: true });
m.chunks.push({ rec: 1, index: 2, offset: 6, duration: 8, audio: true, transcribed: false });
assert.deepStrictEqual(transcribe.liveView(m.id).text, ["Deuxième phrase."]);
assert.strictEqual(transcribe._test.coveredUntil(m, 1), 6);
// The stream gives up: meetings is told, the text heard so far stays shown.
handlers.onEnd("quota");
assert.ok(notes.includes("failed:stream"));
assert.strictEqual(stopped, 1);
assert.deepStrictEqual(transcribe.liveView(m.id).text, ["Deuxième phrase."]);
assert.strictEqual(transcribe.livePcm(m.id, 1, 0, pcm(10), null), false, "no stream any more");
assert.ok(/live-off .*reason=stream/.test(fs.readFileSync(path.join(tmp, "transcription.log"), "utf8")));

// No audio from the recorder (older Jarvis.exe): the watchdog gives up.
transcribe.onStream(m.id, 1, true);
const before = notes.filter((n) => n === "failed:stream").length;
setTimeout(() => {
  assert.strictEqual(notes.filter((n) => n === "failed:stream").length, before + 1, "watchdog");
  console.log("ok");
  process.exit(0);
}, 8300);
