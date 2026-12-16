// The model only proposes tool calls ([[OUTIL: …]]); nothing is sent until the user confirms.
const fs = require("fs");
const path = require("path");
const mailer = require("./mailer");
const store = require("./connectors-store");
const local = require("./local-tools");
const mcp = require("./mcp");
const activity = require("./activity");

let FILE = "", readKeys = () => ({}), saveKey = () => {};

function init(opts) {
  FILE = path.join(opts.dataDir, "outils.json");
  readKeys = opts.readKeys;
  saveKey = opts.saveKey;
  migrate();
}

// use: what Jarvis is told the tool is for when the user gave no description of their own.
const CHAT_FIELDS = "text (le message à publier, en texte simple)";
const KINDS = {
  slack: { label: "Slack : publier un message", fields: CHAT_FIELDS, use: "publier un message dans un canal Slack" },
  discord: { label: "Discord : publier un message", fields: CHAT_FIELDS, use: "publier un message dans un salon Discord" },
  teams: { label: "Teams : publier un message", fields: CHAT_FIELDS, use: "publier un message dans un canal Microsoft Teams" },
  gchat: { label: "Google Chat : publier un message", fields: CHAT_FIELDS, use: "publier un message dans un espace Google Chat" },
  "smtp-email": { label: "E-mail : envoyer depuis ta messagerie", use: "envoyer un e-mail depuis la boîte mail de l'utilisateur",
    fields: "to (adresse(s) e-mail du destinataire, séparées par des virgules), cc (copie, facultatif), subject (objet), text (le message, en texte simple)" },
  "notion-task": { label: "Notion : créer une tâche", use: "créer une tâche dans la base de tâches Notion",
    fields: "title (titre court de la tâche), due (échéance au format AAAA-MM-JJ, facultatif), description (détail, facultatif)" },
  webhook: { label: "Webhook (n8n, Make, Zapier…)" },
  "brevo-email": { label: "Brevo : envoyer un e-mail", use: "envoyer un e-mail avec Brevo", fields: "to (adresse e-mail du destinataire), subject (objet), text (le message, en texte simple)" },
  "brevo-contact": { label: "Brevo : ajouter un contact", use: "ajouter un contact dans Brevo", fields: "email, firstName (prénom), lastName (nom), listId (numéro de liste, facultatif)" },
};
const CHAT_KINDS = store.CHAT;

function read() {
  try {
    const d = JSON.parse(fs.readFileSync(FILE, "utf8"));
    return { tools: Array.isArray(d.tools) ? d.tools : [], brevo: d.brevo || {} };
  } catch (_) { return { tools: [], brevo: {} }; }
}
function write(d) { fs.writeFileSync(FILE, JSON.stringify(d, null, 2), "utf8"); }
const keyName = (id) => "OUTIL_" + id.toUpperCase().replace(/[^A-Z0-9]/g, "_") + "_URL";

// Before #545 a service had to be added twice: as a connector for the meetings, as a tool for the Dialogue. The tools
// become connectors, which every app uses; each one leaves outils.json only once its connector reads back.
function migrate() {
  for (const t of read().tools) {
    const url = CHAT_KINDS.includes(t.kind) || t.kind === "webhook";
    let ok = false;
    if (url) { const u = readKeys()[keyName(t.id)]; ok = !u || store.adopt({ type: t.kind, name: t.name, description: t.description, method: t.method, url: u }); }
    else if (t.kind === "smtp-email" || t.kind === "notion-task") ok = !t.description;
    if (!ok) continue;
    const d = read();
    d.tools = d.tools.filter((x) => x.id !== t.id);
    write(d);
    if (url) saveKey("", keyName(t.id));
  }
}

// What the Dialogue, the Assistant and the agents can do with the connected services: nothing to add by hand.
const slug = (s) => String(s).toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 24).replace(/-$/, "") || "service";
function usable() {
  const d = read(), out = [], ids = new Set();
  const add = (t) => { let id = t.id, n = 2; while (ids.has(id)) id = t.id + "-" + n++; ids.add(id); out.push({ ...t, id }); };
  // what the user wrote on an older tool of this kind still says when to use it
  const said = (kind) => (d.tools.find((t) => t.kind === kind && t.description) || {}).description || "";
  for (const c of store.list()) {
    if (c.type === "email" ? !c.ready : c.type === "notion" ? !c.tasks : !c.ready) continue;
    const kind = c.type === "email" ? "smtp-email" : c.type === "notion" ? "notion-task" : c.type;
    add({ id: "service-" + slug(c.name), name: c.name, kind, description: c.description || said(kind), connector: c.id });
  }
  if (readKeys().BREVO_API_KEY) for (const kind of ["brevo-email", "brevo-contact"]) {
    const mine = d.tools.filter((t) => t.kind === kind);
    for (const t of mine.length ? mine : [{ id: kind, name: KINDS[kind].label, description: "" }]) add({ id: t.id, name: t.name, kind, description: t.description });
  }
  return out;
}

function list() {
  const d = read();
  return { tools: usable(), brevo: { hasKey: !!readKeys().BREVO_API_KEY, senderEmail: d.brevo.senderEmail || "", senderName: d.brevo.senderName || "" } };
}

// "Débrancher" Brevo
function removeBrevo() {
  const d = read();
  d.brevo = {};
  d.tools = d.tools.filter((t) => !/^brevo-/.test(t.kind));
  write(d);
  saveKey("", "BREVO_API_KEY");
  return { ok: true };
}

function setBrevo({ key, senderEmail, senderName }) {
  const d = read();
  if (key !== undefined && String(key).trim()) {
    const k = String(key).trim();
    if (!/^xkeysib-[A-Za-z0-9-]{20,}$/.test(k)) return { error: "Une clé API Brevo commence par « xkeysib- » (Brevo → SMTP & API → Clés API)." };
    saveKey(k, "BREVO_API_KEY");
  }
  if (senderEmail !== undefined) {
    const e = String(senderEmail).trim();
    if (e && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e)) return { error: "L'adresse d'expéditeur n'est pas valide." };
    d.brevo.senderEmail = e;
  }
  if (senderName !== undefined) d.brevo.senderName = String(senderName).trim().slice(0, 80);
  write(d);
  return { ok: true };
}

// The user's own tools, then the local tools that act on the computer (local-tools.js, off by default).
// ...and the tools of the user's MCP servers (mcp.js), with the results of the calls they confirmed.
// o.results: false leaves out the recent MCP results, which server.js puts at the end of the prompt (#199).
function promptSection(o = {}) { return userToolsSection() + local.promptSection() + mcp.promptSection(o); }
function userToolsSection() {
  const tools = usable();
  // a Notion with a key only files meetings and tasks: the model must not claim more (#545)
  const partial = store.list().filter((c) => c.type === "notion" && c.hasToken && !c.mcp).map((c) => "« " + c.name + " »");
  const limits = (partial.length ? `\n\nNOTION PAR CLÉ (${partial.join(", ")}) : il ne sert qu'à ranger les réunions et créer des tâches. Tu ne peux ni chercher, ni lire, ni modifier ses pages.` : "")
    + (tools.length ? "\nCes outils envoient seulement : ils ne te donnent pas accès aux messages reçus." : "");
  if (!tools.length) return limits;
  let p = `\n\nOUTILS : tu peux PROPOSER une action avec les outils ci-dessous. Pour cela, ajoute tout à la fin de ta réponse
une balise [[OUTIL: identifiant | {"champ": "valeur"}]] (un objet JSON valide sur une ligne). L'utilisateur verra la proposition
et devra cliquer sur « Confirmer » : rien n'est fait avant. Dans ta réponse parlée, dis en une phrase ce que tu proposes et demande
de confirmer à l'écran ; ne dis jamais que c'est déjà fait. Ne lis pas la balise à voix haute. Propose un outil seulement si
l'utilisateur le demande ou si c'est clairement utile ; s'il manque une information indispensable (une adresse e-mail…), demande-la d'abord.
N'invente jamais d'adresse e-mail.\nOutils disponibles :`;
  for (const t of tools) {
    const { fields, use } = KINDS[t.kind];
    let about = t.description || use || "";
    if (about && !/[.!?…]$/.test(about)) about += ".";
    p += `\n- ${t.id} — ${t.name}${about ? " : " + about : ""}${fields ? " Champs : " + fields + "." : ""}`;
  }
  return p + limits;
}

function extract(raw) {
  const d = { tools: usable() };
  const proposals = [];
  // after an MCP result (untrusted data) everything proposed is flagged; what it wants to remember becomes a card (#493)
  const afterMcp = mcp.hasResults(), source = afterMcp ? mcp.resultsSource() : "";
  let text = String(raw || "");
  text = text.replace(/\[\[\s*OUTIL\s*:\s*([a-z0-9-]+)\s*\|?\s*([\s\S]*?)\]\]/gi, (_, id, json) => {
    const t = d.tools.find((x) => x.id === id.toLowerCase());
    const isLocal = !t && local.isLocal(id);
    const m = !t && !isLocal ? mcp.find(id) : null;
    if (!t && !isLocal && !m) return "";
    let args = {};
    try { args = JSON.parse(json.trim() || "{}"); } catch (_) { try { args = JSON.parse(json.trim().replace(/[“”]/g, '"')); } catch (__) { args = { texte: json.trim() }; } }
    if (!args || typeof args !== "object" || Array.isArray(args)) args = { valeur: args };
    const clean = {};
    for (const [k, v] of Object.entries(args).slice(0, 20)) clean[String(k).slice(0, 40)] = typeof v === "string" ? v.slice(0, 5000) : v;
    // local tools are checked and registered by server.js (local-tools.js), which knows whether the turn read untrusted content
    const flag = afterMcp ? { untrusted: true, source } : {};
    if (isLocal) proposals.push({ tool: id.toLowerCase(), local: true, args: clean, ...flag });
    else if (m) proposals.push({ tool: id.toLowerCase(), name: m.server.name + " · " + (m.tool.title || m.tool.name), kind: "mcp", args: clean, ...flag });
    else proposals.push({ tool: t.id, name: t.name, kind: t.kind, args: clean, ...flag });
    return "";
  }).trim();
  return { text, proposals, mcpSource: afterMcp ? source || "MCP" : "" };
}

async function run(id, args) {
  if (/^mcp-/.test(String(id))) return mcp.call(id, args);
  const t = usable().find((x) => x.id === id);
  const r = await runTool(id, args);
  // who it went to, never what it says (#507)
  if (t) activity.add({ type: "envoi", what: t.name, target: String((args && (args.to || args.email)) || ""), status: r.error ? "error" : "ok" });
  return r;
}
async function runTool(id, args) {
  const d = read(), keys = readKeys();
  const t = usable().find((x) => x.id === id);
  if (!t) return { error: "Cet outil n'existe plus." };
  const c = t.connector && store.full(t.connector);
  args = args && typeof args === "object" && !Array.isArray(args) ? args : {};
  try {
    if (t.kind === "webhook") return await store.postWebhook(c.url, c.method, args);
    if (CHAT_KINDS.includes(t.kind)) return await store.postChat(t.kind, c.url, chatText(args), "Recrée-la et colle-la dans le connecteur.");
    if (t.kind === "smtp-email") {
      const text = String(args.text || args.message || "");
      return await mailer.send(c, c.password, { to: args.to || args.email, cc: args.cc, subject: args.subject, html: textToHtml(text) });
    }
    if (t.kind === "notion-task") {
      const title = String(args.title || args.titre || args.text || "").trim();
      if (!title) return { error: "Il manque le titre de la tâche." };
      const r = await store.notion(c).createTasks(c, [{ title, due: String(args.due || ""), description: String(args.description || "") }], {}, "");
      return r.ok ? { ok: true, message: "Tâche « " + title.slice(0, 120) + " » créée dans Notion." } : { error: r.error };
    }
    const key = keys.BREVO_API_KEY;
    if (!key) return { error: "Cet outil n'existe plus." };
    const H = { "Content-Type": "application/json", accept: "application/json", "api-key": key };
    if (t.kind === "brevo-email") {
      const to = String(args.to || args.email || "").trim();
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(to)) return { error: "Adresse du destinataire invalide." };
      if (!d.brevo.senderEmail) return { error: "Indique l'adresse d'expéditeur Brevo dans les réglages." };
      const text = String(args.text || args.message || "");
      const html = "<div style=\"font-family:sans-serif;line-height:1.5\">" + textToHtml(text) + "</div>";
      const res = await fetch("https://api.brevo.com/v3/smtp/email", {
        method: "POST", headers: H, signal: AbortSignal.timeout(30000),
        body: JSON.stringify({ sender: { email: d.brevo.senderEmail, name: d.brevo.senderName || undefined }, to: [{ email: to }], subject: String(args.subject || "Message").slice(0, 200), htmlContent: html, textContent: text }),
      });
      const j = await res.json().catch(() => ({}));
      if (!res.ok) return { error: "Brevo refuse l'envoi : " + (j.message || res.status) };
      return { ok: true, message: "E-mail envoyé à " + to + "." };
    }
    if (t.kind === "brevo-contact") {
      const email = String(args.email || "").trim();
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) return { error: "Adresse e-mail du contact invalide." };
      const body = { email, updateEnabled: true, attributes: {} };
      if (args.firstName) body.attributes.FIRSTNAME = String(args.firstName);
      if (args.lastName) body.attributes.LASTNAME = String(args.lastName);
      if (args.listId && /^\d+$/.test(String(args.listId))) body.listIds = [Number(args.listId)];
      const post = () => fetch("https://api.brevo.com/v3/contacts", { method: "POST", headers: H, body: JSON.stringify(body), signal: AbortSignal.timeout(30000) });
      let res = await post();
      let j = await res.json().catch(() => ({}));
      // French Brevo accounts name these attributes PRENOM and NOM.
      if (!res.ok && /attribute/i.test(j.message || "") && Object.keys(body.attributes).length) {
        body.attributes = {};
        if (args.firstName) body.attributes.PRENOM = String(args.firstName);
        if (args.lastName) body.attributes.NOM = String(args.lastName);
        res = await post();
        j = await res.json().catch(() => ({}));
      }
      if (!res.ok) return { error: "Brevo refuse le contact : " + (j.message || res.status) };
      return { ok: true, message: "Contact " + email + " ajouté dans Brevo." };
    }
    return { error: "Type d'outil inconnu." };
  } catch (e) {
    return { error: e.name === "TimeoutError" ? "L'outil met trop de temps à répondre." : "Impossible de joindre l'outil (vérifie ta connexion)." };
  }
}

const textToHtml = store.textToHtml;
function chatText(args) {
  const t = args.text || args.message || args.texte || args.content;
  if (typeof t === "string" && t.trim()) return t.trim();
  return Object.entries(args).map(([k, v]) => k + " : " + (typeof v === "string" ? v : JSON.stringify(v))).join("\n");
}
module.exports = { init, list, setBrevo, removeBrevo, promptSection, extract, run, CHAT_KINDS };
