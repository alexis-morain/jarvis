// Ollama through its own API: its OpenAI-compatible one can't set the context size, and Ollama then cuts a long text
// without a word (#515). Also the models of this computer (list, download, delete, #516) and Ollama's own installer on Windows (#517).
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const https = require("https");
const crypto = require("crypto");
const { execFile, spawn } = require("child_process");
const attachments = require("./attachments");

const GB = 1e9;
const MIN_CTX = 4096, MAX_CTX = 131072, REMOTE_CTX = 16384;   // remote: its memory is unknown
const STICKY_MS = 10 * 60000;   // changing the size reloads the model: a smaller question keeps the size in use
const cfg = { dataDir: "", root: "http://127.0.0.1:11434", onPulled: () => {}, setupUrl: "https://ollama.com/download/OllamaSetup.exe", platform: process.platform };
const init = (o) => Object.assign(cfg, o);

// fetch gives up after 5 min without an answer, which a long meeting on a small computer needs: plain http instead.
function request(url, { method = "GET", body, key = "", timeout = 10000 } = {}) {
  return new Promise((resolve, reject) => {
    const data = body ? JSON.stringify(body) : "";
    const req = (url.startsWith("https:") ? https : http).request(url, {
      method, headers: { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(data), ...(key ? { Authorization: "Bearer " + key } : {}) },
    }, (res) => {
      let out = "";
      res.setEncoding("utf8");
      res.on("data", (c) => { out += c; });
      res.on("error", (e) => { clearTimeout(t); reject(e); });
      res.on("end", () => { clearTimeout(t); let d = {}; try { d = JSON.parse(out); } catch (_) {} resolve({ status: res.statusCode, data: d }); });
    });
    const t = setTimeout(() => req.destroy(Object.assign(new Error("timeout"), { name: "TimeoutError" })), Math.max(1000, timeout));
    req.on("error", (e) => { clearTimeout(t); reject(e); });
    req.end(data);
  });
}

const rootOf = (base) => String(base || "").replace(/\/+$/, "").replace(/\/v1$/, "");
const isHere = (root) => { try { return /^(127\.|localhost$|\[::1\]$)/.test(new URL(root).hostname); } catch (_) { return false; } };

// Is this address a real Ollama? LM Studio, llama.cpp… share the same entry of the settings but not this API.
const known = new Map();
async function is(base, key) {
  const root = rootOf(base), k = known.get(root);
  if (k && Date.now() - k.at < 5 * 60000) return k.yes;
  let yes = false;
  try { const r = await request(root + "/api/version", { key, timeout: 2000 }); yes = r.status === 200 && typeof r.data.version === "string"; } catch (_) { return false; }
  known.set(root, { at: Date.now(), yes });
  return yes;
}

// ---- context size ----
// Rough on purpose, a little high: about 3 characters a token in our languages, one in the scripts without spaces or with few merges.
function tokens(text) {
  const s = String(text || "");
  const wide = (s.match(/[Ѐ-῿⺀-￿]/g) || []).length;
  return Math.ceil((s.length - wide) / 3 + wide / 1.3);
}
const infos = new Map(), sizes = new Map();   // root + model -> what the model is; the size it runs with (or the most it took)
async function infoOf(root, model, key) {
  const k = root + " " + model, had = infos.get(k);
  if (had && Date.now() - had.at < 10 * 60000) return had;
  const out = { at: Date.now(), max: 0, perToken: 131072, bytes: 5 * GB };
  try {
    const { data } = await request(root + "/api/show", { method: "POST", body: { model }, key, timeout: 5000 });
    const mi = data.model_info || {}, a = mi["general.architecture"];
    const n = (f) => (typeof mi[a + "." + f] === "number" ? mi[a + "." + f] : 0);
    out.max = n("context_length");
    const heads = n("attention.head_count"), kv = n("attention.head_count_kv") || heads, head = n("attention.key_length") || (heads ? n("embedding_length") / heads : 0);
    if (n("block_count") && kv && head) out.perToken = 2 * n("block_count") * kv * head * 2;   // keys and values, 2 bytes each
    const tags = await request(root + "/api/tags", { key, timeout: 5000 });
    const m = (tags.data.models || []).find((x) => x.name === model || x.name === model + ":latest");
    if (m) { out.bytes = m.size || out.bytes; out.cloud = !!m.remote_model; }
  } catch (_) {}
  infos.set(k, out);
  return out;
}
// The most tokens this model can hold here: its own maximum, and what this computer's memory leaves once the model is loaded.
function room(info, root) {
  let most = MAX_CTX;
  if (!info.cloud) most = isHere(root) ? Math.floor((os.totalmem() * 0.7 - info.bytes) / info.perToken) : REMOTE_CTX;
  if (info.max) most = Math.min(most, info.max);
  most = Math.min(Math.max(most, Math.min(MIN_CTX, info.max || MIN_CTX)), MAX_CTX);
  return Math.floor(most / 1024) * 1024 || most;
}

const CUT = "\n[… passage retiré : trop long pour ce modèle …]\n";
const cutMiddle = (text, max) => {   // max: tokens
  const s = String(text || "");
  if (tokens(s) <= max) return s;
  const keep = Math.max(200, Math.floor(s.length * (max / tokens(s))) - CUT.length);
  return s.slice(0, Math.floor(keep * 0.5)) + CUT + s.slice(-Math.floor(keep * 0.5));
};
// A conversation that does not fit: its oldest messages go first, then the middle of what is left.
function shrink(system, history, max) {
  const sys = cutMiddle(system, Math.floor(max * 0.6));
  const left = max - tokens(sys);
  const h = history.slice();
  while (h.length > 1 && h.reduce((n, m) => n + tokens(m.text), 0) > left) h.shift();
  while (h.length > 1 && h[0].role === "assistant") h.shift();
  return { system: sys, history: h.map((m, i) => (i === h.length - 1 ? { ...m, text: cutMiddle(m.text, left) } : m)) };
}

// Same answer as providers.js's chatOnce. strict: a task that must not lose a word (a summary, a correction) fails with
// tooLong and room (tokens) rather than being cut; otherwise the answer carries cut: true.
async function chat({ base, key = "", model, system, history, maxTokens = 8192, timeout = 120000, strict = false, name = "Ollama" }) {
  const root = rootOf(base), k = root + " " + model, until = Date.now() + timeout;
  const info = await infoOf(root, model, key);
  const sys = Array.isArray(system) ? system.join("") : String(system || "");
  for (let attempt = 0; ; attempt++) {
    const used = sizes.get(k) || {};
    const max = Math.min(room(info, root), used.cap || MAX_CTX);
    const reserve = Math.min(maxTokens, 4096, Math.floor(max / 3));   // the answer takes its place in the same size
    const most = max - reserve;
    const images = history.reduce((n, m) => n + attachments.filesOf(m).filter((f) => /^image\//.test(f.mime)).length, 0) * 1000;
    let need = tokens(sys) + history.reduce((n, m) => n + tokens(m.text) + 8, 0) + images, cut = false, s = sys, h = history;
    if (need > most) {
      if (strict) return { status: 400, tooLong: true, room: most, body: { error: { message: "context length exceeded" } }, error: `Ce texte est trop long pour ${model} sur cet ordinateur.` };
      ({ system: s, history: h } = shrink(sys, history, most - images));
      need = most; cut = true;
    }
    let ctx = MIN_CTX;
    while (ctx < need + reserve) ctx *= 2;
    if (Date.now() - (used.at || 0) < STICKY_MS) ctx = Math.max(ctx, used.ctx || 0);
    ctx = Math.min(ctx, max);
    const r = await request(root + "/api/chat", { method: "POST", key, timeout: until - Date.now(), body: {
      model, stream: false, options: { num_ctx: ctx, num_predict: Math.max(reserve, Math.min(maxTokens, ctx - need)) },
      messages: [...(s ? [{ role: "system", content: s }] : []), ...h.map((m) => {
        const pics = attachments.filesOf(m).filter((f) => /^image\//.test(f.mime)).map((f) => f.data);
        return { role: m.role === "assistant" ? "assistant" : "user", content: String(m.text || ""), ...(pics.length ? { images: pics } : {}) };
      })],
    } });
    const err = String((r.data.error && (r.data.error.message || r.data.error)) || "");
    // not enough memory for this size after all: half of it
    if (r.status >= 500 && /memory|alloc/i.test(err) && ctx > MIN_CTX && attempt < 4) { sizes.set(k, { cap: Math.max(MIN_CTX, Math.floor(ctx / 2)) }); continue; }
    if (r.status !== 200) return { status: r.status, body: { error: { message: err } }, message: err };
    sizes.set(k, { ...used, ctx, at: Date.now() });
    const text = String((r.data.message && r.data.message.content) || "").replace(/<think>[\s\S]*?<\/think>/g, "").trim();
    return { status: 200, text, ...(cut ? { cut } : {}), usage: { prompt: r.data.prompt_eval_count || 0, out: r.data.eval_count || 0, cached: 0 } };
  }
}

// ---- the models of this computer (#516) ----
// Checked in December 2026 on https://ollama.com/library and https://huggingface.co/OpenLLM-France.
const SUGGESTED = [
  { id: "gemma3:1b", name: "Gemma 3 · 1B", sizeMb: 806, minRamGb: 4, about: "Très léger, pour un petit ordinateur" },
  { id: "ministral-3:3b", name: "Ministral 3 · 3B", sizeMb: 2954, minRamGb: 8, about: "Français (Mistral AI), rapide" },
  { id: "hf.co/OpenLLM-France/Lucie-7B-Instruct-v1.1-gguf", name: "Lucie · 7B", sizeMb: 4069, minRamGb: 12, about: "Français, entièrement open source (OpenLLM France)" },
  { id: "ministral-3:8b", name: "Ministral 3 · 8B", sizeMb: 6022, minRamGb: 16, about: "Français (Mistral AI), bon équilibre" },
  { id: "gpt-oss:20b", name: "gpt-oss · 20B", sizeMb: 13793, minRamGb: 32, about: "Les réponses les plus fines, pour un ordinateur puissant" },
];
const sameModel = (a, b) => { const n = (x) => String(x).toLowerCase().replace(/:latest$/, ""); return n(a) === n(b); };

// What the user may type: a name of Ollama's library, or a Hugging Face address (the page of a model, or one .gguf file of it).
function modelName(input) {
  let s = String(input || "").trim().replace(/^ollama\s+(run|pull)\s+/i, "");
  const hf = s.match(/^(?:https?:\/\/)?(?:www\.)?(?:huggingface\.co|hf\.co)\/([\w.-]+)\/([\w.-]+)(:[\w.-]+)?(?:\/(?:blob|resolve)\/[^/]+\/([^?#]+))?/i);
  if (hf) {
    if (/^(datasets|spaces|docs|models|collections)$/i.test(hf[1])) return "";
    const file = hf[4] ? decodeURIComponent(hf[4]) : "";
    if (file && !/^[\w.-]+\.gguf$/i.test(file)) return "";
    return `hf.co/${hf[1]}/${hf[2]}${file ? ":" + file : hf[3] || ""}`;
  }
  s = s.replace(/^https?:\/\/(www\.)?ollama\.com\/(library\/)?/i, "");
  return /^\w[\w.-]*(\/\w[\w.-]*)?(:[\w.-]+)?$/.test(s) && s.length <= 120 ? s : "";
}

const pulls = new Map();   // name -> { name, received, total, percent, error, ctrl }
async function running() { try { const r = await request(cfg.root + "/api/version", { timeout: 1500 }); return r.status === 200 ? String(r.data.version || "?") : ""; } catch (_) { return ""; } }

async function state() {
  const version = await running();
  let models = [];
  if (version) try {
    models = ((await request(cfg.root + "/api/tags", { timeout: 5000 })).data.models || []).map((m) => ({ name: String(m.name || ""), sizeMb: Math.round((m.size || 0) / 1e6), params: (m.details && m.details.parameter_size) || "" })).filter((m) => m.name);
  } catch (_) {}
  const ram = os.totalmem() / GB;
  const fits = SUGGESTED.filter((m) => m.minRamGb <= ram + 1);   // 16 GB are sold, a little less is seen
  return {
    running: !!version, version, models,
    pulls: [...pulls.values()].map(({ ctrl, ...p }) => p),
    suggested: SUGGESTED.map((m) => ({ ...m, fits: fits.includes(m), best: m === fits[fits.length - 1], installed: models.some((x) => sameModel(x.name, m.id)) })),
    setup: { offered: cfg.platform === "win32" && !version, present: !version && !!appPath(), link: "https://ollama.com/download", ...setupState },
  };
}

// One progress line of /api/pull at a time. Ollama keeps what it already has: a stopped download goes on from there.
async function pull(input) {
  const name = modelName(input);
  if (!name) return { error: "Je ne reconnais pas ce modèle. Donne son nom chez Ollama (par exemple ministral-3:3b) ou l'adresse de sa page Hugging Face." };
  if (!(await running())) return { error: "Ollama ne répond pas : ouvre-le, puis réessaie." };
  const had = pulls.get(name);
  if (had && !had.error) return { ok: true, name };
  const p = { name, received: 0, total: 0, percent: 0, error: "", ctrl: new AbortController() };
  pulls.set(name, p);
  p.done = (async () => {
    try {
      const res = await fetch(cfg.root + "/api/pull", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ model: name }), signal: AbortSignal.any([p.ctrl.signal, AbortSignal.timeout(6 * 3600000)]) });
      const layers = new Map();
      let buf = "", ok = false;
      const line = (l) => {
        if (!l.trim()) return;
        const d = JSON.parse(l);
        if (d.error) throw new Error(String(d.error));
        if (d.digest) layers.set(d.digest, { total: d.total || 0, done: d.completed || 0 });
        if (d.status === "success") ok = true;
        p.total = [...layers.values()].reduce((n, x) => n + x.total, 0);
        p.received = [...layers.values()].reduce((n, x) => n + x.done, 0);
        p.percent = p.total ? Math.floor((p.received / p.total) * 100) : 0;
      };
      const dec = new TextDecoder();
      for await (const c of res.body) { buf += dec.decode(c, { stream: true }); const ls = buf.split("\n"); buf = ls.pop(); ls.forEach(line); }
      line(buf);
      if (!ok) throw new Error("interrupted");
      pulls.delete(name);
      infos.clear();
      cfg.onPulled(name);
    } catch (e) {
      if (p.ctrl.signal.aborted) { pulls.delete(name); return; }
      const m = String(e.message || "");
      p.error = /not exist|not found|file does not|manifest|400|invalid/i.test(m) ? "Ollama ne trouve pas ce modèle. Vérifie son nom ou son adresse."
        : /space|disk/i.test(m) ? "Il n'y a plus assez de place sur le disque." : /not compatible|gguf|unsupported|newer version|requires/i.test(m) ? "Ollama ne sait pas lire ce modèle : choisis-en un au format GGUF, ou mets Ollama à jour." : "Le téléchargement s'est interrompu. Réessaie : il reprendra où il en était.";
      console.error("[Jarvis] Ollama, téléchargement de", name, ":", m.slice(0, 200));
    }
  })();
  return { ok: true, name };
}
function cancelPull(name) { const p = pulls.get(String(name || "")); if (p) { p.ctrl.abort(); pulls.delete(p.name); } return { ok: true }; }
async function remove(name) {
  try {
    const r = await request(cfg.root + "/api/delete", { method: "DELETE", body: { model: String(name || "") }, timeout: 30000 });
    return r.status === 200 || r.status === 404 ? { ok: true } : { error: "Ollama n'a pas pu supprimer ce modèle." };
  } catch (_) { return { error: "Ollama ne répond pas : ouvre-le, puis réessaie." }; }
}

// ---- installing Ollama on Windows (#517) ----
// Its official installer, run only when Windows finds its signature valid and it is Ollama's. The user goes through its window.
const SIGNER_RE = /(^|,\s*)O="?Ollama Inc\.?"?\s*(,|$)/;
const signedByOllama = (out) => { const [status, subject = ""] = String(out || "").trim().split(/\r?\n/); return status.trim() === "Valid" && SIGNER_RE.test(subject.trim()); };
const checkSignature = (file) => new Promise((ok) => execFile("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command",
  "$s = Get-AuthenticodeSignature -LiteralPath $env:JARVIS_CHECK; $s.Status; $s.SignerCertificate.Subject"],
{ windowsHide: true, timeout: 180000, env: { ...process.env, JARVIS_CHECK: file } }, (e, out) => ok(!e && signedByOllama(out))));
const runSetup = (file) => new Promise((ok, ko) => { const p = spawn(file, [], { stdio: "ignore" }); p.on("error", ko); p.on("exit", ok); });

// Already there but closed: opening it is enough.
function appPath() {
  if (cfg.platform !== "win32") return "";
  const p = path.join(process.env.LOCALAPPDATA || "", "Programs", "Ollama", "ollama app.exe");
  return process.env.LOCALAPPDATA && fs.existsSync(p) ? p : "";
}
function open() {
  const p = appPath();
  if (!p || installing) return { error: "Ollama n'est pas installé sur cet ordinateur." };
  try { const c = spawn(p, [], { detached: true, stdio: "ignore" }); c.on("error", () => {}); c.unref(); } catch (_) { return { error: "Ollama ne s'est pas ouvert." }; }
  setupState = { step: "start", percent: 100, error: "" };
  installing = started(60000).finally(() => { installing = null; });
  return { ok: true };
}
async function started(wait) {
  for (const until = Date.now() + wait; Date.now() < until; await new Promise((r) => setTimeout(r, 1500))) if (await running()) { known.clear(); setupState = { step: "", percent: 0, error: "" }; return; }
  setupState = { step: "", percent: 0, error: "Ollama ne répond pas encore. Ouvre-le depuis le menu Démarrer." };
}

let setupState = { step: "", percent: 0, error: "" }, installing = null;
function install({ check = checkSignature, run = runSetup, wait = 120000 } = {}) {
  if (cfg.platform !== "win32") return { error: "Sur cet ordinateur, installe Ollama depuis son site : ollama.com/download." };
  if (installing) return { ok: true };
  const dir = path.join(cfg.dataDir, "ollama-setup-" + crypto.randomBytes(4).toString("hex")), file = path.join(dir, "OllamaSetup.exe");
  setupState = { step: "download", percent: 0, error: "" };
  const fail = (msg, e) => { setupState = { step: "", percent: 0, error: msg }; console.error("[Jarvis] Installation d'Ollama :", (e && e.message) || msg); };
  installing = (async () => {
    try {
      fs.mkdirSync(dir, { recursive: true });
      try {
        const res = await fetch(cfg.setupUrl, { signal: AbortSignal.timeout(3 * 3600000) });
        if (!res.ok || !res.body) throw new Error("HTTP " + res.status);
        const total = +res.headers.get("content-length") || 0;
        const out = fs.createWriteStream(file);
        let got = 0;
        const broken = new Promise((_, ko) => out.on("error", ko));
        broken.catch(() => {});
        for await (const c of res.body) {
          got += c.length;
          if (!out.write(c)) await Promise.race([new Promise((r) => out.once("drain", r)), broken]);
          setupState.percent = total ? Math.floor((got / total) * 100) : 0;
        }
        await Promise.race([new Promise((r) => out.end(r)), broken]);
        if (total && got !== total) throw new Error("interrupted");
      } catch (e) { return fail(e.code === "ENOSPC" ? "Il n'y a plus assez de place sur le disque." : "Le téléchargement d'Ollama a échoué. Vérifie ta connexion, puis réessaie.", e); }
      setupState = { step: "check", percent: 100, error: "" };
      if (!(await check(file))) return fail("Le fichier téléchargé n'est pas signé par Ollama : Jarvis ne l'a pas ouvert.");
      setupState = { step: "window", percent: 100, error: "" };
      try { await run(file); } catch (e) { return fail("L'installateur d'Ollama ne s'est pas ouvert.", e); }
      setupState = { step: "start", percent: 100, error: "" };
      await started(wait);
    } finally { try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) {} installing = null; }
  })();
  return { ok: true, done: installing };
}

module.exports = { init, is, chat, tokens, state, pull, cancelPull, remove, install, open, modelName, sameModel, SUGGESTED, _test: { room, shrink, signedByOllama, pulls, sizes, infos, known } };
