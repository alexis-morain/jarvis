// Plain node check of the local usage counters (stats.js). Run: node test/stats.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { createStats } = require("../stats");

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-stats-"));

process.on("exit", () => { try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) {} });   // no jarvis-* folder left in %TEMP% (#409)
let seeded = 0;
const seed = () => { seeded++; return { since: "2026-10-01T08:00:00.000Z", meetings: { a1: 600, b2: 1800 }, dialogues: 7 }; };
const now = new Date("2026-12-07T10:00:00.000Z");

let s = createStats({ dataDir: dir, seed });
let v = s.view(now);
assert.strictEqual(seeded, 1);
assert.deepStrictEqual(v.meetings, { count: 2, seconds: 2400 });
assert.strictEqual(v.dialogues, 7);
assert.strictEqual(v.days, 67);
assert.deepStrictEqual(v.dictation, { words: 0, wordsMonth: 0, wpm: 0 });

s.addDictation(60, 30, new Date("2026-11-20T10:00:00Z"));
s.addDictation(90, 30, now);
s.addDictation(0, 5, now);
s.addDictation(10, 0, now);
s.addDialogue();
s.setMeeting("a1", 900);
s.setMeeting("../x", 5);
v = s.view(now);
assert.strictEqual(v.dictation.words, 160);
assert.strictEqual(v.dictation.wordsMonth, 100);
assert.strictEqual(v.dictation.wpm, 150, "speed counts only timed segments");
assert.strictEqual(v.dialogues, 8);
assert.deepStrictEqual(v.meetings, { count: 2, seconds: 2700 });

s = createStats({ dataDir: dir, seed });
assert.strictEqual(seeded, 1, "the seed runs once");
assert.strictEqual(s.view(now).dictation.words, 160);

fs.writeFileSync(path.join(dir, "statistiques.json"), "garbage");
assert.strictEqual(createStats({ dataDir: dir, seed }).view(now).dialogues, 7, "a broken file is rebuilt from the seed");
console.log("stats: ok");
