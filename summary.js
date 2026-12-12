// Meeting summaries and their templates. The text is written by the chat list of the settings (server.js), like the dialog.
const { languageName } = require("./languages");
let meetings = null;
let TPL_FILE = "";
let notify = () => {};
// complete(prompt, { agentId }) -> { text } or { error }, given by server.js.
let completeWith = async () => ({ error: "Aucune IA n'est configurée." });
const running = new Set();

const TEMPLATES = {
  reunion: {
    name: "Réunion",
    plan: `## Résumé
(deux à quatre phrases : l'objet de la réunion et ce qu'il faut en retenir)
## Points clés
## Décisions
## Actions
(une puce par action : **qui** — quoi — échéance si elle a été dite)
## Questions en suspens`,
  },
  client: {
    name: "Point client / projet",
    plan: `## Résumé
## Contexte et enjeux du client
## Ce qui a été présenté ou proposé
## Retours du client
## Décisions
## Prochaines étapes
(une puce par action : **qui** — quoi — échéance si elle a été dite)
## Points de vigilance`,
  },
  coaching: {
    name: "Séance de coaching",
    plan: `## Thème de la séance
## Ce que la personne a exploré
## Prises de conscience
## Engagements d'ici la prochaine séance
(une puce par engagement, formulé avec les mots de la personne quand c'est possible)
## Ressources évoquées
## Pistes pour la prochaine séance`,
  },
  decouverte: {
    name: "Entretien découverte",
    plan: `## La personne ou la structure
## Situation actuelle
## Besoins et difficultés
## Opportunités
## Suite convenue`,
  },
};

let getLanguage = () => "fr";
function init(opts) {
  meetings = opts.meetings;
  if (opts.dataDir) TPL_FILE = require("path").join(opts.dataDir, "modeles-synthese.json");
  if (opts.notify) notify = opts.notify;
  if (opts.complete) completeWith = opts.complete;
  if (opts.getLanguage) getLanguage = opts.getLanguage;
}

function readUser() {
  try { const d = JSON.parse(require("fs").readFileSync(TPL_FILE, "utf8")); return Array.isArray(d.templates) ? d.templates : []; } catch (_) { return []; }
}
function writeUser(list) {
  const fs = require("fs");
  fs.mkdirSync(require("path").dirname(TPL_FILE), { recursive: true });
  fs.writeFileSync(TPL_FILE, JSON.stringify({ templates: list }, null, 2), "utf8");
}
function allTemplates() {
  const user = readUser();
  const out = {};
  for (const [id, t] of Object.entries(TEMPLATES)) {
    const u = user.find((x) => x.id === id);
    out[id] = { name: (u && u.name) || t.name, plan: (u && u.plan) || t.plan, builtin: true, modified: !!u };
  }
  for (const u of user) if (!TEMPLATES[u.id] && u.name && u.plan) out[u.id] = { name: u.name, plan: u.plan, builtin: false, modified: false };
  return out;
}
function templates() {
  return Object.entries(allTemplates()).map(([id, t]) => ({ id, ...t }));
}
function saveTemplate({ id, name, plan } = {}) {
  name = String(name || "").trim().slice(0, 80);
  plan = String(plan || "").trim().slice(0, 6000);
  if (!name || !plan) return { error: "Donne un nom et un plan au modèle." };
  if (!TPL_FILE) return { error: "Impossible d'enregistrer." };
  id = /^[a-z0-9-]{2,40}$/.test(String(id || "")) ? id : "perso-" + Date.now().toString(36);
  const list = readUser().filter((x) => x.id !== id);
  list.push({ id, name, plan });
  writeUser(list);
  return { ok: true, id, templates: templates() };
}
function removeTemplate(id) {
  writeUser(readUser().filter((x) => x.id !== id));
  return { ok: true, templates: templates() };
}

function guessTemplate(m) {
  const t = String(m.title || "").toLowerCase();
  if (/coach|séance|seance/.test(t)) return "coaching";
  if (/découverte|decouverte|premier (rdv|rendez|échange|echange)/.test(t)) return "decouverte";
  if (/client|projet|devis|offre|proposition|kick/.test(t)) return "client";
  return "reunion";
}

const hhmm = (iso) => new Date(iso).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: "Europe/Paris" });

function transcriptText(m) {
  return (m.transcript || []).map((s) => `[${hhmm(s.at)}] ${s.speaker} : ${s.text}`).join("\n");
}

function buildPrompt(m, tpl) {
  const who = (m.attendees || []).map((a) => a.name || a.email).filter(Boolean);
  const when = m.eventStart || m.startedAt || m.createdAt;
  const lang = getLanguage() || "fr";
  return `Tu rédiges le compte rendu d'un rendez-vous, ${lang !== "fr" ? `EN ${languageName(lang).toUpperCase()} : traduis aussi les titres de section du plan` : "en français"}, pour l'utilisateur (« Moi » dans la transcription).

Titre : ${m.title || "Sans titre"}
Date : ${new Date(when).toLocaleString("fr-FR", { dateStyle: "full", timeStyle: "short", timeZone: "Europe/Paris" })}
Participants : Moi${who.length ? ", " + who.join(", ") : ""}

RÈGLES
- Les notes de l'utilisateur sont l'ossature : ce qu'il a noté est important, garde-le et complète-le avec la transcription.
- REPÈRE : chaque ligne qui reprend une note de l'utilisateur (même reformulée ou complétée) commence par le symbole ◆ juste après le tiret (« - ◆ texte ») ou en début de ligne. Les lignes qui viennent seulement de la transcription n'ont pas ce symbole. Ne mets jamais ◆ dans les titres.
- N'invente rien. Si une section n'a pas de contenu, écris « — » sous son titre.
- Reste concis et concret : des phrases courtes, des puces, les chiffres, noms et dates exacts.
- Format : markdown simple uniquement (## titres, - puces, **gras**). Pas de tableau, pas d'emoji, pas de titre principal.
- Les interlocuteurs non identifiés s'appellent « Interlocuteur 1 », « Interlocuteur 2 » : garde ces noms, ou utilise un prénom s'il est clair dans la transcription.

PLAN À SUIVRE
${tpl.plan}

NOTES DE L'UTILISATEUR
"""
${String(m.notes || "(aucune note)").slice(0, 40000)}
"""

TRANSCRIPTION
"""
${transcriptText(m).slice(-200000) || "(aucune transcription)"}
"""`;
}

// opts.agentId: the meeting's agent (#309), which writes its summary.
async function complete(prompt, opts = {}) {
  const r = await completeWith(prompt, opts);
  if (r.error) return { error: r.error };
  const text = String(r.text || "").replace(/^```(?:markdown)?\s*/i, "").replace(/```\s*$/, "").trim();
  return text ? { text, via: r.via } : { error: "Réponse vide de l'IA." };
}

async function generate(id, templateId) {
  const m = meetings.read(id);
  if (!m) return { error: "Note introuvable." };
  if (!(m.transcript || []).length && !String(m.notes || "").trim())
    return { error: "Rien à synthétiser : la note et la transcription sont vides." };
  if (running.has(id)) return { error: "La synthèse est déjà en cours." };
  const all = allTemplates();
  const tplId = all[templateId] ? templateId : all[m.summaryTemplate] ? m.summaryTemplate : guessTemplate(m);
  running.add(id);
  notify(id, { summaryStatus: "generating", summaryTemplate: tplId });
  try {
    const r = await complete(buildPrompt(m, all[tplId]), { agentId: m.agentId || "" });
    if (r.error) {
      notify(id, { summaryStatus: "error", summaryError: r.error });
      return { error: r.error };
    }
    const fresh = meetings.read(id);
    if (!fresh) return { error: "Note introuvable." };
    fresh.summary = r.text;
    fresh.summaryTemplate = tplId;
    fresh.summaryAt = new Date().toISOString();
    meetings.write(fresh);
    notify(id, { summaryStatus: "done", summary: fresh.summary, summaryTemplate: tplId, summaryAt: fresh.summaryAt });
    return { summary: fresh.summary, summaryTemplate: tplId, summaryAt: fresh.summaryAt };
  } finally {
    running.delete(id);
  }
}

function onTranscriptFinal(id) {
  const m = meetings.read(id);
  if (!m || m.summary || !(m.transcript || []).length) return;
  generate(id).catch(() => {});
}

function isRunning(id) { return running.has(id); }

module.exports = { complete, init, templates, saveTemplate, removeTemplate, generate, onTranscriptFinal, isRunning, transcriptText, TEMPLATES };
