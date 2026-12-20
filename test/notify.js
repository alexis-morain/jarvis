// Plain node check of #524: phone notifications on ntfy (notify.js): settings kept in MES_CLES.txt, validation,
// one JSON POST per message, generic fixed texts only, events all off at first. No network: fetch is injected.
// Run: node test/notify.js
const assert = require("assert");
const n = require("../notify");

const store = {};
const sent = [];
let reply = { ok: true, status: 200 };
n.init({
  readKeys: () => ({ ...store }),
  saveKey: (v, k) => { store[k] = v; },
  removeKey: (k) => { delete store[k]; },
  fetch: async (url, opts) => {
    sent.push({ url, opts });
    if (reply === "throw") { const e = new Error("timeout"); e.name = "TimeoutError"; throw e; }
    if (reply === "offline") throw new Error("offline");
    return reply;
  },
});

// ---- settings: server, topic, optional token in MES_CLES.txt ----
assert.deepStrictEqual(n.view(), { configured: false, server: "https://ntfy.sh", topicHint: "", hasToken: false, public: true });
assert.ok(/Adresse du serveur ntfy invalide/.test(n.save({ server: "ftp://x", topic: "a".repeat(22) }).error));
assert.ok(/Choisis un topic/.test(n.save({}).error));
assert.ok(/ne peut contenir/.test(n.save({ topic: "court!" }).error));
assert.ok(/au moins 20/.test(n.save({ topic: "court" }).error), "a public ntfy.sh topic must be long");
assert.strictEqual(n.save({ server: "https://ntfy.mon-domaine.fr", topic: "jarvis-maison" }).ok, true, "own server: short topic ok");
assert.strictEqual(n.view().server, "https://ntfy.mon-domaine.fr");
assert.strictEqual(store.NTFY_SERVER, "https://ntfy.mon-domaine.fr");
assert.ok(/Jeton invalide/.test(n.save({ token: "a b" }).error));
const topic = n.randomTopic();
assert.ok(topic.startsWith("jarvis-") && topic.length >= 20 && /^[A-Za-z0-9_-]+$/.test(topic));
const r = n.save({ server: "https://ntfy.sh", topic, token: "tk_abc" });
assert.ok(r.ok && r.ntfy.configured && r.ntfy.hasToken && r.ntfy.public);
assert.deepStrictEqual([store.NTFY_TOPIC, store.NTFY_TOKEN], [topic, "tk_abc"]);
assert.ok(!("NTFY_SERVER" in store), "the default server is not stored");
// the view never shows the full topic nor the token
assert.ok(!JSON.stringify(n.view()).includes("tk_abc") && !JSON.stringify(n.view()).includes(topic));

// ---- one JSON POST, with the token, and a timeout on every request ----
(async () => {
  await n.send({ title: "Titre", message: "Message" });
  assert.strictEqual(sent[0].url, "https://ntfy.sh/");
  assert.strictEqual(sent[0].opts.method, "POST");
  assert.strictEqual(sent[0].opts.headers.Authorization, "Bearer tk_abc");
  assert.ok(sent[0].opts.signal, "AbortSignal.timeout on the request");
  const body = JSON.parse(sent[0].opts.body);
  assert.deepStrictEqual([body.topic, body.title, body.message, body.priority], [topic, "Titre", "Message", 3]);

  // readable failures, never a throw
  reply = { ok: false, status: 401 };
  assert.ok(/vérifie le jeton/.test((await n.send({ title: "x" })).error));
  reply = { ok: false, status: 429 };
  assert.ok(/limite les envois/.test((await n.send({ title: "x" })).error));
  reply = { ok: false, status: 500 };
  assert.ok(/erreur 500/.test((await n.send({ title: "x" })).error));
  reply = "throw";
  assert.ok(/ne répond pas/.test((await n.send({ title: "x" })).error));
  reply = "offline";
  assert.ok(/Impossible de joindre/.test((await n.send({ title: "x" })).error));
  reply = { ok: true, status: 200 };

  // ---- events: nothing is on at first, unknown events are ignored ----
  sent.length = 0;
  assert.deepStrictEqual(await n.notify("summary", {}), { skipped: true });
  assert.deepStrictEqual(await n.notify("summary", { summary: false, command: true, card: true }), { skipped: true });
  assert.deepStrictEqual(await n.notify("inconnu", { summary: true }), { skipped: true });
  assert.strictEqual(sent.length, 0, "nothing sent");

  // an enabled event sends a fixed generic text: no meeting title, no file name, no content
  await n.notify("summary", { summary: true });
  assert.strictEqual(sent.length, 1);
  const b1 = JSON.parse(sent[0].opts.body);
  assert.deepStrictEqual([b1.title, b1.message], ["Compte rendu prêt", "Ton compte rendu de réunion est prêt dans Jarvis."]);
  await n.notify("command", { command: true }, true);
  assert.deepStrictEqual([JSON.parse(sent[1].opts.body).title, JSON.parse(sent[1].opts.body).message], ["Tâche terminée", "Ta tâche sur l'ordinateur est terminée dans Jarvis."]);
  await n.notify("command", { command: true }, false);
  const b3 = JSON.parse(sent[2].opts.body);
  assert.deepStrictEqual([b3.title, b3.message], ["Tâche échouée", "Ta tâche sur l'ordinateur a échoué dans Jarvis."]);
  await n.notify("card", { card: true });
  assert.strictEqual(JSON.parse(sent[3].opts.body).title, "Action à valider");
  assert.ok(JSON.parse(sent[3].opts.body).message.includes("confirmation"));
  await n.test();
  assert.strictEqual(JSON.parse(sent[4].opts.body).title, "Test");

  // ---- clear: all keys removed, nothing sent any more ----
  n.clear();
  assert.deepStrictEqual(Object.keys(store), []);
  assert.deepStrictEqual(await n.notify("summary", { summary: true }), { skipped: true });
  assert.ok(/pas configuré/.test((await n.send({ title: "x" })).error));
  console.log("notify: ok");
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
