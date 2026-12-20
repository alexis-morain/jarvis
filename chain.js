// Ordered model lists: dictation (global), one per app (#309: dialogue, reunion, focus, assistant; planification removed in #341) and the
// meeting transcription (shown with the Réunion app), and the state of each model: paused after a quota error or an overload, blocked by a refused key or an unknown model.
// Jarvis tries the first available model of a list; availability is inferred from the services' answers.
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const { PROVIDERS, paidOnly, localName } = require("./providers");

// Kinds of model: what a service can do. "chat" is the kind of every app list.
const USAGES = ["dictation", "transcription", "chat"];
// Apps (#308, #309): the frames where the AI works, each with its own ordered list of chat models.
// images: its answers may carry a capture (the Assistant); transcription: the meeting transcription list belongs to it.
const APPS = [
  { id: "dialogue", name: "Dialogue" },
  { id: "reunion", name: "Réunion", transcription: true },
  { id: "focus", name: "Focus" },
  { id: "assistant", name: "Assistant", images: true },
];
const APP_IDS = APPS.map((a) => a.id);
const isApp = (id) => APP_IDS.includes(id);
// Every stored list.
const LISTS = ["dictation", "transcription", ...APP_IDS];
const kindOf = (list) => (isApp(list) ? "chat" : list);
const MODEL_RE = /^[a-z0-9][a-z0-9._:\/@-]{1,120}$/i;
const URL_RE = /^https?:\/\/[^\s"'<>]{3,300}$/i;
const LOCAL_URL_RE = /^http:\/\/(127\.0\.0\.1|localhost|\[::1\])(:|\/|$)/i;
const MAX_ITEMS = 24;
const GEMINI_BASE = "https://generativelanguage.googleapis.com/v1beta";

// Added by default when a provider is added. OpenRouter's free models change often: picked from its ":free" list instead.
const CHAT_DEFAULTS = {
  gemini: ["gemini-flash-latest", "gemini-flash-lite-latest"],
  groq: ["openai/gpt-oss-120b", "openai/gpt-oss-20b"],
  // the abonnement CLIs (#565): Claude Code's own aliases; Codex keeps its default model (empty)
  "claude-sub": ["opus", "sonnet"],
  "openai-sub": [""],
};
// Services that can transcribe audio, with their default models (the fastest first, for dictation).
const STT_DEFAULTS = {
  gemini: ["gemini-flash-latest", "gemini-flash-lite-latest"],
  groq: ["whisper-large-v3-turbo", "whisper-large-v3"],
  openai: ["whisper-1"],
  mistral: ["voxtral-mini-latest"],
  custom: [],
  local: [],
};
// Engines that are not AI providers with a key: the page's own speech recognition and whisper.cpp on this PC.
const ENGINES = {
  chrome: { name: "Reconnaissance vocale de Chrome", short: "Chrome" },
  local: { name: "Transcription sur ce PC (whisper.cpp)", short: "Ce PC" },
  windows: { name: "Reconnaissance vocale de Windows", short: "Windows" },
  apple: { name: "Reconnaissance vocale de macOS", short: "macOS" },
};

const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
function compatible(usage, provider) {
  usage = kindOf(usage);
  if (usage === "chat") return !!PROVIDERS[provider];
  if (usage === "dictation" && provider === "chrome") return true;
  if (usage === "dictation" && provider === "windows") return process.platform === "win32";
  if (usage === "dictation" && provider === "apple") return process.platform === "darwin";
  return has(STT_DEFAULTS, provider);
}
const needsUrl = (id) => id === "custom" || id === "ollama";
const cleanUrl = (u) => (URL_RE.test(String(u || "")) ? String(u).trim().replace(/\/+$/, "") : "");

function baseOf(item) {
  if (item.provider === "gemini") return GEMINI_BASE;
  if (["local", "chrome", "windows", "apple"].includes(item.provider)) return "";
  if (needsUrl(item.provider)) return item.baseUrl || (PROVIDERS[item.provider] || {}).base || "";
  return (PROVIDERS[item.provider] || {}).base || "";
}
function hostOf(item) {
  try { return new URL(baseOf(item)).hostname; } catch (_) { return ""; }
}
// Never paused for a quota: whisper.cpp, the page's recognition, Ollama and any service on this PC.
function isLocal(item) {
  return ["local", "chrome", "windows"].includes(item.provider) || item.provider === "ollama" || LOCAL_URL_RE.test(baseOf(item));
}
function nameOf(id) {
  if (ENGINES[id] && !PROVIDERS[id]) return ENGINES[id].short;
  return (PROVIDERS[id] && PROVIDERS[id].short) || "";
}
// "Groq · whisper-large-v3-turbo", shown under answers and in the settings.
function labelOf(item) {
  const name = (item.provider === "ollama" && item.baseUrl && (localName(item.baseUrl) || hostOf(item))) || nameOf(item.provider) || hostOf(item) || item.provider;
  return item.model ? name + " · " + item.model : name;
}

function normalizeItem(usage, raw) {
  if (!raw || typeof raw !== "object") return null;
  const provider = String(raw.provider || "");
  if (!compatible(usage, provider)) return null;
  const engineOnly = ["chrome", "local", "windows", "apple"].includes(provider);
  const model = engineOnly ? "" : MODEL_RE.test(String(raw.model || "")) ? String(raw.model) : "";
  const baseUrl = needsUrl(provider) ? cleanUrl(raw.baseUrl) : "";
  if (provider === "custom" && !baseUrl) return null;
  const item = { provider, model };
  if (baseUrl) item.baseUrl = baseUrl;
  return item;
}
const itemKey = (i) => i.provider + ":" + i.model;
const sameItem = (a, b) => itemKey(a) === itemKey(b) && (a.baseUrl || "") === (b.baseUrl || "");

function normalizeList(usage, list) {
  const out = [];
  for (const raw of Array.isArray(list) ? list : []) {
    const i = normalizeItem(usage, raw);
    if (i && !out.some((x) => sameItem(x, i))) out.push(i);
    if (out.length >= MAX_ITEMS) break;
  }
  return out;
}

// Migration of settings written before the lists: each old chain entry (one provider, its checked models,
// none = automatic) becomes one item per model. The old fields stay readable but are no longer written.
function fromOldEntries(usage, entries) {
  const out = [];
  for (const e of Array.isArray(entries) ? entries : []) {
    if (!e || typeof e !== "object") continue;
    const models = (Array.isArray(e.models) ? e.models : []).map(String).filter((m) => MODEL_RE.test(m));
    const defaults = (kindOf(usage) === "chat" ? CHAT_DEFAULTS : STT_DEFAULTS)[e.provider] || [];
    for (const model of models.length ? models : defaults.length ? defaults : [""]) out.push({ provider: e.provider, model, baseUrl: e.baseUrl });
  }
  return normalizeList(usage, out);
}
function legacyChat(s) {
  const provider = PROVIDERS[s.provider] ? s.provider : "gemini";
  const models = s.model && s.model !== "auto" && MODEL_RE.test(s.model) ? [s.model] : [];
  return fromOldEntries("chat", [{ provider, baseUrl: s.baseUrl, models }]);
}
// An address of the old engines form, matched to a known provider when it is one.
function namedProvider(url) {
  const u = cleanUrl(url);
  return ["groq", "openai", "mistral"].find((id) => PROVIDERS[id].base === u) || "";
}
function legacyTranscription(s) {
  const engine = s.transcriptionEngine;
  if (engine === "local") return [{ provider: "local", model: "" }];
  if (engine === "openai") {
    const named = namedProvider(s.transcriptionBaseUrl);
    const model = MODEL_RE.test(String(s.transcriptionModel || "")) ? [s.transcriptionModel] : [];
    return fromOldEntries("transcription", [{ provider: named || "custom", baseUrl: named ? "" : s.transcriptionBaseUrl, models: model }]);
  }
  return fromOldEntries("transcription", [{ provider: "gemini", models: [] }]);
}
function legacyDictation(s) {
  const engine = s.dictationEngine;
  if (engine === "local") return [{ provider: "local", model: "" }];
  if (engine === "windows" || engine === "apple") return [{ provider: engine, model: "" }, { provider: "chrome", model: "" }];
  if (engine === "openai") {
    const named = namedProvider(s.dictationBaseUrl);
    const model = MODEL_RE.test(String(s.dictationModel || "")) ? s.dictationModel : (STT_DEFAULTS[named] || [])[0] || "";
    const list = normalizeList("dictation", [{ provider: named || "custom", model, baseUrl: named ? "" : s.dictationBaseUrl }]);
    if (list.length) return list;
  }
  // Keep the live recognizer at the head; Windows and macOS supply their own native one.
  const native = process.platform === "win32" ? "windows" : process.platform === "darwin" ? "apple" : "chrome";
  return [{ provider: native, model: "" }, ...(native === "chrome" ? [] : [{ provider: "chrome", model: "" }]), { provider: "gemini", model: "gemini-flash-latest" }];
}

function migrate(usage, s) {
  if (usage === "chat") {
    const old = fromOldEntries("chat", s.chain);
    return old.length ? old : legacyChat(s);
  }
  if (usage === "transcription") {
    const old = fromOldEntries("transcription", s.transcriptionChain);
    return old.length ? old : legacyTranscription(s);
  }
  return legacyDictation(s);
}

// The item first, the rest of the list after it (an agent's pinned model, the Assistant's former model).
function pinnedFirst(list, item) {
  if (!item || !item.provider) return list;
  const found = list.find((i) => i.provider === item.provider && (i.model || "") === (item.model || "")) || null;
  return found ? [found, ...list.filter((i) => i !== found)] : list;
}

// Every list of the settings, migrated from the old fields when they were never saved.
// An app list never saved starts from the former single chat list (#309); the Assistant's starts with its former
// model (assistantModel, #302). `chat` is a read-only alias of the Dialogue's list, for older readers.
function listsOf(s) {
  s = s || {};
  const saved = s.chains && typeof s.chains === "object" ? s.chains : {};
  const out = {};
  for (const usage of ["dictation", "transcription"]) {
    out[usage] = Array.isArray(saved[usage]) ? normalizeList(usage, saved[usage]) : migrate(usage, s);
  }
  const chat = Array.isArray(saved.chat) ? normalizeList("chat", saved.chat) : migrate("chat", s);
  for (const app of APP_IDS) {
    if (Array.isArray(saved[app])) out[app] = normalizeList(app, saved[app]);
    else out[app] = app === "assistant" ? pinnedFirst(chat, s.assistantModel) : chat.slice();
  }
  out.chat = out.dialogue;
  return out;
}

// A newly added provider's models go at the end of each list, before whisper.cpp and Ollama.
function withItems(list, items) {
  const add = items.filter((i) => !list.some((x) => sameItem(x, i)));
  const at = list.findIndex((x) => x.provider === "local" || x.provider === "ollama");
  const out = at === -1 ? [...list, ...add] : [...list.slice(0, at), ...add, ...list.slice(at)];
  return out.slice(0, MAX_ITEMS);
}
function withoutProvider(lists, provider) {
  const out = {};
  for (const usage of LISTS) out[usage] = (lists[usage] || []).filter((i) => i.provider !== provider);
  return out;
}
// Takes one address of "custom" / "ollama" out of the lists (an Ollama item without address is the default one).
function withoutInstance(lists, provider, baseUrl, defaultUrl = "") {
  const at = (i) => i.baseUrl || defaultUrl;
  const out = {};
  for (const usage of LISTS) out[usage] = (lists[usage] || []).filter((i) => !(i.provider === provider && at(i) === baseUrl));
  return out;
}
// Puts the item first; used by the older settings forms, which pick one engine or model.
function withHead(list, item) {
  return [item, ...list.filter((x) => !sameItem(x, item))].slice(0, MAX_ITEMS);
}

// Views of the lists for the older endpoints (/api/chain, /api/engines) while the interface moves to /api/ai.
function toOldChain(list) {
  const out = [];
  for (const i of list) {
    const last = out[out.length - 1];
    if (last && last.provider === i.provider && last.baseUrl === (i.baseUrl || "")) { if (i.model) last.models.push(i.model); continue; }
    out.push({ provider: i.provider, baseUrl: i.baseUrl || "", models: i.model ? [i.model] : [], cap: 0, used: 0 });
  }
  return out;
}
function engineOf(item) {
  if (!item) return { engine: "", baseUrl: "", model: "" };
  if (["chrome", "local", "windows", "apple", "gemini"].includes(item.provider)) return { engine: item.provider, baseUrl: "", model: item.model };
  return { engine: "openai", baseUrl: baseOf(item), model: item.model };
}

// Name of the key of one "Autre service compatible OpenAI" in MES_CLES.txt, from its address.
const customKeyName = (url) => "CUSTOM_API_KEY_" + crypto.createHash("sha256").update(String(url || "").replace(/\/+$/, "")).digest("hex").slice(0, 10).toUpperCase();

// Keys: the provider's own key; for audio, also the key saved by the old engines form for the same address.
function keyFor(usage, item, keys, settings = {}) {
  if (["chrome", "local", "windows", "apple"].includes(item.provider)) return "";
  const p = PROVIDERS[item.provider];
  const legacy = kindOf(usage) === "chat" ? "" : keys[usage === "dictation" ? "DICTATION_API_KEY" : "TRANSCRIPTION_API_KEY"] || "";
  const legacyUrl = cleanUrl(((settings.legacyUrls || {})[usage]) || "");
  // each custom service has its own key (#284); the single older key only serves the address saved with it
  if (item.provider === "custom") {
    const only = settings.providerUrls && settings.providerUrls.custom;
    return (legacy && (!legacyUrl || legacyUrl === item.baseUrl) ? legacy : "") || keys[customKeyName(item.baseUrl)] || (!only || only === item.baseUrl ? keys[p.keyName] : "") || "";
  }
  return (p && keys[p.keyName]) || (legacy && legacyUrl && legacyUrl === baseOf(item) ? legacy : "");
}
// A short fingerprint of the key, so a model blocked for a refused key comes back once the key changes.
const fingerprint = (key) => (key ? crypto.createHash("sha256").update(String(key)).digest("hex").slice(0, 12) : "");

// Durations of the pause rules.
const MINUTE_MS = 60000;
const OVERLOAD_MS = 2 * 60000;
const OVERLOAD_MAX_MS = 30 * 60000;
const CREDIT_MS = 60 * 60000;
const MAX_WAIT_MS = 36 * 3600000;
const PAID_MS = 7 * 24 * 3600000;

// "2m59.56s", "7.66s", "1h0m0s", "6ms" (Groq, OpenAI), an RFC 3339 date (Anthropic), seconds or an HTTP date (retry-after).
function parseReset(v, now) {
  if (v === undefined || v === null || v === "") return null;
  const s = String(v).trim();
  if (/^\d+(\.\d+)?$/.test(s)) return now + Math.round(parseFloat(s) * 1000);
  const parts = [...s.matchAll(/(\d+(?:\.\d+)?)(ms|h|m|s)/g)];
  if (parts.length && parts.map((p) => p[0]).join("") === s) {
    const unit = { ms: 1, s: 1000, m: 60000, h: 3600000 };
    return now + Math.round(parts.reduce((t, p) => t + parseFloat(p[1]) * unit[p[2]], 0));
  }
  const t = Date.parse(s);
  return Number.isFinite(t) ? t : null;
}

// The provider says nothing is left (Groq, OpenAI, Anthropic): pause before the error, until the announced reset.
// Groq's request counters are per day (a few thousand on the free plans) BUT the small models also have a
// per-minute one: a reset-requests under MINUTE_WINDOW_MS is that window, not the daily one (#363 — after ~50
// transcription requests Groq was paused a whole day for a 3-minute window). Such a short window stays "limit".
const MINUTE_WINDOW_MS = 30 * 60000;
const REMAINING = [
  ["x-ratelimit-remaining-requests", "x-ratelimit-reset-requests", true],
  ["x-ratelimit-remaining-tokens", "x-ratelimit-reset-tokens"],
  ["anthropic-ratelimit-requests-remaining", "anthropic-ratelimit-requests-reset"],
  ["anthropic-ratelimit-tokens-remaining", "anthropic-ratelimit-tokens-reset"],
  ["anthropic-ratelimit-input-tokens-remaining", "anthropic-ratelimit-input-tokens-reset"],
  ["anthropic-ratelimit-output-tokens-remaining", "anthropic-ratelimit-output-tokens-reset"],
];
function exhausted(provider, headers, now) {
  if (!headers) return null;
  let until = 0, requests = false;
  for (const [rem, reset, perDayAtGroq] of REMAINING) {
    if (headers[rem] === undefined || String(headers[rem]).trim() !== "0") continue;
    const t = parseReset(headers[reset], now);
    if (t && t > until) { until = t; requests = !!perDayAtGroq; }
  }
  if (!until) return null;
  const perDay = provider === "groq" && requests && until - now > MINUTE_WINDOW_MS;
  return { kind: perDay ? "day" : "limit", until: Math.min(until, now + MAX_WAIT_MS) };
}

// Gemini's daily quotas reset at midnight, Pacific time.
function tzOffset(ms, timeZone) {
  const p = {};
  for (const x of new Intl.DateTimeFormat("en-US", { timeZone, hourCycle: "h23", year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" }).formatToParts(new Date(ms))) p[x.type] = x.value;
  return Date.UTC(+p.year, +p.month - 1, +p.day, +p.hour, +p.minute, +p.second) - Math.floor(ms / 1000) * 1000;
}
function nextPacificMidnight(now) {
  const tz = "America/Los_Angeles";
  const local = new Date(now + tzOffset(now, tz));
  const midnight = Date.UTC(local.getUTCFullYear(), local.getUTCMonth(), local.getUTCDate() + 1);
  const guess = midnight - tzOffset(now, tz);
  return midnight - tzOffset(guess, tz); // the offset may change overnight (daylight saving)
}

// Gemini's 429 may carry google.rpc details: QuotaFailure (a quotaId with "PerDay") and RetryInfo (retryDelay "37s").
function geminiDetails(body) {
  const err = (body && body.error) || {};
  const details = Array.isArray(err.details) ? err.details : [];
  const day = details.some((d) => /QuotaFailure/.test(d["@type"] || "") && (d.violations || []).some((v) => /PerDay/i.test(String(v.quotaId || "") + String(v.quotaMetric || ""))))
    || err.code === "quota_exceeded" || /per ?day|daily/i.test(String(err.message || ""));
  const info = details.find((d) => /RetryInfo/.test(d["@type"] || ""));
  return { day, retryDelay: info ? String(info.retryDelay || "") : "" };
}

// "Your plan does not include this model" (#145), as opposed to a refused key or a quota used up:
// Gemini answers 429 with a free-tier quota of "limit: 0" (or a QuotaFailure whose quota value is 0), or 403 PERMISSION_DENIED
// about the model; Groq answers 403 with a model permission error. Anything about the key itself stays a key error.
function noAccess(item, r) {
  const status = r.status || 0;
  const err = (r.body && r.body.error) || {};
  const msg = String(typeof err === "string" ? err : err.message || "");
  if (item.provider === "gemini") {
    const details = Array.isArray(err.details) ? err.details : [];
    if (status === 429) {
      return /\blimit: ?0\b/.test(msg) || details.some((d) => /QuotaFailure/.test(d["@type"] || "") && (d.violations || []).some((v) => String(v.quotaValue) === "0"));
    }
    if (status === 403) {
      const keyIssue = /API[ _]?key|SERVICE_DISABLED|leaked|has not been used|is disabled/i.test(msg)
        || details.some((d) => /API_KEY|SERVICE_DISABLED|CONSUMER|BILLING_DISABLED/.test(String(d.reason || "")));
      return !keyIssue && /model/i.test(msg);
    }
    return false;
  }
  if (item.provider === "groq" && status === 403) {
    return /model_permission|permission_denied/i.test(String(err.code || "")) || (/model/i.test(msg) && /access|permission|plan|blocked/i.test(msg));
  }
  return false;
}

// The question does not fit this model (#494): its context size, or more tokens than its per-minute allowance takes at once
// (Groq 413, OpenAI 429 "Request too large"). Nothing is wrong with the model: short questions still work, so no pause.
const TOO_LONG_RE = new RegExp([
  "context_length_exceeded", "maximum context length", "context (length|window|size|limit)", "exceed_context_size",
  "prompt is too long", "request too large", "request_too_large", "request entity too large", "payload too large",
  "input token count.{0,40}exceeds", "too large for model", "too many (input )?tokens", "reduce the length of the (messages|input|prompt)", "tokens to keep from the initial prompt",
].join("|"), "i");
function tooLong(r) {
  const status = r.status || 0;
  if (status === 413) return true;
  if (![400, 422, 429, 500].includes(status)) return false;
  const err = (r.body && (r.body.error || r.body)) || {};
  // 429 is usually a quota ("too many tokens per minute"), which does pause: only an outright "too large" counts
  const re = status === 429 ? /request too large/i : TOO_LONG_RE;
  return re.test([typeof err === "string" ? err : "", err.message, err.code, err.type, r.error].filter((x) => typeof x === "string").join(" "));
}

// Sorts one failure into a kind, and the pause it calls for.
// r: { status, headers, body, timedOut, missing } as returned by an attempt.
function classify(item, r, now = Date.now()) {
  if (r.missing) return { kind: "missing" };
  const status = r.status || 0;
  const msg = String((r.body && r.body.error && (r.body.error.message || r.body.error)) || "");
  if (noAccess(item, r)) return { kind: "paid" };
  if (status === 401 || status === 403 || (status === 400 && /API key/i.test(msg))) return { kind: "key" };
  if (status === 404) return { kind: "model" };
  if (tooLong(r)) return { kind: "toolong" };
  if (status === 402) return { kind: "credit", until: now + CREDIT_MS };
  if (status === 429) {
    const h = r.headers || {};
    if (item.provider === "gemini") {
      const g = geminiDetails(r.body);
      if (g.day) return { kind: "day", until: nextPacificMidnight(now) };
      const t = parseReset(g.retryDelay, now) || parseReset(h["retry-after"], now);
      return { kind: "minute", until: Math.min(t || now + MINUTE_MS, now + MAX_WAIT_MS) };
    }
    const ex = exhausted(item.provider, h, now);
    if (ex && ex.kind === "day") return ex;
    // OpenRouter's own limits send X-RateLimit-Reset in milliseconds since the epoch.
    const orReset = item.provider === "openrouter" && /^\d{12,}$/.test(String(h["x-ratelimit-reset"] || "")) ? +h["x-ratelimit-reset"] : 0;
    const t = parseReset(h["retry-after"], now) || orReset || (ex && ex.until);
    return { kind: "minute", until: Math.min(t && t > now ? t : now + MINUTE_MS, now + MAX_WAIT_MS) };
  }
  if (r.timedOut || status === 0 || status === 408 || status >= 500) return { kind: "overload" };
  // a text-only model, asked again without the images, that still failed (#304): the next model may do better
  if (r.noImage) return { kind: "vision" };
  return { kind: "other" };
}

// Kinds that move on to the next model of the list.
const SWITCH = new Set(["missing", "key", "paid", "model", "credit", "minute", "day", "limit", "overload", "vision", "toolong"]);
// Kinds that only say "too many requests right now": when every model ends on one of these, the user is told to
// raise their quotas or add a model (#304), instead of the last service's own message.
const LIMIT_KINDS = new Set(["credit", "minute", "day", "limit", "overload"]);
const OUT_OF_LIMITS = "Modèle hors limite. Augmentez vos quotas ou ajoutez un nouveau modèle.";
const TOO_LONG = "Question trop longue pour tes modèles : raccourcis-la, commence une nouvelle conversation ou ajoute un modèle qui accepte plus de texte.";
// LM Studio, llama.cpp… only their own settings can give the model more room (#515)
const TOO_LONG_LOCAL = "Question trop longue pour le modèle de ton ordinateur : augmente sa taille de contexte dans le logiciel qui le fait tourner (LM Studio, llama.cpp, Jan…), puis recharge-le.";

// Model states, kept in memory and in a small file of the data folder.
// Per "provider:model": { state: "paused" | "blocked", until (ms or null), reason, fails, key, at }.
// Per "plan:provider": { key, at }: this key reached a model of the static paid list (#145), so that list no longer applies to it.
function createStates(file, now = () => Date.now()) {
  let data = null;
  function load() {
    if (data) return data;
    try { data = JSON.parse(fs.readFileSync(file, "utf8")); } catch (_) { data = null; }
    if (!data || typeof data !== "object" || Array.isArray(data)) data = {};
    return data;
  }
  function save() {
    if (!file) return;
    try { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, JSON.stringify(data, null, 2), "utf8"); } catch (_) {}
  }
  function current(item, keyPrint = "") {
    const d = load();
    const e = d[itemKey(item)];
    if (!e) return null;
    // a new key, or a plan that may have changed in a week, is tried again
    const stale = (e.reason === "key" && e.key !== keyPrint) || (e.reason === "paid" && (e.key !== keyPrint || !(now() - (e.at || 0) < PAID_MS)));
    if (stale) { delete d[itemKey(item)]; save(); return null; }
    return e;
  }
  // { state: "ok" | "paused" | "blocked", until: ISO date or null, reason }
  function get(item, keyPrint) {
    const e = current(item, keyPrint);
    if (!e || e.state === "ok" || (e.state === "paused" && e.until <= now())) return { state: "ok", until: null, reason: "" };
    return { state: e.state, until: e.until ? new Date(e.until).toISOString() : null, reason: e.reason };
  }
  const available = (item, keyPrint) => get(item, keyPrint).state === "ok";

  function pause(item, until, reason) {
    const d = load();
    d[itemKey(item)] = { ...(d[itemKey(item)] || {}), state: "paused", until, reason };
    save();
  }
  function success(item, headers, keyPrint = "") {
    const d = load();
    let had = !!d[itemKey(item)];
    delete d[itemKey(item)];
    if (paidOnly(item.provider, item.model) && !paidPlan(item.provider, keyPrint)) { d["plan:" + item.provider] = { key: keyPrint, at: now() }; had = true; }
    const ex = isLocal(item) ? null : exhausted(item.provider, headers, now());
    if (ex) pause(item, ex.until, ex.kind);
    else if (had) save();
  }
  function failure(item, c, keyPrint = "") {
    if (isLocal(item) && c.kind !== "model") return;
    const d = load();
    const k = itemKey(item);
    const prev = d[k] || {};
    if (c.kind === "key") d[k] = { state: "blocked", until: null, reason: "key", key: keyPrint };
    else if (c.kind === "paid") {
      d[k] = { state: "blocked", until: null, reason: "paid", key: keyPrint, at: now() };
      const plan = d["plan:" + item.provider];
      if (plan && plan.key === keyPrint && paidOnly(item.provider, item.model)) delete d["plan:" + item.provider];
    }
    else if (c.kind === "model") d[k] = { state: "blocked", until: null, reason: "model" };
    else if (c.kind === "overload") {
      const fails = (prev.fails || 0) + 1;
      d[k] = { state: "paused", until: now() + Math.min(OVERLOAD_MS * 2 ** (fails - 1), OVERLOAD_MAX_MS), reason: "overload", fails };
    } else if (c.until) d[k] = { state: "paused", until: c.until, reason: c.kind, ...(prev.fails ? { fails: prev.fails } : {}) };
    else return;
    save();
  }
  // Models unknown to their service (404) are tried again once the lists are saved.
  function clearModels() {
    const d = load();
    let changed = false;
    for (const k of Object.keys(d)) if (d[k].reason === "model") { delete d[k]; changed = true; }
    if (changed) save();
  }
  // The key reached a model of the static paid list: that list is ignored for this key.
  function paidPlan(provider, keyPrint = "") {
    const p = load()["plan:" + provider];
    return !!(p && p.key === keyPrint);
  }
  // Greyed in Settings: the service said this key has no access, or the model is on the static paid list and the key never reached one.
  function paid(item, keyPrint = "") {
    const e = current(item, keyPrint);
    if (e && e.reason === "paid") return true;
    return paidOnly(item.provider, item.model) && !paidPlan(item.provider, keyPrint);
  }
  function clearProvider(provider) {
    const d = load();
    let changed = false;
    for (const k of Object.keys(d)) if (k.startsWith(provider + ":") || k === "plan:" + provider) { delete d[k]; changed = true; }
    if (changed) save();
  }
  return { get, available, success, failure, clearModels, clearProvider, paid, paidPlan, _data: () => load() };
}

const shared = new Map();
function statesFor(dataDir) {
  const file = path.join(dataDir, "etat-modeles.json");
  if (!shared.has(file)) shared.set(file, createStates(file));
  return shared.get(file);
}

// Walks a list: skips models paused or blocked, tries the others in order, and records what each answer says.
// attempt(item) returns { ok: true, headers?, ... } or { status, error, headers?, body?, timedOut?, missing? }.
// switchAll: any failure moves on (transcription and dictation); otherwise only the kinds in SWITCH do.
// Returns { ok: true, item, ... }, the first real failure, or { paused: true, until } when every model is paused,
// or { empty: true } when the list is empty. limited: true when every model was out of its limits (tried and failed
// with a LIMIT_KINDS answer, or skipped while paused); without switchAll, error is then OUT_OF_LIMITS (#304).
// tooLong: true when no model answered and the question was too long for at least one; error is then TOO_LONG (#494).
// onFailure(item, r, kind): called for each model that failed, to log it.
// Called once per real request with the item, the tokens the service reported and { requests, audioSeconds, headers } (usage-counter.js, #286, #365).
let usageHook = null;
const setUsageHook = (fn) => { usageHook = fn; };

async function run(items, attempt, { states = null, keyPrint = () => "", deadline = Infinity, minLeft = 4000, now = Date.now, switchAll = false, onFailure = null } = {}) {
  if (!items.length) return { empty: true };
  let first = null, firstMissing = null, until = null, limited = true, long = false, longLocal = true;
  for (const item of items) {
    if (now() > deadline - minLeft) break;
    if (states && !states.available(item, keyPrint(item))) {
      const s = states.get(item, keyPrint(item));
      if (s.until && (!until || s.until < until)) until = s.until;
      if (s.state !== "paused") limited = false;   // blocked: a refused key or an unknown model
      continue;
    }
    const r = (await attempt(item)) || { status: 0 };
    if (usageHook && (r.ok || r.status) && !r.missing) { try { usageHook(item, r.usage ? (r.usage.prompt || 0) + (r.usage.out || 0) : 0, { requests: r.requests, audioSeconds: r.audioSeconds, headers: r.headers }); } catch (_) {} }
    if (r.ok) { if (states) states.success(item, r.headers, keyPrint(item)); return { ...r, item }; }
    const c = classify(item, r, now());
    if (states) states.failure(item, c, keyPrint(item));
    if (onFailure) { try { onFailure(item, r, c.kind); } catch (_) {} }
    if (c.kind === "toolong") { long = true; if (!isLocal(item) || r.tooLong) longLocal = false; }
    if (!LIMIT_KINDS.has(c.kind)) limited = false;
    if (c.kind === "missing") firstMissing = firstMissing || { ...r, item, kind: c.kind };
    else first = first || { ...r, item, kind: c.kind };
    if (!switchAll && !SWITCH.has(c.kind)) return { ...r, item, kind: c.kind };
  }
  const out = first || firstMissing || { paused: true, until };
  if (long && !switchAll) return { ...out, tooLong: true, error: longLocal ? TOO_LONG_LOCAL : TOO_LONG };
  if (!limited) return out;
  return switchAll ? { ...out, limited: true } : { ...out, limited: true, error: OUT_OF_LIMITS };
}

module.exports = {
  USAGES, APPS, APP_IDS, LISTS, isApp, kindOf, pinnedFirst, CHAT_DEFAULTS, STT_DEFAULTS, ENGINES, MAX_ITEMS, GEMINI_BASE,
  compatible, normalizeItem, normalizeList, listsOf, migrate, legacyChat, legacyTranscription, legacyDictation,
  withItems, withoutProvider, withoutInstance, customKeyName, withHead, toOldChain, fromOldEntries, engineOf, namedProvider,
  baseOf, hostOf, isLocal, labelOf, nameOf, itemKey, sameItem, keyFor, fingerprint,
  parseReset, exhausted, nextPacificMidnight, classify, tooLong, noAccess, paidOnly, createStates, statesFor, run, setUsageHook, SWITCH, LIMIT_KINDS, OUT_OF_LIMITS, TOO_LONG,
};
