// Plain node check of #363: the recorder writes the last 1.5 s of a chunk at the head of the next one
// (chunk.overlap, shifted offset), the field survives in reunion.json, and the duplicated segments are
// dropped at assembly. Run: node test/transcribe-overlap.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const meetings = require("../meetings");
const recorder = require("../recorder");
const transcribe = require("../transcribe");
const { RATE } = require("../stt-live");

// ---- the recorder keeps a tail and shifts the offset ----
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-test-ov-"));
const chunks = [];
recorder.init({ meetings: { chunk: (c) => chunks.push(c), addRecorderClient: () => {} }, platform: "linux" });   // addRecorderClient: called where a recorder is installed
const pcm = (seconds) => Buffer.alloc(RATE * seconds * 2);
const track = (buffers) => ({
  parts: buffers.slice(), bytes: buffers.reduce((a, b) => a + b.length, 0), tail: null, live: null,
  take() { const b = Buffer.concat(this.parts, this.bytes); this.parts = []; this.bytes = 0; return b; },
});
const s = { id: "ov-test-0001", dir: tmp, index: 1, chunkStart: 0, t0: Date.now() - 2000, mic: track([pcm(2)]), sys: track([pcm(2)]), live: false };
recorder._test.flush(s, false);
assert.strictEqual(chunks[0].offset, 0);
assert.strictEqual(chunks[0].overlap, undefined, "the first chunk repeats nothing");
assert.ok(s.mic.tail && s.mic.tail.length === Math.round(RATE * recorder._test.OVERLAP_SECONDS) * 2, "the tail is kept for the next chunk");

s.t0 = Date.now() - 4000;
s.mic.parts = [pcm(2)]; s.mic.bytes = pcm(2).length;
s.sys.parts = [pcm(2)]; s.sys.bytes = pcm(2).length;
recorder._test.flush(s, true);
assert.strictEqual(chunks[1].overlap, recorder._test.OVERLAP_SECONDS);
assert.strictEqual(chunks[1].offset, 0.5, "the file starts 1.5 s before the logical boundary");
assert.strictEqual(chunks[1].duration, 3.5);
assert.strictEqual(s.mic.tail, null, "nothing kept after the last chunk");

// ---- the field survives in reunion.json ----
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-test-ovm-"));
meetings.init(dir, {});
const note = meetings.create({});
meetings.chunk({ id: note.id, index: 1, offset: 0, duration: 15, micPeak: 0.01, sysPeak: 0.01, mic: null, sys: null, overlap: 1.5 });
meetings.chunk({ id: note.id, index: 2, offset: 15, duration: 15, micPeak: 0.01, sysPeak: 0.01, mic: null, sys: null });
assert.strictEqual(meetings.read(note.id).chunks[0].overlap, 1.5);
assert.strictEqual(meetings.read(note.id).chunks[1].overlap, 0, "an older recorder without overlap stays at 0");

// ---- the duplicated segments are dropped at assembly ----
const seg = (id, chunk, start, end, text) => ({ id, rec: 1, chunk, speaker: "Les autres", attribution: "them", start_time: start, end_time: end, text });
const fc = { rec: 1, index: 2, offset: 15, overlap: 1.5 };
const existing = [seg("p1", 1, 10, 16, "bonjour jean dupont"), seg("p2", 1, 5, 8, "on commence la réunion")];
const added = [
  seg("a1", 2, 15, 19.5, "bonjour jean dupont"),            // the same words, cut by the overlap: dropped
  seg("a2", 2, 15.5, 19, "parlons du budget prévisionnel"), // new words in the shared window: kept
  seg("a3", 2, 18, 22, "bonjour jean dupont dit plus tard"), // at or after the zone: kept
];
const kept = transcribe._test.dropOverlapped(existing, added, fc);
assert.deepStrictEqual(kept.map((x) => x.id), ["a2", "a3"]);

// No overlap field (older recorder, Windows chunks): nothing is ever dropped.
assert.strictEqual(transcribe._test.dropOverlapped(existing, added, { rec: 1, index: 2, offset: 15 }).length, 3);

fs.rmSync(tmp, { recursive: true, force: true });
fs.rmSync(dir, { recursive: true, force: true });
console.log("transcribe-overlap: ok");
