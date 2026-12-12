// Plain node check (#247): every agent answers to its name in hands-free (public/wake-words.js).
// Run: node test/wake-words.js
const assert = require("assert");
const W = require("../public/wake-words.js");

const data = {
  builtin: [{ id: "dialogue", name: "Jarvis" }],
  agents: [
    { id: "a1b2c3", name: "Compta", enabled: true, triggers: [{ type: "manual" }] },
    { id: "d4e5f6", name: "Jean-Luc", enabled: true, triggers: [{ type: "schedule", when: "tous les jours à 8:00" }] },
    { id: "g7h8i9", name: "Zoé", enabled: false, triggers: [{ type: "manual" }] },
    { id: "j1k2l3", name: "Al", enabled: true, triggers: [{ type: "manual" }] },
  ],
};
const list = W.build(data);
const ids = list.map((e) => e.id).sort();
// Jarvis stays with app.js; the built-in apps are no longer agents (#309), so only the user's agents are listed here
assert.deepStrictEqual(ids, ["a1b2c3", "d4e5f6"]);
const m = (t) => W.match(t, list);

// variants: case, accents, punctuation, greeting, one extra final letter
assert.deepStrictEqual(m("Compta, combien j'ai dépensé ?"), { id: "a1b2c3", kind: "agent", name: "Compta", manual: true, rest: "combien j'ai dépensé ?" });
assert.strictEqual(m("compta, combien j'ai dépensé ?").id, "a1b2c3");
assert.strictEqual(m("compta, combien j'ai dépensé ?").manual, true);
assert.strictEqual(m("Jean-Luc, fais le point").id, "d4e5f6");
assert.strictEqual(m("jean luc fais le point").rest, "fais le point");
assert.strictEqual(m("Jean Luc, fais le point").rest, "fais le point");

// false positives: a name said in passing, a word starting with the name, a paused or too short agent
assert.strictEqual(m("j'ai parlé à Compta hier"), null);
assert.strictEqual(m("Comptable, ça marche"), null);
assert.strictEqual(m("Zoé, aide-moi"), null);
assert.strictEqual(m("Al, aide-moi"), null);
assert.strictEqual(m("Jarvis, quelle heure est-il ?"), null, "Jarvis keeps its own matching in app.js");
assert.strictEqual(m(""), null);

// the Dialogue renamed: its new name is listed (it acts as "Jarvis")
const renamed = W.build({ builtin: [{ id: "dialogue", name: "Max" }], agents: [] });
assert.strictEqual(W.match("Max, quelle heure ?", renamed).id, "dialogue");
assert.strictEqual(W.match("Max quelle heure", renamed).rest, "quelle heure");

// longest name first
const two = W.build({ builtin: [], agents: [{ id: "aaa111", name: "Léo", triggers: [] }, { id: "bbb222", name: "Léo Pro", triggers: [] }] });
assert.strictEqual(W.match("Leo pro, vas-y", two).id, "bbb222");
assert.strictEqual(W.match("Léo, vas-y", two).id, "aaa111");

// non-Latin names
const ru = W.build({ builtin: [], agents: [{ id: "ccc333", name: "Нора", triggers: [] }] });
assert.strictEqual(W.match("Нора, итоги встречи", ru).rest, "итоги встречи");

// warnings at typing
assert.strictEqual(W.nameIssue("Al"), "short");
assert.strictEqual(W.nameIssue("A.B"), "short");
assert.strictEqual(W.nameIssue("Notes"), "common");
assert.strictEqual(W.nameIssue("Réunion"), "common");
assert.strictEqual(W.nameIssue("Nora"), "");
assert.strictEqual(W.nameIssue("Compta"), "");
assert.ok(W.issueText("Al") && W.issueText("focus") && !W.issueText("Timo"));

// Focus: duration and task
assert.deepStrictEqual(W.splitFocus("25 minutes"), { minutes: 25, task: "" });
assert.deepStrictEqual(W.splitFocus("45 min sur le rapport"), { minutes: 45, task: "le rapport" });
assert.deepStrictEqual(W.splitFocus("une heure pour les mails"), { minutes: 60, task: "les mails" });
assert.deepStrictEqual(W.splitFocus("1 h 30 sur le budget."), { minutes: 90, task: "le budget" });
assert.deepStrictEqual(W.splitFocus("une demi-heure"), { minutes: 30, task: "" });
assert.deepStrictEqual(W.splitFocus("le rapport"), { minutes: 0, task: "le rapport" });
assert.deepStrictEqual(W.splitFocus(""), { minutes: 0, task: "" });

// the page wires it: script before app.js, shipped in the Windows installer (app-launch.js too, #313)
const fs = require("fs"), path = require("path");
const root = path.join(__dirname, "..");
const html = fs.readFileSync(path.join(root, "public", "index.html"), "utf8");
assert.ok(html.indexOf('src="/wake-words.js"') > 0 && html.indexOf('src="/wake-words.js"') < html.indexOf('src="/app.js"'));
assert.ok(html.includes('src="/app-launch.js"'));
assert.ok(fs.readFileSync(path.join(root, "installer", "Setup.cs"), "utf8").includes('@"public\\wake-words.js"'));
assert.ok(fs.readFileSync(path.join(root, "installer", "Setup.cs"), "utf8").includes('@"public\\app-launch.js"'));
assert.ok(fs.readFileSync(path.join(root, "installer", "build-installer.ps1"), "utf8").includes("public\\wake-words.js,wake-words.js"));
assert.ok(fs.readFileSync(path.join(root, "installer", "build-installer.ps1"), "utf8").includes("public\\app-launch.js,app-launch.js"));

console.log("ok");
