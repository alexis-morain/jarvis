// Plain node check of #304: the chat list ending with every model out of its limits gives "Modèle hors limite",
// each failed model is reported for the log, and a text-only model refusing the image is asked again without it.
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
