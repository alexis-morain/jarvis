// The page's scripts share one global scope. A file wrapped in a bare block `{ ... }` still leaks its function
// declarations to it (sloppy-mode hoisting, Annex B): agents-ui.js's showList() replaced app.js's history list,
// which stayed empty (#249), and feedback-ui.js's say() swallowed the Dialogue's answers.
// So: no bare block at column 0 (use an IIFE), and no global function declared by two scripts.
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const dir = path.join(__dirname, "..", "public");
const html = fs.readFileSync(path.join(dir, "index.html"), "utf8");
const files = [...html.matchAll(/<script src="\/([\w.-]+\.js)"/g)].map((m) => m[1]);
assert.ok(files.includes("app.js") && files.includes("agents-ui.js"), "scripts listed in index.html");

const bare = [];
const owner = new Map();
const clashes = [];
for (const f of fs.readdirSync(dir).filter((x) => x.endsWith(".js"))) {
  const lines = fs.readFileSync(path.join(dir, f), "utf8").split("\n");
  lines.forEach((l, i) => { if (/^\{\s*$/.test(l)) bare.push(`${f}:${i + 1}`); });
  if (!files.includes(f)) continue;
  for (const l of lines) {
    const m = l.match(/^(?:async\s+)?function\s*\*?\s*([A-Za-z_$][\w$]*)/);
    if (!m) continue;
    if (owner.has(m[1]) && owner.get(m[1]) !== f) clashes.push(`${m[1]}: ${owner.get(m[1])} and ${f}`);
    else owner.set(m[1], f);
  }
}
assert.deepStrictEqual(bare, [], "bare blocks at column 0 (wrap them in (() => { ... })();):\n" + bare.join("\n"));
assert.deepStrictEqual(clashes, [], "global functions declared twice:\n" + clashes.join("\n"));
assert.strictEqual(owner.get("showList"), "app.js");
assert.strictEqual(owner.get("say"), "app.js");
console.log("page-globals: ok (" + files.length + " scripts)");
