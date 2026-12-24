// public/cites.js and NoteExport.segmentAt (#645): only known labels become links, and a time finds its segment.
const assert = require("assert");
global.window = {};
require("../public/cites.js");
require("../public/note-export.js");
const { parts, unspoken } = window.Cites;

const a = { label: "[Budget (v2) <img src=x>, 00:05]", id: "note-a", t: 5 };
const text = `Le budget est gelé ${a.label}. Voir [Inventée, 01:00].`;
assert.deepStrictEqual(parts(text, [a]), ["Le budget est gelé ", a, ". Voir [Inventée, 01:00]."]);
assert.deepStrictEqual(parts(text, []), [text]);
assert.deepStrictEqual(parts(a.label + a.label, [a]), [a, a]);
assert.strictEqual(unspoken(text, [a]), "Le budget est gelé. Voir [Inventée, 01:00].");
assert.strictEqual(unspoken(a.label, [a]), "");
assert.strictEqual(unspoken("Rien.", undefined), "Rien.");

// two recordings: start_time restarts at 0, `at` places both on the subtitles' timeline
const note = {
  transcript: [
    { at: "2026-02-01T10:00:05.000Z", start_time: 5, end_time: 7, text: "un" },
    { at: "2026-02-01T10:00:09.000Z", start_time: 9, end_time: 9, text: " " },
    { at: "2026-02-01T11:02:03.000Z", start_time: 0, end_time: 2, text: "deux" },
  ],
};
const at = window.NoteExport.segmentAt;
assert.strictEqual(at(note, 5), 0);
assert.strictEqual(at(note, 3723), 2);
assert.strictEqual(at(note, 99999), 2, "past the end: the last one");
assert.strictEqual(at({ transcript: [] }, 0), -1);
console.log("cites: ok");
