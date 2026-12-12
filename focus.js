
const fs = require("fs");
const path = require("path");
const { languageName } = require("./languages");

let FILE = "";
let complete = async () => ({ error: "IA indisponible." });
let toLauncher = () => {};
let toPage = () => {};
let session = null;
let timer = null;

const DEFAULT_DISTRACTIONS = "YouTube, Instagram, Facebook, TikTok, X, Twitter, Netflix, Reddit, Twitch, Prime Video, Disney+";

function init(opts) {
  FILE = path.join(opts.dataDir, "focus.json");
  // prompts are French; in another language the model is told to write in that language
  // agentId: the session's agent (#309), Jarvis by default
  complete = (prompt, agentId = "") => {
    const l = opts.getLanguage ? opts.getLanguage() : "fr";
    return opts.complete(l && l !== "fr" ? prompt + `\n\nIMPORTANT : écris tous les textes (étapes, bilan) en ${languageName(l)}, et non en français.` : prompt, { agentId });
  };
  toLauncher = opts.toLauncher;
  toPage = opts.toPage;
  const d = load();
  if (d.current && d.current.active && d.current.endsAt > Date.now()) { session = d.current; arm(); }
  else if (d.current && d.current.active) { session = d.current; finish("temps").catch(() => {}); }
}

function load() {
  try { return JSON.parse(fs.readFileSync(FILE, "utf8")); } catch (_) { return { distractions: DEFAULT_DISTRACTIONS, history: [] }; }
}
function store(patch) {
  const d = { ...load(), ...patch };
  fs.mkdirSync(path.dirname(FILE), { recursive: true });
  fs.writeFileSync(FILE, JSON.stringify(d, null, 2), "utf8");
  return d;
}

function patterns(list) {
  return String(list || "").split(/[,;\n]/).map((s) => s.trim()).filter(Boolean).slice(0, 40).flatMap((w) => {
    if (/^x$/i.test(w)) return [" / X", "x.com"];          // X shows up in browser titles as "… / X".
    if (/^twitter$/i.test(w)) return ["Twitter", "twitter.com"];
    return w.length >= 2 ? [w] : [];
  });
}

function publicState() {
  if (!session) return { active: false };
  const s = session;
  return {
    active: s.active, id: s.id, task: s.task, minutes: s.minutes, agentId: s.agentId || "", startedAt: s.startedAt, endsAt: s.endsAt, endedAt: s.endedAt || null,
    steps: s.steps, current: s.steps.findIndex((x) => !x.done), distractions: s.distractions.length,
    summary: s.summary || "", summaryPending: !!s.summaryPending, reason: s.reason || "",
  };
}

function push() {
  const st = publicState();
  toPage(st);
  toLauncher({ cmd: "focus", state: st.active ? { ...st, patterns: patterns(load().distractions) } : { active: false, ended: !!st.endedAt } });
  if (session && session.active) store({ current: session });
}

function arm() {
  clearTimeout(timer);
  if (session && session.active) timer = setTimeout(() => finish("temps").catch(() => {}), Math.max(0, session.endsAt - Date.now()));
}

function parseSteps(text) {
  const t = String(text || "");
  const m = t.match(/\[[\s\S]*\]/);
  if (m) {
    try {
      const arr = JSON.parse(m[0]).map((x) => String(typeof x === "string" ? x : x.text || x.step || "").trim()).filter(Boolean);
      if (arr.length) return arr.slice(0, 6);
    } catch (_) {}
  }
  const lines = t.split("\n").map((l) => l.replace(/^\s*(?:[-*•]|\d+[.)])\s*/, "").trim()).filter((l) => l && l.length < 160);
  return lines.slice(0, 5);
}

async function start({ task, minutes, distractions, agentId } = {}) {
  task = String(task || "").trim().slice(0, 500);
  agentId = /^[0-9a-z]{3,30}$/.test(String(agentId || "")) ? String(agentId) : "";
  minutes = Math.round(Number(minutes));
  if (!task) return { error: "Dis-moi sur quoi tu veux travailler." };
  if (!(minutes >= 5 && minutes <= 240)) return { error: "Choisis une durée entre 5 minutes et 4 heures." };
  if (session && session.active) return { error: "Une session de focus est déjà en cours." };
  if (typeof distractions === "string") store({ distractions: distractions.slice(0, 1000) });

  const prompt = `Découpe cette tâche de travail en 3 à 5 petites étapes concrètes, faisables en ${minutes} minutes au total.
Tâche : « ${task} »
Règles : étapes courtes (moins de 70 caractères), verbe d'action au début, en français, tutoiement implicite, dans l'ordre où les faire. La dernière étape peut être de relire ou conclure.
Réponds UNIQUEMENT par un tableau JSON de chaînes, sans aucun autre texte. Exemple : ["Ouvrir le document et relire le plan", "Rédiger l'introduction"]`;
  let steps = [];
  try {
    // Do not wait for the AI more than 15 s: start with simple steps instead.
    const r = await Promise.race([complete(prompt, agentId), new Promise((ok) => setTimeout(() => ok({ error: "lent" }), 15000))]);
    if (!r.error) steps = parseSteps(r.text);
  } catch (_) {}
  if (steps.length < 2) steps = ["Préparer ce qu'il te faut", task.length < 70 ? task : "Avancer sur la tâche", "Relire et conclure"];

  const now = Date.now();
  session = {
    id: new Date(now).toISOString().replace(/[:.]/g, "-"),
    active: true, task, minutes, agentId, startedAt: now, endsAt: now + minutes * 60000,
    steps: steps.map((text) => ({ text, done: false, at: null })), distractions: [],
  };
  arm();
  push();
  return { ok: true, state: publicState() };
}

function setStep(index, done = true) {
  if (!session || !session.active) return { error: "Aucune session en cours." };
  const st = session.steps[Number(index)];
  if (!st) return { error: "Étape inconnue." };
  st.done = !!done;
  st.at = st.done ? Date.now() : null;
  push();
  if (session.steps.every((x) => x.done)) setTimeout(() => { if (session && session.active) finish("fini").catch(() => {}); }, 1500);
  return { ok: true, state: publicState() };
}

function distracted(title) {
  if (!session || !session.active) return { ok: false };
  session.distractions.push({ at: Date.now(), title: String(title || "").slice(0, 120) });
  push();
  return { ok: true };
}

// Keep only the matched site name, never the full window title.
function siteOf(title) {
  const t = String(title || "");
  const found = String(load().distractions || DEFAULT_DISTRACTIONS).split(/[,;\n]/).map((s) => s.trim()).filter(Boolean)
    .find((w) => (/^x$/i.test(w) ? / \/ X\b|x\.com/.test(t) : t.toLowerCase().includes(w.toLowerCase())));
  return found || "autre";
}

async function finish(reason = "stop") {
  if (!session || !session.active) return { error: "Aucune session en cours." };
  clearTimeout(timer);
  const s = session;
  s.active = false;
  s.endedAt = Date.now();
  s.reason = reason;
  s.summaryPending = true;
  push();
  store({ current: null });

  const done = s.steps.filter((x) => x.done).map((x) => x.text);
  const todo = s.steps.filter((x) => !x.done).map((x) => x.text);
  const realMin = Math.max(1, Math.round((s.endedAt - s.startedAt) / 60000));
  const sites = {};
  for (const d of s.distractions) { const k = siteOf(d.title); sites[k] = (sites[k] || 0) + 1; }
  const prompt = `Fais un petit bilan bienveillant d'une session de travail en mode focus, en français, en tutoyant.
Tâche : « ${s.task} »
Durée prévue : ${s.minutes} min ; durée réelle : ${realMin} min (${reason === "fini" ? "toutes les étapes cochées" : reason === "temps" ? "temps écoulé" : "arrêtée avant la fin"}).
Étapes faites : ${done.length ? done.join(" ; ") : "aucune"}
Étapes non faites : ${todo.length ? todo.join(" ; ") : "aucune"}
Décrochages (site ou appli qui distrait ouvert) : ${s.distractions.length}${Object.keys(sites).length ? " (" + Object.entries(sites).map(([k, v]) => `${k} : ${v}`).join(", ") + ")" : ""}
Écris 3 à 5 phrases courtes : ce qui est accompli, les décrochages sans juger, et un conseil concret pour la prochaine fois (par exemple par où reprendre). Texte simple, pas de titre, pas de liste, pas d'emoji.`;
  let summary = "";
  try {
    const r = await complete(prompt, s.agentId || "");
    summary = r.error ? "" : String(r.text || "").trim();
  } catch (_) {}
  if (!summary) summary = `Tu as fait ${done.length} étape${done.length > 1 ? "s" : ""} sur ${s.steps.length} en ${realMin} minutes, avec ${s.distractions.length} décrochage${s.distractions.length > 1 ? "s" : ""}.`;
  s.summary = summary;
  s.summaryPending = false;
  const d = load();
  const entry = {
    id: s.id, task: s.task, minutes: s.minutes, agentId: s.agentId || "", realMinutes: realMin, startedAt: s.startedAt, endedAt: s.endedAt, reason,
    steps: s.steps, distractions: s.distractions.length, sites, summary,
  };
  store({ history: [entry, ...(d.history || [])].slice(0, 200) });
  if (session === s) push();
  return { ok: true, state: publicState() };
}

function info() {
  const d = load();
  return { state: publicState(), distractions: d.distractions || DEFAULT_DISTRACTIONS, defaultMinutes: d.defaultMinutes || 45, durations: d.durations || [25, 45, 60, 90], history: (d.history || []).slice(0, 30) };
}

function saveSettings({ defaultMinutes, distractions, durations } = {}) {
  const m = Math.round(Number(defaultMinutes));
  if (!(m >= 5 && m <= 240)) return { error: "Choisis une durée entre 5 et 240 minutes." };
  let list = (Array.isArray(durations) ? durations : []).map((x) => Math.round(Number(x))).filter((x) => x >= 5 && x <= 240);
  list = [...new Set(list)].sort((a, b) => a - b).slice(0, 8);
  if (!list.length) return { error: "Garde au moins une durée." };
  store({ defaultMinutes: m, durations: list, distractions: String(distractions || "").slice(0, 1000) || DEFAULT_DISTRACTIONS });
  return { ok: true };
}

function removeEntry(id) {
  const d = load();
  store({ history: (d.history || []).filter((h) => h.id !== id) });
  return { ok: true };
}

function resend() { if (session && session.active) push(); }

module.exports = { init, start, setStep, distracted, finish, info, saveSettings, removeEntry, resend, publicState, patterns };
