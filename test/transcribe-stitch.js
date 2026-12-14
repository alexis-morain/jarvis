// Plain node check of #363: the sentences are stitched back together as the transcript covers the audio
// (rolling, before the last chunks come back), and the final pass stitches everything once.
// Run: node test/transcribe-stitch.js
const assert = require("assert");
const transcribe = require("../transcribe");

const seg = (id, rec, chunk, speaker, start, end, text) =>
  ({ id, rec, chunk, speaker, attribution: speaker === "Moi" ? "me" : "them", start_time: start, end_time: end, text });
const words = (m) => m.map((s) => s.text);

const m = { transcript: [
  seg("a", 1, 1, "Moi", 0, 4, "on commence"),
  seg("b", 1, 1, "Moi", 5, 9, "par le plan"),
  seg("c", 1, 2, "Les autres", 10, 12, "merci Jean"),
  seg("d", 1, 3, "Les autres", 13, 15, "pour ton retour"),
] };

// Rolling: everything before the first chunk still waiting (limit = coveredUntil) is stitched at once,
// the segments at and after the limit keep their shape until their own chunk comes back.
const rolling = transcribe._test.stitchSegments(m, 10);
assert.deepStrictEqual(words(rolling), ["on commence par le plan", "merci Jean", "pour ton retour"], "merged up to the limit only");
assert.strictEqual(rolling[0].end_time, 9, "the block ends where its last segment ends");

// Final: no limit, the same rule stitches the rest.
const final = transcribe._test.stitchSegments(m);
assert.deepStrictEqual(words(final), ["on commence par le plan", "merci Jean pour ton retour"]);

// What never merges: another speaker, another recording, a gap of 3 s or more.
const apart = { transcript: [
  seg("a", 1, 1, "Moi", 0, 4, "un"),
  seg("b", 1, 1, "Les autres", 5, 7, "deux"),
  seg("c", 2, 1, "Moi", 8, 10, "trois"),
  seg("d", 1, 2, "Moi", 14, 16, "quatre"),
] };
assert.deepStrictEqual(words(transcribe._test.stitchSegments(apart)), ["un", "deux", "trois", "quatre"]);

// finalPass: once every chunk is done the whole transcript is stitched, and only once.
const done = {
  status: "enregistrée", transcriptFinal: false,
  chunks: [{ rec: 1, index: 1, audio: false, transcribed: true }],
  transcript: [seg("a", 1, 1, "Moi", 0, 4, "bonjour"), seg("b", 1, 1, "Moi", 5, 8, "à tous")],
};
assert.strictEqual(transcribe._test.finalPass(done), true);
assert.deepStrictEqual(words(done.transcript), ["bonjour à tous"]);
assert.strictEqual(done.transcriptFinal, true);
assert.strictEqual(transcribe._test.finalPass(done), false, "a second call does nothing");

// A chunk still waiting (or a recording still going): no final pass, the rolling stitch does the work.
const pending = {
  status: "enregistrement", transcriptFinal: false,
  chunks: [{ rec: 1, index: 1, audio: false, transcribed: true }, { rec: 1, index: 2, audio: true, transcribed: false }],
  transcript: [seg("a", 1, 1, "Moi", 0, 4, "bonjour"), seg("b", 1, 1, "Moi", 5, 8, "à tous")],
};
assert.strictEqual(transcribe._test.finalPass(pending), false);

console.log("transcribe-stitch: ok");
