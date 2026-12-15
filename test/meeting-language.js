// Plain node check of #412: a meeting chunk is no longer sent with the interface's language (Whisper forced to "fr"
// translated an English meeting): "auto" by default, the meeting's dominant language for a quiet chunk, a manual choice as is.
// Run: node test/meeting-language.js
const assert = require("assert");
const stt = require("../stt");
const transcribe = require("../transcribe");

(async () => {
  // ---- what the Whisper-style services receive ----
  const sent = [];
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (url, opts) => {
    sent.push({ url, language: opts.body.get("language") });
    return { status: 200, headers: { get: () => null }, text: async () => JSON.stringify({ language: "english", segments: [{ start: 0, end: 2, text: "Hello everyone" }] }) };
  };
  const wav = Buffer.alloc(64);
  const call = async (o) => { sent.length = 0; const r = await stt._test.openaiTranscribe(wav, { baseUrl: "http://127.0.0.1:9/v1", model: "m", ...o }); assert.ok(r.data); return sent[0].language; };
  assert.strictEqual(await call({ language: "auto", local: true }), "auto", "whisper-server detects the language (its default is English)");
  assert.strictEqual(await call({ language: "auto", local: false, baseUrl: "https://api.groq.com/openai/v1" }), null, "online: no language field = detection");
  assert.strictEqual(await call({ language: "en", local: false, baseUrl: "https://api.groq.com/openai/v1" }), "en", "a manual choice is sent");
  assert.strictEqual(await call({ local: true }), "auto", "no language never means English on whisper-server");
  globalThis.fetch = realFetch;
  assert.strictEqual(stt.langCode("english"), "en");
  assert.strictEqual(stt.langCode("fr"), "fr");
  assert.strictEqual(stt.langCode("klingon"), "");
  // Gemini: no "mostly in French" hint when the meeting's language is left to detection
  const g = (language) => stt._test.geminiPrompt({ language, attendees: [], hasMic: true, hasPc: false });
  assert.ok(!/le plus souvent/.test(g("auto")) && /langue où elle est dite/.test(g("auto")));
  assert.ok(/le plus souvent en anglais/i.test(g("en")));

  // ---- the language chosen for each chunk ----
  let setting = "auto";
  transcribe.init({ meetings: { read: () => null, write: () => {}, list: () => [], dirOf: () => "." }, dataDir: require("os").tmpdir(), getMeetingLanguage: () => setting, getLanguage: () => "fr" });
  const { chunkLanguage, dominantLanguage } = transcribe._test;
  const loud = { micPeak: 0.4, sysPeak: 0, duration: 30 }, quiet = { micPeak: 0.013, sysPeak: 0, duration: 30 };
  const fresh = { chunks: [] };
  const english = { chunks: [{ lang: "en" }, { lang: "en" }, { lang: "fr" }, {}] };
  assert.strictEqual(chunkLanguage(fresh, loud), "auto", "never the interface's language");
  assert.strictEqual(chunkLanguage(fresh, quiet), "auto", "no dominant language yet: detection");
  assert.strictEqual(dominantLanguage(english), "en");
  assert.strictEqual(chunkLanguage(english, loud), "auto", "a clear chunk is still detected (a meeting may switch language)");
  assert.strictEqual(chunkLanguage(english, quiet), "en", "a quiet chunk gets the meeting's dominant language");
  assert.strictEqual(chunkLanguage(english, { micPeak: 0.5, duration: 4 }), "en", "so does a very short one");
  assert.strictEqual(dominantLanguage({ chunks: [{ lang: "en" }, { lang: "fr" }] }), "", "no clear majority, no guess");
  setting = "de";
  assert.strictEqual(chunkLanguage(english, quiet), "de", "a manual choice wins");
  console.log("meeting-language: ok");
})().catch((e) => { console.error(e); process.exit(1); });
