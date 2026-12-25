// Plain node check of the "⋯" menus that close when the focus leaves them (public/*.js).
// WebKit (the Mac window, Safari) does not focus a button pressed with the mouse: the focus goes to the nearest
// focusable parent, so such a menu closed on the press and the click on "Modifier" or "Supprimer" was lost.
// A menu that closes on focusout must keep the focus where it is while one of its entries is pressed.
// Run: node test/menu-mouse.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const pub = path.join(__dirname, "..", "public");
const bad = [];
let seen = 0;
for (const f of fs.readdirSync(pub).filter((f) => f.endsWith(".js") && !/^(i18n|xterm)/.test(f))) {
  const src = fs.readFileSync(path.join(pub, f), "utf8");
  for (const m of src.matchAll(/(\w+)\.addEventListener\("focusout",[^\n]*\b\1\.open = false/g)) {
    seen++;
    if (!/\.addEventListener\("mousedown", \(e\) => e\.preventDefault\(\)\)/.test(src)) bad.push(f + ": " + m[1]);
  }
}
assert.ok(seen >= 1, "the skills menu closes when the focus leaves it");
assert.deepStrictEqual(bad, [], "menus that lose a mouse click in WebKit: " + bad.join(", "));
console.log("menu-mouse: ok");
