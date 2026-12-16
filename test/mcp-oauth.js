// One-click connection (#545): discovery, registration, PKCE, return address, refresh, expiry, against a local fake service.
const http = require("http"), fs = require("fs"), os = require("os"), path = require("path"), crypto = require("crypto"), assert = require("assert");
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-oauth-"));
const keys = {};
const mcp = require("../mcp"), oauth = require("../mcp-oauth"), services = require("../services");
mcp.init({ dataDir: dir, readKeys: () => ({ ...keys }), saveKey: (v, n) => { keys[n] = v; }, removeKey: (n) => { delete keys[n]; } });

let base = "", challenge = "", access = "", refresh = "", n = 0, refreshes = 0, deny = false, registered = null;
const body = (req) => new Promise((r) => { let s = ""; req.on("data", (d) => (s += d)); req.on("end", () => r(s)); });
const fake = http.createServer(async (req, res) => {
  const json = (o, code = 200, h = {}) => { res.writeHead(code, { "Content-Type": "application/json", ...h }); res.end(JSON.stringify(o)); };
  const b = await body(req);
  if (req.url === "/meta") return json({ resource: base + "/mcp", authorization_servers: [base], scopes_supported: ["read"] });
  if (req.url === "/.well-known/oauth-authorization-server") return json({ issuer: base, authorization_endpoint: base + "/authorize", token_endpoint: base + "/token", registration_endpoint: base + "/register", scopes_supported: ["read", "offline_access"], code_challenge_methods_supported: ["S256"], authorization_response_iss_parameter_supported: true });
  if (req.url === "/register") { registered = JSON.parse(b); return json({ client_id: "c1" }, 201); }
  if (req.url === "/token") {
    const q = new URLSearchParams(b);
    if (q.get("grant_type") === "authorization_code") {
      if (q.get("code") !== "good" || crypto.createHash("sha256").update(q.get("code_verifier")).digest("base64url") !== challenge) return json({ error: "invalid_grant" }, 400);
    } else { refreshes++; if (deny || q.get("refresh_token") !== refresh) return json({ error: "invalid_grant" }, 400); await new Promise((r) => setTimeout(r, 30)); }
    access = "a" + ++n + "x".repeat(5000); refresh = "r" + n;
    return json({ access_token: access, refresh_token: refresh, expires_in: 3600, token_type: "bearer" });
  }
  if (req.url === "/mcp") {
    if (req.headers.authorization !== "Bearer " + access) return json({}, 401, { "WWW-Authenticate": `Bearer resource_metadata="${base}/meta"` });
    const m = JSON.parse(b);
    if (m.id === undefined) return json({}, 202);
    if (m.method === "initialize") return json({ jsonrpc: "2.0", id: m.id, result: { protocolVersion: "2025-06-18", serverInfo: { name: "Faux" } } });
    if (m.method === "tools/list") return json({ jsonrpc: "2.0", id: m.id, result: { tools: [{ name: "lire", annotations: { readOnlyHint: true } }] } });
    return json({ jsonrpc: "2.0", id: m.id, result: { content: [{ type: "text", text: "ok" }] } });
  }
  json({}, 404);
});

fake.listen(0, "127.0.0.1", async () => {
  try {
    base = "http://127.0.0.1:" + fake.address().port;
    const s = mcp.create({ name: "Faux", transport: "http", url: base + "/mcp" }).server;
    const back = "http://127.0.0.1:47821/oauth/callback";
    const begin = async () => { const r = await mcp.startConnection({ id: s.id }, back); assert(r.ok, r.error); const u = new URL(r.url); challenge = u.searchParams.get("code_challenge"); return { ...r, q: u.searchParams }; };
    const end = (o) => mcp.finishConnection(new URLSearchParams(o));

    let r = await begin();
    assert.deepStrictEqual(registered.redirect_uris, [back]);
    assert.strictEqual(r.q.get("scope"), "read offline_access");
    assert.strictEqual(oauth.progress(r.state).status, "waiting");
    assert((await end({ state: "inconnu", code: "good", iss: base })).error, "unknown state refused");
    assert((await end({ state: r.state, code: "good", iss: "https://autre.example" })).error, "another issuer refused");
    assert((await end({ state: r.state, code: "good", iss: base })).error, "a state serves once");
    r = await begin();
    assert((await end({ state: r.state, code: "good" })).error, "missing iss refused when announced");
    r = await begin();
    assert(/refusé/.test((await end({ state: r.state, error: "access_denied", iss: base })).error));
    assert.strictEqual(mcp.list()[0].oauth, false);

    r = await begin();
    const done = await end({ state: r.state, code: "good", iss: base });
    assert(done.ok, done.error);
    assert.deepStrictEqual([oauth.progress(r.state).status, oauth.progress(r.state).id], ["done", s.id]);
    const v = mcp.list()[0];
    assert(v.oauth && !v.expired && v.tools.length === 1);
    const file = fs.readFileSync(path.join(dir, "mcp.json"), "utf8");
    assert(!file.includes(access) && !file.includes('"' + refresh + '"') && !JSON.stringify(v).includes(access), "no token in the file nor the page");
    assert(Object.keys(keys).some((k) => /_OAUTH_ACCESS$/.test(k)));

    // a refused token is renewed once, even with several calls at the same time
    access = "perime"; refreshes = 0;
    const all = await Promise.all([mcp.call("mcp-faux-lire", {}), mcp.call("mcp-faux-lire", {}), mcp.call("mcp-faux-lire", {})]);
    assert(all.every((x) => x.ok), JSON.stringify(all));
    assert.strictEqual(refreshes, 1);

    // renewal refused: the service is shown as expired, then connected again
    access = "perime"; deny = true;
    assert(/expiré/.test((await mcp.call("mcp-faux-lire", {})).error));
    assert(mcp.list()[0].expired);
    deny = false;
    r = await begin();
    assert((await end({ state: r.state, code: "good", iss: base })).ok);
    assert(!mcp.list()[0].expired && mcp.list().length === 1);

    mcp.remove(s.id);
    assert.deepStrictEqual(Object.keys(keys), []);
    assert((await mcp.startConnection({ service: "__proto__" }, back)).error);
    assert(services.all().every((x) => /^https:\/\//.test(x.url)) && services.byUrl("https://mcp.notion.com/mcp/") === "notion");
    console.log("mcp-oauth: ok");
  } catch (e) { console.error(e); process.exitCode = 1; }
  finally { mcp.stopAll(); fake.close(); fake.closeAllConnections(); fs.rmSync(dir, { recursive: true, force: true }); }
});
