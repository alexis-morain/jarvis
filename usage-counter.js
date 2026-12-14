// Requests and tokens sent to each AI service, per model and per day (consommation-ia.json), for the bars of Settings > AI (#286).
// Counted by chain.run for every real call; the number never leaves the computer. Days and minutes are UTC, like the free tiers' resets.
const fs = require("fs");
const path = require("path");

const num = (n) => (Number.isFinite(+n) && +n > 0 ? Math.round(+n) : 0);
const dayOf = (ms) => new Date(ms).toISOString().slice(0, 10);

// The user's own "plafond" of a provider card (#294), saved in reglages.json as aiLimits["provider|address"]; it replaces the default one.
// A model of the card can have its own (#298): aiLimits["provider|address|model"], which wins over the card's.
// audioSecondsHour / audioSecondsDay: seconds of audio sent for transcription (Groq's free plan counts them, #365).
const LIMIT_FIELDS = ["requestsDay", "tokensDay", "requestsMinute", "tokensMinute", "audioSecondsHour", "audioSecondsDay"];

// "2m59.56s", "7.66s", "1h0m0s" (Groq, OpenAI) → milliseconds, or 0.
function resetMs(v) {
  const s = String(v == null ? "" : v).trim();
  if (/^\d+(\.\d+)?$/.test(s)) return Math.round(parseFloat(s) * 1000);
  const parts = [...s.matchAll(/(\d+(?:\.\d+)?)(ms|h|m|s)/g)];
  if (!parts.length || parts.map((p) => p[0]).join("") !== s) return 0;
  const unit = { ms: 1, s: 1000, m: 60000, h: 3600000 };
  return Math.round(parts.reduce((t, p) => t + parseFloat(p[1]) * unit[p[2]], 0));
}
// What the service says is left of its request quota (Groq: per day), from its rate-limit headers; null when it says nothing.
function remainingOf(headers, t) {
  if (!headers) return null;
  const left = parseInt(headers["x-ratelimit-remaining-requests"], 10);
  if (!Number.isFinite(left) || left < 0) return null;
  const limit = parseInt(headers["x-ratelimit-limit-requests"], 10);
  const ms = resetMs(headers["x-ratelimit-reset-requests"]);
  return { requests: left, limit: Number.isFinite(limit) && limit > 0 ? limit : 0, at: t, resetAt: ms ? t + ms : 0 };
}
const limitKey = (provider, baseUrl = "", model = "") => String(provider) + "|" + String(baseUrl || "") + (model ? "|" + String(model).slice(0, 200) : "");
// The per-model plafonds of one card: { model: limits }
function modelLimits(all, provider, baseUrl = "") {
  const prefix = limitKey(provider, baseUrl) + "|", out = {};
  for (const [k, v] of Object.entries(all || {})) if (k.startsWith(prefix) && k.length > prefix.length) out[k.slice(prefix.length)] = v;
  return out;
}
// Only whole positive numbers are kept; null when nothing is left (the default applies again).
function cleanLimits(raw) {
  const out = {};
  if (raw && typeof raw === "object") for (const f of LIMIT_FIELDS) { const n = Math.round(+raw[f]); if (Number.isFinite(n) && n > 0 && n <= 1e12) out[f] = n; }
  return Object.keys(out).length ? out : null;
}
function cleanAllLimits(raw) {
  const out = {};
  if (raw && typeof raw === "object" && !Array.isArray(raw)) for (const [k, v] of Object.entries(raw)) { const c = /^[a-z0-9_-]{1,40}\|/i.test(k) && cleanLimits(v); if (c) out[k] = c; }
  return out;
}

function createUsage({ dataDir, now = Date.now }) {
  const file = path.join(dataDir, "consommation-ia.json");
  let data = null;
  function load() {
    if (data) return data;
    try { data = JSON.parse(fs.readFileSync(file, "utf8")); } catch (_) { data = null; }
    if (!data || typeof data !== "object" || Array.isArray(data)) data = {};
    return data;
  }
  function save() {
    try {
      fs.mkdirSync(dataDir, { recursive: true });
      fs.writeFileSync(file + ".tmp", JSON.stringify(data));
      fs.renameSync(file + ".tmp", file);
    } catch (_) {}
  }
  // the address is part of the key: two services of "custom" or "ollama" count apart
  const keyOf = (item) => [item.provider, item.baseUrl || "", item.model || ""].join("|");

  // `tokens` is what the service reported (sent + written), 0 when it said nothing (audio, errors).
  // extra: { requests } (a meeting chunk sends one per track), { audioSeconds } sent, { headers } (rate-limit headers only).
  function record(item, tokens = 0, extra = {}) {
    if (!item || !item.provider || item.provider === "chrome") return;
    const d = load(), t = now(), k = keyOf(item);
    const e = d[k] || { provider: item.provider, baseUrl: item.baseUrl || "", model: item.model || "" };
    const day = dayOf(t), minute = Math.floor(t / 60000), hour = Math.floor(t / 3600000);
    const n = Math.max(1, num(extra && extra.requests)), audio = Math.max(0, +(extra && extra.audioSeconds) || 0);
    if (e.day !== day) { e.day = day; e.requests = 0; e.tokens = 0; e.audioSeconds = 0; }
    if (e.minute !== minute) { e.minute = minute; e.minuteRequests = 0; e.minuteTokens = 0; }
    if (e.hour !== hour) { e.hour = hour; e.hourAudioSeconds = 0; }
    e.requests += n; e.minuteRequests += n;
    e.tokens += num(tokens); e.minuteTokens += num(tokens);
    e.audioSeconds = Math.round(((e.audioSeconds || 0) + audio) * 10) / 10;
    e.hourAudioSeconds = Math.round(((e.hourAudioSeconds || 0) + audio) * 10) / 10;
    const left = remainingOf(extra && extra.headers, t);
    if (left) e.remaining = left;
    d[k] = e;
    // forget what is older than a week
    for (const [key, v] of Object.entries(d)) if (t - Date.parse(v.day || 0) > 7 * 86400000) delete d[key];
    save();
  }

  // Today's numbers of one provider (and one address for "custom" / "ollama"), one entry per model.
  function today(provider, baseUrl = "") {
    const d = load(), t = now(), day = dayOf(t), minute = Math.floor(t / 60000), hour = Math.floor(t / 3600000);
    const out = [];
    for (const e of Object.values(d)) {
      if (e.provider !== provider || (baseUrl !== null && (e.baseUrl || "") !== baseUrl) || e.day !== day) continue;
      const row = { model: e.model, requests: e.requests, tokens: e.tokens, minuteRequests: e.minute === minute ? e.minuteRequests : 0, minuteTokens: e.minute === minute ? e.minuteTokens : 0,
        ...(e.audioSeconds ? { audioSeconds: e.audioSeconds, hourAudioSeconds: e.hour === hour ? e.hourAudioSeconds || 0 : 0 } : {}) };
      // the service's own count, while it still holds (before its reset, and from the last 24 h)
      const r = e.remaining;
      if (r && t - r.at < 86400000 && (!r.resetAt || t < r.resetAt)) row.remaining = { requests: r.requests, limit: r.limit, resetAt: r.resetAt ? new Date(r.resetAt).toISOString() : "" };
      out.push(row);
    }
    return out;
  }
  function clear(provider) {
    const d = load();
    for (const [k, v] of Object.entries(d)) if (v.provider === provider) delete d[k];
    save();
  }
  return { record, today, clear };
}

module.exports = { createUsage, cleanLimits, cleanAllLimits, limitKey, modelLimits, LIMIT_FIELDS, resetMs, remainingOf };
