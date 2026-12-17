// The abonnement providers (#565): Jarvis asks the CLI already connected (claude, codex) headless.
// Fake CLIs are put on a temp PATH: they read stdin and answer like the real ones (JSON for claude -p,
// JSONL events for codex exec). No network, no real CLI needed.
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const providers = require("./../providers");
const chain = require("./../chain");

// ---------- the registry ----------
assert.strictEqual(providers.PROVIDERS["claude-sub"].command, "claude");
assert.strictEqual(providers.PROVIDERS["openai-sub"].command, "codex");
assert.strictEqual(providers.PROVIDERS["claude-sub"].keyOptional, true);
assert.ok(chain.compatible("chat", "claude-sub"), "chat usage");
assert.ok(!chain.compatible("dictation", "claude-sub"), "no dictation: a CLI does not transcribe");
assert.strictEqual(chain.labelOf({ provider: "claude-sub", model: "opus" }), "Claude · opus");
assert.strictEqual(chain.labelOf({ provider: "openai-sub", model: "" }), "ChatGPT");
assert.deepStrictEqual(chain.CHAT_DEFAULTS["claude-sub"], ["opus", "sonnet"]);
// the saved items: opus/sonnet for Claude, the CLI's default model (empty) for Codex
assert.deepStrictEqual(
  chain.normalizeList("dialogue", chain.CHAT_DEFAULTS["openai-sub"].map((m) => ({ provider: "openai-sub", model: m }))),
  [{ provider: "openai-sub", model: "" }]);
assert.deepStrictEqual(
  chain.normalizeList("dialogue", chain.CHAT_DEFAULTS["claude-sub"].map((m) => ({ provider: "claude-sub", model: m }))),
  [{ provider: "claude-sub", model: "opus" }, { provider: "claude-sub", model: "sonnet" }]);
// the listModels of a CLI is its fixed list, no fetch (checked below, in the async part)

// #574: claude-sub launches a light Claude Code (no settings, no MCP, Read only)
const claudeArgs = providers.CLI_SPEC["claude-sub"].args("opus");
assert.ok(claudeArgs.includes("--setting-sources") && claudeArgs.includes("") && claudeArgs.includes("--strict-mcp-config")
  && claudeArgs.includes("--tools") && claudeArgs.includes("Read"), "the light flags are in the command line");

// ---------- the maquette's menu groups and the recap's zones (public/ai-setup.js) ----------
const aiSetup = fs.readFileSync("public/ai-setup.js", "utf8");
const groups = eval("(" + /const MENU_GROUPS = (\[[\s\S]*?\]);/.exec(aiSetup)[1] + ")");
assert.deepStrictEqual(groups.map((g) => g.title), ["Tu as un abonnement ?", "Tu as une clé API ?", "Sur ton ordinateur et tes services"]);
assert.deepStrictEqual(groups[0].ids, ["claude-sub", "openai-sub"]);
assert.ok(groups[1].ids.includes("gemini") && groups[1].ids.includes("openrouter"), "the key list is whole");
assert.ok(groups[2].ids.includes("ollama") && groups[2].ids.includes("custom"), "the local list is whole");
// the recap "Où vont tes données": the requests go through the provider's infra, like its API
assert.ok(/"claude-sub": \{[^}]*zone: "anthropic"/.test(aiSetup), "claude-sub has its zone");
assert.ok(/"openai-sub": \{[^}]*zone: "openai"/.test(aiSetup), "openai-sub has its zone");

// ---------- fake CLIs on a temp PATH ----------
(async () => {
assert.deepStrictEqual((await providers.listModels("claude-sub", {}, "")).map((m) => m.id), ["opus", "sonnet"]);
assert.deepStrictEqual(await providers.listModels("openai-sub", {}, ""), []);


const BIN = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-test-cli-"));
const EXT = process.platform === "win32" ? ".cmd" : "";
// claude: reads stdin, answers like `claude -p --output-format json` (a JSON object with result)
fs.writeFileSync(path.join(BIN, "claude.js"), `
const fs = require("fs");
let input = "";
process.stdin.on("data", (d) => input += d);
process.stdin.on("end", () => {
  const fail = process.env.FAKE_CLI_FAIL;
  if (fail === "quota") { console.error("Usage limit reached"); process.exit(1); }
  if (fail === "json") { process.stdout.write(JSON.stringify({ type: "result", result: "You've hit your limit", is_error: true })); return; }
  if (fail === "exit") { process.stdout.write(JSON.stringify({ type: "result", result: "à moitié", is_error: false })); process.exitCode = 1; return; }
  if (process.env.ANTHROPIC_API_KEY) { console.error("billed to the API"); process.exit(5); }
  if (fail === "login") { console.error("Please log in"); process.exit(1); }
  if (!process.argv.includes("--output-format")) process.exit(3);
  // #574: the light launch — no settings (the empty value must survive the command line), no MCP, Read only
  const ssi = process.argv.indexOf("--setting-sources");
  if (ssi < 0 || process.argv[ssi + 1] !== "" || !process.argv.includes("--strict-mcp-config") || !process.argv.includes("--tools") || !process.argv.includes("Read")) process.exit(6);
  const joint = input.includes("Pièce jointe") ? /joint-[0-9]+\\.[a-z]+/.exec(input) : null;
  let seen = "";
  if (joint) seen = fs.statSync(joint[0]) && " lu";
  process.stdout.write(JSON.stringify({ type: "result", result: "réponse du CLI" + (joint ? " (pièce jointe" + seen + ")" : ""), is_error: false }));
});
`);
// codex: answers like `codex exec --json` (JSONL events, the last agent_message wins)
fs.writeFileSync(path.join(BIN, "codex.js"), `
let input = "";
process.stdin.on("data", (d) => input += d);
process.stdin.on("end", () => {
  if (!process.argv.includes("--json")) { console.log("pas le bon mode"); process.exit(4); }
  if (process.env.FAKE_CLI_FAIL === "json") { process.stdout.write(JSON.stringify({ type: "turn.failed", error: { message: "usage limit" } }) + "\\n"); return; }
  process.stdout.write(JSON.stringify({ type: "item.started", item: { type: "reasoning" } }) + "\\n");
  process.stdout.write(JSON.stringify({ type: "item.completed", item: { type: "agent_message", text: "réponse codex" } }) + "\\n");
});
`);
for (const name of ["claude", "codex"]) {
  fs.writeFileSync(path.join(BIN, name + EXT), process.platform === "win32"
    ? `@node "%~dp0${name}.js" %*\r\n`
    : `#!/bin/sh\nexec node "${path.join(BIN, name)}.js" "$@"\n`, { mode: 0o755 });
}
const env = { ...process.env, PATH: BIN + path.delimiter + (process.env.PATH || "") };

assert.ok(providers.cliDetected("claude-sub", process.platform, env), "claude found on PATH");
assert.ok(providers.cliDetected("openai-sub", process.platform, env), "codex found on PATH");
assert.ok(!providers.cliDetected("claude-sub", process.platform, { ...env, PATH: os.tmpdir() }), "absent CLI not detected");

// ---------- a chat through the fake claude ----------
const r = await providers.chat("claude-sub", {}, "", "opus", "Tu réponds en français.", [{ role: "user", text: "bonjour" }], { env });
assert.strictEqual(r.status, 200, r.error);
assert.strictEqual(r.text, "réponse du CLI");

// a joint (screen, PDF) is written to a throw-away folder and given to the CLI by path
const img = Buffer.from("png").toString("base64");
const r2 = await providers.chat("claude-sub", {}, "", "", "sys", [{ role: "user", text: "vois ça", image: img }], { env });
assert.strictEqual(r2.status, 200, r2.error);
assert.strictEqual(r2.text, "réponse du CLI (pièce jointe lu)");

// ---------- the errors that matter to an abonnement (#41) ----------
const q = await providers.chat("claude-sub", {}, "", "opus", "", [{ role: "user", text: "coucou" }], { env: { ...env, FAKE_CLI_FAIL: "quota" } });
assert.strictEqual(q.status, 0);
assert.ok(/limite d'utilisation/.test(q.error), "quota read from the CLI's stderr: " + q.error);
const l = await providers.chat("claude-sub", {}, "", "opus", "", [{ role: "user", text: "coucou" }], { env: { ...env, FAKE_CLI_FAIL: "login" } });
assert.strictEqual(l.status, 0);
assert.ok(/n'est pas connecté/.test(l.error), "not connected read too: " + l.error);

// the CLI may report the failure in its JSON, on stdout: never shown as an answer
for (const id of ["claude-sub", "openai-sub"]) {
  const j = await providers.chat(id, {}, "", "", "", [{ role: "user", text: "coucou" }], { env: { ...env, FAKE_CLI_FAIL: "json" } });
  assert.strictEqual(j.status, 0, id);
  assert.ok(/limite d'utilisation/.test(j.error), id + ": quota read from the JSON: " + j.error);
}
const x = await providers.chat("claude-sub", {}, "", "", "", [{ role: "user", text: "coucou" }], { env: { ...env, FAKE_CLI_FAIL: "exit" } });
assert.strictEqual(x.status, 0, "a failed exit is not an answer");
// an API key of the environment never reaches the CLI: it would be billed instead of the subscription
const k = await providers.chat("claude-sub", {}, "", "", "", [{ role: "user", text: "coucou" }], { env: { ...env, ANTHROPIC_API_KEY: "x" } });
assert.strictEqual(k.status, 200, k.error);

// ---------- found is not added (the guide's banner would never show), and every text is translated ----------
assert.ok(/p\.kind === "cli" \? chain\.LISTS\.some/.test(fs.readFileSync("server.js", "utf8")), "a CLI is added once its models are in a list");
const en = fs.readFileSync("public/i18n.js", "utf8");
for (const s of [...groups.map((g) => g.title), groups[0].note, "Claude (abonnement)", "ChatGPT (abonnement)", providers.cliMissing("claude-sub"), providers.cliMissing("openai-sub"), q.error, l.error,
  "Sur ton ordinateur, Jarvis a trouvé Claude Code.", "Sur ton ordinateur, Jarvis a trouvé Codex."]) assert.ok(en.includes(JSON.stringify(s) + ":"), "translated: " + s);

// ---------- codex: the JSONL answer ----------
const c = await providers.chat("openai-sub", {}, "", "", "", [{ role: "user", text: "salut" }], { env });
assert.strictEqual(c.status, 200);
assert.strictEqual(c.text, "réponse codex");

// no shell metacharacter ever reaches the command line: a model that is not a clean word is dropped
assert.ok(providers.CLI_ARG_RE.test("opus") && providers.CLI_ARG_RE.test("gpt-5.1-codex"), "the real model names pass");
for (const bad of ["a b", "a;rm", "a\nb", 'a"b']) assert.ok(!providers.CLI_ARG_RE.test(bad), "dropped: " + bad);
const sp = providers.cliSpawnSpec("claude", providers.CLI_SPEC["claude-sub"].args('a"b'), process.platform, env);
if (sp.args) assert.ok(!JSON.stringify(sp.args).includes('a"b') && !JSON.stringify(sp.args).includes("a b"), "the bad model never joins the line");
fs.rmSync(BIN, { recursive: true, force: true });
console.log("ok cli-providers");
})().catch((e) => { console.error(e); process.exit(1); });
