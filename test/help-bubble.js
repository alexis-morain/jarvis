// Plain node check of #408: the shortcuts help lives in the "?" bubble next to the sphere, never again as a
// permanent note under the Dialogue's composer (it came back after #154 and #343, through merges).
// Run: node test/help-bubble.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const pub = path.join(__dirname, "..", "public");
const html = fs.readFileSync(path.join(pub, "index.html"), "utf8");
const css = fs.readFileSync(path.join(pub, "style.css"), "utf8");
const app = fs.readFileSync(path.join(pub, "app.js"), "utf8");

assert.ok(!/class="shortcuts"/.test(html), "no shortcuts note under the composer");
assert.ok(!/maintenus : parler|: mains libres ·/.test(html), "no hard-coded shortcut sentence in the page");
assert.ok(!/(^|[\s,}])\.shortcuts\b/m.test(css), "no style left for the old note");
assert.ok(/id="help-btn"/.test(html) && /id="hotkey-help"[^>]*>[\s\S]*class="orb-help-keys"/.test(html), "the \"?\" bubble holds the shortcuts list");
assert.ok(/fetch\("\/api\/shortcuts"/.test(app), "the bubble shows the shortcuts as set in Settings > Voix");
console.log("help-bubble: ok");
