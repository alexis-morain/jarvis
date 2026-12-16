// Plain node check of ollama.js against a fake Ollama: context size (#515), a long meeting read in parts (summary.js),
// the models of this computer (#516) and the signature check before its installer runs (#517).
// Run: node test/ollama.js
const assert = require("assert");
const fs = require("fs");
const http = require("http");
const os = require("os");
const path = require("path");
const ollama = require("../ollama");
const providers = require("../providers");
const summary = require("../summary");

(async () => {
  const asked = [];
  let models = [{ name: "petit:3b", size: 2e9, details: { parameter_size: "3B" } }], mem = 0, pullLines = [], reply = null, hang = false;
  const srv = http.createServer((req, res) => {
    let body = "";
    req.on("data", (c) => { body += c; });
    req.on("end", () => {
      const b = body ? JSON.parse(body) : {}, json = (d, s = 200) => { res.statusCode = s; res.end(JSON.stringify(d)); };
      if (req.url === "/api/version") return json({ version: "0.40.0" });
      if (req.url === "/api/tags") return json({ models });
      if (req.url === "/api/show") return json({ model_info: { "general.architecture": "x", "x.context_length": b.model === "petit:3b" ? 8192 : 40960, "x.block_count": 1, "x.embedding_length": 64, "x.attention.head_count": 4, "x.attention.head_count_kv": 4 } });
      if (req.url === "/api/chat") {
        asked.push(b);
        if (mem && b.options.num_ctx > mem) return json({ error: "model requires more system memory (9 GiB) than is available" }, 500);
        return json({ message: { content: reply ? reply(b) : "<think>hm</think>salut" }, prompt_eval_count: 10, eval_count: 2 });
      }
      if (req.url === "/api/pull") { for (const l of pullLines) res.write(JSON.stringify(l) + "\n"); if (!hang) res.end(); return; }
      if (req.url === "/api/delete") { models = models.filter((m) => m.name !== b.model); return json({}); }
      json({}, 404);
    });
  });
  await new Promise((r) => srv.listen(0, "127.0.0.1", r));
  const root = `http://127.0.0.1:${srv.address().port}`, base = root + "/v1", settings = { baseUrl: base };
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-ollama-"));
  const say = (model, text, opts) => providers.chat("ollama", settings, "", model, "Tu es Jarvis.", Array.isArray(text) ? text : [{ role: "user", text }], opts);
  const last = () => asked[asked.length - 1];

  // Ollama's own API, with a size that holds the question and its answer
  let r = await say("grand", "coucou");
  assert.deepStrictEqual([r.text, r.usage.prompt, last().options.num_ctx >= 4096, last().stream], ["salut", 10, true, false]);
  r = await say("grand", "mot ".repeat(15000));   // about 20 000 tokens
  assert.strictEqual(r.error, undefined);
  assert.ok(last().options.num_ctx >= 20000 + 4096 && last().options.num_ctx <= 40960, "num_ctx " + last().options.num_ctx);
  assert.ok(!r.cut);
  const big = last().options.num_ctx;
  await say("grand", "coucou");
  assert.strictEqual(last().options.num_ctx, big, "a short question does not reload the model");

  // too long: a conversation loses its oldest messages and says so; a task refuses instead
  const talk = [{ role: "user", text: "DEBUT " + "mot ".repeat(6000) }, { role: "assistant", text: "oui" }, { role: "user", text: "ma question" }];
  r = await say("petit:3b", talk);
  assert.strictEqual(r.cut, true);
  assert.ok(last().options.num_ctx <= 8192 && !JSON.stringify(last()).includes("DEBUT") && JSON.stringify(last()).includes("ma question"));
  r = await say("petit:3b", "A" + "mot ".repeat(9000) + "Z", { strict: true });
  assert.ok(r.tooLong && r.room > 3000 && r.room < 8192);
  assert.strictEqual(require("../chain").tooLong(r), true);
  // an image goes along
  await say("grand", [{ role: "user", text: "regarde", image: "QUJD" }]);
  assert.deepStrictEqual(last().messages[1].images, ["QUJD"]);

  // not enough memory for this size: half of it, and the size is remembered
  ollama._test.sizes.clear();
  mem = 16384;
  r = await say("grand", "mot ".repeat(8000), { maxTokens: 12000 });
  assert.strictEqual(r.text, "salut");
  assert.ok(last().options.num_ctx <= 16384);
  mem = 0;

  // a one-hour meeting on a small model: every part is read, the first words included
  const meeting = { title: "Budget", startedAt: "2026-12-01T09:00:00Z", notes: "- budget voté", transcript: Array.from({ length: 900 }, (_, i) => ({ at: new Date(Date.UTC(2026, 11, 1, 9, 0, i * 4)).toISOString(), speaker: i % 2 ? "Moi" : "Interlocuteur 1", text: `phrase${i} ` + "nous parlons du projet en détail ".repeat(2) })) };
  const seen = new Set();
  reply = (b) => { const t = b.messages.map((m) => m.content).join("\n"), found = t.match(/phrase\d+/g) || []; found.forEach((x) => seen.add(x)); return /Voici la partie/.test(t) ? "- noté " + found[0] : "SYNTHESE " + (t.match(/- noté phrase\d+/g) || []).length; };
  const ask = (text) => providers.chat("ollama", settings, "", "petit:3b", "Tu rédiges.", [{ role: "user", text }], { strict: true, maxTokens: 12000 });
  r = await summary._test.inParts(meeting, summary.TEMPLATES.reunion, 4096, ask);
  assert.ok(!r.error, r.error);
  assert.strictEqual(seen.size, 900, "the whole meeting was read");
  assert.ok(/^SYNTHESE ([2-9]|\d\d)/.test(r.text), r.text);
  assert.strictEqual(r.cut, false);
  assert.ok(last().messages[1].content.includes("noté phrase0") && last().messages[1].content.includes("budget voté"));
  // a model that never shortens anything: both ends stay, and the user is told
  r = await summary._test.inParts(meeting, summary.TEMPLATES.reunion, 4096, async (text) => ({ text: /Voici la partie/.test(text) ? text.slice(text.indexOf('"""')) : "fin" }));
  assert.deepStrictEqual([r.text, r.cut], ["fin", true]);
  for (const p of summary._test.partsOf("x".repeat(20000) + "\ncourt", 500)) assert.ok(ollama.tokens(p) <= 500);

  // names: Ollama's library, a Hugging Face page or file; nothing else
  for (const [a, b] of [["ministral-3:3b", "ministral-3:3b"], ["ollama run gemma3:1b", "gemma3:1b"], ["https://ollama.com/library/mistral:7b", "mistral:7b"],
    ["https://huggingface.co/OpenLLM-France/Lucie-7B-Instruct-v1.1-gguf", "hf.co/OpenLLM-France/Lucie-7B-Instruct-v1.1-gguf"],
    ["https://huggingface.co/a/b-GGUF/blob/main/b-Q4_K_M.gguf", "hf.co/a/b-GGUF:b-Q4_K_M.gguf"], ["hf.co/a/b:Q4_K_M", "hf.co/a/b:Q4_K_M"],
    ["https://huggingface.co/a/b/blob/main/README.md", ""], ["https://huggingface.co/datasets/x", ""], ["https://evil.example/x/y", ""], ["../x", ""], ["", ""]]) {
    assert.strictEqual(ollama.modelName(a), b, a);
  }

  // download with its progress, then in the lists; a name Ollama refuses says so; delete
  const done = [];
  ollama.init({ dataDir: tmp, root, onPulled: (n) => done.push(n) });
  pullLines = [{ status: "pulling manifest" }, { status: "pulling a", digest: "a", total: 300, completed: 100 }, { status: "pulling b", digest: "b", total: 100, completed: 100 }];
  hang = true;
  await ollama.pull("gemma3:1b");
  for (let i = 0; i < 50 && !(await ollama.state()).pulls[0].percent; i++) await new Promise((x) => setTimeout(x, 20));
  let st = await ollama.state();
  assert.deepStrictEqual([st.running, st.pulls[0].name, st.pulls[0].percent, st.models[0].sizeMb], [true, "gemma3:1b", 50, 2000]);
  ollama.cancelPull("gemma3:1b");
  assert.deepStrictEqual([(await ollama.state()).pulls.length, done], [0, []]);
  hang = false;
  pullLines = [...pullLines, { status: "success" }];
  await ollama.pull("gemma3:1b");
  await (ollama._test.pulls.get("gemma3:1b") || {}).done;
  assert.deepStrictEqual([done, (await ollama.state()).pulls.length], [["gemma3:1b"], 0]);
  pullLines = [{ error: "pull model manifest: file does not exist" }];
  await ollama.pull("nexiste-pas");
  await ollama._test.pulls.get("nexiste-pas").done;
  assert.ok(/ne trouve pas/.test((await ollama.state()).pulls[0].error));
  assert.ok((await ollama.pull("pas un nom")).error);
  assert.deepStrictEqual(await ollama.remove("petit:3b"), { ok: true });
  assert.strictEqual((await ollama.state()).models.length, 0);

  // Ollama's installer: run only when its signature is valid and Ollama's
  const ok = "Valid\r\nCN=Ollama Inc., O=Ollama Inc., L=Toronto, S=Ontario, C=CA, SERIALNUMBER=2713355\r\n";
  assert.strictEqual(ollama._test.signedByOllama(ok), true);
  for (const bad of ["NotSigned\r\n", ok.replace("Valid", "HashMismatch"), "Valid\r\nCN=Ollama Inc., O=Someone Else, C=US", 'Valid\r\nCN=x, O="Not Ollama Inc."', ""]) assert.strictEqual(ollama._test.signedByOllama(bad), false, bad);
  assert.ok(/ollama\.com/.test((() => { ollama.init({ platform: "linux" }); return ollama.install().error; })()));
  const files = http.createServer((q, s) => { s.setHeader("Content-Length", 5); s.end("hello"); });
  await new Promise((x) => files.listen(0, "127.0.0.1", x));
  ollama.init({ platform: "win32", setupUrl: `http://127.0.0.1:${files.address().port}/` });
  const ran = [];
  await ollama.install({ check: async () => false, run: async () => ran.push(1) }).done;
  assert.deepStrictEqual(ran, [], "an unsigned file is never opened");
  st = await ollama.state();
  assert.ok(/pas signé/.test(st.setup.error));
  await ollama.install({ check: async (f) => fs.readFileSync(f, "utf8") === "hello", run: async () => ran.push(1) }).done;
  st = await ollama.state();
  assert.deepStrictEqual([ran, st.setup.step, st.setup.error], [[1], "", ""]);
  assert.deepStrictEqual(fs.readdirSync(tmp), [], "the installer is deleted");

  files.close(); srv.close(); srv.closeAllConnections(); files.closeAllConnections();
  fs.rmSync(tmp, { recursive: true, force: true });
  console.log("ollama: ok");
})().catch((e) => { console.error(e); process.exit(1); });
