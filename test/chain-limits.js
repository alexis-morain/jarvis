// Plain node check of #304: the chat list ending with every model out of its limits gives "Modèle hors limite",
// each failed model is reported for the log, a question too long for a model goes to the next one (#494), and a text-only model refusing the image is asked again without it.
// Run: node test/chain-limits.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const chain = require("../chain");
const providers = require("../providers");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-limits-"));
const items = [{ provider: "gemini", model: "gemini-flash-latest" }, { provider: "groq", model: "openai/gpt-oss-120b" }, { provider: "custom", model: "glm-5.3", baseUrl: "https://api.example.com/v1" }];

(async () => {
  // every model fails on a quota, an overload or a timeout: the global message, not the last service's
  const answers = [{ status: 503, error: "Gemini surchargé" }, { status: 429, error: "Groq : limite atteinte" }, { status: 0, timedOut: true, error: "délai" }];
  const failed = [];
  let i = 0;
  let r = await chain.run(items, async () => answers[i++], { onFailure: (item, f, kind) => failed.push([item.provider, f.status, kind]) });
  assert.strictEqual(r.ok, undefined);
  assert.strictEqual(r.limited, true);
  assert.strictEqual(r.error, chain.OUT_OF_LIMITS);
  assert.strictEqual(r.error, "Modèle hors limite. Augmentez vos quotas ou ajoutez un nouveau modèle.");
  assert.deepStrictEqual(failed, [["gemini", 503, "overload"], ["groq", 429, "minute"], ["custom", 0, "overload"]]);

  // the models paused by those failures are skipped next time: still "out of limits"
  const states = chain.createStates(path.join(tmp, "states.json"));
  i = 0;
  await chain.run(items, async () => answers[i++], { states });
  let calls = 0;
  r = await chain.run(items, async () => { calls++; return { ok: true }; }, { states });
  assert.strictEqual(calls, 0);
  assert.strictEqual(r.paused, true);
  assert.strictEqual(r.error, chain.OUT_OF_LIMITS);

  // a refused key keeps its own message, even when the other models are out of their limits
  i = 0;
  const withKey = [{ status: 503, error: "surchargé" }, { status: 401, error: "Groq refuse la clé." }, { status: 429, error: "limite" }];
  r = await chain.run(items, async () => withKey[i++]);
  assert.strictEqual(r.limited, undefined);
  assert.strictEqual(r.error, "surchargé");

  // a non-switching error (400) stops the list with its own message
  r = await chain.run(items, async () => ({ status: 400, error: "requête invalide" }));
  assert.strictEqual(r.limited, undefined);
  assert.strictEqual(r.error, "requête invalide");

  // a question too long for a model (#494): the next one is tried, and the first is not paused
  const e = (message, code, type) => ({ error: { message, code, type } });
  const long = [
    ["gemini", 400, e("The input token count (1200345) exceeds the maximum number of tokens allowed (1048576).", 400)],
    ["groq", 413, e("Request too large for model `openai/gpt-oss-20b` on tokens per minute (TPM): Limit 8000, Requested 9500", "rate_limit_exceeded", "tokens")],
    ["groq", 400, e("Please reduce the length of the messages or completion.", "context_length_exceeded")],
    ["openai", 400, e("This model's maximum context length is 128000 tokens.", "context_length_exceeded")],
    ["openai", 429, e("Request too large for gpt-4.1 on tokens per min (TPM): Limit 30000, Requested 41000.", "rate_limit_exceeded", "tokens")],
    ["anthropic", 400, e("prompt is too long: 208310 tokens > 200000 maximum", undefined, "invalid_request_error")],
    ["mistral", 400, { object: "error", message: "Prompt contains 40000 tokens, too large for model with 32768 maximum context length" }],
    ["openrouter", 400, e("This endpoint's maximum context length is 8192 tokens. However, you requested about 9000 tokens", 400)],
    ["ollama", 400, e("the request exceeds the available context size, try increasing it", 400, "exceed_context_size_error")],
  ];
  for (const [provider, status, body] of long) assert.strictEqual(chain.classify({ provider, model: "m" }, { status, body }).kind, "toolong", provider + " " + status);
  assert.strictEqual(chain.classify({ provider: "openai", model: "m" }, { status: 429, body: e("Rate limit reached", "rate_limit_exceeded", "tokens") }).kind, "minute", "an ordinary quota still pauses");
  assert.strictEqual(chain.classify({ provider: "openai", model: "m" }, { status: 400, body: e("Invalid value for temperature") }).kind, "other");
  const st = chain.createStates(path.join(tmp, "long.json"));
  const big = { status: 413, error: "Groq : trop long", body: long[1][2] };
  r = await chain.run(items, async (item) => (item.provider === "custom" ? { ok: true, raw: "réponse" } : big), { states: st });
  assert.deepStrictEqual([r.ok, r.raw, r.item.provider], [true, "réponse", "custom"]);
  assert.ok(st.available(items[0]) && st.available(items[1]), "short questions still go to the first models");
  r = await chain.run(items, async () => big, { states: st });
  assert.deepStrictEqual([r.tooLong, r.limited, r.error], [true, undefined, chain.TOO_LONG]);
  i = 0;
  r = await chain.run(items, async () => [big, { status: 429 }, { status: 503 }][i++]);
  assert.strictEqual(r.error, chain.TOO_LONG, "the others out of their limits: a shorter question is what helps now");

  // transcription and dictation (switchAll) keep the service's message and their codes, only flagged
  i = 0;
  r = await chain.run(items, async () => ({ ...answers[i++], code: "x" }), { switchAll: true });
  assert.strictEqual(r.limited, true);
  assert.strictEqual(r.error, "Gemini surchargé");

  // a model asked again without the image that still fails moves on to the next one
  r = await chain.run(items.slice(1), async (item) => (item.provider === "groq" ? { status: 400, noImage: true, error: "encore 400" } : { ok: true, raw: "ok" }));
  assert.strictEqual(r.ok, true);
  assert.strictEqual(r.item.provider, "custom");

  // providers.chat: a text-only model refusing the image is asked again without it, with the window's text
  assert.strictEqual(providers.refusesImage({ status: 400, error: "Autre service : glm-5.3 is not a multimodal model" }), true);
  assert.strictEqual(providers.refusesImage({ status: 400, body: { error: { message: "image_url is not supported by this model" } } }), true);
  assert.strictEqual(providers.refusesImage({ status: 400, error: "max_tokens too large" }), false);
  assert.strictEqual(providers.refusesImage({ status: 429, error: "image quota" }), false);

  const realFetch = global.fetch;
  const sent = [];
  global.fetch = async (url, init) => {
    const body = JSON.parse(init.body);
    sent.push(body);
    const withImage = body.messages.some((m) => Array.isArray(m.content) && m.content.some((c) => c.type === "image_url"));
    if (withImage) return { status: 400, headers: new Map(), json: async () => ({ error: { message: "glm-5.3 is not a multimodal model" } }) };
    return { status: 200, headers: new Map(), json: async () => ({ choices: [{ message: { content: "Voici le mail corrigé." } }], usage: {} }) };
  };
  try {
    const history = [{ role: "user", text: "Corrige ce mail", files: [{ mime: "image/jpeg", data: "AAAA" }] }];
    const out = await providers.chat("custom", { baseUrl: "https://api.example.com/v1" }, "k", "glm-5.3", ["stable", "Texte complet de la fenêtre : Bonjour"], history);
    assert.strictEqual(out.status, 200);
    assert.strictEqual(out.text, "Voici le mail corrigé.");
    assert.strictEqual(out.noImage, true);
    assert.strictEqual(sent.length, 2);
    assert.strictEqual(sent[1].messages[1].content, "Corrige ce mail");
    assert.ok(/Texte complet de la fenêtre : Bonjour/.test(sent[1].messages[0].content));
    assert.ok(/ne lit pas les images/.test(sent[1].messages[0].content));
    assert.ok(history[0].files.length === 1, "the caller's history is left as it was");

    // without an image, a 400 is not asked again
    sent.length = 0;
    global.fetch = async (url, init) => { sent.push(JSON.parse(init.body)); return { status: 400, headers: new Map(), json: async () => ({ error: { message: "vision what?" } }) }; };
    const plain = await providers.chat("custom", { baseUrl: "https://api.example.com/v1" }, "k", "glm-5.3", "sys", [{ role: "user", text: "Salut" }]);
    assert.strictEqual(plain.status, 400);
    assert.strictEqual(sent.length, 1);
    assert.strictEqual(plain.noImage, undefined);
  } finally {
    global.fetch = realFetch;
  }

  fs.rmSync(tmp, { recursive: true, force: true });
  console.log("chain-limits: ok");
})().catch((e) => { console.error(e); process.exit(1); });
