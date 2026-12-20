// Chat and summary providers. Speech-to-text (meetings, dictation) has its own engines in stt.js.

const attachments = require("./attachments");
const ollama = require("./ollama");
const appCode = require("./app-code");
const { spawn } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const PROVIDERS = {
  gemini: { name: "Gemini (Google, gratuit)", short: "Gemini", keyName: "GEMINI_API_KEY", keyHelp: "https://aistudio.google.com/apikey", free: true },
  groq: { name: "Groq (gratuit, très rapide)", short: "Groq", keyName: "GROQ_API_KEY", base: "https://api.groq.com/openai/v1", kind: "openai", keyHelp: "https://console.groq.com/keys", free: true },
  openai: { name: "OpenAI", short: "OpenAI", keyName: "OPENAI_API_KEY", base: "https://api.openai.com/v1", kind: "openai", keyHelp: "https://platform.openai.com/api-keys" },
  anthropic: { name: "Claude (Anthropic)", short: "Claude", keyName: "ANTHROPIC_API_KEY", base: "https://api.anthropic.com/v1", kind: "anthropic", def: "claude-opus-5-5", keyHelp: "https://platform.claude.com/settings/keys" },
  mistral: { name: "Mistral AI", short: "Mistral", keyName: "MISTRAL_API_KEY", base: "https://api.mistral.ai/v1", kind: "openai", def: "mistral-large-latest", keyHelp: "https://console.mistral.ai/api-keys" },
  openrouter: { name: "OpenRouter (des centaines de modèles)", short: "OpenRouter", keyName: "OPENROUTER_API_KEY", base: "https://openrouter.ai/api/v1", kind: "openai", keyHelp: "https://openrouter.ai/keys", free: true },
  ollama: { name: "Ollama (IA locale, sur ce PC)", short: "Ollama", keyName: "OLLAMA_API_KEY", base: "http://127.0.0.1:11434/v1", kind: "openai", keyOptional: true, free: true },
  custom: { name: "Autre service compatible OpenAI", short: "", keyName: "CUSTOM_API_KEY", kind: "openai", needsUrl: true, keyOptional: true },
  // The subscription (#565): Jarvis asks the CLI already connected to the user's plan, headless. No key, no API billing.
  "claude-sub": { name: "Claude (abonnement)", short: "Claude", kind: "cli", command: "claude", keyOptional: true, free: true },
  "openai-sub": { name: "ChatGPT (abonnement)", short: "ChatGPT", kind: "cli", command: "codex", keyOptional: true, free: true },
};

// Local inference servers (#279). All speak the OpenAI API; they are stored under the "ollama" provider with their address,
// so settings saved before this list existed keep working. The port tells which one an address is.
const LOCAL_INFERERS = [
  { id: "ollama", name: "Ollama", url: "http://127.0.0.1:11434/v1", port: 11434 },
  { id: "lmstudio", name: "LM Studio", url: "http://localhost:1234/v1", port: 1234 },
  { id: "llamacpp", name: "llama.cpp", url: "http://localhost:8080/v1", port: 8080 },
  { id: "jan", name: "Jan", url: "http://localhost:1337/v1", port: 1337 },
  { id: "strata", name: "Strata", url: "", port: 0 },
  { id: "other", name: "Autre (URL compatible OpenAI)", url: "", port: 0 },
];
// "LM Studio" for http://192.168.1.5:1234/v1, "" when the port is not a known one.
function localName(url) {
  try {
    const port = Number(new URL(url).port);
    const found = port && LOCAL_INFERERS.find((i) => i.port === port);
    return found ? found.name : "";
  } catch (_) { return ""; }
}
function hostnameOf(url) { try { return new URL(url).hostname; } catch (_) { return ""; } }
// These servers answer under /v1: "http://localhost:1234" is completed, any other path is kept.
function normalizeLocalUrl(url) {
  const u = String(url || "").trim().replace(/\/+$/, "");
  try { return new URL(u).pathname === "/" ? u + "/v1" : u; } catch (_) { return u; }
}
// The name shown for a provider, with the inferer's own name when an "ollama" entry points elsewhere.
function displayName(id, settings) {
  const p = PROVIDERS[id];
  if (id === "ollama") return (settings && settings.baseUrl && localName(settings.baseUrl)) || (settings && settings.baseUrl ? "Serveur local" : "Ollama");
  return p.name;
}

// Models a free key cannot use (#145), shown greyed with a "Payant" tag until the key proves otherwise.
// Checked in December 2026:
// - Gemini: "Free Tier: Not available" on https://ai.google.dev/gemini-api/docs/pricing (Pro, image, Omni, Gemini 4 Carbon/Neon/Argon, Genie, Lyria).
// - Groq: models tagged "Enterprise" (contact sales) on https://console.groq.com/docs/models; https://console.groq.com/docs/rate-limits lists the others.
// The services' own answers are remembered per key on top of this list (chain.js, reason "paid").
const PAID_ONLY = {
  gemini: /(^|[-\/])pro([-.]|$)|image|nano-banana|omni|^gemini-4-(carbon|neon|argon)|^genie|^lyria/i,
  groq: /^(llama-3\.1-8b-instant|llama-3\.3-70b-versatile|meta-models\/muse-spark-open|minimaxai\/minimax-m2\.7)$/i,
};
const paidOnly = (id, model) => !!(PAID_ONLY[id] && model && PAID_ONLY[id].test(String(model)));

function publicList() {
  return Object.entries(PROVIDERS).map(([id, p]) => ({
    id, name: p.name, needsUrl: !!p.needsUrl, keyOptional: !!p.keyOptional, keyHelp: p.keyHelp || "", defaultUrl: p.base || "", free: !!p.free,
  }));
}

function baseOf(id, settings) {
  const p = PROVIDERS[id];
  if (!p) return "";
  if (p.needsUrl || (id === "ollama" && settings.baseUrl)) return String(settings.baseUrl || p.base || "").replace(/\/+$/, "");
  return p.base;
}

function headersFor(id, key) {
  const p = PROVIDERS[id];
  if (p.kind === "anthropic") return { "Content-Type": "application/json", "x-api-key": key, "anthropic-version": "2026-10-21" };
  const h = { "Content-Type": "application/json" };
  if (key) h.Authorization = "Bearer " + key;
  if (id === "openrouter") { h["HTTP-Referer"] = "http://localhost"; h["X-Title"] = "Jarvis"; }
  return h;
}

function friendly(status, msg, name) {
  if (status === 401 || status === 403) return `${name} refuse la clé. Vérifie-la dans les réglages (Intelligence artificielle).`;
  if (status === 429) return `${name} : limite atteinte ou crédit épuisé. Réessaie plus tard.`;
  if (status === 404) return `${name} ne connaît pas ce modèle. Choisis-en un autre sous la barre de texte.`;
  if (status >= 500) return `${name} ne répond pas pour le moment. Réessaie dans un instant.`;
  if (!status) return `Impossible de joindre ${name}. ${msg || ""}`.trim();
  return `${name} : ${msg || "erreur " + status}`;
}

const AUDIO_RE = /whisper|voxtral|transcribe/i;

// A text-only model refusing the images of a request (#304), e.g. "glm-5.3 is not a multimodal model" (Scaleway, 400).
const NO_VISION_RE = /multi-?modal|vision|image/i;
function refusesImage(r) {
  if (!r || r.status !== 400) return false;
  let body = "";
  try { body = JSON.stringify(r.body || {}).slice(0, 2000); } catch (_) {}
  return NO_VISION_RE.test(`${r.error || ""} ${body}`);
}
// The same messages without their images (PDFs and text kept), to ask a text-only model again.
function withoutImages(history) {
  return history.map((m) => {
    if (!m || (!m.image && !(Array.isArray(m.files) && m.files.length))) return m;
    const { image, ...rest } = m;
    if (Array.isArray(rest.files)) rest.files = rest.files.filter((f) => !/^image\//.test(String(f.mime || "")));
    return rest;
  });
}
const hasImages = (history) => history.some((m) => attachments.filesOf(m).some((f) => /^image\//.test(String(f.mime || ""))));

// The rate-limit headers chain.js reads to pause a model (Groq, OpenAI, Anthropic, OpenRouter), lowercased.
const RATE_HEADER_RE = /^(retry-after|x-ratelimit-|anthropic-ratelimit-)/;
function rateHeaders(res) {
  const out = {};
  if (res && res.headers && typeof res.headers.forEach === "function") res.headers.forEach((v, k) => { if (RATE_HEADER_RE.test(k.toLowerCase())) out[k.toLowerCase()] = v; });
  return out;
}

async function listModels(id, settings, key, opts = {}) {
  const p = PROVIDERS[id];
  if (!p) return [];
  if (p.kind === "cli") return CLI_MODELS[id].map((m) => ({ id: m, name: m }));
  const base = baseOf(id, settings);
  if (!base) return [];
  const res = await fetch(`${base}/models` + (p.kind === "anthropic" ? "?limit=100" : ""), {
    headers: headersFor(id, key), signal: AbortSignal.timeout(opts.timeout || 15000),
  }).catch((err) => {
    if (id !== "ollama") throw err;
    // a local server that is not running: say which one, not "fetch failed"
    throw new Error(friendly(0, err.name === "TimeoutError" ? "(délai dépassé)" : "Vérifie qu'il est lancé et que son serveur local est démarré.", displayName(id, settings)));
  });
  if (!res.ok) {
    const data = await res.json().catch(() => ({}));
    const e = new Error(friendly(res.status, data.error && (data.error.message || data.error), displayName(id, settings)));
    e.status = res.status;
    throw e;
  }
  const data = await res.json();
  let list = (data.data || data.models || []).map((m) => ({ id: m.id || m.name, name: m.display_name || m.name || m.id }));
  if (opts.audio) list = list.filter((m) => AUDIO_RE.test(String(m.id)) && !/realtime|tts|diarize/.test(m.id));
  else if (id === "openai") list = list.filter((m) => /^(gpt|o\d|chatgpt)/.test(m.id) && !/audio|realtime|tts|transcribe|image|search|embedding|instruct/.test(m.id));
  if (id === "mistral" && !opts.audio) list = list.filter((m) => !/embed|moderation|ocr|voxtral/.test(m.id));
  if (!opts.audio && id === "groq") list = list.filter((m) => !AUDIO_RE.test(String(m.id)) && !/guard|orpheus|tts|playai/.test(m.id));
  list = list.filter((m) => m.id).sort((a, b) => (id === "anthropic" ? 0 : a.id.localeCompare(b.id)));
  // OpenRouter's free models (":free") first: they are the ones a free key can use.
  if (id === "openrouter") list.sort((a, b) => Number(/:free$/.test(b.id)) - Number(/:free$/.test(a.id)));
  return list;
}

// The label shown under each answer, e.g. "Groq · openai/gpt-oss-120b".
function label(id, settings, model) {
  const p = PROVIDERS[id];
  let name = p ? p.short : id;
  if (id === "ollama" && settings && settings.baseUrl) name = localName(settings.baseUrl) || hostnameOf(settings.baseUrl) || name;
  if (!name) { try { name = new URL(baseOf(id, settings)).hostname; } catch (_) { name = "?"; } }
  return model ? name + " · " + model : name;
}

async function defaultModel(id, settings, key) {
  const p = PROVIDERS[id];
  if (p.def) return p.def;
  const list = await listModels(id, settings, key).catch(() => []);
  if (id === "openai") {
    const pick = list.find((m) => /^gpt-[\d.]+-mini$/.test(m.id)) || list.find((m) => /^gpt-/.test(m.id));
    if (pick) return pick.id;
  }
  return list.length ? list[0].id : "";
}

const NO_IMAGE_NOTE = "\n\nCe modèle ne lit pas les images : la capture ou l'image jointe a été retirée. Réponds à partir du texte fourni (le texte de la fenêtre, s'il est donné) ; s'il ne suffit pas, dis simplement que tu ne peux pas voir l'image.";

// ---------- the subscription, through the headless CLI (#565) ----------
// One process per question: the conversation is written to stdin, the answer is read from stdout.
// The work happens in a throw-away folder, so nothing of the user's is touched, and the CLI's own
// history is left alone. Reading files is allowed (the joints), writing is not.

// Stable model names the CLIs accept: aliases for Claude Code (the plan decides the quota), the CLI's
// own default for Codex (no flag: empty model).
const CLI_MODELS = {
  "claude-sub": ["opus", "sonnet"],
  "openai-sub": [],
};

// The command line of the question, per CLI. claude: JSON output ({ result, is_error }), plan mode so
// nothing is written; codex: --json events, its sandbox is read-only by default, the check is skipped
// because the throw-away folder is not a git repo.
const CLI_SPEC = {
  "claude-sub": {
    // A light Claude Code (#574): the user's settings, hooks and plugins are what makes each launch
    // slow (11–18 s per answer, about 4 s with --setting-sources ""). Read still reads the joints,
    // plan mode still blocks any write.
    args: (model) => ["-p", "--output-format", "json", "--setting-sources", "", "--strict-mcp-config", "--permission-mode", "plan", "--tools", "Read", ...(model ? ["--model", model] : [])],
    // is_error: the CLI reports a quota or a login problem in the same JSON, "result" is then the message, not an answer.
    // A bad JSON (a wrapper printing a banner): the raw output stays readable.
    parse: (stdout) => {
      let j;
      try { j = JSON.parse(stdout); } catch (_) { return { text: stdout.trim() }; }
      const result = String((j && j.result) || "").trim();
      return j && j.is_error ? { error: result || String(j.subtype || "") || "erreur inconnue" } : { text: result };
    },
  },
  "openai-sub": {
    args: (model) => ["exec", "--json", "--skip-git-repo-check", ...(model ? ["-m", model] : [])],
    // JSONL events: the answer is the last "agent_message" item, unless the turn failed; without any event, the raw output
    parse: (stdout) => {
      let text = "", error = "", failed = false, events = false;
      for (const line of String(stdout).split(/\r?\n/)) {
        const s = line.trim();
        if (!s.startsWith("{")) continue;
        try {
          const e = JSON.parse(s);
          const item = e.item || {};
          events = true;
          if (e.type === "error" || e.type === "turn.failed") error = String(e.message || (e.error && e.error.message) || error);
          if (e.type === "turn.failed") failed = true;
          if (item.type === "agent_message" && item.text) text = item.text;
          else if (e.type === "agent_message" && e.message) text = e.message;
        } catch (_) {}
      }
      if (failed || (events && !text)) return { error: error || "erreur inconnue" };
      return { text: (text || stdout).trim() };
    },
  },
};

// The CLI's own name, for the messages: "Claude Code", "Codex".
const CLI_NAMED = { "claude-sub": "Claude Code", "openai-sub": "Codex" };

// Whether the CLI is installed on this computer (the same walk of PATH as App Code's harnesses).
function cliDetected(id, platform = process.platform, env = process.env) {
  const p = PROVIDERS[id];
  return !!(p && p.kind === "cli" && appCode.detectInPath(p.command, platform, env));
}

// The prompt: the system, then the conversation as a transcript. The joints (screens, PDFs) are written
// to the throw-away folder and given by path: the CLIs read their files from disk.
async function cliPrompt(id, system, history, dir) {
  const parts = [];
  const sys = Array.isArray(system) ? system.filter(Boolean).join("\n\n") : String(system || "").trim();
  if (sys) parts.push("Consignes que tu suis :\n" + sys);
  for (const m of history || []) {
    for (const f of attachments.filesOf(m)) {
      const ext = f.mime === "application/pdf" ? ".pdf" : "." + (String(f.mime).split("/")[1] || "bin").replace(/[^a-z0-9]/gi, "");
      const file = path.join(dir, "joint-" + (parts.length) + ext);
      await fs.promises.writeFile(file, Buffer.from(f.data, "base64")).catch(() => {});
      parts.push(`Pièce jointe (${f.mime}), lis-la si la question en a besoin : ${file}`);
    }
    const text = String(m.text || "").trim();
    if (text) parts.push((m.role === "assistant" ? "Assistant" : "Utilisateur") + " :\n" + text);
  }
  parts.push("Réponds maintenant, en une seule réponse en clair (pas de commande, pas d'écriture de fichier) : ton texte est donné tel quel à l'utilisateur.");
  return parts.join("\n\n");
}

// A readable message for the failures that matter to an abonnement (#41): quota, not connected, the rest.
function cliError(id, stderr, stdout) {
  const name = PROVIDERS[id].name, cli = CLI_NAMED[id];
  const t = `${stderr}\n${stdout}`;
  if (/usage limit|rate limit|limit reached|hit your .*limit|quota|exceeded/i.test(t)) return `${name} : limite d'utilisation de l'abonnement atteinte. Réessaie plus tard.`;
  if (/not logged in|please (log|sign) in|login|authentication|credentials|api key/i.test(t)) return `${name} n'est pas connecté. Ouvre « ${PROVIDERS[id].command} » dans un terminal, connecte-toi une fois, puis réessaie.`;
  const line = t.split(/\r?\n/).map((s) => s.trim()).filter(Boolean).pop() || "erreur inconnue";
  return `${name} (${cli}) : ${line.slice(0, 300)}`;
}

const cliMissing = (id) => `${PROVIDERS[id].name} : le CLI « ${PROVIDERS[id].command} » n'est pas installé sur cet ordinateur. Installe-le, connecte-toi une fois dans le terminal, puis réessaie.`;

// With one of these in the environment the CLIs bill the API instead of using the subscription.
const API_KEY_VARS = /^(ANTHROPIC_API_KEY|ANTHROPIC_AUTH_TOKEN|OPENAI_API_KEY|CODEX_API_KEY)$/i;
const cliEnv = (env) => Object.fromEntries(Object.entries(env).filter(([k]) => !API_KEY_VARS.test(k)));

// On Windows the CLI runs under cmd.exe: killing that one alone would leave the CLI running.
function killTree(child) {
  try {
    if (process.platform === "win32" && child.pid) spawn("taskkill", ["/pid", String(child.pid), "/t", "/f"], { windowsHide: true, stdio: "ignore" }).on("error", () => {});
    else child.kill();
  } catch (_) {}
}

// One argument on a CLI's command line: the flags and values come from this file or from a model name
// that chain.js has already checked against MODEL_RE. Anything else stays refused (never a shell issue).
const CLI_ARG_RE = /^[a-z0-9._:/@-]+$/i;
// The empty string passes (#574): it is the value of --setting-sources, meaning "no settings".
// On cmd.exe it has to be written as "" or the batch file drops it; null means a refused argument.
const cliArg = (a) => { const s = String(a); return s === "" ? '""' : CLI_ARG_RE.test(s) ? s : null; };
// A .cmd or .bat (what npm installs on Windows) needs cmd.exe: one clean line, the program quoted, the
// arguments bare (they are only flags and checked values). app-code's cmdArg targets question texts,
// not flags, and would quote-escape them (#565).
function cliSpawnSpec(command, args, platform = process.platform, env = process.env) {
  const file = appCode.resolveInPath(command, platform, env);
  if (!file) return { error: "notfound" };
  if (platform === "win32" && /\.(cmd|bat)$/i.test(file)) {
    const line = [`"${file}"`, ...args.map(cliArg).filter((a) => a !== null)].join(" ");
    return { cmd: env.ComSpec || env.COMSPEC || "cmd.exe", args: ["/d", "/s", "/c", `"${line}"`], verbatim: true };
  }
  return { cmd: file, args: args.slice(), verbatim: false };
}

async function cliChat(id, model, system, history, opts = {}) {
  const p = PROVIDERS[id];
  const platform = opts.platform || process.platform, env = opts.env || process.env;
  const dir = await fs.promises.mkdtemp(path.join(os.tmpdir(), "jarvis-cli-"));
  try {
    const sp = cliSpawnSpec(p.command, CLI_SPEC[id].args(model || ""), platform, env);
    if (sp.error) return { status: 0, error: cliMissing(id) };
    const prompt = await cliPrompt(id, system, history, dir);
    return await new Promise((resolve) => {
      let out = "", err = "", done = false, timedOut = false;
      const child = spawn(sp.cmd, sp.args, { cwd: dir, env: cliEnv(env), windowsHide: true, windowsVerbatimArguments: !!sp.verbatim, stdio: ["pipe", "pipe", "pipe"] });
      const timer = setTimeout(() => { timedOut = true; killTree(child); }, opts.timeout || 120000);
      const end = (r) => { if (!done) { done = true; clearTimeout(timer); resolve(r); } };
      child.stdout.on("data", (d) => { out += d; });
      child.stderr.on("data", (d) => { err += d; });
      child.on("error", () => end({ status: 0, error: `${p.name} : impossible de lancer « ${p.command} ».` }));
      child.on("close", (code) => {
        if (timedOut) return end({ status: 0, timedOut: true, error: `${p.name} : délai dépassé (${Math.round((opts.timeout || 120000) / 1000)} s).` });
        const r = out.trim() ? CLI_SPEC[id].parse(out) : {};
        // an answer needs both a clean exit and a text: anything else lets the next AI of the list answer
        if (r.error || code || !r.text) return end({ status: 0, error: cliError(id, r.error ? "" : err, r.error || r.text || "") });
        end({ status: 200, text: r.text });
      });
      child.stdin.on("error", () => {});
      child.stdin.end(prompt);
    });
  } finally {
    fs.rm(dir, { recursive: true, force: true }, () => {});
  }
}

// A model that refuses the images (#304) is asked once more without them, with the text it was given.
// The answer then carries noImage: true.
async function chat(id, settings, key, model, system, history, opts = {}) {
  const r = await chatOnce(id, settings, key, model, system, history, opts);
  if (!refusesImage(r) || !hasImages(history)) return r;
  const sys = Array.isArray(system) ? [...system.slice(0, -1), (system[system.length - 1] || "") + NO_IMAGE_NOTE] : (system || "") + NO_IMAGE_NOTE;
  const again = await chatOnce(id, settings, key, model, sys, withoutImages(history), opts);
  return { ...again, noImage: true, imageError: r.error };
}

const CACHED = { type: "ephemeral" };
async function chatOnce(id, settings, key, model, system, history, opts = {}) {
  const { maxTokens = 8192, timeout = 120000, strict = false } = opts;
  const p = PROVIDERS[id];
  const base = baseOf(id, settings);
  const shownName = displayName(id, settings);
  if (p.kind === "cli") return cliChat(id, model, system, history, opts);
  if (!base) return { status: 0, error: "Adresse du service manquante : complète-la dans les réglages." };
  if (!key && !p.keyOptional) return { status: 0, error: `Il me faut ta clé ${p.name} : ajoute-la dans les réglages (Intelligence artificielle).` };
  let res, data;
  try {
    if (p.kind === "anthropic") {
      const body = {
        model,
        max_tokens: Math.min(maxTokens, 16000),
        // parts that stay the same are cached (#199); below the model's minimum size Claude just doesn't cache
        system: Array.isArray(system)
          ? system.filter(Boolean).map((text) => ({ type: "text", text, cache_control: CACHED }))
          : system,
        // a dialogue (two parts): the history is cached too, up to the message before the last question (#491)
        messages: history.map((m, i) => ({
          role: m.role === "assistant" ? "assistant" : "user",
          content: Array.isArray(system) && i === history.length - 2 && String(m.text || "").trim() && !attachments.filesOf(m).length
            ? [{ type: "text", text: m.text, cache_control: CACHED }]
            : attachments.filesOf(m).length
            ? [...attachments.filesOf(m).map((f) => ({ type: f.mime === "application/pdf" ? "document" : "image", source: { type: "base64", media_type: f.mime, data: f.data } })), { type: "text", text: m.text }]
            : m.text,
        })),
      };
      const headers = headersFor(id, key);
      // Recent Claude models may refuse a request on safety grounds; this beta retries it server-side.
      if (/^claude-(opus-5|sonnet-5-5|fable)/.test(model)) {
        headers["anthropic-beta"] = "server-side-fallback-2026-07-01";
        body.fallbacks = "default";
      }
      res = await fetch(`${base}/messages`, { method: "POST", headers, body: JSON.stringify(body), signal: AbortSignal.timeout(timeout) });
      data = await res.json().catch(() => ({}));
      if (res.status !== 200) return { status: res.status, error: friendly(res.status, data.error && data.error.message, p.name), headers: rateHeaders(res), body: data };
      if (data.stop_reason === "refusal") return { status: 200, error: "Claude a refusé de répondre à cette demande." };
      const text = (data.content || []).filter((b) => b.type === "text").map((b) => b.text).join("").trim();
      const u = data.usage || {};
      const cached = u.cache_read_input_tokens || 0;
      return { status: 200, text, headers: rateHeaders(res), usage: { prompt: (u.input_tokens || 0) + cached + (u.cache_creation_input_tokens || 0), cached, out: u.output_tokens || 0 } };
    }
    // a real Ollama: its own API, the only one that takes a context size (#515)
    if (id === "ollama" && await ollama.is(base, key)) {
      const r = await ollama.chat({ base, key, model, system, history, maxTokens, timeout, strict });
      return r.status === 200 || r.tooLong ? r : { status: r.status, error: friendly(r.status, r.message, shownName), body: r.body };
    }
    res = await fetch(`${base}/chat/completions`, {
      method: "POST",
      headers: headersFor(id, key),
      signal: AbortSignal.timeout(timeout),
      body: JSON.stringify({
        model,
        messages: [{ role: "system", content: Array.isArray(system) ? system.join("") : system }, ...history.map((m) => ({
          role: m.role === "assistant" ? "assistant" : "user",
          content: attachments.filesOf(m).length
            ? [{ type: "text", text: m.text }, ...attachments.filesOf(m).map((f) => (f.mime === "application/pdf"
              ? { type: "file", file: { filename: f.name || "document.pdf", file_data: "data:application/pdf;base64," + f.data } }
              : { type: "image_url", image_url: { url: `data:${f.mime};base64,${f.data}` } }))]
            : m.text,
        }))],
        max_tokens: maxTokens,
      }),
    });
    data = await res.json().catch(() => ({}));
    if (res.status !== 200) return { status: res.status, error: friendly(res.status, data.error && (data.error.message || data.error), shownName), headers: rateHeaders(res), body: data };
    const c = data.choices && data.choices[0] && data.choices[0].message;
    const text = String((c && c.content) || "").replace(/<think>[\s\S]*?<\/think>/g, "").trim();
    const u = data.usage || {};
    return { status: 200, text, headers: rateHeaders(res), usage: { prompt: u.prompt_tokens || 0, out: u.completion_tokens || 0, cached: (u.prompt_tokens_details && u.prompt_tokens_details.cached_tokens) || 0 } };
  } catch (e) {
    return { status: 0, timedOut: e.name === "TimeoutError", error: friendly(0, e.name === "TimeoutError" ? "(délai dépassé)" : e.message, shownName) };
  }
}

// OpenRouter's remaining credit and free-model requests of the day, shown with its models in the settings.
async function openrouterKey(key) {
  if (!key) return null;
  try {
    const res = await fetch("https://openrouter.ai/api/v1/key", { headers: { Authorization: "Bearer " + key }, signal: AbortSignal.timeout(8000) });
    if (!res.ok) return null;
    const d = ((await res.json().catch(() => ({}))) || {}).data || {};
    const free = d.free_model_daily_requests || null;
    return {
      limit: typeof d.limit === "number" ? d.limit : null,
      remaining: typeof d.limit_remaining === "number" ? d.limit_remaining : null,
      usage: typeof d.usage === "number" ? d.usage : null,
      freeTier: !!d.is_free_tier,
      freeRequestsLeft: free && typeof free.remaining === "number" ? free.remaining : null,
    };
  } catch (_) { return null; }
}

module.exports = { LOCAL_INFERERS, localName, hostnameOf, normalizeLocalUrl, displayName, PROVIDERS, PAID_ONLY, paidOnly, publicList, listModels, defaultModel, chat, baseOf, label, rateHeaders, openrouterKey, refusesImage, withoutImages, hasImages, CLI_MODELS, CLI_SPEC, CLI_NAMED, CLI_ARG_RE, cliDetected, cliMissing, cliEnv, cliPrompt, cliError, cliChat, cliSpawnSpec };
