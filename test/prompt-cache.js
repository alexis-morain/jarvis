// Plain node check of the prompt cache (#199) in providers.js, with a fake fetch: Claude gets the stable start of the
// system prompt as a cached block and the variable end apart; OpenAI-compatible services get one system message;
// the token counts (sent, cached) come back for the log.
// Run: node test/prompt-cache.js
const assert = require("assert");
const providers = require("../providers");

(async () => {
  let sent = null;
  global.fetch = async (url, opts) => {
    sent = { url: String(url), body: JSON.parse(opts.body) };
    const claude = /anthropic/.test(url);
    const body = claude
      ? { content: [{ type: "text", text: "ok" }], usage: { input_tokens: 50, cache_read_input_tokens: 900, cache_creation_input_tokens: 0 } }
      : { choices: [{ message: { content: "ok" } }], usage: { prompt_tokens: 950, prompt_tokens_details: { cached_tokens: 768 } } };
    return { status: 200, ok: true, headers: new Map(), json: async () => body };
  };
  const history = [{ role: "user", text: "salut" }];

  let r = await providers.chat("anthropic", {}, "k", "claude-haiku-4-5", ["STABLE", "VARIABLE"], history);
  assert.strictEqual(r.text, "ok");
  assert.deepStrictEqual(sent.body.system, [
    { type: "text", text: "STABLE", cache_control: { type: "ephemeral" } },
    { type: "text", text: "VARIABLE", cache_control: { type: "ephemeral" } },
  ]);
  assert.deepStrictEqual(r.usage, { prompt: 950, cached: 900, out: 0 });
  // #491: the history is cached up to the message before the last question, which carries what changes
  const long = [{ role: "user", text: "a" }, { role: "assistant", text: "b" }, { role: "user", text: "c" }];
  await providers.chat("anthropic", {}, "k", "claude-haiku-4-5", ["STABLE", ""], long);
  assert.deepStrictEqual(sent.body.messages.map((m) => m.content), ["a", [{ type: "text", text: "b", cache_control: { type: "ephemeral" } }], "c"]);
  // an empty variable part is not sent (the API refuses empty text blocks)
  await providers.chat("anthropic", {}, "k", "claude-haiku-4-5", ["STABLE", ""], history);
  assert.strictEqual(sent.body.system.length, 1);
  // a plain string (summaries, dictation) is sent as before
  await providers.chat("anthropic", {}, "k", "claude-haiku-4-5", "Résume.", history);
  assert.strictEqual(sent.body.system, "Résume.");

  r = await providers.chat("groq", {}, "k", "openai/gpt-oss-120b", ["STABLE", "VARIABLE"], history);
  assert.deepStrictEqual(sent.body.messages[0], { role: "system", content: "STABLEVARIABLE" });
  assert.deepStrictEqual(r.usage, { prompt: 950, cached: 768, out: 0 });
  console.log("prompt-cache: ok");
})().catch((e) => { console.error(e); process.exit(1); });
