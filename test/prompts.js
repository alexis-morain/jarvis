// Plain node check of the editable prompts (#158): override used, default restored, length limit.
// Run: node test/prompts.js
const assert = require("assert");
const prompts = require("../prompts");

// no override: defaults
let p = prompts.normalize(undefined);
assert.deepStrictEqual(p, { dictation: "", dialog: "", focus: "", meeting: "", cleanDictation: false, cleanMeeting: true });
// the Focus prompt (#348): editable, the default when empty
assert.strictEqual(prompts.effective("focus", prompts.normalize({ focus: "  Étapes de 5 minutes.  " })), "Étapes de 5 minutes.");
assert.strictEqual(prompts.effective("focus", {}), prompts.DEFAULTS.focus);
assert.strictEqual(prompts.effective("dictation", p), prompts.DEFAULTS.dictation);
assert.ok(/processeur de texte UNIQUEMENT/.test(prompts.DEFAULTS.dictation) && /é/.test(prompts.DEFAULTS.dictation));
// the meeting transcript clean-up (#363): editable, on by default, opt-out
assert.strictEqual(prompts.effective("meeting", p), prompts.DEFAULTS.meeting);
assert.ok(/ne reformules pas|ne résumes pas/.test(prompts.DEFAULTS.meeting) && /JSON/.test(prompts.DEFAULTS.meeting));
p = prompts.normalize({ meeting: "  Répare surtout les noms propres.  ", cleanMeeting: false });
assert.strictEqual(prompts.effective("meeting", p), "Répare surtout les noms propres.");
assert.strictEqual(p.cleanMeeting, false);
assert.strictEqual(prompts.normalize({}).cleanMeeting, true);

// override used
p = prompts.normalize({ dictation: "  Corrige seulement les fautes.  ", dialog: "Tu es Jarvis. Date : {{date}}. {{longueur}}", cleanDictation: true });
assert.strictEqual(prompts.effective("dictation", p), "Corrige seulement les fautes.");
// a custom prompt from before #199 with {{date}}: its sentence is dropped, the date goes at the end (dateLine)
assert.strictEqual(prompts.dialogText(p, { length: "court" }), "Tu es Jarvis. court");
assert.strictEqual(prompts.dialogText({ dialog: "Tu es Jarvis.\nNous sommes le {{date}} (heure de Paris).\n\nLONGUEUR : {{longueur}}" }, { length: "L" }), "Tu es Jarvis.\n\nLONGUEUR : L");
assert.strictEqual(p.cleanDictation, true);

// default text restored: empty, blank, or equal to the default all mean "no override"
for (const v of ["", "   ", prompts.DEFAULTS.dictation, prompts.DEFAULTS.dictation.replace(/\n/g, "\r\n")]) {
  assert.strictEqual(prompts.normalize({ dictation: v }).dictation, "", JSON.stringify(v).slice(0, 20));
}
// the default dialog prompt no longer starts with the date (#199): same start for every question, so it can be cached
assert.ok(!prompts.DEFAULTS.dialog.includes("{{date}}") && !/Nous sommes le/.test(prompts.DEFAULTS.dialog));
assert.ok(!/\{\{/.test(prompts.dialogText(prompts.normalize({}), { length: "l" })));
assert.strictEqual(prompts.dialogText({}, { length: "L" }), prompts.dialogText({}, { length: "L" }));
assert.strictEqual(prompts.dateLine("lundi 7 décembre 2026 à 10:00"), "DATE ET HEURE : nous sommes le lundi 7 décembre 2026 à 10:00 (heure de Paris).");

// length limit and bad input
assert.strictEqual(prompts.normalize({ dialog: "x".repeat(prompts.MAX + 500) }).dialog.length, prompts.MAX);
assert.deepStrictEqual(prompts.normalize("nope"), { dictation: "", dialog: "", focus: "", meeting: "", cleanDictation: false, cleanMeeting: true });
assert.strictEqual(prompts.normalize({ cleanDictation: "true" }).cleanDictation, false);
console.log("prompts: ok");
