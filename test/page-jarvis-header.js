// Some routes refuse even a read without the X-Jarvis header (server.js: /api/harnais, /api/code, /api/mcp,
// /api/agents, /api/casquettes). A page fetch of one of them with no options gets a 403 that once showed as an
// empty state: "undefined" in the harnesses folder field (#440). So: no bare fetch("/api/...") to those routes.
// Run: node test/page-jarvis-header.js
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const dir = path.join(__dirname, "..", "public");
const GUARDED = /^\/api\/(harnais|code|mcp|agents|casquettes)\b/;
const bad = [];
for (const f of fs.readdirSync(dir).filter((x) => x.endsWith(".js"))) {
  const src = fs.readFileSync(path.join(dir, f), "utf8");
  // fetch("/api/...") or fetch(`/api/...`) closed right after the URL: no headers at all
  for (const m of src.matchAll(/fetch\(\s*(["'`])(\/api\/[^"'`]*)\1\s*\)/g)) {
    if (GUARDED.test(m[2])) bad.push(`${f}:${src.slice(0, m.index).split("\n").length} ${m[2]}`);
  }
}
assert.deepStrictEqual(bad, [], "fetch without the X-Jarvis header to a guarded route:\n" + bad.join("\n"));

// the harnesses folder page sends it on its read
const ui = fs.readFileSync(path.join(dir, "harnais-ui.js"), "utf8");
assert.ok(/fetch\("\/api\/harnais",\s*\{[^}]*"X-Jarvis": "1"/.test(ui), "harnais-ui.js reads /api/harnais with X-Jarvis");

console.log("page-jarvis-header: ok");
