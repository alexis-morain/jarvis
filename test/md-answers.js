// The answers of the AI: what is shown (answerHtml) never lets HTML through, what is spoken (mdSpoken) has no marks.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ctx = {};
vm.createContext(ctx);
vm.runInContext(fs.readFileSync(path.join(__dirname, "..", "public", "md-editor.js"), "utf8"), ctx);
const { answerHtml, mdSpoken } = ctx;

assert.strictEqual(answerHtml("Bonjour **toi**\n\nSuite"), "<p>Bonjour <strong>toi</strong></p><p>Suite</p>");
assert.strictEqual(answerHtml("- un\n\n- deux"), "<ul><li>un</li><li>deux</li></ul>");
assert.strictEqual(answerHtml("```sh\nls <a> **x**\n```\nfin"), "<pre><code>ls &lt;a&gt; **x**</code></pre><p>fin</p>");
assert.strictEqual(answerHtml("| a | b |\n|---|---|\n| 1 | **2** |"), '<div class="md-table"><table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td><strong>2</strong></td></tr></tbody></table></div>');
assert.strictEqual(answerHtml("a\n\n---\nb"), "<p>a</p><hr><p>b</p>");
assert.strictEqual(answerHtml("```\nsans fin"), "<pre><code>sans fin</code></pre>");
for (const bad of ["<img src=x onerror=alert(1)>", "| <script> |\n|---|\n| <b> |", "[x](javascript:alert(1))", '[x](https://a.fr/"onclick="y)'])
  assert.ok(!/<(img|script|b)\b|href="javascript|"onclick/.test(answerHtml(bad)), bad);

assert.strictEqual(mdSpoken("## Titre\n\nUn **mot** et `code`, [lien](https://a.fr).\n\n- a\n- b"), "Titre\n\nUn mot et code, lien.\n\na\nb");
assert.strictEqual(mdSpoken("Voici :\n```js\nlet a = 1;\n```\nFini."), "Voici :\n\nFini.");
assert.strictEqual(mdSpoken("| a | b |\n|---|---|\n| 1 | 2 |"), "a, b.\n\n1, 2.");
assert.strictEqual(mdSpoken("2 * 3 * 4 = 24"), "2 * 3 * 4 = 24");
console.log("md-answers: ok");
