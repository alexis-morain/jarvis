// Speech-to-text engines shared by meeting transcription, dictation and the setup screens.
// Every engine returns the same shapes, so meetings.js and the summaries never depend on the engine.
const fs = require("fs");
const path = require("path");
const { languageName } = require("./languages");
const nativeSpeech = require("./native-speech");
const chain = require("./chain");
const { rateHeaders } = require("./providers");
const dictionary = require("./dictionary-store");
const liveStt = require("./stt-live");

const GEMINI_API = chain.GEMINI_BASE;
const TRANSCRIPTION_ENGINES = ["gemini", "openai", "local"];
const DICTATION_ENGINES = ["chrome", "windows", "apple", "gemini", "openai", "local"];

// states: the model states of chain.js; without them, no model is ever paused.
let cfg = { dataDir: __dirname, getSettings: () => ({}), getKeys: () => ({}), states: null };
function configure(opts) { cfg = { ...cfg, ...opts }; }

const ctx = (o = {}) => ({ settings: o.settings || cfg.getSettings(), keys: o.keys || cfg.getKeys(), language: o.language || (o.settings || cfg.getSettings()).language || "fr" });
const toBuffer = (x) => (Buffer.isBuffer(x) ? x : x && fs.existsSync(x) ? fs.readFileSync(x) : null);
const listOf = (usage, settings) => (settings.chains && Array.isArray(settings.chains[usage]) ? settings.chains[usage] : chain.listsOf(settings)[usage]);

// Every message the page may show: fixed French sentences, translated by the page (public/i18n*.js).
// The technical detail (status, exception) goes to the server log only.
const MSG = {
  noGeminiKey: "Il manque la clé Gemini : ajoute-la dans les réglages.",
  geminiQuota: "Limite gratuite de Gemini atteinte : la transcription reprendra toute seule.",
  geminiDown: "Gemini ne répond pas pour le moment. Vérifie ta connexion Internet.",
  noUrl: "Adresse du service de transcription manquante : complète-la dans les réglages.",
  down: "Le service de transcription ne répond pas pour le moment. Vérifie ta connexion Internet.",
  badKey: "Le service de transcription refuse la clé. Vérifie-la dans les réglages.",
  quota: "Le service de transcription a atteint sa limite, ou ton crédit est épuisé. Réessaie plus tard.",
  refused: "Le service de transcription a refusé l'audio. Vérifie l'adresse et le modèle dans les réglages.",
  unreadable: "Le service de transcription a renvoyé une réponse illisible. Réessaie dans un instant.",
  localDown: "La transcription sur ce PC ne répond pas pour le moment. Réessaie dans un instant.",
  localMissing: "La transcription sur ce PC n'est pas encore installée : ouvre les réglages pour l'installer.",
  localStart: "La transcription sur ce PC n'a pas pu démarrer. Essaie un modèle plus léger dans les réglages.",
  installNetwork: "Installation impossible : vérifie ta connexion Internet, puis réessaie.",
  installCorrupt: "Installation impossible : le fichier téléchargé est abîmé. Réessaie.",
  installFailed: "Installation impossible. Réessaie, ou choisis un autre moteur de transcription.",
  installMac: "Sur Mac, installe d'abord le programme whisper-cpp avec Homebrew (commande : brew install whisper-cpp), puis réessaie.",
  installUnsupported: "La transcription sur ce PC n'est pas disponible pour ce type d'ordinateur.",
  unknownModel: "Modèle inconnu.",
  installBusy: "Un téléchargement est en cours : attends qu'il se termine.",
  removeFailed: "Impossible de supprimer ce modèle. Réessaie dans un instant.",
  allPaused: "Toutes les IA de transcription sont en pause pour le moment : la transcription reprendra toute seule.",
  noKey: "Il manque la clé du service de transcription : ajoute-la dans les réglages.",
  noModel: "Aucune IA n'est choisie pour la transcription : ajoute-en une dans les réglages.",
  noClipEngine: "Aucune IA n'est choisie pour la dictée sur le serveur : ajoute-en une dans les réglages.",
  tooSlow: "La dictée a mis trop de temps à répondre. Réessaie dans un instant.",
};
// info: { status, headers, body, timedOut } of the failed request, read by chain.js to pause the model.
function fail(code, detail, info = {}) {
  if (detail) console.error("[Jarvis] Transcription (" + code + ") :", detail);
  return { retry: true, error: MSG[code], code, ...info };
}
const clipError = (r) => ({ error: r.error, code: r.code });

const SCHEMA = {
  type: "OBJECT",
  properties: {
    segments: {
      type: "ARRAY",
      items: {
        type: "OBJECT",
        properties: {
          track: { type: "STRING", enum: ["micro", "pc"] },
          speaker: { type: "STRING" },
          start: { type: "NUMBER" },
          end: { type: "NUMBER" },
          text: { type: "STRING" },
        },
        required: ["track", "start", "text"],
      },
    },
  },
  required: ["segments"],
};

// Transcribing needs no reasoning, and unbounded thinking made each chunk slow enough for the queue to fall behind.
// Each model gets its lowest accepted setting: Gemini 3 Flash-Lite takes "minimal", Flash only "low",
// 2.5 Flash takes a zero budget. A model that refuses a setting (400) is asked the next one, down to none,
// and the setting that went through is remembered for the next chunks.
const THINKING_LEVELS = [{ thinkingLevel: "minimal" }, { thinkingLevel: "low" }, null];
function thinkingSteps(model) {
  if (/^gemini-(1\.|2\.0)/.test(model)) return [null]; // no thinking at all
  if (/^gemini-2\.5-flash/.test(model)) return [{ thinkingBudget: 0 }, null];
  if (/^gemini-2\.5-pro/.test(model)) return [{ thinkingBudget: 128 }, null]; // cannot be turned off
  return THINKING_LEVELS;
}
const thinkingStep = new Map(); // model -> index in thinkingSteps(model)
const refusesThinking = (status, err) =>
  status === 400 && !/API key/i.test(err.message || "") && (/thinking/i.test(err.message || "") || err.status === "INVALID_ARGUMENT");

// One Gemini model: the list in chain.js decides which one comes next.
async function callGemini(apiKey, model, parts, generationConfig, timeout = 120000) {
  if (!apiKey) return fail("noGeminiKey");
  const steps = thinkingSteps(model);
  const first = Math.min(thinkingStep.get(model) || 0, steps.length - 1);
  const started = Date.now();
  let res, data, step = first;
  try {
    for (;;) {
      const thinkingConfig = steps[step];
      res = await fetch(`${GEMINI_API}/models/${model}:generateContent`, {
        signal: AbortSignal.timeout(Math.max(3000, timeout - (Date.now() - started))),
        method: "POST",
        headers: { "Content-Type": "application/json", "x-goog-api-key": apiKey },
        body: JSON.stringify({ contents: [{ role: "user", parts }], generationConfig: thinkingConfig ? { ...generationConfig, thinkingConfig } : generationConfig }),
      });
      data = await res.json().catch(() => ({}));
      if (thinkingConfig && step < steps.length - 1 && refusesThinking(res.status, data.error || {})) { step++; continue; }
      break;
    }
  } catch (e) {
    return fail("geminiDown", `${model} ${e.name} ${e.message}`, { status: 0, timedOut: e.name === "TimeoutError" });
  }
  // Only blame the setting when the request went through without it (a 400 can come from the audio too).
  if (step !== first && res.status !== 400) {
    thinkingStep.set(model, step);
    console.log(`[Jarvis] Transcription : ${model} refuse ce niveau de réflexion, envoyé avec ${JSON.stringify(steps[step] || "aucun")}`);
  }
  if (res.status === 200) return { text: (data.candidates?.[0]?.content?.parts || []).filter((p) => !p.thought).map((p) => p.text || "").join(""), headers: rateHeaders(res) };
  const msg = (data.error && data.error.message) || "";
  const info = { status: res.status, headers: rateHeaders(res), body: data };
  if (res.status === 429) return fail("geminiQuota", `${model} 429 ${msg}`, info);
  if (res.status === 404 || res.status >= 500) return fail("geminiDown", `${model} ${res.status} ${msg}`, info);
  return fail(res.status === 400 && /API key/i.test(msg) || res.status === 403 ? "badKey" : "refused", `Gemini ${model} ${res.status} ${msg}`, info);
}

function geminiPrompt({ language, attendees = [], hasMic, hasPc, words }) {
  const who = attendees.map((a) => (typeof a === "string" ? a : a.name || a.email)).filter(Boolean);
  return [
    // #412: "auto" = no expected language, the meeting may be in any of them
    language === "auto"
      ? "Tu transcris un extrait d'une réunion. Transcris chaque phrase dans la langue où elle est dite."
      : `Tu transcris un extrait d'une réunion (le plus souvent en ${languageName(language || "fr")} ; transcris chaque phrase dans la langue où elle est dite).`,
    hasMic && hasPc
      ? "Tu reçois deux pistes audio du même extrait, synchronisées : la piste 1 « micro » est le micro de l'utilisateur (c'est lui, « Moi ») ; la piste 2 « pc » est le son de son ordinateur (les autres participants de la visio)."
      : hasMic
        ? "Tu reçois une seule piste audio : « micro », le micro de l'utilisateur (« Moi »). Le son de l'ordinateur était muet."
        : "Tu reçois une seule piste audio : « pc », le son de l'ordinateur de l'utilisateur (les autres participants). Son micro était muet.",
    "Transcris fidèlement, mot à mot, en ponctuant correctement. N'invente rien, ne résume pas, ne traduis pas.",
    "Découpe en phrases ou groupes de phrases (un segment toutes les 5 à 20 secondes environ), avec start et end en secondes depuis le début de l'extrait.",
    "track = la piste où la parole est enregistrée. Le micro capte parfois aussi le haut-parleur : si une même phrase s'entend sur les deux pistes, garde-la une seule fois, dans la piste où elle est la plus nette (en général « pc » pour les autres).",
    "speaker : pour la piste micro, mets « Moi ». Pour la piste pc, distingue les voix : « Interlocuteur 1 », « Interlocuteur 2 »… (garde le même numéro pour une même voix)" +
      (who.length ? `. Participants prévus : ${who.join(", ")} ; utilise un prénom seulement si la personne est clairement identifiable (elle se présente ou on l'appelle par son nom).` : "."),
    "Ignore les silences, bruits, musiques. S'il n'y a aucune parole, renvoie une liste vide.",
    dictionary.wordsHint(words),
  ].filter(Boolean).join("\n");
}

const geminiModel = (item) => item.model || chain.STT_DEFAULTS.gemini[0];

// Gemini hears both tracks in one call, which lets it drop the echo of the speakers in the mic.
async function geminiChunk(tracks, { language, attendees, keys, model }) {
  const mic = tracks.mic && tracks.mic.toString("base64");
  const pc = tracks.pc && tracks.pc.toString("base64");
  const parts = [{ text: geminiPrompt({ language, attendees, hasMic: !!mic, hasPc: !!pc }) }];
  if (mic) parts.push({ text: "Piste « micro » :" }, { inlineData: { mimeType: "audio/wav", data: mic } });
  if (pc) parts.push({ text: "Piste « pc » :" }, { inlineData: { mimeType: "audio/wav", data: pc } });
  const r = await callGemini(keys.GEMINI_API_KEY, model, parts,
    { temperature: 0, maxOutputTokens: 16384, responseMimeType: "application/json", responseSchema: SCHEMA });
  if (r.retry) return r;
  try {
    const segs = JSON.parse(r.text).segments || [];
    return { headers: r.headers, segments: segs.map((s) => ({ track: s.track === "micro" ? "mic" : "pc", speaker: s.speaker, start_time: +s.start || 0, end_time: +s.end || +s.start || 0, text: s.text })) };
  } catch (_) { return fail("unreadable", "Gemini: " + String(r.text).slice(0, 200)); }
}

async function geminiClip(buf, { mime, language, keys, model, timeout }) {
  const prompt = `Transcris mot à mot ce que dit la personne (le plus souvent en ${languageName(language || "fr")}), avec la ponctuation. Renvoie seulement le texte, sans commentaire. S'il n'y a aucune parole, renvoie un texte vide. ${dictionary.wordsHint()}`.trim();
  return callGemini(keys.GEMINI_API_KEY, model,
    [{ text: prompt }, { inlineData: { mimeType: mime || "audio/webm", data: buf.toString("base64") } }], { temperature: 0, maxOutputTokens: 4096 }, timeout);
}

// OpenAI-compatible /audio/transcriptions: OpenAI, Groq, Mistral Voxtral, Scaleway, and the local whisper-server.

const EXT = { "audio/wav": "wav", "audio/x-wav": "wav", "audio/webm": "webm", "audio/ogg": "ogg", "audio/mpeg": "mp3", "audio/mp4": "m4a", "audio/flac": "flac" };

async function openaiTranscribe(buf, { baseUrl, model, apiKey, mime = "audio/wav", language, local: isLocal = false, verbose = true, timeout = 180000 }) {
  const base = String(baseUrl || "").replace(/\/+$/, "");
  if (!base) return fail("noUrl");
  const form = new FormData();
  const type = String(mime).split(";")[0];
  form.append("file", new Blob([buf], { type }), "audio." + (EXT[type] || "wav"));
  form.append("model", model || "whisper-1");
  // #412: forcing a language makes Whisper translate a quiet or noisy chunk spoken in another one. "auto" lets it
  // detect the language: whisper-server needs the word (its own default is English), online services the field left out.
  if (language === "auto") { if (isLocal) form.append("language", "auto"); }
  else if (language) form.append("language", String(language).slice(0, 2));
  else if (isLocal) form.append("language", "auto");
  form.append("temperature", "0");
  // Whisper-style models take the vocabulary as a prompt.
  const hint = dictionary.wordsHint();
  if (hint) form.append("prompt", hint);
  if (verbose) { form.append("response_format", "verbose_json"); form.append("timestamp_granularities[]", "segment"); }
  const started = Date.now();
  let res, data;
  try {
    res = await fetch(`${base}/audio/transcriptions`, { method: "POST", body: form, headers: apiKey ? { Authorization: "Bearer " + apiKey } : {}, signal: AbortSignal.timeout(timeout) });
    const raw = await res.text();
    try { data = JSON.parse(raw); } catch (_) { data = { text: raw }; }
  } catch (e) {
    return fail(isLocal ? "localDown" : "down", `${base} ${e.name} ${e.message}`, { status: 0, timedOut: e.name === "TimeoutError" });
  }
  const headers = rateHeaders(res);
  if (res.status === 200) return { data, headers };
  const msg = (data && data.error && (data.error.message || data.error)) || "";
  // Some services (gpt-4o-transcribe, Voxtral) refuse verbose_json: plain text still works.
  if (verbose && res.status === 400 && /response_format|verbose|timestamp/i.test(String(msg)))
    return openaiTranscribe(buf, { baseUrl, model, apiKey, mime, language, local: isLocal, verbose: false, timeout: Math.max(3000, timeout - (Date.now() - started)) });
  const info = { status: res.status, headers, body: data };
  if (res.status === 401 || res.status === 403) return fail("badKey", `${base} ${res.status} ${msg}`, info);
  if (res.status === 429) return fail("quota", `${base} ${res.status} ${msg}`, info);
  return fail(res.status >= 500 ? (isLocal ? "localDown" : "down") : "refused", `${base} ${res.status} ${typeof msg === "string" ? msg : JSON.stringify(msg)}`, info);
}

// The language Whisper detected, as a 2-letter code: OpenAI and Groq answer "english", whisper-server "en".
const LANG_NAMES = { english: "en", french: "fr", spanish: "es", german: "de", italian: "it", portuguese: "pt", russian: "ru", chinese: "zh", japanese: "ja", hindi: "hi", bengali: "bn", arabic: "ar", dutch: "nl", polish: "pl", turkish: "tr", ukrainian: "uk", korean: "ko", catalan: "ca", swedish: "sv" };
function langCode(v) {
  const t = String(v || "").trim().toLowerCase();
  if (/^[a-z]{2}$/.test(t)) return t;
  return LANG_NAMES[t] || "";
}

function segmentsFrom(data, duration) {
  const list = Array.isArray(data.segments) && data.segments.length ? data.segments : String(data.text || "").trim() ? [{ start: 0, end: duration || 0, text: data.text }] : [];
  return list.map((s) => ({ start_time: +s.start || 0, end_time: +s.end || +s.start || 0, text: String(s.text || "").trim() })).filter((s) => s.text && !isHallucination(s.text));
}

// Whisper invents these on silence or music.
const HALLUCINATIONS = /^(\[.*\]|\(.*\)|\*.*\*$|♪+|sous-titr|merci d'avoir regardé|merci d'avoir suivi|n'oubliez pas de (vous )?abonner|abonnez-vous|thanks for watching|thank you for watching|please subscribe|like and subscribe|subtitles by|amara\.org|untertitel)/i;
// A short phrase said again and again ("merci. merci. merci.") is a loop on silence or noise, not speech (#225).
const REPEATED = /^(.{1,40}?)(?:[\s.,;:!?…-]+\1){2,}[\s.,;:!?…-]*$/i;
const isHallucination = (t) => {
  t = t.trim();
  // no letter or digit at all (dots, dashes, music signs): nothing was said
  return HALLUCINATIONS.test(t) || REPEATED.test(t) || !/[\p{L}\p{N}]/u.test(t);
};

const words = (t) => String(t).toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^a-z0-9 ]/g, " ").split(/\s+/).filter((w) => w.length > 2);
// The mic hears the speakers too: drop a "Moi" segment that repeats what the PC track says at the same time.
function dropEcho(mic, pc) {
  return mic.filter((m) => {
    const mw = words(m.text);
    if (!mw.length) return false;
    return !pc.some((p) => {
      if (p.end_time < m.start_time - 2 || p.start_time > m.end_time + 2) return false;
      const pw = new Set(words(p.text));
      return mw.filter((w) => pw.has(w)).length / mw.length >= 0.6;
    });
  });
}

// Seconds of audio in a WAV buffer (its header's byte rate), 0 for anything else: counted against Groq's audio limits (#365).
function wavSeconds(buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 44 || buf.toString("ascii", 0, 4) !== "RIFF" || buf.toString("ascii", 8, 12) !== "WAVE") return 0;
  const byteRate = buf.readUInt32LE(28);
  return byteRate > 0 ? Math.round(((buf.length - 44) / byteRate) * 10) / 10 : 0;
}

// One request per track: both are counted, with their seconds of audio (#365).
async function perTrack(tracks, run) {
  const out = {};
  let headers, requests = 0, audioSeconds = 0, language = "";
  for (const track of ["mic", "pc"]) {
    if (!tracks[track]) continue;
    const r = await run(tracks[track], track);
    requests++;
    audioSeconds += wavSeconds(tracks[track]);
    if (r.retry) return { ...r, requests, audioSeconds };
    out[track] = r.segments;
    headers = r.headers;
    if (!language && r.language && r.segments.length) language = r.language;
  }
  const pc = (out.pc || []).map((s) => ({ ...s, track: "pc", speaker: "Les autres" }));
  const mic = dropEcho(out.mic || [], pc).map((s) => ({ ...s, track: "mic", speaker: "Moi" }));
  return { headers, requests, audioSeconds, language, segments: mic.concat(pc).sort((a, b) => a.start_time - b.start_time) };
}


function normaliseTracks(input, track) {
  if (Buffer.isBuffer(input) || typeof input === "string") return { [track === "pc" ? "pc" : "mic"]: toBuffer(input) };
  return { mic: toBuffer(input && input.mic), pc: toBuffer(input && input.pc) };
}

// Failures that need the user (no key, no address, engine not installed) are marked missing:
// the next model is tried without hiding the error of the ones that really failed.
const MISSING = new Set(["noGeminiKey", "noUrl", "noKey", "localMissing"]);
const asStep = (r) => ({ ...r, missing: MISSING.has(r.code) });
const isLocalUrl = (u) => /^http:\/\/(127\.0\.0\.1|localhost|\[::1\])/.test(u);

// The address and key of an online model, or a failure when one is missing.
function online(usage, item, settings, keys) {
  const baseUrl = chain.baseOf(item);
  if (!baseUrl) return { fail: asStep(fail("noUrl")) };
  const apiKey = chain.keyFor(usage, item, keys, settings);
  if (!apiKey && !isLocalUrl(baseUrl)) return { fail: asStep(fail("noKey")) };
  return { baseUrl, apiKey, model: item.model || (chain.STT_DEFAULTS[item.provider] || [])[0] || "" };
}

// One model of the transcription list.
async function chunkWith(item, tracks, { settings, keys, language, opts }) {
  if (item.provider === "gemini") {
    const r = await geminiChunk(tracks, { language, attendees: opts.attendees, keys, model: geminiModel(item) });
    return r.retry ? asStep(r) : { ok: true, segments: r.segments, headers: r.headers };
  }
  let run;
  if (item.provider === "local") {
    const ready = await local.ensureRunning();
    if (ready.error) return asStep({ retry: true, error: ready.error, code: ready.code });
    run = (buf) => openaiTranscribe(buf, { baseUrl: ready.baseUrl, language, local: true });
  } else {
    const o = online("transcription", item, settings, keys);
    if (o.fail) return o.fail;
    run = (buf) => openaiTranscribe(buf, { baseUrl: o.baseUrl, model: o.model, apiKey: o.apiKey, language, local: isLocalUrl(o.baseUrl) });
  }
  const r = await perTrack(tracks, async (buf) => {
    const x = await run(buf);
    return x.retry ? x : { segments: segmentsFrom(x.data, opts.duration), headers: x.headers, language: langCode(x.data && x.data.language) };
  });
  return r.retry ? asStep(r) : { ok: true, segments: r.segments, headers: r.headers, requests: r.requests, audioSeconds: r.audioSeconds, language: r.language };
}

function usedBy(item) {
  if (item.provider === "gemini" || item.provider === "local") return { engine: item.provider, host: "" };
  return { engine: "openai", host: chain.hostOf(item) };
}

const keyPrint = (usage, settings, keys) => (item) => chain.fingerprint(chain.keyFor(usage, item, keys, settings));

// input: a WAV (path or Buffer) with { track }, or { mic, pc } for both tracks of the same chunk.
// The transcription list is walked in order, skipping paused models: any failure moves on to the next model.
// opts.onFailure(item, r, kind): each model that failed and was left behind (transcription.log, #363).
// Returns { segments: [{ track, speaker, start_time, end_time, text }], used: { engine, host }, via } with times from the start of the chunk,
// or { retry: true, error } when no model could do it: the caller keeps the audio and tries again later.
async function transcribeChunk(input, opts = {}) {
  const { settings, keys, language } = ctx(opts);
  const tracks = normaliseTracks(input, opts.track);
  if (!tracks.mic && !tracks.pc) return { segments: [] };
  const r = await chain.run(listOf("transcription", settings), (item) => chunkWith(item, tracks, { settings, keys, language, opts }),
    { states: cfg.states, keyPrint: keyPrint("transcription", settings, keys), switchAll: true, ...(opts.onFailure ? { onFailure: opts.onFailure } : {}) });
  if (r.ok) return { segments: r.segments, used: usedBy(r.item), via: chain.labelOf(r.item), language: r.language || "" };
  if (r.empty) return fail("noModel");
  if (r.paused) return fail("allPaused");
  return { retry: true, error: r.error, code: r.code };
}

// A dictation clip is short: a model slower than this moves on to the next one (and is paused like an overload).
const clipTimeout = (bytes) => Math.min(30000, 8000 + Math.round(bytes / 20));

async function clipWith(item, buf, { settings, keys, language, mime, timeout }) {
  let r;
  if (item.provider === "gemini") r = await geminiClip(buf, { mime, language, keys, model: geminiModel(item), timeout });
  else if (item.provider === "local") {
    const ready = await local.ensureRunning();
    if (ready.error) return asStep({ retry: true, error: ready.error, code: ready.code });
    r = await openaiTranscribe(buf, { baseUrl: ready.baseUrl, mime, language, local: true, verbose: false, timeout });
  } else {
    const o = online("dictation", item, settings, keys);
    if (o.fail) return o.fail;
    r = await openaiTranscribe(buf, { baseUrl: o.baseUrl, model: o.model, apiKey: o.apiKey, mime, language, local: isLocalUrl(o.baseUrl), verbose: false, timeout });
  }
  if (r.retry) return asStep(r.timedOut ? { ...r, error: MSG.tooSlow, code: "tooSlow" } : r);
  return { ok: true, text: String((r.data ? r.data.text : r.text) || "").trim(), headers: r.headers, audioSeconds: item.provider === "gemini" ? 0 : wavSeconds(buf) };
}

// A short clip for dictation, sent by the page when Chrome's recognition is not first or failed.
// The dictation list is walked in order, Chrome's recognition left out. Returns { text, via } or { error, code }.
async function transcribeClip(buf, opts = {}) {
  const { settings, keys, language } = ctx(opts);
  if (!buf || !buf.length) return { text: "" };
  const mime = opts.mime || "audio/webm";
  const items = listOf("dictation", settings).filter((i) => i.provider !== "chrome");
  const r = await chain.run(items, (item) => clipWith(item, buf, { settings, keys, language, mime, timeout: clipTimeout(buf.length) }),
    { states: cfg.states, keyPrint: keyPrint("dictation", settings, keys), switchAll: true });
  if (r.ok) return { text: r.text, via: chain.labelOf(r.item) };
  if (r.empty) return clipError(fail("noClipEngine"));
  if (r.paused) return { error: MSG.allPaused, code: "allPaused" };
  return { error: r.error, code: r.code };
}

// The head of the transcription list, for notes transcribed before "used" was recorded.
function currentEngine(settings = cfg.getSettings()) {
  return chain.engineOf(listOf("transcription", settings)[0]).engine || "gemini";
}

// Where meeting audio goes when it leaves this PC, kept on each note for its privacy badge.
function transcriptionHost(settings = cfg.getSettings()) {
  const head = listOf("transcription", settings)[0];
  return head && currentEngine(settings) === "openai" ? chain.hostOf(head) : "";
}

// Whether one model of the list can be used now (key present, engine installed).
function usable(usage, item, settings, keys) {
  if (item.provider === "chrome") return true;
  if (item.provider === "windows" || item.provider === "apple") return nativeSpeech.ready(item.provider);
  if (item.provider === "local") return local.status().installed;
  if (item.provider === "gemini") return Boolean(keys.GEMINI_API_KEY);
  const base = chain.baseOf(item);
  return Boolean(base && (chain.keyFor(usage, item, keys, settings) || isLocalUrl(base)));
}
function isReady(kind, settings = cfg.getSettings(), keys = cfg.getKeys()) {
  return listOf(kind, settings).some((i) => usable(kind, i, settings, keys));
}

// True live transcription (#159) goes to Gemini's Live API only. Offered when Gemini heads the meeting list and has
// a key, so meeting audio never goes to a service the user did not put first for meetings.
function liveReady(settings = cfg.getSettings(), keys = cfg.getKeys()) {
  const head = listOf("transcription", settings)[0];
  return liveStt.available() && Boolean(keys.GEMINI_API_KEY) && !!head && head.provider === "gemini";
}
// handlers: onText, onInterim, onState, onEnd (see stt-live.js). The dictionary words bias the recognition.
function openLive(handlers = {}) {
  const settings = cfg.getSettings();
  return liveStt.createStream({ apiKey: cfg.getKeys().GEMINI_API_KEY, language: (settings.meetingLanguage && settings.meetingLanguage !== "auto" ? settings.meetingLanguage : settings.language) || "fr", words: dictionary.read().words, ...handlers });
}

// Local engine: whisper.cpp's whisper-server, downloaded on first use and run on 127.0.0.1 only.

// whisper.cpp builds, checked against these SHA-256 before use. Windows and Linux use the official ones;
// whisper.cpp publishes none for macOS, so .github/workflows/whisper-macos.yml builds them into Jarvis's "whisper-<version>" release.
// A build with an empty sum is not offered yet: the Mac then falls back to Homebrew's whisper-cpp.
// v1.9.2 is the latest official release that ships Windows and Linux builds; to update, change the version and every sum.
const WHISPER = {
  version: "v1.9.2",
  official: (f) => `https://github.com/ggml-org/whisper.cpp/releases/download/${WHISPER.version}/${f}`,
  ours: (f) => `https://github.com/jarvis-la-suite/jarvis/releases/download/whisper-${WHISPER.version}/${f}`,
  builds: {
    "win32-x64": { file: "whisper-bin-x64.zip", sha256: "49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a" },
    "linux-x64": { file: "whisper-bin-ubuntu-x64.tar.gz", sha256: "46811a3ecf584307480a220b9ef5ff81b7b22dc41577cbc274ce3afc61f753b1" },
    "linux-arm64": { file: "whisper-bin-ubuntu-arm64.tar.gz", sha256: "7e26fa6a36d9174d5c0bf033ccbc026c3b5e569e2ee787058241346ef5392719" },
    "darwin-arm64": { file: "whisper-bin-macos-arm64.tar.gz", ours: true, sha256: "" },
    "darwin-x64": { file: "whisper-bin-macos-x64.tar.gz", ours: true, sha256: "" },
  },
};
const whisperBuild = (key) => { const b = WHISPER.builds[key]; return b && b.sha256 ? b : null; };
// Multilingual models, pinned to one commit of the whisper.cpp model repository.
const MODEL_URL = (f) => `https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/${f}`;
const LOCAL_MODELS = [
  { id: "base", name: "Rapide", file: "ggml-base-q8_0.bin", sizeMb: 82, minRamGb: 0, sha256: "c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9" },
  { id: "small", name: "Équilibré", file: "ggml-small-q8_0.bin", sizeMb: 265, minRamGb: 8, sha256: "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f" },
  { id: "large-v3-turbo", name: "Précis", file: "ggml-large-v3-turbo-q5_0.bin", sizeMb: 574, minRamGb: 16, sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2" },
];
const IDLE_STOP = 10 * 60000;

const local = (() => {
  const os = require("os");
  const crypto = require("crypto");
  const net = require("net");
  const { spawn, execFile } = require("child_process");
  const st = { progress: null, error: "", installing: null, proc: null, port: 0, model: "", starting: null, idle: null };

  const root = () => path.join(cfg.dataDir, "whisper");
  const binDir = () => path.join(root(), WHISPER.version);
  const modelPath = (m) => path.join(root(), "models", m.file);
  const platformKey = () => `${process.platform}-${process.arch}`;
  const exeName = process.platform === "win32" ? "whisper-server.exe" : "whisper-server";

  function findIn(dir) {
    if (!fs.existsSync(dir)) return "";
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.isFile() && e.name === exeName) return p;
      if (e.isDirectory()) { const f = findIn(p); if (f) return f; }
    }
    return "";
  }
  function serverBinary() {
    const own = findIn(binDir());
    if (own) return own;
    if (process.platform === "darwin") {
      for (const d of ["/opt/homebrew/bin", "/usr/local/bin", ...String(process.env.PATH || "").split(":")])
        if (d && fs.existsSync(path.join(d, "whisper-server"))) return path.join(d, "whisper-server");
    }
    return "";
  }

  function recommended() {
    const ram = os.totalmem() / 2 ** 30, cores = os.cpus().length;
    if (ram >= 15 && cores >= 8) return "large-v3-turbo";
    return ram >= 7.5 ? "small" : "base";
  }
  function chosenModel() {
    const want = cfg.getSettings().localModel;
    const ok = LOCAL_MODELS.filter((m) => fs.existsSync(modelPath(m)));
    return ok.find((m) => m.id === want) || ok[ok.length - 1] || null;
  }

  function status() {
    const m = chosenModel();
    const supported = !!whisperBuild(platformKey()) || process.platform === "darwin";
    return {
      installed: !!(m && serverBinary()),
      running: !!st.proc,
      model: m ? m.id : "",
      sizeMb: m ? m.sizeMb : 0,
      progress: st.progress,
      error: st.error,
      supported,
      recommended: recommended(),
      models: LOCAL_MODELS.map((x) => ({ id: x.id, name: x.name, sizeMb: x.sizeMb, minRamGb: x.minRamGb, installed: fs.existsSync(modelPath(x)) })),
    };
  }

  async function download(url, dest, sha256, onBytes) {
    const res = await fetch(url, { signal: AbortSignal.timeout(60 * 60000) });
    if (!res.ok || !res.body) throw Object.assign(new Error(`download ${res.status} ${url}`), { code: "installNetwork" });
    const total = +res.headers.get("content-length") || 0;
    const hash = crypto.createHash("sha256");
    const part = dest + ".part";
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    const out = fs.createWriteStream(part);
    let got = 0;
    try {
      for await (const chunk of res.body) {
        hash.update(chunk);
        got += chunk.length;
        if (!out.write(chunk)) await new Promise((r) => out.once("drain", r));
        onBytes(got, total);
      }
      await new Promise((r, j) => out.end((e) => (e ? j(e) : r())));
    } catch (e) { out.destroy(); try { fs.unlinkSync(part); } catch (_) {} throw e; }
    if (hash.digest("hex") !== sha256) { fs.unlinkSync(part); throw Object.assign(new Error("SHA-256 mismatch " + url), { code: "installCorrupt" }); }
    fs.renameSync(part, dest);
  }

  const run = (cmd, args) => new Promise((ok, ko) => execFile(cmd, args, { windowsHide: true }, (e, _o, err) => (e ? ko(new Error(String(err || e.message).trim())) : ok())));

  async function installBinary(onProgress) {
    if (serverBinary()) return;
    const b = whisperBuild(platformKey());
    if (!b) {
      if (process.platform === "darwin") throw Object.assign(new Error("no macOS build"), { code: "installMac" });
      throw Object.assign(new Error("unsupported " + platformKey()), { code: "installUnsupported" });
    }
    const tmp = path.join(root(), b.file);
    await download(b.ours ? WHISPER.ours(b.file) : WHISPER.official(b.file), tmp, b.sha256, (got, total) => onProgress("program", got, total));
    fs.mkdirSync(binDir(), { recursive: true });
    // tar ships with Windows 10 and later and reads .zip files too.
    await run("tar", ["-xf", tmp, "-C", binDir()]);
    fs.unlinkSync(tmp);
    const exe = serverBinary();
    if (!exe) throw Object.assign(new Error("whisper-server missing after extraction"), { code: "installFailed" });
    if (process.platform !== "win32") fs.chmodSync(exe, 0o755);
  }

  function install(modelId, onProgress = () => {}) {
    if (st.installing) return st.installing;
    const m = LOCAL_MODELS.find((x) => x.id === (modelId || recommended()));
    if (!m) return Promise.resolve(clipError(fail("unknownModel")));
    st.error = "";
    const report = (step, got, total) => {
      st.progress = { step, model: m.id, received: got, total, percent: total ? Math.round((got / total) * 100) : null };
      onProgress(st.progress);
    };
    report("program", 0, 0);
    st.installing = (async () => {
      try {
        await installBinary(report);
        if (!fs.existsSync(modelPath(m))) await download(MODEL_URL(m.file), modelPath(m), m.sha256, (got, total) => report("model", got, total));
        st.progress = null;
        if (cfg.saveSettings) cfg.saveSettings({ localModel: m.id });
        if (st.proc && st.model !== m.id) stop();
        return { ok: true };
      } catch (e) {
        st.progress = null;
        const code = e.code || (e.name === "TimeoutError" || e.name === "TypeError" || /ECONN|ENOTFOUND|socket/i.test(e.message) ? "installNetwork" : "installFailed");
        st.error = fail(code, e.message).error;
        return { error: st.error, code };
      } finally { st.installing = null; }
    })();
    return st.installing;
  }

  const freePort = () => new Promise((ok, ko) => {
    const s = net.createServer().once("error", ko);
    s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => ok(p)); });
  });

  function touch() {
    clearTimeout(st.idle);
    st.idle = setTimeout(stop, IDLE_STOP);
    st.idle.unref();
  }

  async function start() {
    const m = chosenModel(), exe = serverBinary();
    if (!m || !exe) return clipError(fail("localMissing"));
    const port = await freePort();
    const threads = String(Math.max(1, Math.min(8, os.cpus().length - 1)));
    const proc = spawn(exe, ["-m", modelPath(m), "--host", "127.0.0.1", "--port", String(port), "--inference-path", "/v1/audio/transcriptions", "-t", threads],
      { cwd: path.dirname(exe), windowsHide: true, stdio: ["ignore", "ignore", "pipe"] });
    let log = "";
    proc.stderr.on("data", (d) => { log = (log + d).slice(-2000); });
    proc.on("exit", () => { if (st.proc === proc) { st.proc = null; clearTimeout(st.idle); } });
    st.proc = proc; st.port = port; st.model = m.id;
    const until = Date.now() + 120000;
    while (Date.now() < until) {
      if (proc.exitCode !== null || proc.signalCode) break;
      const ok = await fetch(`http://127.0.0.1:${port}/health`, { signal: AbortSignal.timeout(2000) }).then((r) => r.ok, () => false);
      if (ok) { touch(); return { baseUrl: `http://127.0.0.1:${port}/v1` }; }
      await new Promise((r) => setTimeout(r, 500));
    }
    stop();
    return clipError(fail("localStart", "whisper-server: " + log.trim().split("\n").slice(-5).join(" | ")));
  }

  async function ensureRunning() {
    if (st.proc && st.port) { touch(); return { baseUrl: `http://127.0.0.1:${st.port}/v1` }; }
    if (!st.starting) st.starting = start().finally(() => { st.starting = null; });
    return st.starting;
  }

  function stop() {
    clearTimeout(st.idle);
    if (st.proc) { try { st.proc.kill(); } catch (_) {} }
    st.proc = null; st.port = 0;
  }
  process.on("exit", stop);

  // A model taken off this computer (#516): the engine stops first, so the file is free on Windows.
  async function removeModel(id) {
    const m = LOCAL_MODELS.find((x) => x.id === id);
    if (!m || st.installing) return { error: m ? MSG.installBusy : MSG.unknownModel };
    if (st.proc && st.model === m.id) { const p = st.proc; stop(); await new Promise((r) => { p.once("exit", r); setTimeout(r, 3000).unref(); }); }
    try { fs.rmSync(modelPath(m), { force: true }); } catch (_) { return { error: MSG.removeFailed }; }
    return { ok: true };
  }

  const pid = () => (st.proc && st.proc.pid) || 0;
  return { status, install, removeModel, ensureRunning, stop, recommended, pid };
})();

module.exports = {
  langCode,
  configure, transcribeChunk, transcribeClip, isReady, usable, currentEngine, transcriptionHost, local, liveReady, openLive,
  TRANSCRIPTION_ENGINES, DICTATION_ENGINES,
  LOCAL_MODELS, MSG,
  _test: { geminiPrompt, segmentsFrom, dropEcho, isHallucination, thinkingStep, clipTimeout, wavSeconds, perTrack, openaiTranscribe },
};
