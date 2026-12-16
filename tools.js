// The model only proposes tool calls ([[OUTIL: …]]); nothing is sent until the user confirms.
const fs = require("fs");
const path = require("path");
const mailer = require("./mailer");
const connector = require("./connector");
const store = require("./connectors-store");
const local = require("./local-tools");
const mcp = require("./mcp");
const activity = require("./activity");

let FILE = "", readKeys = () => ({}), saveKey = () => {};

function init(opts) {
  FILE = path.join(opts.dataDir, "outils.json");
  readKeys = opts.readKeys;
  saveKey = opts.saveKey;
}

// use: what Jarvis is told the tool is for when the user gave no description of their own.
// needs: what must be set up for the tool to work (url = an address kept in MES_CLES.txt).
const CHAT_FIELDS = "text (le message à publier, en texte simple)";
const KINDS = {
  slack: { label: "Slack : publier un message", needs: "url", fields: CHAT_FIELDS, use: "publier un message dans un canal Slack",
    url: /^https:\/\/hooks\.slack\.com\/(services|workflows|triggers)\/[^\s"'<>]{6,800}$/i, urlError: "Une adresse Slack commence par https://hooks.slack.com/…" },
  discord: { label: "Discord : publier un message", needs: "url", fields: CHAT_FIELDS, use: "publier un message dans un salon Discord",
    url: /^https:\/\/([a-z]+\.)?discord(app)?\.com\/api\/webhooks\/[^\s"'<>]{6,800}$/i, urlError: "Une adresse Discord commence par https://discord.com/api/webhooks/…" },
  teams: { label: "Teams : publier un message", needs: "url", fields: CHAT_FIELDS, use: "publier un message dans un canal Microsoft Teams",
    url: /^https:\/\/[a-z0-9.-]+\.(logic\.azure\.com|webhook\.office\.com|powerplatform\.com)(:\d+)?\/[^\s"'<>]{6,1500}$/i, urlError: "Colle l'adresse donnée par le workflow Teams (elle contient logic.azure.com, powerplatform.com ou webhook.office.com)." },
  gchat: { label: "Google Chat : publier un message", needs: "url", fields: CHAT_FIELDS, use: "publier un message dans un espace Google Chat",
    url: /^https:\/\/chat\.googleapis\.com\/v1\/spaces\/[^\s"'<>]{6,800}$/i, urlError: "Une adresse Google Chat commence par https://chat.googleapis.com/v1/spaces/…" },
  "smtp-email": { label: "E-mail : envoyer depuis ta messagerie", needs: "smtp", use: "envoyer un e-mail depuis la boîte mail de l'utilisateur",
    fields: "to (adresse(s) e-mail du destinataire, séparées par des virgules), cc (copie, facultatif), subject (objet), text (le message, en texte simple)" },
  "notion-task": { label: "Notion : créer une tâche", needs: "notion", use: "créer une tâche dans la base de tâches Notion",
    fields: "title (titre court de la tâche), due (échéance au format AAAA-MM-JJ, facultatif), description (détail, facultatif)" },
  webhook: { label: "Webhook (n8n, Make, Zapier…)", needs: "url" },
  "brevo-email": { label: "Brevo : envoyer un e-mail", needs: "brevo", use: "envoyer un e-mail avec Brevo", fields: "to (adresse e-mail du destinataire), subject (objet), text (le message, en texte simple)" },
  "brevo-contact": { label: "Brevo : ajouter un contact", needs: "brevo", use: "ajouter un contact dans Brevo", fields: "email, firstName (prénom), lastName (nom), listId (numéro de liste, facultatif)" },
};
const CHAT_KINDS = ["slack", "discord", "teams", "gchat"];
const usesUrl = (kind) => !!(KINDS[kind] && KINDS[kind].needs === "url");

function read() {
  try {
    const d = JSON.parse(fs.readFileSync(FILE, "utf8"));
    return { tools: Array.isArray(d.tools) ? d.tools : [], brevo: d.brevo || {} };
  } catch (_) { return { tools: [], brevo: {} }; }
}
function write(d) { fs.writeFileSync(FILE, JSON.stringify(d, null, 2), "utf8"); }
const keyName = (id) => "OUTIL_" + id.toUpperCase().replace(/[^A-Z0-9]/g, "_") + "_URL";

// the e-mail and Notion task tools use the first E-mail connector ready / Notion connector with a task base
const mailConnector = () => store.firstFull((c) => c.type === "email" && c.ready);
const taskConnector = () => store.firstFull((c) => c.type === "notion" && c.tasks);
function setup(keys) {
  return { brevo: !!keys.BREVO_API_KEY, smtp: !!mailConnector(), notion: !!taskConnector() };
}
// what is missing for this tool to work, or "" when it is ready
function missing(t, keys, s) {
  const k = KINDS[t.kind];
  if (!k) return "kind";
  if (k.needs === "url") return keys[keyName(t.id)] ? "" : "url";
  return s[k.needs] ? "" : k.needs;
}

function list() {
  const d = read(), keys = readKeys(), s = setup(keys);
  return {
    tools: d.tools.map((t) => {
      const m = missing(t, keys, s);
      return { id: t.id, name: t.name, description: t.description, kind: t.kind, method: t.method || "POST", ready: !m, missing: m };
    }),
    brevo: { hasKey: s.brevo, senderEmail: d.brevo.senderEmail || "", senderName: d.brevo.senderName || "" },
    setup: s,
    kinds: Object.entries(KINDS).map(([id, k]) => ({ id, label: k.label, needs: k.needs })),
  };
}

function add({ name, description, kind, method, url }) {
  name = String(name || "").trim().slice(0, 60);
  description = String(description || "").trim().slice(0, 600);
  if (!KINDS[kind]) return { error: "Type d'outil inconnu." };
  if (!name) return { error: "Donne un nom à l'outil." };
  if (usesUrl(kind)) {
    url = String(url || "").trim();
    if (KINDS[kind].url) { if (!KINDS[kind].url.test(url)) return { error: KINDS[kind].urlError }; }
    else if (!/^https:\/\/[^\s"'<>]{6,800}$/i.test(url) && !/^http:\/\/(localhost|127\.0\.0\.1)[:/][^\s"'<>]{0,800}$/i.test(url)) return { error: "L'adresse du webhook doit commencer par https://" };
  }
  if (kind === "webhook" && !description) return { error: "Explique en une phrase quand Jarvis doit s'en servir (et quelles informations envoyer)." };
  const d = read();
  const base = name.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 24) || "outil";
  let id = base, i = 2;
  while (d.tools.some((t) => t.id === id)) id = base + "-" + i++;
  d.tools.push({ id, name, description, kind, method: method === "GET" ? "GET" : "POST" });
  if (usesUrl(kind)) saveKey(url, keyName(id));
  write(d);
  return { ok: true, id };
}

function remove(id) {
  const d = read();
  const t = d.tools.find((x) => x.id === id);
  if (!t) return { error: "Outil introuvable." };
  d.tools = d.tools.filter((x) => x.id !== id);
  if (usesUrl(t.kind)) saveKey("", keyName(id));
  write(d);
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
  const d = read(), keys = readKeys(), s = setup(keys);
  const usable = d.tools.filter((t) => !missing(t, keys, s));
  if (!usable.length) return "";
  let p = `\n\nOUTILS : tu peux PROPOSER une action avec les outils ci-dessous. Pour cela, ajoute tout à la fin de ta réponse
une balise [[OUTIL: identifiant | {"champ": "valeur"}]] (un objet JSON valide sur une ligne). L'utilisateur verra la proposition
et devra cliquer sur « Confirmer » : rien n'est fait avant. Dans ta réponse parlée, dis en une phrase ce que tu proposes et demande
de confirmer à l'écran ; ne dis jamais que c'est déjà fait. Ne lis pas la balise à voix haute. Propose un outil seulement si
l'utilisateur le demande ou si c'est clairement utile ; s'il manque une information indispensable (une adresse e-mail…), demande-la d'abord.
N'invente jamais d'adresse e-mail.\nOutils disponibles :`;
  for (const t of usable) {
    const { fields, use } = KINDS[t.kind];
    let about = t.description || use || "";
    if (about && !/[.!?…]$/.test(about)) about += ".";
    p += `\n- ${t.id} — ${t.name}${about ? " : " + about : ""}${fields ? " Champs : " + fields + "." : ""}`;
  }
  return p;
}

function extract(raw) {
  const d = read();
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
  const t = read().tools.find((x) => x.id === id);
  const r = await runTool(id, args);
  // who it went to, never what it says (#507)
  if (t) activity.add({ type: "envoi", what: t.name, target: String((args && (args.to || args.email)) || ""), status: r.error ? "error" : "ok" });
  return r;
}
async function runTool(id, args) {
  const d = read(), keys = readKeys();
  const t = d.tools.find((x) => x.id === id);
  if (!t) return { error: "Cet outil n'existe plus." };
  args = args && typeof args === "object" && !Array.isArray(args) ? args : {};
  try {
    if (t.kind === "webhook") {
      const url = keys[keyName(t.id)];
      if (!url) return { error: "L'adresse de ce webhook manque : rebranche l'outil dans les réglages." };
      return await store.postWebhook(url, t.method, args);
    }
    if (CHAT_KINDS.includes(t.kind)) {
      const url = keys[keyName(t.id)];
      if (!url) return { error: "L'adresse de ce canal manque : rebranche l'outil dans les réglages." };
      return await store.postChat(t.kind, url, chatText(args));
    }
    if (t.kind === "smtp-email") {
      const c = mailConnector();
      if (!c) return { error: "Configure d'abord le serveur d'envoi dans Réglages > Connecteurs et outils > E-mail." };
      const text = String(args.text || args.message || "");
      return await mailer.send(c, c.password, { to: args.to || args.email, cc: args.cc, subject: args.subject, html: textToHtml(text) });
    }
    if (t.kind === "notion-task") {
      const title = String(args.title || args.titre || args.text || "").trim();
      if (!title) return { error: "Il manque le titre de la tâche." };
      const c = taskConnector();
      if (!c) return { error: "Choisis ta base de tâches dans Réglages > Connecteurs et outils." };
      const r = await connector.createTasks(c, [{ title, due: String(args.due || ""), description: String(args.description || "") }], {}, "");
      return r.ok ? { ok: true, message: "Tâche « " + title.slice(0, 120) + " » créée dans Notion." } : { error: r.error };
    }
    const key = keys.BREVO_API_KEY;
    if (!key) return { error: "La clé Brevo manque : ajoute-la dans les réglages (Connecteurs et outils)." };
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
module.exports = { init, list, add, remove, setBrevo, promptSection, extract, run, CHAT_KINDS };
