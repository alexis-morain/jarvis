// The app's former name must not come back, in a file or in a file name. site/ is the old website, removed on its own.
// Run: node test/former-name.js
const { execFileSync } = require("child_process");
const assert = require("assert");
const name = ["jar", "vis"].join("");
const git = (...a) => { try { return execFileSync("git", a, { encoding: "utf8" }); } catch (e) { if (e.status === 1) return ""; throw e; } };
const files = git("ls-files").split("\n").filter((f) => f.toLowerCase().includes(name) && !f.startsWith("site/"));
const lines = git("grep", "-niI", name, "--", ".", ":!site").split("\n").filter(Boolean).map((l) => l.slice(0, 160));
assert.deepStrictEqual([...files, ...lines], []);
console.log("former-name: ok");
