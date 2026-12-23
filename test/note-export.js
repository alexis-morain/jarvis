// Plain node check of a note's files (#644) and of its speakers' names (#643): SRT and WebVTT cues from the segments,
// the speaker's chosen name in front, and a file name without the characters a system refuses.
// Run: node test/note-export.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const code = fs.readFileSync(path.join(__dirname, "..", "public", "note-export.js"), "utf8");
const ctx = { window: {} };
vm.runInNewContext(code, ctx);
const X = ctx.window.NoteExport;
assert.ok(X, "note-export.js sets window.NoteExport");

const note = {
  title: "Point / équipe : budget?",
  eventStart: "2026-12-22T09:00:00Z",
  speakerNames: { "Les autres": "Claire" },
  transcript: [
    { rec: 1, speaker: "Moi", start_time: 0.5, end_time: 2.25, at: "2026-12-22T09:00:00.500Z", text: "Bonjour à tous" },
    { rec: 1, speaker: "Les autres", start_time: 3, end_time: 3, at: "2026-12-22T09:00:03.000Z", text: "Salut\nça va" },
    // a second recording starts its times at 0 again: its place comes from `at`
    { rec: 2, speaker: "Les autres", start_time: 1, end_time: 4, at: "2026-12-22T10:00:01.000Z", text: "On reprend" },
  ],
};

assert.strictEqual(X.speakerOf(note.transcript[1], note.speakerNames), "Claire");
assert.strictEqual(X.speakerOf(note.transcript[0], note.speakerNames), "Moi");
assert.strictEqual(X.speakerOf({}, {}), "");

assert.strictEqual(X.srt(note, (s) => s), [
  "1",
  "00:00:00,500 --> 00:00:02,250",
  "Moi : Bonjour à tous",
  "",
  "2",
  "00:00:03,000 --> 00:00:04,000",
  "Claire : Salut ça va",
  "",
  "3",
  "01:00:01,000 --> 01:00:04,000",
  "Claire : On reprend",
  "",
].join("\r\n"));

const vtt = X.vtt(note, (s) => s);
assert.ok(vtt.startsWith("WEBVTT\n\n"), "a WebVTT file starts with its signature");
assert.ok(vtt.includes("00:00:00.500 --> 00:00:02.250\n<v Moi>Bonjour à tous\n"), vtt);
assert.ok(vtt.includes("<v Claire>Salut ça va"), vtt);
// a "Moi" label is translated by the page, a chosen name never is
const en = X.vtt(note, (s) => (s === "Moi" ? "Me" : s));
assert.ok(en.includes("<v Me>Bonjour") && en.includes("<v Claire>"), en);
assert.strictEqual(X.vtt({ transcript: [] }, (s) => s), "WEBVTT\n");

assert.strictEqual(X.fileName(note, "srt"), "2026-12-22 Point équipe budget.srt");
assert.strictEqual(X.fileName({ createdAt: "2026-12-21T08:00:00Z", title: "  " }, "md"), "2026-12-21 Sans titre.md");
assert.strictEqual(X.fileName({ createdAt: "2026-12-21T08:00:00Z", title: "CON" }, "md"), "2026-12-21 CON.md");
assert.ok(X.fileName({ createdAt: "2026-12-21T08:00:00Z", title: "x".repeat(300) }, "vtt").length <= 120);

// A name or a sentence never turns into Markdown or HTML in the exported file (#667)
const trap = "<img src=x onerror=alert(1)>";
assert.strictEqual(X.mdText(trap + " *a* _b_ [c](d) `e` # f \\"),
  "\\<img src=x onerror=alert(1)\\> \\*a\\* \\_b\\_ \\[c\\](d) \\`e\\` \\# f \\\\");
const tricky = { speakerNames: { "Les autres": trap, "Moi": "**Moi**" }, transcript: [
  { speaker: "Moi", at: "2026-12-22T09:00:00Z", text: "Je *pense* que" },
  { speaker: "Les autres", at: "2026-12-22T09:00:05Z", text: "1 < 2" },
] };
assert.strictEqual(X.transcriptMd(tricky, () => "10:00"),
  "**\\*\\*Moi\\*\\*** (10:00) : Je \\*pense\\* que\n\n**\\<img src=x onerror=alert(1)\\>** (10:00) : 1 \\< 2");
assert.strictEqual(X.plainText(X.transcriptMd(tricky, () => "10:00")),
  "**Moi** (10:00) : Je *pense* que\n\n" + trap + " (10:00) : 1 < 2");
assert.ok(X.srt(tricky, (s) => s).includes("&lt;img src=x onerror=alert(1)&gt; : 1 &lt; 2"), "SRT players read tags");
assert.ok(!X.vtt(tricky, (s) => s).includes("<img"), "WebVTT escapes tags");

// The summary's headings go under its own "## Notes améliorées" section
assert.strictEqual(X.nestHeadings("## Décisions\n- x\n### Détail", 3), "### Décisions\n- x\n#### Détail");
assert.strictEqual(X.nestHeadings("# A\ntexte\n## B", 3), "### A\ntexte\n#### B");
assert.strictEqual(X.nestHeadings("### Déjà\n#### Plus bas", 3), "### Déjà\n#### Plus bas");
assert.strictEqual(X.nestHeadings("- rien\nde titre", 3), "- rien\nde titre");
assert.strictEqual(X.nestHeadings("##### Cinq\n# Un", 3), "###### Cinq\n### Un");

console.log("note-export: ok");
