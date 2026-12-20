// Phone notifications on ntfy (#524, after #222): free, no Jarvis account, no Jarvis server to host: ntfy.sh or
// one's own ntfy. Receive only. Nothing private goes in the message: just that a summary, a task or an action is
// ready. Server, topic and optional token live in MES_CLES.txt (NTFY_SERVER, NTFY_TOPIC, NTFY_TOKEN), never on the page.
const crypto = require("crypto");

const DEFAULT_SERVER = "https://ntfy.sh";
const TOPIC_RE = /^[A-Za-z0-9_-]{1,64}$/;
// On the public ntfy.sh, anyone who knows the topic reads the messages: it must be long and random.
const PUBLIC_MIN = 20;
// The events the user may turn on (everything is off at first). The messages are fixed: no title, no content.
const EVENTS = {
  summary: ["Compte rendu prêt", "Ton compte rendu de réunion est prêt dans Jarvis."],
  command: ["Tâche terminée", "Ta tâche sur l'ordinateur est terminée dans Jarvis."],
  card: ["Action à valider", "Une action attend ta confirmation dans Jarvis."],
};
const EVENT_IDS = Object.keys(EVENTS);
const TEST = ["Test", "Les notifications de Jarvis fonctionnent."];

let deps = { readKeys: () => ({}), saveKey: () => {}, removeKey: () => {}, fetch: (...a) => fetch(...a) };
function init(d) { deps = { ...deps, ...d }; }

function config() {
  const k = deps.readKeys();
  const server = String(k.NTFY_SERVER || DEFAULT_SERVER).replace(/\/+$/, "");
  return { server, topic: k.NTFY_TOPIC || "", token: k.NTFY_TOKEN || "" };
}
const isPublic = (server) => /^https?:\/\/(www\.)?ntfy\.sh$/i.test(server);

// What the page may see: never the token; the topic only in part (it is a secret on ntfy.sh).
function view() {
  const c = config();
  return { configured: !!c.topic, server: c.server, topicHint: c.topic ? c.topic.slice(0, 4) + "…" + c.topic.slice(-3) : "", hasToken: !!c.token, public: isPublic(c.server) };
}

function randomTopic() {
  const abc = "abcdefghijkmnpqrstuvwxyz23456789";
  let s = "jarvis-";
  for (const b of crypto.randomBytes(22)) s += abc[b % abc.length];
  return s;
}

// { server?, topic?, token? }: an empty topic or token keeps the saved one; token "-" removes it.
function save(b = {}) {
  const old = config();
  const server = String(b.server || old.server || DEFAULT_SERVER).trim().replace(/\/+$/, "");
  const topic = String(b.topic || "").trim() || old.topic;
  if (!/^https?:\/\/[^\s/?#]+(\/[^\s?#]*)?$/i.test(server) || server.length > 200) return { error: "Adresse du serveur ntfy invalide : elle commence par https://" };
  if (!topic) return { error: "Choisis un topic (ou clique sur « Générer »)." };
  if (!TOPIC_RE.test(topic)) return { error: "Le topic ne peut contenir que des lettres, des chiffres, - et _ (64 au plus)." };
  if (isPublic(server) && topic.length < PUBLIC_MIN) return { error: `Sur ntfy.sh, n'importe qui peut lire un topic qu'il devine : choisis-en d'au moins ${PUBLIC_MIN} caractères (« Générer » en crée un), ou ton propre serveur.` };
  const token = String(b.token || "").trim();
  if (token && token !== "-" && !/^[\x21-\x7e]{1,200}$/.test(token)) return { error: "Jeton invalide." };
  if (server === DEFAULT_SERVER) deps.removeKey("NTFY_SERVER"); else deps.saveKey(server, "NTFY_SERVER");
  deps.saveKey(topic, "NTFY_TOPIC");
  if (token === "-") deps.removeKey("NTFY_TOKEN");
  else if (token) deps.saveKey(token, "NTFY_TOKEN");
  return { ok: true, ntfy: view() };
}

function clear() {
  for (const k of ["NTFY_SERVER", "NTFY_TOPIC", "NTFY_TOKEN"]) deps.removeKey(k);
  return { ok: true, ntfy: view() };
}

// Sends one message; { ok } or { error } (French). Never throws.
async function send({ title = "Jarvis", message = "", priority = 3, tags = [] } = {}) {
  const c = config();
  if (!c.topic) return { error: "ntfy n'est pas configuré." };
  const headers = { "Content-Type": "application/json" };
  if (c.token) headers.Authorization = "Bearer " + c.token;
  try {
    const res = await deps.fetch(c.server + "/", {
      method: "POST", headers, signal: AbortSignal.timeout(10000),
      body: JSON.stringify({ topic: c.topic, title: String(title).slice(0, 200), message: String(message).slice(0, 3500) || "—", priority, tags }),
    });
    if (res.ok) return { ok: true };
    if (res.status === 401 || res.status === 403) return { error: `Le serveur ntfy refuse l'envoi (${res.status}) : vérifie le jeton.`, status: res.status };
    if (res.status === 429) return { error: "Le serveur ntfy limite les envois (429) : réessaie plus tard.", status: 429 };
    return { error: `Le serveur ntfy répond une erreur ${res.status}.`, status: res.status };
  } catch (e) {
    return { error: e && e.name === "TimeoutError" ? "Le serveur ntfy ne répond pas." : "Impossible de joindre le serveur ntfy." };
  }
}

// Tells the phone that an event happened, only when the user turned that event on (events: { summary, command, card }).
// The message comes from EVENTS: fixed and generic, never a meeting title, a file name or any content.
// ok=false is for a task that failed (still generic: no command, no output).
async function notify(event, events, ok = true) {
  const e = EVENTS[event];
  if (!e || !events || events[event] !== true) return { skipped: true };
  if (!view().configured) return { skipped: true };
  const [title, message] = event === "command" && ok === false
    ? ["Tâche échouée", "Ta tâche sur l'ordinateur a échoué dans Jarvis."]
    : e;
  return send({ title, message });
}

const test = () => send({ title: TEST[0], message: TEST[1] });

module.exports = { init, config, view, save, clear, send, notify, test, randomTopic, EVENTS: EVENT_IDS, DEFAULT_SERVER, PUBLIC_MIN };
