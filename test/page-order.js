// Plain node check of public/index.html (#100): the page scripts are plain <script> tags, run as soon as they are read,
// so an element a script uses at load time must come before that script in the page, or the script stops there.
// A top-level line such as `$("update-chip").addEventListener(...)` is taken as a use at load time.
// Run: node test/page-order.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const pub = path.join(__dirname, "..", "public");
const html = fs.readFileSync(path.join(pub, "index.html"), "utf8");
const problems = [];

for (const m of html.matchAll(/<script src="\/([\w-]+\.js)"><\/script>/g)) {
  const file = m[1], at = m.index;
  const code = fs.readFileSync(path.join(pub, file), "utf8");
  for (const u of code.matchAll(/^\$\("([\w-]+)"\)/gm)) {
    const id = u[1];
    const el = html.indexOf(`id="${id}"`);
    if (el > at) problems.push(`${file} uses #${id} at load time, but the element comes after the script in index.html`);
  }
}

assert.deepStrictEqual(problems, []);
console.log("ok");
