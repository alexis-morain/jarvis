// Plain node check of activity.js (#507: what Jarvis and the agents did, without content nor keys, 90 days)
// and of handing the driven browser over to the user (#508, local-tools.js).
// Run: node test/activity.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const A = require("../activity");
const L = require("../local-tools");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-activity-"));
const days = (n) => new Date(Date.now() - n * 86400000).toISOString();

(async () => {
  // at start: lines over 90 days go, in this journal and in the two older ones; a line without a date stays
  fs.writeFileSync(path.join(tmp, "activite.log"), `{"at":"${days(100)}","agent":"Jarvis"}\n{"at":"${days(5)}","agent":"Jarvis","what":"recent"}\n`);
  fs.writeFileSync(path.join(tmp, "actions.log"), `${days(91)} | pc-ouvrir | old\n${days(1)} | pc-ouvrir | new\nno date\n`);
  A.init({ dataDir: tmp, secrets: () => ["my-own-private-value"] });
  assert.deepStrictEqual(A.read().map((x) => x.what), ["recent"]);
  assert.ok(!/old/.test(fs.readFileSync(path.join(tmp, "actions.log"), "utf8")));
  assert.ok(/new\nno date/.test(fs.readFileSync(path.join(tmp, "actions.log"), "utf8")));

  // keys never reach the journal: the ones Jarvis knows, and what looks like one
  for (const [s, hidden] of [["curl -H my-own-private-value", "my-own-private-value"], ["x sk-abcdefghijklmnop", "abcdefghijklmnop"], ["Authorization: Bearer abcdefgh12345", "abcdefgh12345"],
    ["deploy --token=hunter2hunter2", "hunter2"], ["password: hunter2", "hunter2"], ["https://me:hunter2@host/x", "hunter2"], ["AIzaSyA1234567890abcdefghijk", "1234567890"]]) {
    assert.ok(!A._test.clean(s, 200).includes(hidden), s);
  }
  assert.strictEqual(A._test.clean("npm  test\n--all", 200), "npm test --all");

  // who acts, however deep, and two at the same time
  await Promise.all([A.as("Léa", async () => { await null; A.add({ type: "web", what: "a", auto: true }); }), A.as("Max", async () => { A.add({ type: "mcp", what: "b" }); })]);
  A.add({ type: "unknown", what: "c", status: "error" });
  const by = Object.fromEntries(A.read().map((x) => [x.what, x]));
  assert.deepStrictEqual([by.a.agent, by.b.agent, by.c.agent], ["Léa", "Max", "Jarvis"]);
  assert.deepStrictEqual([by.a.auto, by.b.auto, by.c.type, by.c.status], [true, false, "ordinateur", "error"]);

  // the computer tools are noted through their own log: asked or not, refused, cancelled
  let paused = 0, resumed = 0, reads = 0;
  const browser = { init() {}, isOpen: () => true, pause: async () => { paused++; }, resume: () => { resumed++; }, read: async () => { reads++; return { ok: true, title: "Mon compte", url: "https://example.com/", text: "Bonjour", fields: [], buttons: [] }; } };
  L.init({ dataDir: tmp, readKeys: () => ({}), browser });
  L.save({ enabled: true, families: { browser: true }, browserDomains: ["example.com"] });

  // the user's turn: the browser is held as soon as the card shows, and nothing is read meanwhile
  const ask = () => A.as("Léa", () => L.propose("pc-navigateur", { action: "passer la main", texte: "Connecte-toi" }));
  let card = ask();
  assert.deepStrictEqual([card.kind, card.summary, paused, resumed, reads], ["main", "Connecte-toi", 1, 0, 0]);
  assert.ok(card.expiresIn >= 20 * 60000, "time enough to sign in");
  assert.strictEqual(await L.takeHandedBack(), null, "not given back yet");
  const r = await L.confirm(card.id, { by: "clic" });
  assert.ok(r.ok, r.error);
  assert.strictEqual(resumed, 1);
  const page = await L.takeHandedBack();
  assert.ok(page && /Bonjour/.test(JSON.stringify(page)), "the next question starts from the page");
  assert.strictEqual(await L.takeHandedBack(), null, "only once");
  const line = A.read().find((x) => x.target === "passer la main");
  assert.deepStrictEqual([line.agent, line.type, line.auto, line.status], ["Léa", "web", false, "ok"]);
  assert.ok(!/Bonjour|Mon compte/.test(fs.readFileSync(path.join(tmp, "activite.log"), "utf8")), "never the content of a page");

  // given up: the browser is Jarvis's again, but nothing follows
  card = ask();
  L.cancel(card.id);
  assert.strictEqual(resumed, 2);
  assert.strictEqual(await L.takeHandedBack(), null);
  assert.strictEqual(A.read()[0].status, "cancelled");

  // no part of a sequence: it would go on without waiting
  assert.ok(L.propose("pc-sequence", { etapes: [{ outil: "pc-navigateur", action: "passer la main" }] }).error);

  fs.rmSync(tmp, { recursive: true, force: true });
  console.log("activity: ok");
})().catch((e) => { console.error(e); process.exit(1); });
