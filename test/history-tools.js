// Plain node check of public/history-tools.js: a conversation as Markdown, a new one taken up from a message, and
// the counts of several files. Run: node test/history-tools.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ctx = { window: {}, document: { getElementById: () => null, createTreeWalker() {} } };
vm.createContext(ctx);
for (const f of ["note-export.js", "cites.js", "history-tools.js"]) vm.runInContext(fs.readFileSync(path.join(__dirname, "..", "public", f), "utf8"), ctx);
const H = ctx.window.HistoryTools;
const same = (a, b, m) => assert.deepStrictEqual(JSON.parse(JSON.stringify(a)), b, m);

const cite = { label: "[Budget, 02:10]", id: "r1", t: 130 };
const s = { title: "Prix *2027*", messages: [
  { role: "user", text: "Combien ?", at: "2026-12-28T10:00:00Z" },
  { role: "assistant", text: "**12 €** [Budget, 02:10]", at: "2026-12-28T10:00:05Z", via: "Groq · a_b", cites: [cite], docs: ["devis.pdf"] },
  { role: "user", text: "Et après ?" },
] };
assert.strictEqual(H.markdown(s, (d) => d.slice(11, 16)),
  "# Prix \\*2027\\*\n\n**Moi** (10:00)\n\nCombien ?\n\n**Nemos** (10:00 · Groq · a\\_b)\n\n**12 €**\n\n**Moi**\n\nEt après ?\n");

const b = H.upTo(s.messages, s.messages[1]);
same(b.map((m) => m.text), ["Combien ?", "**12 €** [Budget, 02:10]"]);
assert.ok(!("docs" in b[1]), "the files stay with the conversation they belong to");
b[0].text = "x";
assert.strictEqual(s.messages[0].text, "Combien ?", "the original is not touched");
same(H.upTo(s.messages, {}), [], "a message that left the conversation starts nothing");

const total = { counts: {}, whole: true, errors: [] };
H.add(total, { added: 2, cut: 1, whole: true });
H.add(total, { added: 3, whole: false });
H.add(total, { error: "Refusé." });
same([total.counts.added, total.counts.cut, total.whole, total.errors], [5, 1, false, ["Refusé."]]);
console.log("ok");
