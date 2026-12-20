// Plain node check of the model lists and model states (chain.js): migration of older settings, error classification,
// pause durations, first available model, and dictation and transcription moving on to the next model (stt.js).
// Run: node test/model-states.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const chain = require("../chain");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-states-"));
const MIN = 60000;

(async () => {
  // Migration: the old chains become one item per model; empty model lists take the defaults (or "automatic").
  let l = chain.listsOf({ provider: "openai", model: "gpt-x" });
  assert.deepStrictEqual(l.chat, [{ provider: "openai", model: "gpt-x" }]);
  assert.deepStrictEqual(l.transcription, [{ provider: "gemini", model: "gemini-flash-latest" }, { provider: "gemini", model: "gemini-flash-lite-latest" }]);
  const nativeSpeech = process.platform === "win32" ? "windows" : process.platform === "darwin" ? "apple" : "chrome";
  assert.deepStrictEqual(l.dictation, [{ provider: nativeSpeech, model: "" }, ...(nativeSpeech === "chrome" ? [] : [{ provider: "chrome", model: "" }]), { provider: "gemini", model: "gemini-flash-latest" }]);
  assert.deepStrictEqual(chain.listsOf({}).chat, [{ provider: "gemini", model: "gemini-flash-latest" }, { provider: "gemini", model: "gemini-flash-lite-latest" }]);
  l = chain.listsOf({
    chain: [{ provider: "groq", models: ["m1", "bad model"], cap: 50 }, { provider: "openai", models: [] }, { provider: "nope" }],
    transcriptionChain: [{ provider: "groq", models: [] }, { provider: "custom", baseUrl: "https://stt.example.com/v1/", models: ["w1"] }, { provider: "local", models: [] }],
    dictationEngine: "openai", dictationBaseUrl: "https://api.groq.com/openai/v1", dictationModel: "",
  });
  assert.deepStrictEqual(l.chat, [{ provider: "groq", model: "m1" }, { provider: "openai", model: "" }]);
  assert.deepStrictEqual(l.transcription, [
    { provider: "groq", model: "whisper-large-v3-turbo" }, { provider: "groq", model: "whisper-large-v3" },
    { provider: "custom", model: "w1", baseUrl: "https://stt.example.com/v1" }, { provider: "local", model: "" },
  ]);
  assert.deepStrictEqual(l.dictation, [{ provider: "groq", model: "whisper-large-v3-turbo" }]);
  assert.deepStrictEqual(chain.listsOf({ transcriptionEngine: "openai", transcriptionBaseUrl: "https://x.example/v1", transcriptionModel: "w2" }).transcription,
    [{ provider: "custom", model: "w2", baseUrl: "https://x.example/v1" }]);
  assert.deepStrictEqual(chain.listsOf({ dictationEngine: "local", transcriptionEngine: "local" }).dictation, [{ provider: "local", model: "" }]);
  // Saved lists win over the old fields; incompatible items are dropped.
  l = chain.listsOf({ provider: "openai", chains: { chat: [{ provider: "anthropic", model: "claude-x" }], transcription: [{ provider: "anthropic", model: "c" }, { provider: "chrome" }, { provider: "mistral", model: "voxtral-mini-latest" }] } });
  assert.deepStrictEqual(l.chat, [{ provider: "anthropic", model: "claude-x" }]);
  assert.deepStrictEqual(l.transcription, [{ provider: "mistral", model: "voxtral-mini-latest" }]);
  assert.strictEqual(l.dictation[0].provider, nativeSpeech);                  // not saved yet: migrated
  // A new provider's models go before the local ones.
  assert.deepStrictEqual(chain.withItems([{ provider: "gemini", model: "a" }, { provider: "local", model: "" }], [{ provider: "groq", model: "w" }, { provider: "gemini", model: "a" }]).map((i) => i.provider), ["gemini", "groq", "local"]);
  assert.deepStrictEqual(chain.toOldChain([{ provider: "groq", model: "a" }, { provider: "groq", model: "b" }, { provider: "gemini", model: "c" }]).map((e) => [e.provider, e.models]), [["groq", ["a", "b"]], ["gemini", ["c"]]]);

  // Reset values: Go durations (Groq, OpenAI), RFC 3339 (Anthropic), seconds.
  const now = Date.UTC(2026, 11, 5, 12, 0, 0);
  assert.strictEqual(chain.parseReset("2m59.56s", now), now + 179560);
  assert.strictEqual(chain.parseReset("7.66s", now), now + 7660);
  assert.strictEqual(chain.parseReset("6ms", now), now + 6);
  assert.strictEqual(chain.parseReset("1h0m0s", now), now + 3600000);
  assert.strictEqual(chain.parseReset("30", now), now + 30000);
  assert.strictEqual(chain.parseReset("2026-12-05T12:05:00Z", now), now + 5 * MIN);
  // Gemini's daily quotas: midnight Pacific (08:00 UTC in December).
  assert.strictEqual(chain.nextPacificMidnight(now), Date.UTC(2026, 11, 6, 8, 0, 0));
  assert.strictEqual(chain.nextPacificMidnight(Date.UTC(2026, 6, 1, 3, 0, 0)), Date.UTC(2026, 6, 1, 7, 0, 0)); // summer: 07:00 UTC, same day

  // Classification.
  const g = { provider: "gemini", model: "gemini-flash-latest" };
  const q = { provider: "groq", model: "whisper-large-v3-turbo" };
  const c = (item, r) => chain.classify(item, r, now);
  assert.deepStrictEqual(c(q, { status: 429, headers: { "retry-after": "12" } }), { kind: "minute", until: now + 12000 });
  assert.deepStrictEqual(c(q, { status: 429 }), { kind: "minute", until: now + MIN });
  assert.deepStrictEqual(c(q, { status: 429, headers: { "x-ratelimit-remaining-requests": "0", "x-ratelimit-reset-requests": "3h0m0s" } }), { kind: "day", until: now + 3 * 3600000 });
  // #363: a reset under half an hour is a per-minute window of a small model, not Groq's daily counter —
  // it must not pause the model for a day (it happened after ~50 transcription requests).
  assert.deepStrictEqual(c(q, { status: 429, headers: { "x-ratelimit-remaining-requests": "0", "x-ratelimit-reset-requests": "2m59.56s" } }), { kind: "minute", until: now + 179560 });
  assert.deepStrictEqual(c(q, { status: 429, headers: { "x-ratelimit-remaining-requests": "0", "x-ratelimit-reset-requests": "10m0s" } }), { kind: "minute", until: now + 600000 });
  const perDay = { error: { code: 429, status: "RESOURCE_EXHAUSTED", message: "Quota exceeded", details: [
    { "@type": "type.googleapis.com/google.rpc.QuotaFailure", violations: [{ quotaMetric: "generativelanguage.googleapis.com/generate_content_free_tier_requests", quotaId: "GenerateRequestsPerDayPerProjectPerModel-FreeTier" }] },
    { "@type": "type.googleapis.com/google.rpc.RetryInfo", retryDelay: "37s" }] } };
  assert.deepStrictEqual(c(g, { status: 429, body: perDay }), { kind: "day", until: Date.UTC(2026, 11, 6, 8, 0, 0) });
  const perMinute = JSON.parse(JSON.stringify(perDay));
  perMinute.error.details[0].violations[0].quotaId = "GenerateRequestsPerMinutePerProjectPerModel-FreeTier";
  assert.deepStrictEqual(c(g, { status: 429, body: perMinute }), { kind: "minute", until: now + 37000 });
  assert.strictEqual(c(g, { status: 400, body: { error: { message: "API key not valid. Please pass a valid API key." } } }).kind, "key");
  assert.strictEqual(c(q, { status: 401 }).kind, "key");
  assert.strictEqual(c(q, { status: 404 }).kind, "model");
  assert.strictEqual(c(q, { status: 503 }).kind, "overload");
  assert.strictEqual(c(q, { status: 0, timedOut: true }).kind, "overload");
  assert.strictEqual(c(q, { status: 400 }).kind, "other");
  assert.strictEqual(c(q, { status: 0, missing: true }).kind, "missing");
  assert.deepStrictEqual(c({ provider: "openrouter", model: "x:free" }, { status: 429, headers: { "x-ratelimit-reset": String(now + 90000) } }), { kind: "minute", until: now + 90000 });

  // Pauses: overload doubles from 2 min up to 30 min and resets on success; "0 left" pauses before the error.
  let t = now;
  const st = chain.createStates(path.join(tmp, "etat.json"), () => t);
  const item = { provider: "groq", model: "m" };
  const until = () => Date.parse(st.get(item).until) - t;
  for (const expected of [2, 4, 8, 16, 30, 30]) { st.failure(item, { kind: "overload" }); assert.strictEqual(until(), expected * MIN); }
  st.success(item, {});
  st.failure(item, { kind: "overload" });
  assert.strictEqual(until(), 2 * MIN);
  t += 2 * MIN + 1;
  assert.strictEqual(st.available(item), true);                               // the pause is over
  st.success(item, { "x-ratelimit-remaining-tokens": "0", "x-ratelimit-reset-tokens": "7.66s" });
  assert.deepStrictEqual(st.get(item), { state: "paused", until: new Date(t + 7660).toISOString(), reason: "limit" });
  st.success(item, { "anthropic-ratelimit-requests-remaining": "0", "anthropic-ratelimit-requests-reset": new Date(t + 5 * MIN).toISOString() });
  assert.strictEqual(until(), 5 * MIN);
  // Kept on disk.
  assert.strictEqual(chain.createStates(path.join(tmp, "etat.json"), () => t).get(item).reason, "limit");
  // A refused key blocks until the key changes; an unknown model until the lists are saved.
  st.failure(item, { kind: "key" }, "print-a");
  assert.deepStrictEqual(st.get(item, "print-a"), { state: "blocked", until: null, reason: "key" });
  assert.strictEqual(st.available(item, "print-b"), true);
  st.failure(item, { kind: "model" });
  assert.strictEqual(st.available(item), false);
  st.clearModels();
  assert.strictEqual(st.available(item), true);
  // Local engines are never paused for a quota or an overload.
  const loc = { provider: "local", model: "" };
  st.failure(loc, { kind: "minute", until: t + MIN });
  st.failure(loc, { kind: "overload" });
  st.failure({ provider: "custom", model: "w", baseUrl: "http://127.0.0.1:8080/v1" }, { kind: "overload" });
  assert.strictEqual(st.available(loc), true);
  assert.strictEqual(st.available({ provider: "custom", model: "w", baseUrl: "http://127.0.0.1:8080/v1" }), true);

  // run(): the first available model answers; paused models are skipped without a request.
  t = now;
  const rs = chain.createStates(null, () => t);
  const items = [{ provider: "gemini", model: "a" }, { provider: "gemini", model: "b" }, { provider: "groq", model: "c" }];
  const answers = { a: { status: 429 }, b: { status: 503 }, c: { ok: true, text: "c" } };
  const seen = [];
  const attempt = async (i) => { seen.push(i.model); return answers[i.model]; };
  let r = await chain.run(items, attempt, { states: rs, now: () => t });
  assert.strictEqual(r.item.model, "c");
  assert.deepStrictEqual(seen, ["a", "b", "c"]);
  seen.length = 0;
  r = await chain.run(items, attempt, { states: rs, now: () => t });
  assert.deepStrictEqual(seen, ["c"]);                                           // a and b paused
  t += MIN + 1;
  answers.a = { ok: true, text: "a" };
  seen.length = 0;
  r = await chain.run(items, attempt, { states: rs, now: () => t });
  assert.deepStrictEqual(seen, ["a"]);                                           // a's minute is over, back first
  // A bad request stops the chat list, but not the audio lists.
  answers.a = { status: 400, error: "bad" };
  r = await chain.run(items, attempt, { states: rs, now: () => t });
  assert.strictEqual(r.error, "bad");
  r = await chain.run(items, attempt, { states: rs, now: () => t, switchAll: true });
  assert.strictEqual(r.item.model, "c");
  // Everything paused: no request at all, and the earliest end of pause.
  const all = chain.createStates(null, () => t);
  all.failure(items[0], { kind: "minute", until: t + 5 * MIN });
  all.failure(items[1], { kind: "minute", until: t + 3 * MIN });
  all.failure(items[2], { kind: "day", until: t + 60 * MIN });
  seen.length = 0;
  r = await chain.run(items, attempt, { states: all, now: () => t });
  assert.deepStrictEqual(seen, []);
  assert.strictEqual(r.paused, true);
  assert.strictEqual(r.until, new Date(t + 3 * MIN).toISOString());
  assert.strictEqual((await chain.run([], attempt)).empty, true);
  // A missing key moves on, and a real error further down is reported first.
  r = await chain.run([{ provider: "groq", model: "x" }, { provider: "openai", model: "y" }],
    async (i) => (i.provider === "groq" ? { status: 0, missing: true, error: "no key" } : { status: 429, error: "quota" }));
  assert.strictEqual(r.error, "quota");

  // Dictation in stt.js: Chrome is left to the page; Gemini too slow, Groq answers, and Gemini is skipped while paused.
  const stt = require("../stt");
  const calls = [];
  let geminiDelay = true;
  global.fetch = async (url, opts) => {
    url = String(url);
    calls.push(/generativelanguage/.test(url) ? "gemini" : "groq");
    if (/generativelanguage/.test(url)) {
      if (geminiDelay) return new Promise((ok, ko) => opts.signal.addEventListener("abort", () => ko(Object.assign(new Error("timeout"), { name: "TimeoutError" }))));
      return { status: 200, headers: new Map(), json: async () => ({ candidates: [{ content: { parts: [{ text: "salut gemini" }] } }] }) };
    }
    return { status: 200, headers: new Map([["x-ratelimit-remaining-requests", "100"]]), text: async () => JSON.stringify({ text: "salut groq" }) };
  };
  console.error = () => {};
  console.log = () => {};
  const ss = chain.createStates(null);
  stt.configure({
    states: ss,
    getSettings: () => ({ language: "fr", chains: { dictation: [{ provider: "chrome", model: "" }, { provider: "gemini", model: "gemini-flash-lite-latest" }, { provider: "groq", model: "whisper-large-v3-turbo" }] } }),
    getKeys: () => ({ GEMINI_API_KEY: "g", GROQ_API_KEY: "q" }),
  });
  assert.strictEqual(stt._test.clipTimeout(1000), 8050);
  // Shorter than the real limit, so the test runs fast.
  const realTimeout = AbortSignal.timeout;
  const alive = setInterval(() => {}, 1000); // AbortSignal.timeout's timer does not keep node running
  AbortSignal.timeout = () => realTimeout(50);
  r = await stt.transcribeClip(Buffer.from("x"));
  AbortSignal.timeout = realTimeout;
  clearInterval(alive);
  assert.deepStrictEqual(r, { text: "salut groq", via: "Groq · whisper-large-v3-turbo" });
  assert.deepStrictEqual(calls, ["gemini", "groq"]);
  assert.strictEqual(ss.get({ provider: "gemini", model: "gemini-flash-lite-latest" }).reason, "overload");
  calls.length = 0;
  geminiDelay = false;
  r = await stt.transcribeClip(Buffer.from("x"));
  assert.deepStrictEqual(calls, ["groq"]);
  // Only Chrome in the list: the server has nothing to try.
  stt.configure({ getSettings: () => ({ chains: { dictation: [{ provider: "chrome", model: "" }] } }) });
  assert.strictEqual((await stt.transcribeClip(Buffer.from("x"))).code, "noClipEngine");

  // Meeting transcription: Gemini out of its daily quota, Groq's whisper answers with the privacy badge's host.
  calls.length = 0;
  global.fetch = async (url) => {
    url = String(url);
    calls.push(/generativelanguage/.test(url) ? "gemini" : "groq");
    if (/generativelanguage/.test(url)) return { status: 429, headers: new Map(), json: async () => perDay };
    return { status: 200, headers: new Map(), text: async () => JSON.stringify({ text: "bonjour", segments: [{ start: 0, end: 2, text: "bonjour" }] }) };
  };
  const ts = chain.createStates(null);
  stt.configure({
    states: ts,
    getSettings: () => ({ language: "fr", chains: { transcription: [{ provider: "gemini", model: "gemini-flash-latest" }, { provider: "groq", model: "whisper-large-v3-turbo" }] } }),
    getKeys: () => ({ GEMINI_API_KEY: "g", GROQ_API_KEY: "q" }),
  });
  r = await stt.transcribeChunk(Buffer.from("x"), { track: "mic", duration: 10 });
  assert.strictEqual(r.segments[0].text, "bonjour");
  assert.deepStrictEqual(r.used, { engine: "openai", host: "api.groq.com" });
  assert.strictEqual(ts.get({ provider: "gemini", model: "gemini-flash-latest" }).reason, "day");
  calls.length = 0;
  await stt.transcribeChunk(Buffer.from("x"), { track: "mic", duration: 10 });
  assert.deepStrictEqual(calls, ["groq"]);
  // Groq without a key and Gemini paused: the chunk waits, with the missing-key message.
  stt.configure({ getKeys: () => ({ GEMINI_API_KEY: "g" }) });
  r = await stt.transcribeChunk(Buffer.from("x"), { track: "mic" });
  assert.strictEqual(r.retry, true);
  assert.strictEqual(r.code, "noKey");
  // Everything paused: the audio stays on disk.
  ts.failure({ provider: "groq", model: "whisper-large-v3-turbo" }, { kind: "minute", until: Date.now() + MIN });
  r = await stt.transcribeChunk(Buffer.from("x"), { track: "mic" });
  assert.strictEqual(r.code, "allPaused");

  try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {}
  process.stdout.write("ok\n");
})().catch((e) => { process.stderr.write(String(e.stack) + "\n"); process.exit(1); });
