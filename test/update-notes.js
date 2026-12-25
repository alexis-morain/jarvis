// Plain node check of "Voir les nouveautés" in the update card (public/app.js), run on the real code with a fake page.
// The card showed GitHub's generated notes as they come ("## What's Changed", "by @someone in https://…/pull/767",
// "**Full Changelog**"), while the "Nouveautés" bubble shown after the update cleans the same text (#118).
// Both now go through the same cleanNotes().
// Run: node test/update-notes.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const read = (f) => fs.readFileSync(path.join(__dirname, "..", "public", f), "utf8");
const app = read("app.js");
const from = app.indexOf("let updateInfo = null;"), to = app.indexOf("// The chip sits before the gear");
assert.ok(from >= 0 && to > from, "the update card is found in app.js");

const nodes = {};
const $ = (id) => nodes[id] || (nodes[id] = { id, hidden: false, textContent: "", disabled: false, setAttribute() {} });
const ctx = { $, String, setUpdatePopover() {} };
vm.runInNewContext(app.slice(from, to) + "\nthis.showUpdateCard = showUpdateCard; this.cleanNotes = typeof cleanNotes === 'function' ? cleanNotes : null;", ctx);

const body = [
  "## What's Changed",
  "* Lot 1.71 : connecteurs, panneau, appels by @vianmora in https://github.com/nemos-suite/nemos-desktop/pull/767",
  "* fix(notes): le dossier suit le déplacement by @someone-else in https://github.com/nemos-suite/nemos-desktop/pull/761",
  "* Release 1.71.0 : dev to main by @github-actions[bot] in https://github.com/nemos-suite/nemos-desktop/pull/770",
  "",
  "",
  "**Full Changelog**: https://github.com/nemos-suite/nemos-desktop/compare/v1.70.0...v1.71.0",
].join("\r\n");
const card = (notes) => { ctx.showUpdateCard({ available: true, enabled: true, skipped: false, platform: "darwin", latest: { version: "1.72.0", notes } }); };

card(body);
const want = "• Lot 1.71 : connecteurs, panneau, appels\n• le dossier suit le déplacement";
assert.strictEqual($("update-notes").textContent, want, "the card of the chip shows the cleaned notes");
assert.strictEqual($("update-notes-settings").textContent, want, "the card of the settings too");
assert.strictEqual($("update-notes-toggle").hidden, false);

// notes with nothing to tell once cleaned: no "Voir les nouveautés" over an empty box
card("## What's Changed\n* Release 1.72.0 : dev to main by @github-actions[bot] in https://github.com/nemos-suite/nemos-desktop/pull/800\n\n**Full Changelog**: https://github.com/x/y/compare/a...b");
assert.strictEqual($("update-notes").textContent, "");
assert.strictEqual($("update-notes-toggle").hidden, true, "nothing to tell: the link is hidden");
assert.strictEqual($("update-notes-settings-toggle").hidden, true);

// notes written by hand lose their Markdown signs. cleanNotes() is moved as it was: on a bullet it also drops a leading
// "word:" (written for "fix:", it takes "Mac:" too); that is not changed here.
card("Corrige l'enregistrement sur **Mac**.\n\n- Notes : [le guide](https://example.org)");
assert.strictEqual($("update-notes").textContent, "Corrige l'enregistrement sur Mac.\n\n• Notes : le guide");

// one function for the card and for the bubble shown after the update (tips.js)
const tips = read("tips.js");
assert.ok(!/function cleanNotes/.test(tips) && /cleanNotes\(info\.notes\)/.test(tips), "tips.js uses the cleanNotes() of app.js");
assert.ok(read("index.html").indexOf('src="/app.js"') < read("index.html").indexOf('src="/tips.js"'), "app.js is loaded before tips.js");
console.log("update-notes: ok");
