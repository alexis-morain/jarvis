// Plain node check of #477: a recording left on for nothing asks "Toujours là ?" after 5 min of silence and stops
// by itself after 15 min; any sound or "Continuer" starts the count again. Whisper's phrases on silence are dropped.
// Run: node test/meeting-idle.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const meetings = require("../meetings");
const transcribe = require("../transcribe");

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-test-idle-"));
const states = [];
meetings.init(dir, { notifyPage: (s) => states.push(s) });
const sent = [];
meetings.addRecorderClient({ write: (line) => sent.push(JSON.parse(line.replace(/^data: /, ""))) });
const r = meetings.start({ title: "Oubliée" });
assert.ok(r.ok, JSON.stringify(r));
const id = r.id;
let index = 0;
const feed = (peak, duration = 30, overlap = 1.5) => meetings.chunk({ id, index: ++index, offset: index * 30, duration, overlap, micPeak: peak, sysPeak: 0 });
const state = () => meetings.publicState();

// speech, then a quiet room: the count only runs on the quiet chunks, without the seconds heard twice (overlap)
feed(0.02);
for (let i = 0; i < 10; i++) feed(0.0004);
assert.strictEqual(state().idleSeconds, 285, "10 quiet chunks of 28.5 new seconds");
assert.strictEqual(state().idleWarn, false);
feed(0.0012);
assert.strictEqual(state().idleWarn, true, "5 min of silence: Toujours là ?");
const notes = sent.filter((c) => c.cmd === "notify");
assert.strictEqual(notes.length, 1, "one Windows notification");
assert.strictEqual(notes[0].title, "Toujours là ?");
assert.ok(/l'écoute s'arrête dans 10 min/.test(notes[0].text), notes[0].text);
feed(0.0001);
assert.strictEqual(sent.filter((c) => c.cmd === "notify").length, 1, "not again on every chunk");

// "Continuer" starts the count again, and so does any sound
assert.ok(meetings.keepListening().ok);
assert.strictEqual(state().idleSeconds, 0);
assert.strictEqual(state().idleWarn, false);
for (let i = 0; i < 5; i++) feed(0.0004);
feed(0.05);
assert.strictEqual(state().idleSeconds, 0, "a voice resets the count");

// 15 min of silence: the recording stops by itself and the note says why
for (let i = 0; i < 40 && !state().stopping; i++) feed(0.0004);
assert.strictEqual(state().stopping, true, "stopped after 15 min");
assert.ok(sent.some((c) => c.cmd === "stop" && c.id === id), "the recorder is told to stop");
meetings.status({ id, recording: false });
const rec = meetings.read(id).recordings.slice(-1)[0];
assert.strictEqual(rec.stoppedBy, "silence");
assert.strictEqual(meetings.keepListening().error, "Aucun enregistrement en cours.");

// Whisper on silence: dropped only when the chunk is that quiet
const quiet = { micPeak: 0.0004, sysPeak: 0 }, loud = { micPeak: 0.02, sysPeak: 0 };
for (const t of ["Merci.", "Merci beaucoup.", "partager cette vidéo avec vos amis !", "Au revoir !", "Thank you."]) assert.ok(transcribe._silentPhrase(t, quiet), t);
assert.ok(!transcribe._silentPhrase("Merci beaucoup.", loud), "a real thank-you stays");
assert.ok(!transcribe._silentPhrase("Merci pour le devis, on valide.", quiet), "a sentence stays");
console.log("meeting-idle: ok");
process.exit(0);
