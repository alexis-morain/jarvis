// Plain node check of the Services page's data and of what moved with it (#545): the catalog matches the server's list
// and the logos, the older Dialogue tools become connectors without loss, a template is filled. Run: node test/services.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const vm = require("vm");

// ---- catalog ----
const w = { window: {} };
vm.createContext(w);
for (const f of ["service-logos.js", "services-catalog.js"]) vm.runInContext(fs.readFileSync(path.join(__dirname, "..", "public", f), "utf8"), w);
const { groups, custom, keys } = w.window.SERVICE_CATALOG;
const cards = groups.flatMap(([, l]) => l);
const known = new Set(require("../services.js").all().map((s) => s.id || s));
for (const [id, name, , how] of [...cards, ...custom]) {
  assert.ok(w.window.SERVICE_LOGOS[id], name + ": logo");
  if (how === "login") assert.ok(known.has(id), name + ": its address is in services.js");
  if (how === "key") assert.ok(/^https:/.test(keys[id]), name + ": its address is in the catalog");
}
assert.strictEqual(new Set(cards.map(([id]) => id)).size, cards.length, "no service twice");

// ---- older tools ----
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-services-"));
const HOOK = "https://hooks.slack.com/services/T000/B000/abcdef", N8N = "https://n8n.exemple.fr/webhook/abcdef";
const secrets = { OUTIL_SLACK_EQUIPE_URL: HOOK, OUTIL_N8N_URL: N8N };
const opts = { dataDir: dir, readKeys: () => secrets, saveKey: (v, n) => { if (v) secrets[n] = v; else delete secrets[n]; }, removeKey: (n) => { delete secrets[n]; } };
fs.writeFileSync(path.join(dir, "outils.json"), JSON.stringify({ tools: [
  { id: "slack-equipe", kind: "slack", name: "Équipe", description: "pour l'équipe" },
  { id: "n8n", kind: "webhook", name: "n8n", description: "ajouter une tâche", method: "GET" },
], brevo: {} }));
const store = require("../connectors-store.js"), tools = require("../tools.js");
store.init(opts);
tools.init(opts);
const list = store.list();
assert.deepStrictEqual(list.map((c) => [c.type, c.name, c.description, c.ready]), [["slack", "Équipe", "pour l'équipe", true], ["webhook", "n8n", "ajouter une tâche", true]]);
assert.strictEqual(list[1].method, "GET");
assert.ok(Object.values(secrets).includes(HOOK) && Object.values(secrets).includes(N8N), "the addresses followed");
assert.ok(!Object.keys(secrets).some((k) => k.startsWith("OUTIL_")), "the old keys are gone");
assert.ok(!JSON.stringify(list).includes("hooks.slack.com"), "no address sent to the page");
assert.deepStrictEqual(tools.list().tools.map((t) => t.id), ["service-equipe", "service-n8n"]);
tools.init(opts);
assert.strictEqual(store.list().length, 2, "nothing moves twice");

// ---- template ----
const text = "{titre} ({date})\nAvec {participants}\n{compte rendu}";
assert.strictEqual(store.fillTemplate(text, { titre: "Budget", date: "lundi", participants: "Ana", "compte rendu": "$& ok" }), "Budget (lundi)\nAvec Ana\n$& ok");
assert.strictEqual(store.fillTemplate(text, { titre: "Budget", date: "lundi", participants: "", "compte rendu": "ok" }), "Budget (lundi)\nok");

fs.rmSync(dir, { recursive: true, force: true });
console.log("services: ok (" + cards.length + " services)");
process.exit(0);
