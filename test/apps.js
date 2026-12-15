// Plain node check of App > Agent > Skills on the server side (#309): one model list per app (chain.js), migrated from
// the former single chat list and the Assistant's model, the routes /api/apps…, and the agentId each AI route takes
// (Dialogue, meeting questions and summary, focus, Assistant), through server.js with a mocked Gemini
// (test/fixtures/fetch-mock-apps.js). Run: node test/apps.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");
const chain = require("../chain");

// ---- chain.js: the lists ----
const LATEST = { provider: "gemini", model: "gemini-flash-latest" }, LITE = { provider: "gemini", model: "gemini-flash-lite-latest" };
assert.deepStrictEqual(chain.APP_IDS, ["dialogue", "reunion", "focus", "assistant"]);
let l = chain.listsOf({ chains: { chat: [LATEST, LITE] }, assistantModel: LITE });
for (const app of chain.APP_IDS) assert.ok(Array.isArray(l[app]) && l[app].length === 2, app);
assert.deepStrictEqual(l.dialogue, [LATEST, LITE], "an app never saved starts from the former chat list");
assert.strictEqual(chain.listsOf({ chains: { planification: [LITE] } }).planification, undefined, "the Planification list is gone (#341)");
assert.deepStrictEqual(l.assistant, [LITE, LATEST], "assistantModel becomes the head of the Assistant's list");
assert.strictEqual(l.chat, l.dialogue, "chat: read-only alias of the Dialogue's list");
assert.notStrictEqual(l.focus, l.dialogue, "each app has its own copy");
l = chain.listsOf({ chains: { chat: [LATEST, LITE], focus: [LITE], dialogue: [LITE, LATEST] } });
assert.deepStrictEqual(l.focus, [LITE], "a saved app list wins");
assert.deepStrictEqual(l.chat, [LITE, LATEST]);
assert.deepStrictEqual(chain.listsOf({ provider: "gemini", model: "auto" }).reunion.map((i) => i.model), ["gemini-flash-latest", "gemini-flash-lite-latest"], "older settings too");
assert.ok(chain.compatible("focus", "groq") && !chain.compatible("focus", "chrome"), "an app list takes chat models");
assert.deepStrictEqual(Object.keys(chain.withoutProvider(l, "gemini")).sort(), [...chain.LISTS].sort(), "removing a provider goes through every list");
assert.deepStrictEqual(chain.pinnedFirst([LATEST, LITE], LITE), [LITE, LATEST]);
assert.deepStrictEqual(chain.pinnedFirst([LATEST], { provider: "groq", model: "x" }), [LATEST], "a model outside the list is not added");

// ---- through server.js ----
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-apps-"));
(async () => {
  const data = path.join(tmp, "data");
  fs.mkdirSync(data);
  fs.writeFileSync(path.join(data, "MES_CLES.txt"), "GEMINI_API_KEY=fake-gemini-key-000000000\n");
  // settings of 1.43: one chat list, the Assistant's model, identities of Nora and Timo
  fs.writeFileSync(path.join(data, "reglages.json"), JSON.stringify({ provider: "gemini", model: "auto", learnAsk: false,
    chains: { chat: [LATEST, LITE] }, assistantModel: LITE,
    agentIdentities: { dialogue: { name: "Max" }, reunion: { name: "Nora", personality: "Calme." }, focus: { name: "Timo" } } }));
  const port = 48000 + Math.floor(Math.random() * 80);
  const srv = spawn(process.execPath, ["-r", path.join(__dirname, "fixtures", "fetch-mock-apps.js"), path.join(__dirname, "..", "server.js")],
    { env: { ...process.env, JARVIS_DATA: data, JARVIS_PORT: String(port) }, stdio: ["ignore", "pipe", "pipe"] });
  let out = "";
  srv.stdout.on("data", (d) => { out += d; });
  srv.stderr.on("data", (d) => { out += d; });
  try {
    for (let i = 0; i < 100 && !/en ligne/.test(out); i++) await new Promise((ok) => setTimeout(ok, 100));
    const call = (method, url, body) => new Promise((ok, ko) => {
      const headers = { Host: `127.0.0.1:${port}`, "Content-Type": "application/json", Origin: `http://127.0.0.1:${port}`, "X-Jarvis": "1" };
      const req = http.request({ host: "127.0.0.1", port, path: url, method, headers }, (res) => {
        let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => { try { ok({ status: res.statusCode, body: JSON.parse(s) }); } catch (e) { ko(e); } });
      });
      req.on("error", ko);
      req.end(body ? JSON.stringify(body) : undefined);
    });
    const calls = () => (fs.existsSync(path.join(data, "calls.jsonl")) ? fs.readFileSync(path.join(data, "calls.jsonl"), "utf8").trim().split("\n").filter(Boolean).map((x) => JSON.parse(x)) : []);
    const lastCall = () => calls().slice(-1)[0];
    const models = (list) => list.map((i) => i.model);
    const settings = () => JSON.parse(fs.readFileSync(path.join(data, "reglages.json"), "utf8"));

    // GET /api/apps: one list per app, migrated
    let x = await call("GET", "/api/apps");
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(x.body.apps.map((a) => a.id), chain.APP_IDS);
    const app = (id) => x.body.apps.find((a) => a.id === id);
    assert.deepStrictEqual(models(app("dialogue").models), ["gemini-flash-latest", "gemini-flash-lite-latest"]);
    assert.deepStrictEqual(models(app("assistant").models), ["gemini-flash-lite-latest", "gemini-flash-latest"], "assistantModel first");
    assert.ok(app("assistant").images);
    assert.ok(Array.isArray(app("reunion").transcriptionModels) && !app("focus").transcriptionModels, "the transcription belongs to Réunion");
    assert.ok(app("dialogue").models[0].label && app("dialogue").models[0].state, "decorated like /api/ai");
    assert.ok(Array.isArray(x.body.compatible.chat) && Array.isArray(x.body.compatible.transcription));
    x = await call("GET", "/api/apps/focus");
    assert.strictEqual(x.body.app.id, "focus");
    assert.strictEqual((await call("GET", "/api/apps/notes")).status, 404, "Notes is not an app");

    // PUT /api/apps/<id>/models: only that app's list changes
    x = await call("PUT", "/api/apps/focus/models", { models: [LITE, LATEST] });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(models(x.body.app.models), ["gemini-flash-lite-latest", "gemini-flash-latest"]);
    let st = settings();
    assert.deepStrictEqual(models(st.chains.focus), ["gemini-flash-lite-latest", "gemini-flash-latest"]);
    assert.deepStrictEqual(models(st.chains.dialogue), ["gemini-flash-latest", "gemini-flash-lite-latest"]);
    assert.deepStrictEqual(models(st.chains.assistant), ["gemini-flash-lite-latest", "gemini-flash-latest"], "the Assistant's former model is now stored in its list");
    assert.ok(!st.assistantModel);
    assert.deepStrictEqual(st.chains.chat, st.chains.dialogue, "chat written for an older Jarvis");
    assert.strictEqual((await call("PUT", "/api/apps/focus/models", { models: [] })).status, 400, "never empty");
    assert.strictEqual((await call("PUT", "/api/apps/focus/models", { transcriptionModels: [LATEST] })).status, 400, "no transcription outside Réunion");
    x = await call("PUT", "/api/apps/reunion/models", { models: [LITE], transcriptionModels: [LITE, LATEST] });
    assert.deepStrictEqual(models(x.body.app.transcriptionModels), ["gemini-flash-lite-latest", "gemini-flash-latest"]);
    assert.deepStrictEqual(models(settings().chains.transcription), ["gemini-flash-lite-latest", "gemini-flash-latest"]);
    // GET /api/ai keeps chains.chat (the Dialogue's) and gives the apps' lists
    x = await call("GET", "/api/ai");
    assert.deepStrictEqual(models(x.body.chains.chat), ["gemini-flash-latest", "gemini-flash-lite-latest"]);
    assert.deepStrictEqual(models(x.body.apps.reunion), ["gemini-flash-lite-latest"]);

    // identities: Nora and Timo are gone without migration, Jarvis keeps its name
    x = await call("GET", "/api/agents");
    assert.deepStrictEqual(x.body.builtin.map((b) => b.id), ["jarvis"]);
    assert.strictEqual(x.body.builtin[0].name, "Max");
    // the three agents set up with Jarvis (#478)
    assert.deepStrictEqual(x.body.all.map((a) => a.id), ["jarvis", "recherche-web", "redaction", "bidouille"]);
    assert.strictEqual(x.body.agents.length, 3);
    assert.ok((await call("DELETE", "/api/agents/jarvis")).body.error);
    x = await call("PUT", "/api/agents/jarvis", { name: "Max", personality: "Pince-sans-rire." });
    assert.ok(!x.body.error, JSON.stringify(x.body));
    assert.deepStrictEqual(Object.keys(settings().agentIdentities), ["jarvis"], "only Jarvis's identity is kept");

    // the Dialogue: Jarvis with the Dialogue's list by default
    x = await call("POST", "/api/chat", { history: [{ role: "user", text: "bonjour" }] });
    assert.strictEqual(x.body.text, "Réponse de gemini-flash-latest.");
    assert.ok(!x.body.agent, "Jarvis: no agent badge");
    assert.match(lastCall().system, /« Max »[\s\S]*Pince-sans-rire/);
    // an added agent chosen by its id: its pinned model first, its persona in the prompt
    x = await call("POST", "/api/agents", { name: "Plume", persona: "Tu écris court et précis.", triggers: [], capabilities: { tools: [] }, model: LITE });
    assert.ok(x.body.agent, JSON.stringify(x.body));
    const plume = x.body.agent.id;
    assert.deepStrictEqual(x.body.all.map((a) => a.id), ["jarvis", "recherche-web", "redaction", "bidouille", plume]);
    x = await call("POST", "/api/chat", { history: [{ role: "user", text: "bonjour" }], agentId: plume });
    assert.strictEqual(x.body.text, "Réponse de gemini-flash-lite-latest.");
    assert.strictEqual(x.body.agent.id, plume);
    assert.match(lastCall().system, /AGENT « Plume »[\s\S]*écris court/);

    // the meeting's agent answers its questions and writes its summary, with the Réunion list
    const m = (await call("POST", "/api/meeting/new", { title: "Point" })).body;
    await call("PUT", "/api/meeting/" + m.id, { notes: "Décision : livrer vendredi." });
    x = await call("POST", "/api/meeting/ask", { id: m.id, history: [{ role: "user", text: "qu'a-t-on décidé ?" }], agentId: plume });
    assert.strictEqual(x.body.agent.id, plume, JSON.stringify(x.body));
    assert.match(lastCall().system, /AGENT « Plume »[\s\S]*app Réunion/);
    assert.strictEqual(lastCall().model, "gemini-flash-lite-latest");
    x = await call("GET", "/api/meeting/" + m.id);
    assert.strictEqual(x.body.agentId, plume, "kept with the meeting");
    x = await call("POST", "/api/meeting/" + m.id + "/summary", {});
    assert.ok(x.body.summary, JSON.stringify(x.body));
    assert.match(lastCall().system, /comptes rendus de réunion[\s\S]*TA PERSONNALITÉ ET TON RÔLE[\s\S]*écris court/, "the same agent writes the summary");
    x = await call("POST", "/api/meeting/ask", { id: m.id, history: [{ role: "user", text: "et ensuite ?" }], agentId: "jarvis" });
    assert.strictEqual(x.body.agent.id, "jarvis");
    assert.strictEqual(lastCall().model, "gemini-flash-lite-latest", "Jarvis with the Réunion list");
    assert.match(lastCall().system, /« Max », dans l'app Réunion/);

    // focus: the session's agent and the Focus list
    x = await call("POST", "/api/focus/start", { task: "Écrire le rapport", minutes: 25, agentId: plume });
    assert.ok(x.body.ok, JSON.stringify(x.body));
    assert.strictEqual(x.body.state.agentId, plume);
    assert.strictEqual(lastCall().model, "gemini-flash-lite-latest");
    assert.match(lastCall().system, /travailler concentré[\s\S]*écris court/);
    await call("POST", "/api/focus/stop", {});

    // the Assistant: Jarvis by default, its own list
    x = await call("POST", "/api/assistant/chat", { history: [{ role: "user", text: "aide-moi" }] });
    assert.strictEqual(x.body.agent.id, "jarvis", JSON.stringify(x.body));
    assert.strictEqual(lastCall().model, "gemini-flash-lite-latest");
    assert.match(lastCall().system, /« Max », dans l'app Assistant/);
    x = await call("POST", "/api/assistant/chat", { history: [{ role: "user", text: "aide-moi" }], agentId: plume });
    assert.strictEqual(x.body.agent.id, plume);
    assert.match(lastCall().system, /AGENT « Plume »[\s\S]*app Assistant/);
    assert.ok((await call("POST", "/api/assistant/chat", { history: [{ role: "user", text: "x" }], agentId: "inconnu99" })).body.error, "unknown agent");

    // a legacy chat-list update is rejected now that each app owns its model list
    const beforeLegacy = settings();
    x = await call("PUT", "/api/ai/chains", { chat: [LITE] });
    assert.strictEqual(x.status, 400, JSON.stringify(x.body));
    st = settings();
    for (const id of chain.APP_IDS) assert.deepStrictEqual(models(st.chains[id]), models(beforeLegacy.chains[id]), id);
    console.log("apps: ok");
  } catch (e) {
    console.error(out.slice(-3000));
    throw e;
  } finally {
    srv.kill();
    fs.rmSync(tmp, { recursive: true, force: true });
  }
})().catch((e) => { console.error(e); process.exit(1); });
