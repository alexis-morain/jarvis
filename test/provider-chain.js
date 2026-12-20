// Plain node check of the whole AI path through server.js, with a mocked fetch (test/fixtures/fetch-mock.js):
// older settings migrated to the three lists, /api/ai and its routes, Gemini out of quota so Groq answers (and Gemini stays paused),
// summaries following the chat list, and the older /api/chain and /api/engines routes kept for the interface.
// Run: node test/provider-chain.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-chain-"));

(async () => {
  const data = path.join(tmp, "data");
  fs.mkdirSync(data);
  fs.writeFileSync(path.join(data, "MES_CLES.txt"), "GEMINI_API_KEY=fake-gemini-key-000000000\n");
  fs.writeFileSync(path.join(data, "reglages.json"), JSON.stringify({ provider: "gemini", model: "auto" }));
  const port = 47900 + Math.floor(Math.random() * 80);
  const srv = spawn(process.execPath, ["-r", path.join(__dirname, "fixtures", "fetch-mock.js"), path.join(__dirname, "..", "server.js")],
    { env: { ...process.env, JARVIS_DATA: data, JARVIS_PORT: String(port) }, stdio: ["ignore", "pipe", "pipe"] });
  let out = "";
  srv.stdout.on("data", (d) => { out += d; });
  srv.stderr.on("data", (d) => { out += d; });
  try {
    for (let i = 0; i < 100 && !/en ligne/.test(out); i++) await new Promise((ok) => setTimeout(ok, 100));
    const call = (method, url, body) => new Promise((ok, ko) => {
      const req = http.request({ host: "127.0.0.1", port, path: url, method, headers: { Host: `127.0.0.1:${port}`, "Content-Type": "application/json" } }, (res) => {
        let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => { try { ok({ status: res.statusCode, body: JSON.parse(s) }); } catch (e) { ko(e); } });
      });
      req.on("error", ko);
      req.end(body ? JSON.stringify(body) : undefined);
    });
    const pairs = (list) => list.map((i) => i.provider + " " + i.model);
    const nativeSpeech = process.platform === "win32" ? "windows" : process.platform === "darwin" ? "apple" : "chrome";
    const log = () => fs.readFileSync(path.join(data, "calls.log"), "utf8").trim().split(String.fromCharCode(10)).map((l) => l.trim());
    // Older settings: migrated, Gemini's default models.
    let x = await call("GET", "/api/ai");
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(pairs(x.body.chains.chat), ["gemini gemini-flash-latest", "gemini gemini-flash-lite-latest"]);
    assert.deepStrictEqual(pairs(x.body.chains.dictation), [nativeSpeech + " ", ...(nativeSpeech === "chrome" ? [] : ["chrome "]), "gemini gemini-flash-latest"]);
    assert.deepStrictEqual(x.body.chains.chat[0].state, { state: "ok", until: null, reason: "" });
    assert.strictEqual(x.body.providers.find((p) => p.id === "gemini").hasKey, true);
    assert.strictEqual(x.body.providers.find((p) => p.id === "groq").configured, false);
    assert.ok(x.body.compatible.chat.some((m) => m.provider === "gemini" && m.model === "gemini-flash-latest"));
    assert.ok(!x.body.compatible.chat.some((m) => m.provider === "groq"));       // no key yet
    assert.deepStrictEqual(x.body.compatible.dictation[0], { provider: "chrome", model: "", label: "Chrome" });

    // Adding Groq: key tested and saved, its models at the end of each list.
    x = await call("POST", "/api/ai/providers", { id: "groq", key: "gsk_fake_key_0000" });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.ok(!JSON.stringify(x.body).includes("gsk_fake_key_0000"));          // keys never go back to the page
    assert.deepStrictEqual(pairs(x.body.chains.chat), ["gemini gemini-flash-latest", "gemini gemini-flash-lite-latest", "groq openai/gpt-oss-120b", "groq openai/gpt-oss-20b"]);
    assert.deepStrictEqual(pairs(x.body.chains.transcription).slice(-2), ["groq whisper-large-v3-turbo", "groq whisper-large-v3"]);
    assert.deepStrictEqual(pairs(x.body.chains.dictation), [nativeSpeech + " ", ...(nativeSpeech === "chrome" ? [] : ["chrome "]), "gemini gemini-flash-latest", "groq whisper-large-v3-turbo"]);
    assert.ok(x.body.compatible.transcription.some((m) => m.provider === "groq" && m.model === "whisper-large-v3"));
    assert.ok(!x.body.compatible.chat.some((m) => /whisper/.test(m.model)));
    assert.ok(/GROQ_API_KEY=gsk_fake_key_0000/.test(fs.readFileSync(path.join(data, "MES_CLES.txt"), "utf8")));
    assert.strictEqual((await call("POST", "/api/ai/providers", { id: "nope" })).status, 400);

    // The dialog: both Gemini models out of quota, Groq answers; then Gemini is paused and not asked again.
    x = await call("POST", "/api/chat", { history: [{ role: "user", text: "salut" }] });
    assert.strictEqual(x.body.text, "Bonjour de Groq", JSON.stringify(x.body));
    assert.strictEqual(x.body.via, "Groq · openai/gpt-oss-120b");
    x = await call("POST", "/api/chat", { history: [{ role: "user", text: "encore" }] });
    assert.strictEqual(x.body.via, "Groq · openai/gpt-oss-120b");
    assert.deepStrictEqual(log(), ["gemini gemini-flash-latest", "gemini gemini-flash-lite-latest", "groq openai/gpt-oss-120b", "groq openai/gpt-oss-120b"]);
    x = await call("GET", "/api/ai");
    assert.strictEqual(x.body.chains.chat[0].state.state, "paused");
    assert.strictEqual(x.body.chains.chat[0].state.reason, "minute");
    assert.strictEqual(x.body.chains.chat[2].state.state, "ok");
    assert.ok(fs.existsSync(path.join(data, "etat-modeles.json")));
    assert.ok(!fs.existsSync(path.join(data, "compteurs.json")));

    // Summaries follow the chat list too.
    const m = (await call("POST", "/api/meeting/new", { title: "Point" })).body;
    await call("PUT", "/api/meeting/" + m.id, { notes: "Décider du budget" });
    x = await call("POST", "/api/meeting/" + m.id + "/summary", {});
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.strictEqual(x.body.summary, "Bonjour de Groq");
    assert.deepStrictEqual(log().slice(-1), ["groq openai/gpt-oss-120b"]);

    // Saving the lists: new order; an empty list is refused.
    x = await call("PUT", "/api/ai/chains", { dialogue: [{ provider: "groq", model: "openai/gpt-oss-120b" }, { provider: "gemini", model: "gemini-flash-latest" }] });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(pairs(x.body.chains.chat), ["groq openai/gpt-oss-120b", "gemini gemini-flash-latest"]);
    assert.strictEqual((await call("PUT", "/api/ai/chains", { dialogue: [] })).status, 400);
    let st = JSON.parse(fs.readFileSync(path.join(data, "reglages.json"), "utf8"));
    assert.deepStrictEqual(pairs(st.chains.chat), ["groq openai/gpt-oss-120b", "gemini gemini-flash-latest"]);
    assert.strictEqual(st.provider, "gemini");                               // the old fields are kept, not rewritten
    assert.strictEqual(st.chain, undefined);

    // The older routes still work on the lists.
    x = await call("GET", "/api/chain");
    assert.deepStrictEqual(x.body.chat.map((e) => [e.provider, e.models]), [["groq", ["openai/gpt-oss-120b"]], ["gemini", ["gemini-flash-latest"]]]);
    await call("PUT", "/api/settings", { provider: "gemini", model: "auto" });  // a provider picked elsewhere becomes the head
    x = await call("GET", "/api/ai");
    assert.deepStrictEqual(pairs(x.body.chains.chat), ["gemini gemini-flash-latest", "groq openai/gpt-oss-120b"]);
    x = await call("GET", "/api/engines");
    assert.strictEqual(x.body.dictation.engine, nativeSpeech);
    x = await call("PUT", "/api/engines", { dictation: { engine: "openai", baseUrl: "https://api.groq.com/openai/v1" } });
    assert.strictEqual(x.body.dictation.engine, "openai");
    assert.strictEqual(x.body.dictation.model, "whisper-large-v3-turbo");
    x = await call("GET", "/api/ai");
    assert.deepStrictEqual(pairs(x.body.chains.dictation), ["groq whisper-large-v3-turbo", nativeSpeech + " ", ...(nativeSpeech === "chrome" ? [] : ["chrome "]), "gemini gemini-flash-latest"]);

    // Removing Groq: key forgotten, its models out of every list.
    x = await call("DELETE", "/api/ai/providers/groq");
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    for (const u of ["chat", "transcription", "dictation"]) assert.ok(!x.body.chains[u].some((i) => i.provider === "groq"), u);
    assert.ok(!/GROQ_API_KEY/.test(fs.readFileSync(path.join(data, "MES_CLES.txt"), "utf8")));
    assert.ok(/GEMINI_API_KEY=/.test(fs.readFileSync(path.join(data, "MES_CLES.txt"), "utf8")));
    // The label is saved with the answer in the session.
    const id = "2026-12-04-120000-test";
    await call("PUT", "/api/sessions/" + id, { messages: [{ role: "user", text: "salut" }, { role: "assistant", text: "Bonjour", via: "Groq · m" }] });
    x = await call("GET", "/api/sessions/" + id);
    assert.strictEqual(x.body.messages[1].via, "Groq · m");
    assert.strictEqual(x.body.messages[0].via, undefined);
  } catch (e) {
    process.stderr.write(out + "\n");
    throw e;
  } finally {
    const exited = new Promise((ok) => srv.once("exit", ok));
    srv.kill();
    await exited;
  }
  try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {}   // Windows may still hold a file for a moment
  process.stdout.write("ok\n");
})().catch((e) => { process.stderr.write(String(e.stack) + "\n"); process.exit(1); });
