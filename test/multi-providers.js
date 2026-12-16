// Several API services ("custom") and several local servers ("ollama") at the same time (#284), each with its own
// key and model catalogue, removed one by one; plus the per-model counters of the usage bars (#286). Fake OpenAI-compatible servers on 127.0.0.1.
// Run: node test/multi-providers.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");
const vm = require("vm");
const { createUsage, cleanLimits, limitKey, modelLimits } = require("./../usage-counter");

// counters: per model, per day, reset at midnight UTC
{
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-usage-"));
  process.on("exit", () => { try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) {} });   // #409
  let t = Date.parse("2026-12-09T10:00:30Z");
  const u = createUsage({ dataDir: dir, now: () => t });
  u.record({ provider: "groq", model: "m1" }, 100);
  u.record({ provider: "groq", model: "m1" }, 50);
  u.record({ provider: "groq", model: "m2" });
  u.record({ provider: "custom", model: "m1", baseUrl: "http://a/v1" }, 5);
  u.record({ provider: "chrome", model: "" });
  assert.deepStrictEqual(u.today("groq").find((x) => x.model === "m1"), { model: "m1", requests: 2, tokens: 150, minuteRequests: 2, minuteTokens: 150 });
  assert.strictEqual(u.today("custom", "http://b/v1").length, 0);
  assert.strictEqual(u.today("custom", "http://a/v1").length, 1);
  assert.strictEqual(u.today("chrome").length, 0);
  t += 61000;
  assert.strictEqual(u.today("groq").find((x) => x.model === "m1").minuteRequests, 0);
  t = Date.parse("2026-12-10T00:00:10Z");
  assert.strictEqual(u.today("groq").length, 0);
}

// default limits and the user's plafond over them (#294)
{
  const win = {};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "..", "public", "ai-catalog.js"), "utf8"), { window: win });
  const lim = (...a) => { const r = win.AiCatalog.limitsOf(...a); return r && { ...r }; }; // plain object (vm realm)
  const pick = (l, ...k) => l && Object.fromEntries(k.map((x) => [x, l[x]]));
  assert.deepStrictEqual(pick(lim({ provider: "groq", model: "openai/gpt-oss-120b" }), "requestsDay", "tokensDay", "source"), { requestsDay: 100, tokensDay: 200000, source: "free" });
  assert.strictEqual(lim({ provider: "groq", model: "openai/gpt-oss-120b", paid: true }), null, "free figure dropped on a paid model");
  // #365: Groq's free plan of 2026-12-14, with the seconds of audio of the Whisper models
  assert.deepStrictEqual(pick(lim({ provider: "groq", model: "whisper-large-v3" }), "requestsDay", "audioSecondsHour", "audioSecondsDay"), { requestsDay: 100, audioSecondsHour: 1800, audioSecondsDay: 7200 });
  assert.deepStrictEqual(pick(lim({ provider: "openrouter", model: "x/y:free" }), "requestsDay", "requestsMinute"), { requestsDay: 50, requestsMinute: 20 });
  assert.strictEqual(lim({ provider: "openrouter", model: "x/y" }), null);
  assert.deepStrictEqual(pick(lim({ provider: "anthropic", model: "claude-sonnet-5-5" }), "requestsMinute", "source"), { requestsMinute: 4000, source: "paid" });
  assert.strictEqual(lim({ provider: "anthropic", model: "claude-haiku-4-5" }).requestsMinute, 1000);
  assert.strictEqual(lim({ provider: "openai", model: "gpt-6-luna" }).tokensMinute, 2000000);
  assert.strictEqual(lim({ provider: "openai", model: "gpt-4o" }), null, "unknown stays unknown");
  assert.strictEqual(lim({ provider: "gemini", model: "gemini-3.5-flash-lite" }), null, "Gemini: no number published");
  assert.strictEqual(lim({ provider: "mistral", model: "mistral-small-4" }), null);
  // the plafond replaces the default (even a paid one) and gives a bar to a provider that had none; never on this computer
  assert.deepStrictEqual(lim({ provider: "groq", model: "openai/gpt-oss-120b" }, { requestsDay: 100 }), { requestsDay: 100, source: "user" });
  assert.deepStrictEqual(lim({ provider: "gemini", model: "m" }, { tokensDay: 5000 }), { tokensDay: 5000, source: "user" });
  assert.strictEqual(lim({ provider: "gemini", model: "m" }, {}), null);
  assert.strictEqual(lim({ provider: "ollama", model: "m" }, { requestsDay: 10 }), null);
  assert.strictEqual(lim({ provider: "local", model: "" }, { requestsDay: 10 }), null);
  assert.deepStrictEqual(cleanLimits({ requestsDay: "250", tokensDay: "", requestsMinute: -3, tokensMinute: "abc" }), { requestsDay: 250 });
  assert.strictEqual(cleanLimits({ requestsDay: "" }), null);
  // per-model plafond keys (#298)
  assert.strictEqual(limitKey("groq", "", "m/x"), "groq||m/x");
  assert.strictEqual(limitKey("custom", "http://h"), "custom|http://h");
  assert.deepStrictEqual(modelLimits({ "groq|": { requestsDay: 1 }, "groq||a": { requestsDay: 2 }, "groq||b": { tokensDay: 3 }, "custom|http://h|a": { requestsDay: 4 } }, "groq"), { a: { requestsDay: 2 }, b: { tokensDay: 3 } });
}

function fake(name, log) {
  const srv = http.createServer((req, res) => {
    let body = "";
    req.on("data", (d) => { body += d; });
    req.on("end", () => {
      log.push({ name, url: req.url, auth: req.headers.authorization || "none" });
      res.setHeader("Content-Type", "application/json");
      if (req.url === "/v1/models") return res.end(JSON.stringify({ data: [{ id: name + "-model-a" }, { id: name + "-model-b" }] }));
      if (req.url === "/v1/chat/completions") return res.end(JSON.stringify({ choices: [{ message: { content: "salut de " + name } }], usage: { prompt_tokens: 7, completion_tokens: 3 } }));
      res.statusCode = 404; res.end("{}");
    });
  });
  return new Promise((ok) => srv.listen(0, "127.0.0.1", () => ok({ srv, url: `http://127.0.0.1:${srv.address().port}/v1` })));
}

(async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-multi-"));
  process.on("exit", () => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });   // #409
  const data = path.join(tmp, "data");
  fs.mkdirSync(data);
  fs.writeFileSync(path.join(data, "MES_CLES.txt"), "GEMINI_API_KEY=fake-gemini-key-000000000\n");
  fs.writeFileSync(path.join(data, "reglages.json"), JSON.stringify({ provider: "gemini", model: "auto" }));
  const log = [];
  const A = await fake("scw", log), B = await fake("infomaniak", log), C = await fake("lmstudio", log), D = await fake("jan", log);
  const port = 47980 + Math.floor(Math.random() * 15);
  const srv = spawn(process.execPath, [path.join(__dirname, "..", "server.js")],
    { env: { ...process.env, JARVIS_DATA: data, JARVIS_PORT: String(port) }, stdio: ["ignore", "pipe", "pipe"] });
  let out = "";
  srv.stdout.on("data", (d) => { out += d; });
  srv.stderr.on("data", (d) => { out += d; });
  try {
    for (let i = 0; i < 100 && !/en ligne/.test(out); i++) await new Promise((ok) => setTimeout(ok, 100));
    const call = (method, url, body, more = {}) => new Promise((ok, ko) => {
      const req = http.request({ host: "127.0.0.1", port, path: url, method, headers: { Host: `127.0.0.1:${port}`, "Content-Type": "application/json", ...more } }, (res) => {
        let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => { try { ok({ status: res.statusCode, body: JSON.parse(s) }); } catch (e) { ko(e); } });
      });
      req.on("error", ko);
      req.end(body ? JSON.stringify(body) : undefined);
    });
    const models = (x, provider) => x.body.compatible.chat.filter((m) => m.provider === provider).map((m) => m.model).sort();
    const inst = (x, id) => (x.body.providers.find((p) => p.id === id) || {}).instances || [];

    // the models of this computer (#516): shown to the page, changed only by it; a chosen one answers first in the Dialogue
    const page = { "X-Jarvis": "1", Origin: `http://127.0.0.1:${port}` };
    let lm = await call("GET", "/api/local-models");
    assert.ok(lm.body.ramGb > 0 && lm.body.whisper.models.length === 3 && Array.isArray(lm.body.ollama.suggested));
    assert.ok(lm.body.ollama.suggested.some((m) => /Lucie/.test(m.name)));
    assert.strictEqual((await call("POST", "/api/local-models/use", { name: "petit:3b" })).status, 403);
    assert.strictEqual((await call("POST", "/api/local-models/use", { name: "petit:3b" }, page)).status, 200);
    lm = await call("GET", "/api/ai");
    assert.strictEqual(lm.body.apps.dialogue[0].model, "petit:3b");
    assert.ok(lm.body.apps.reunion.some((m) => m.model === "petit:3b") && lm.body.apps.reunion[0].provider === "gemini");
    await call("DELETE", "/api/ai/providers/ollama");

    // Two API services, one after the other: the first one stays, each has its own key and catalogue.
    let x = await call("POST", "/api/ai/providers", { id: "custom", baseUrl: A.url, key: "key-of-scaleway-0000" });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    x = await call("POST", "/api/ai/providers", { id: "custom", baseUrl: B.url, key: "key-of-infomaniak-0000" });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(inst(x, "custom").map((i) => i.baseUrl), [A.url, B.url]);
    assert.ok(inst(x, "custom").every((i) => i.hasKey && i.keyState === "ok"));
    assert.deepStrictEqual(models(x, "custom"), ["infomaniak-model-a", "infomaniak-model-b", "scw-model-a", "scw-model-b"]);
    const keys = fs.readFileSync(path.join(data, "MES_CLES.txt"), "utf8");
    assert.ok(/CUSTOM_API_KEY_[0-9A-F]{10}=key-of-scaleway-0000/.test(keys) && /CUSTOM_API_KEY_[0-9A-F]{10}=key-of-infomaniak-0000/.test(keys));
    assert.ok(!JSON.stringify(x.body).includes("key-of-"));

    // Two local servers: the second does not replace the first.
    x = await call("POST", "/api/ai/providers", { id: "ollama", baseUrl: C.url });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    x = await call("POST", "/api/ai/providers", { id: "ollama", baseUrl: D.url });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(inst(x, "ollama").map((i) => i.baseUrl).filter((u) => u === C.url || u === D.url), [C.url, D.url]);
    assert.deepStrictEqual(models(x, "ollama"), ["jan-model-a", "jan-model-b", "lmstudio-model-a", "lmstudio-model-b"]);

    // Each service is called with its own key (and none for the local ones).
    x = await call("PUT", "/api/ai/chains", { dialogue: [{ provider: "custom", model: "infomaniak-model-a", baseUrl: B.url }, { provider: "custom", model: "scw-model-a", baseUrl: A.url }] });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    log.length = 0;
    x = await call("POST", "/api/chat", { history: [{ role: "user", text: "coucou" }] });
    assert.strictEqual(x.body.text, "salut de infomaniak", JSON.stringify(x.body));
    const chatCall = log.find((l) => l.url === "/v1/chat/completions");
    assert.deepStrictEqual([chatCall.name, chatCall.auth], ["infomaniak", "Bearer key-of-infomaniak-0000"]);
    x = await call("GET", "/api/ai");
    const used = inst(x, "custom").find((i) => i.baseUrl === B.url).usage;
    assert.deepStrictEqual([used[0].model, used[0].requests, used[0].tokens], ["infomaniak-model-a", 1, 10]);
    assert.strictEqual(inst(x, "custom").find((i) => i.baseUrl === A.url).usage.length, 0);

    // The plafond of a card is saved per provider and address, overrides the default, and can be removed (#294).
    x = await call("PUT", "/api/ai/limits", { provider: "custom", baseUrl: B.url, requestsDay: "40", tokensDay: "", requestsMinute: 5 });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(inst(x, "custom").find((i) => i.baseUrl === B.url).limits, { requestsDay: 40, requestsMinute: 5 });
    x = await call("PUT", "/api/ai/limits", { provider: "gemini", tokensDay: 100000 });
    assert.deepStrictEqual(x.body.providers.find((p) => p.id === "gemini").limits, { tokensDay: 100000 });
    assert.strictEqual(x.body.providers.find((p) => p.id === "groq").limits, null);
    assert.deepStrictEqual(JSON.parse(fs.readFileSync(path.join(data, "reglages.json"), "utf8")).aiLimits["custom|" + B.url], { requestsDay: 40, requestsMinute: 5 });
    assert.strictEqual((await call("PUT", "/api/ai/limits", { provider: "nope", requestsDay: 1 })).status, 400);
    x = await call("PUT", "/api/ai/limits", { provider: "gemini" });
    assert.strictEqual(x.body.providers.find((p) => p.id === "gemini").limits, null, "empty = default again");
    x = await call("PUT", "/api/ai/limits", { provider: "custom", baseUrl: B.url });
    assert.strictEqual(inst(x, "custom").find((i) => i.baseUrl === B.url).limits, null);
    // A model has its own plafond next to the card's (#298).
    x = await call("PUT", "/api/ai/limits", { provider: "gemini", requestsDay: 9 });
    x = await call("PUT", "/api/ai/limits", { provider: "gemini", model: "gemini-x", tokensDay: 77 });
    const gem = () => x.body.providers.find((p) => p.id === "gemini");
    assert.deepStrictEqual([gem().limits, gem().modelLimits], [{ requestsDay: 9 }, { "gemini-x": { tokensDay: 77 } }]);
    assert.deepStrictEqual(JSON.parse(fs.readFileSync(path.join(data, "reglages.json"), "utf8")).aiLimits["gemini||gemini-x"], { tokensDay: 77 });
    x = await call("PUT", "/api/ai/limits", { provider: "custom", baseUrl: B.url, model: "infomaniak-model-a", requestsDay: 3 });
    assert.deepStrictEqual(inst(x, "custom").find((i) => i.baseUrl === B.url).modelLimits, { "infomaniak-model-a": { requestsDay: 3 } });
    assert.deepStrictEqual(inst(x, "custom").find((i) => i.baseUrl === A.url).modelLimits, {});
    x = await call("PUT", "/api/ai/limits", { provider: "gemini", model: "gemini-x" });
    assert.deepStrictEqual([gem().limits, gem().modelLimits], [{ requestsDay: 9 }, {}], "model removed, card kept");
    await call("PUT", "/api/ai/limits", { provider: "gemini" });
    await call("PUT", "/api/ai/limits", { provider: "custom", baseUrl: B.url, model: "infomaniak-model-a" });

    // Removing one service keeps the others, with their models and keys.
    x = await call("DELETE", "/api/ai/providers/custom?baseUrl=" + encodeURIComponent(A.url));
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(inst(x, "custom").map((i) => i.baseUrl), [B.url]);
    assert.deepStrictEqual(models(x, "custom"), ["infomaniak-model-a", "infomaniak-model-b"]);
    assert.ok(!x.body.chains.chat.some((i) => i.baseUrl === A.url));
    assert.ok(!/key-of-scaleway/.test(fs.readFileSync(path.join(data, "MES_CLES.txt"), "utf8")));
    assert.ok(/key-of-infomaniak/.test(fs.readFileSync(path.join(data, "MES_CLES.txt"), "utf8")));
    x = await call("DELETE", "/api/ai/providers/ollama?baseUrl=" + encodeURIComponent(C.url));
    assert.deepStrictEqual(models(x, "ollama"), ["jan-model-a", "jan-model-b"]);
    // without an address, every address of the provider goes
    x = await call("DELETE", "/api/ai/providers/custom");
    assert.deepStrictEqual(inst(x, "custom"), []);
    assert.ok(!/CUSTOM_API_KEY/.test(fs.readFileSync(path.join(data, "MES_CLES.txt"), "utf8")));
    console.log("ok multi-providers");
  } finally {
    srv.kill();
    for (const s of [A, B, C, D]) s.srv.close();
  }
})().catch((e) => { console.error(e); process.exit(1); });
