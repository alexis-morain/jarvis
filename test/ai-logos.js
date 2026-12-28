// Plain node check of public/ai-setup.js: every logo it names has its file in public/logos.
// A missing one shows as a broken picture next to the service (Settings > AI).
// Run: node test/ai-logos.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const pub = path.join(__dirname, "..", "public");
const src = fs.readFileSync(path.join(pub, "ai-setup.js"), "utf8");
const names = [...new Set([...src.matchAll(/\blogo:\s*"([\w-]+)"/g)].map((m) => m[1]))];
assert.ok(names.length >= 8, "logos found in ai-setup.js: " + names.join(", "));
const missing = names.filter((n) => !fs.existsSync(path.join(pub, "logos", n + ".svg")));
assert.deepStrictEqual(missing, [], "logos without a file in public/logos: " + missing.join(", "));
console.log("ai-logos: " + names.length + " logos, all there");
