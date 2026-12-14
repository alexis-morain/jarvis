// Plain node check of the Notion relations of the meeting export (#339): a relation to a base not shared with the
// integration comes back with a reason instead of vanishing, several pages per relation, and the search in a linked base.
// A local server stands in for Notion. Run: node test/notion-relations.js
const assert = require("assert");
const http = require("http");

const MEET = "a".repeat(32), CLIENTS = "b".repeat(32), SECRET = "c".repeat(32);
const P1 = "1".repeat(32), P2 = "2".repeat(32);
const page = (id, name) => ({ id, properties: { Nom: { type: "title", title: [{ plain_text: name }] } } });
const queries = [];
const mock = http.createServer((req, res) => {
  let body = "";
  req.on("data", (d) => { body += d; });
  req.on("end", () => {
    const json = (o, code = 200) => { res.writeHead(code, { "Content-Type": "application/json" }); res.end(JSON.stringify(o)); };
    if (req.url === "/databases/" + MEET) return json({ title: [{ plain_text: "Réunions" }], properties: {
      Nom: { type: "title" }, Client: { type: "relation", relation: { database_id: CLIENTS } },
      Secret: { type: "relation", relation: { database_id: SECRET } }, Type: { type: "select", select: { options: [{ name: "Coaching" }] } } } });
    if (req.url === "/databases/" + CLIENTS) return json({ title: [{ plain_text: "Clients" }], properties: { Nom: { type: "title" } } });
    if (req.url === "/databases/" + SECRET) return json({ message: "not shared" }, 404);
    if (req.url === `/databases/${CLIENTS}/query`) {
      const b = JSON.parse(body || "{}");
      queries.push(b);
      if (b.filter) return json({ results: [page(P2, "Zeta Conseil")], has_more: false });
      return json({ results: [page(P1, "Acme")], has_more: false });
    }
    json({ message: "?" }, 404);
  });
});

(async () => {
  await new Promise((ok) => mock.listen(0, "127.0.0.1", ok));
  process.env.JARVIS_NOTION_API = `http://127.0.0.1:${mock.address().port}`;
  const connector = require("../connector");
  const conf = { id: "n1", token: "ntn_" + "x".repeat(40), meetingsDb: MEET, hidden: [] };
  try {
    const o = await connector.options(conf, true);
    assert.ok(o.ok, o.error);
    const client = o.fields.find((f) => f.name === "Client");
    assert.deepStrictEqual(client.options.map((x) => x.name), ["Acme"]);
    assert.strictEqual(client.target, "Clients");
    const secret = o.fields.find((f) => f.name === "Secret");
    assert.ok(secret && /partagée/.test(secret.error), "a base not shared is shown with its reason");
    assert.deepStrictEqual(secret.options, []);

    const s = await connector.searchRelation(conf, "Client", "zeta");
    assert.ok(s.ok);
    assert.deepStrictEqual(s.options.map((x) => [x.id, x.name]), [[P2, "Zeta Conseil"]]);
    assert.deepStrictEqual(queries.at(-1).filter, { property: "Nom", title: { contains: "zeta" } });
    assert.deepStrictEqual((await connector.searchRelation(conf, "Client", "z")).options, [], "one letter: no request");
    assert.ok(!(await connector.searchRelation(conf, "Type", "co")).ok, "only a relation is searched");

    const db = { properties: { Client: { type: "relation" }, Type: { type: "select" } } };
    assert.deepStrictEqual(connector.valuesToProps(db, { Client: [P1, P2, P1, "nope"], Type: "Coaching" }),
      { Client: { relation: [{ id: P1 }, { id: P2 }] }, Type: { select: { name: "Coaching" } } });
    assert.deepStrictEqual(connector.valuesToProps(db, { Client: P1 }), { Client: { relation: [{ id: P1 }] } }, "older exports kept one id");
    assert.deepStrictEqual(connector.valuesToProps(db, { Client: [] }), {});
    console.log("notion-relations: ok");
  } finally { mock.close(); }
})().catch((e) => { console.error(e); process.exitCode = 1; mock.close(); });
