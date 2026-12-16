// Activity (#507): what Jarvis and the agents did on this computer and outside, for the "Activité" window of the home page
// (public/activity-ui.js). One JSON line per action in activite.log: when, who, what, on what, how it was allowed, how it ended.
// Never the content (a message, a page, what a tool answered) nor a key. Entries older than 90 days go, here and in the
// two older journals (actions.log, agents.log).
const fs = require("fs");
const path = require("path");
const { AsyncLocalStorage } = require("async_hooks");

const KEEP_DAYS = 90, MAX_LINES = 20000, DAY = 86400000;
const TYPES = ["ordinateur", "fichiers", "commande", "web", "mcp", "envoi", "agent"];
let DIR = "", FILE = "", secrets = () => [], purgedAt = 0;

function init(o) {
  DIR = o.dataDir; FILE = path.join(DIR, "activite.log");
  if (o.secrets) secrets = o.secrets;
  purge();
}

// ---- who acts ----
// The agent answering: askGemini (server.js) runs inside as(), so whatever it starts, however deep, knows its name.
const acting = new AsyncLocalStorage();
const as = (name, fn) => acting.run(String(name || ""), fn);
const who = () => acting.getStore() || "Jarvis";

// ---- writing ----
const KEYLIKE = [
  /\b(sk|pk|rk|xox[abprs]|gh[pousr]|glpat|ntn|secret|AIza|gsk|hf|xkeysib)[-_][\w-]{8,}/g, /\bAIza[\w-]{20,}/g,
  /\b(Bearer|Basic)\s+[\w.~+/=-]{8,}/gi, /((?:api[-_]?key|token|password|passwd|pwd|secret|mot ?de ?passe)["']?\s*[=:]\s*)("[^"]*"|'[^']*'|\S+)/gi,
  /(:\/\/[^/\s:@]+:)[^@\s]+(?=@)/g,
];
function clean(s, n) {
  let t = String(s == null ? "" : s).replace(/\s+/g, " ").trim();
  let known = [];
  try { known = secrets(); } catch (_) {}
  for (const k of known) if (typeof k === "string" && k.length >= 8) t = t.split(k).join("•••");
  t = t.replace(KEYLIKE[3], "$1•••").replace(KEYLIKE[4], "$1•••").replace(KEYLIKE[0], "•••").replace(KEYLIKE[1], "•••").replace(KEYLIKE[2], "$1 •••");
  return t.slice(0, n);
}
// e: { type, what, target, auto: ran without asking, status: ok | error | refused | cancelled, agent }
function add(e) {
  if (!FILE) return;
  try {
    if (Date.now() - purgedAt > DAY) purge();
    const line = { at: new Date().toISOString(), agent: clean(e.agent || who(), 60), type: TYPES.includes(e.type) ? e.type : "ordinateur", what: clean(e.what, 80), target: clean(e.target, 200), auto: !!e.auto, status: e.status || "ok" };
    fs.appendFileSync(FILE, JSON.stringify(line) + "\n", "utf8");
  } catch (_) {}
}
// A line of actions.log (local-tools.js). by: clic, voix (+ " (contenu web)"), utilisateur; lecture, mode x, toujours, plan = nobody was asked.
function local(tool, name, target, result, by) {
  if (by === "plan" && /^ok/.test(result)) return;   // a step of something already noted as a whole
  const type = tool === "pc-commande" ? "commande" : /^pc-fichiers/.test(tool) ? "fichiers" : /^pc-(recherche|lire-page|navigateur|telecharger)/.test(tool) ? "web" : "ordinateur";
  add({ type, what: name, target, auto: !/^(clic|voix|utilisateur|page|raccourci)/.test(by),
    status: /^ok/.test(result) ? "ok" : /^refus/.test(result) ? "refused" : /^(annul|expir|rien en cours|actions annul)/.test(result) ? "cancelled" : "error" });
}

// ---- reading ----
function read({ max = 2000 } = {}) {
  let lines = [];
  try { lines = fs.readFileSync(FILE, "utf8").split("\n"); } catch (_) {}
  const out = [], from = Date.now() - KEEP_DAYS * DAY;
  for (let i = lines.length - 1; i >= 0 && out.length < max; i--) {
    if (!lines[i]) continue;
    try { const e = JSON.parse(lines[i]); if (Date.parse(e.at) >= from) out.push(e); } catch (_) {}
  }
  return out;
}

// Each journal starts its lines with the date: ISO, or {"at":"ISO.
function purge(now = Date.now()) {
  purgedAt = now;
  const limit = new Date(now - KEEP_DAYS * DAY).toISOString();
  for (const f of ["activite.log", "actions.log", "actions.log.1", "agents.log", "agents.old.log"]) {
    const file = path.join(DIR, f);
    try {
      const lines = fs.readFileSync(file, "utf8").split("\n").filter(Boolean);
      const kept = lines.filter((l) => { const at = (l.match(/^(?:\{"at":")?(\d{4}-\d\d-\d\dT[\d:.]+Z)/) || [])[1]; return !at || at >= limit; }).slice(-MAX_LINES);
      if (kept.length === lines.length) continue;
      fs.writeFileSync(file + ".tmp", kept.length ? kept.join("\n") + "\n" : "", "utf8");
      fs.renameSync(file + ".tmp", file);
    } catch (_) {}
  }
}

module.exports = { init, as, who, add, local, read, purge, TYPES, _test: { clean } };
