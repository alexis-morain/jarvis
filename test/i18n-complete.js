// Plain node check that every language pack has every English string and pattern of public/i18n.js, and that no
// pack is empty (a bad merge once emptied them all, #394). Run: node test/i18n-complete.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const pub = path.join(__dirname, "..", "public");
// CRLF on the Windows CI checkout
const src = fs.readFileSync(path.join(pub, "i18n.js"), "utf8").replace(/\r\n/g, "\n");
const MARK = "  };\n  // sentences with a variable part\n  const RULES = [";
const iEn = src.indexOf("{", src.indexOf("const EN = {"));
const iMk = src.indexOf(MARK);
assert.ok(iEn > 0 && iMk > iEn, "i18n.js: EN table and RULES marker");
const EN = vm.runInNewContext("(" + src.slice(iEn, iMk + 3) + ")");
const rStart = src.indexOf("[", iMk + MARK.length - 1);
const RULES = vm.runInNewContext(src.slice(rStart, src.indexOf("\n  ];", rStart) + 4));
assert.ok(Object.keys(EN).length > 1000, "the English table is not empty");

const langs = Object.keys(vm.runInNewContext("(" + src.slice(src.indexOf("{", src.indexOf("var LANGS")), src.indexOf("};", src.indexOf("var LANGS")) + 1) + ")"))
  .filter((l) => l !== "fr" && l !== "en");
for (const l of langs) {
  const file = path.join(pub, "i18n-" + l + ".js");
  assert.ok(fs.existsSync(file), l + ": i18n-" + l + ".js exists");
  const ctx = { I18N_PACKS: {} };
  vm.createContext(ctx);
  vm.runInContext(fs.readFileSync(file, "utf8"), ctx);
  const p = ctx.I18N_PACKS[l];
  assert.ok(p && p.strings && p.rules, l + ": pack registered");
  const missing = Object.keys(EN).filter((k) => !Object.prototype.hasOwnProperty.call(p.strings, k));
  const missingRules = RULES.filter(([re, rep]) => typeof rep === "string" && !Object.prototype.hasOwnProperty.call(p.rules, re.source)).map(([re]) => re.source);
  assert.deepStrictEqual(missing.concat(missingRules), [], l + ": strings or patterns missing from i18n-" + l + ".js");
}
// #595: interface text that used to stay French in English — home cards, seeded agents,
// speaker labels, meeting status, release notes. The strings must exist, and the improved-notes
// card header must stay translatable (only its body, the user's notes, is skipped).
for (const k of ["Montre-lui ta fenêtre pour rédiger un brouillon.",
  "Tiens Ctrl + Win dans une autre appli : Nemos écrit et nettoie ce que tu dictes.",
  "Assistant personnel", "Recherche web", "Rédaction", "Bidouille", "Les autres", "Participants",
  "Nemos a été mis à jour. Les notes de version sont rédigées en français : tu peux les lire sur"])
  assert.ok(EN[k], "EN has: " + k);
assert.ok(RULES.some(([re]) => re.source === "^Interlocuteur (\\d+)$"), "speaker-number rule");
const skip = src.slice(src.indexOf("const SKIP ="), src.indexOf(";", src.indexOf("const SKIP =")));
assert.ok(skip.includes("#summary-body") && !skip.includes("#note-summary"), "summary header translatable, body skipped");
const home = fs.readFileSync(path.join(pub, "home.js"), "utf8");
assert.ok(home.includes("name: T(c.name)") && home.includes("text: T(c.text)"), "home app cards translated at render");
const notes = fs.readFileSync(path.join(pub, "notes.js"), "utf8");
assert.ok(notes.includes("speakerLabel(label)") && notes.includes("name !== label ? name : tr(label)") && notes.includes('tr(n.chunks ? "Enregistrée"'), "speaker and status translated at render");
console.log("i18n-complete: ok (" + langs.join(", ") + ")");
