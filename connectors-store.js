// Connectors: where a note or a message can be sent (E-mail, Notion, Slack, Discord, Teams, Google Chat, Webhook), several
// named ones per type, for every app (#545). A Notion connected in one click has no key here: `mcp` names its server (mcp.js).
// connectors.json keeps { id, type, name, ...settings that are not secret }; each secret stays in MES_CLES.txt
// under its own name (CONNECTOR_<ID>_TOKEN / _PASSWORD / _URL) and never goes back to the page.
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const connector = require("./connector");
const notionMcp = require("./notion-mcp");
const mailer = require("./mailer");
const mcp = require("./mcp");

const TYPES = ["email", "notion", "slack", "discord", "teams", "gchat", "webhook"];
const CHAT = ["slack", "discord", "teams", "gchat"];
const SECRET = { email: "PASSWORD", notion: "TOKEN", slack: "URL", discord: "URL", teams: "URL", gchat: "URL", webhook: "URL" };
const HOOKS = {
  slack: [/^https:\/\/hooks\.slack\.com\/(services|workflows|triggers)\/[^\s"'<>]{6,800}$/i, "Une adresse Slack commence par https://hooks.slack.com/…"],
  discord: [/^https:\/\/([a-z]+\.)?discord(app)?\.com\/api\/webhooks\/[^\s"'<>]{6,800}$/i, "Une adresse Discord commence par https://discord.com/api/webhooks/…"],
  teams: [/^https:\/\/[a-z0-9.-]+\.(logic\.azure\.com|webhook\.office\.com|powerplatform\.com)(:\d+)?\/[^\s"'<>]{6,1500}$/i, "Colle l'adresse donnée par le workflow Teams (elle contient logic.azure.com, powerplatform.com ou webhook.office.com)."],
  gchat: [/^https:\/\/chat\.googleapis\.com\/v1\/spaces\/[^\s"'<>]{6,800}$/i, "Une adresse Google Chat commence par https://chat.googleapis.com/v1/spaces/…"],
};
const WEBHOOK_URL = (u) => /^https:\/\/[^\s"'<>]{6,800}$/i.test(u) || /^http:\/\/(localhost|127\.0\.0\.1)[:/][^\s"'<>]{0,800}$/i.test(u);

let FILE = "", DIR = "", readKeys = () => ({}), saveKey = () => {}, removeKey = () => {};

function init(opts) {
  DIR = opts.dataDir;
  FILE = path.join(DIR, "connectors.json");
  readKeys = opts.readKeys;
  saveKey = opts.saveKey;
  removeKey = opts.removeKey || ((name) => saveKey("", name));
  migrate();
}

const keyName = (id, type) => "CONNECTOR_" + String(id).toUpperCase() + "_" + SECRET[type];
// the SMTP password is stored base64-encoded so that any character survives in MES_CLES.txt
const decode = (v) => (String(v || "").startsWith("b64:") ? Buffer.from(String(v).slice(4), "base64").toString("utf8") : String(v || ""));
const encode = (v) => "b64:" + Buffer.from(String(v).slice(0, 500), "utf8").toString("base64");

function readFile() {
  try {
    const d = JSON.parse(fs.readFileSync(FILE, "utf8"));
    return { ...d, connectors: Array.isArray(d.connectors) ? d.connectors.filter((c) => c && TYPES.includes(c.type) && /^[a-z0-9]{6,20}$/.test(c.id)) : [] };
  } catch (_) { return null; }
}
const read = () => readFile() || { connectors: [] };
function write(d) { fs.mkdirSync(DIR, { recursive: true }); fs.writeFileSync(FILE, JSON.stringify(d, null, 2), "utf8"); }
const newId = (taken) => { let id; do id = crypto.randomBytes(5).toString("hex"); while (taken.some((c) => c.id === id)); return id; };
const readJson = (name) => { try { return JSON.parse(fs.readFileSync(path.join(DIR, name), "utf8")) || {}; } catch (_) { return null; } };

// First launch with connectors: notion.json + NOTION_TOKEN and mail.json + SMTP_PASSWORD become one connector each.
// The old keys are removed only once the new file and keys read back as written.
function migrate() {
  if (readFile()) return;
  const keys = readKeys();
  const d = { connectors: [] };
  const moved = [];
  const notion = readJson("notion.json") || {};
  if (keys.NOTION_TOKEN) {
    const c = { id: newId(d.connectors), type: "notion", name: "Notion", meetingsDb: notion.meetingsDb || "", tasksDb: notion.tasksDb || "", hidden: Array.isArray(notion.hidden) ? notion.hidden : [] };
    d.connectors.push(c);
    moved.push(["NOTION_TOKEN", keyName(c.id, c.type), keys.NOTION_TOKEN]);
  }
  const mail = readJson("mail.json");
  if (mail && mail.host) {
    const c = { id: newId(d.connectors), type: "email", name: "E-mail", ...mailer.DEFAULTS };
    for (const k of Object.keys(mailer.DEFAULTS)) if (mail[k] !== undefined) c[k] = mail[k];
    d.connectors.push(c);
    if (keys.SMTP_PASSWORD) moved.push(["SMTP_PASSWORD", keyName(c.id, c.type), keys.SMTP_PASSWORD]);
  }
  for (const [, name, value] of moved) saveKey(value, name);
  write(d);
  const back = readFile(), now = readKeys();
  const ok = back && back.connectors.length === d.connectors.length && moved.every(([, name, value]) => now[name] === value);
  if (ok) for (const [old] of moved) removeKey(old);
  else try { fs.unlinkSync(FILE); } catch (_) {} // tried again at the next start, the old keys still there
  return ok;
}

// what the page may see: never a secret, only whether it is set
function view(c, keys = readKeys()) {
  const secret = !!keys[keyName(c.id, c.type)];
  const out = { id: c.id, type: c.type, name: c.name, description: c.description || "", template: c.template || null };
  if (c.type === "email") {
    for (const k of Object.keys(mailer.DEFAULTS)) out[k] = c[k] !== undefined ? c[k] : mailer.DEFAULTS[k];
    out.hasPassword = secret;
    out.ready = mailer.ready(out, secret);
  } else if (c.type === "notion") {
    const server = serverOf(c), on = !!(server || secret);
    Object.assign(out, { meetingsDb: c.meetingsDb || "", tasksDb: c.tasksDb || "", hidden: c.hidden || [], hasToken: secret, mcp: server ? server.id : "", connected: on, ready: !!(on && c.meetingsDb), tasks: !!(on && c.tasksDb) });
  } else {
    out.hasUrl = secret;
    if (c.type === "webhook") out.method = c.method === "GET" ? "GET" : "POST";
    out.ready = secret;
  }
  return out;
}
function list() { const keys = readKeys(); return read().connectors.map((c) => view(c, keys)); }

// the working server behind a Notion connected in one click, if any
const serverOf = (c) => (c.mcp && mcp.list().find((s) => s.id === c.mcp && s.enabled && !s.expired)) || null;
// the code that talks to this Notion: its MCP server, or the REST API with the user's own key
const notion = (c) => (c.mcp ? notionMcp : connector);

// for the server only: the settings with the secret, as connector.js / mailer.js take them
function full(id) {
  const c = read().connectors.find((x) => x.id === id);
  if (!c) return null;
  const secret = readKeys()[keyName(c.id, c.type)] || "";
  if (c.type === "email") return { ...mailer.DEFAULTS, ...c, password: decode(secret) };
  if (c.type === "notion") {
    const s = serverOf(c);
    return { meetingsDb: "", tasksDb: "", hidden: [], ...c, token: secret, mcp: s ? s.id : "", call: s && ((tool, args, ms) => mcp.direct(s.id, tool, args, ms)) };
  }
  return { ...c, url: secret };
}
const firstFull = (test) => { for (const c of list()) if (test(c)) return full(c.id); return null; };

const cleanName = (n) => String(n || "").replace(/[\r\n]+/g, " ").trim().slice(0, 60);

function create({ type, name } = {}) {
  if (!TYPES.includes(type)) return { error: "Type de connecteur inconnu." };
  name = cleanName(name);
  if (!name) return { error: "Donne un nom au connecteur." };
  const d = read();
  const c = { id: newId(d.connectors), type, name };
  if (type === "email") Object.assign(c, mailer.DEFAULTS);
  if (type === "notion") Object.assign(c, { meetingsDb: "", tasksDb: "", hidden: [] });
  if (type === "webhook") c.method = "POST";
  d.connectors.push(c);
  write(d);
  return { ok: true, connector: view(c) };
}

// Notion was just connected in one click: the meetings and tasks now go through it. The bases already chosen stay when this
// connection sees them; else the old key keeps working and a second entry is made.
async function linkNotion(serverId) {
  const d = read(), live = new Set(mcp.list().map((s) => s.id));
  if (d.connectors.some((c) => c.mcp === serverId)) return clearCaches();
  for (const c of d.connectors.filter((x) => x.type === "notion" && !(x.mcp && live.has(x.mcp)))) {
    if (c.meetingsDb) {
      const st = await notionMcp.status({ id: c.id, mcp: serverId, call: (tool, args, ms) => mcp.direct(serverId, tool, args, ms), meetingsDb: c.meetingsDb, tasksDb: "", hidden: [] });
      if (st.error) continue;
    }
    const now = read(), x = now.connectors.find((y) => y.id === c.id);
    if (!x) continue;
    x.mcp = serverId;
    write(now);
    removeKey(keyName(x.id, "notion")); // the same bases are read without it: "Débrancher" must leave nothing behind
    return clearCaches();
  }
  const now = read();
  now.connectors.push({ id: newId(now.connectors), type: "notion", name: "Notion", meetingsDb: "", tasksDb: "", hidden: [], mcp: serverId });
  write(now);
  clearCaches();
}
// at start: a connection whose link failed (no network at that moment) is tried again
function relink() {
  const linked = new Set(read().connectors.map((c) => c.mcp));
  for (const s of mcp.list()) if (s.oauth && s.service === "notion" && !linked.has(s.id)) linkNotion(s.id).catch(() => {});
}
const clearCaches = () => { connector.clearCache(); notionMcp.clearCache(); };

// An older "outil" (outils.json) becomes a service of every app; true once its address reads back as written.
function adopt({ type, name, description, method, url }) {
  const d = read();
  const c = { id: newId(d.connectors), type, name: cleanName(name) || type, description: String(description || "").slice(0, 600) };
  if (type === "webhook") c.method = method === "GET" ? "GET" : "POST";
  saveKey(url, keyName(c.id, type));
  if (readKeys()[keyName(c.id, type)] !== url) return false;
  d.connectors.push(c);
  write(d);
  return read().connectors.some((x) => x.id === c.id);
}

const cleanTemplate = (t) => (t && typeof t === "object" && String(t.body || "").trim() ? { subject: String(t.subject || "").replace(/[\r\n]+/g, " ").trim().slice(0, 300), body: String(t.body).slice(0, 5000) } : null);
// {titre} {date} {participants} {compte rendu}; a line about a missing value goes away with it
function fillTemplate(text, values) {
  return String(text || "").split("\n").filter((l) => !/\{participants\}/.test(l) || values.participants).join("\n").replace(/\{(titre|date|participants|compte rendu)\}/g, (_, k) => values[k] || "");
}

// b: { name?, ...settings of its type, and its secret (token, password or url) if changed }
async function update(id, b = {}) {
  const d = read();
  const c = d.connectors.find((x) => x.id === id);
  if (!c) return { error: "Connecteur introuvable.", status: 404 };
  const next = { ...c };
  if (b.name !== undefined) { next.name = cleanName(b.name); if (!next.name) return { error: "Donne un nom au connecteur." }; }
  if (b.description !== undefined) next.description = String(b.description || "").trim().slice(0, 600);
  if (b.template !== undefined) next.template = cleanTemplate(b.template);
  let secret = null;
  if (c.type === "notion") {
    const conf = connector.cleanConf(b);
    if (conf.error) return conf;
    Object.assign(next, conf);
    if (typeof b.token === "string" && b.token.trim()) {
      const tok = b.token.trim();
      if (!connector.tokenOk(tok)) return { error: "Cette clé ne ressemble pas à une clé Notion (elle commence par ntn_ ou secret_)." };
      const ck = await connector.checkToken(tok);
      if (!ck.ok) return { error: ck.error };
      secret = tok;
    }
  } else if (c.type === "email") {
    if (b.host !== undefined || b.fromEmail !== undefined) {
      const conf = mailer.cleanConf(b);
      if (conf.error) return conf;
      Object.assign(next, conf);
    }
    if (typeof b.password === "string" && b.password) secret = encode(b.password);
  } else {
    if (typeof b.url === "string" && b.url.trim()) {
      const u = b.url.trim();
      if (HOOKS[c.type] && !HOOKS[c.type][0].test(u)) return { error: HOOKS[c.type][1] };
      if (c.type === "webhook" && !WEBHOOK_URL(u)) return { error: "L'adresse du webhook doit commencer par https://" };
      secret = u;
    }
    if (c.type === "webhook" && b.method !== undefined) next.method = b.method === "GET" ? "GET" : "POST";
  }
  if (secret !== null) saveKey(secret, keyName(c.id, c.type));
  Object.assign(c, next);
  write(d);
  clearCaches();
  return { ok: true, connector: view(c) };
}

function remove(id) {
  const d = read();
  const c = d.connectors.find((x) => x.id === id);
  if (!c) return { error: "Connecteur introuvable.", status: 404 };
  d.connectors = d.connectors.filter((x) => x.id !== id);
  write(d);
  removeKey(keyName(c.id, c.type));
  clearCaches();
  return { ok: true };
}

const textToHtml = (text) => String(text || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/\n/g, "<br>");

// Slack, Discord, Teams and Google Chat each take a slightly different message body.
async function postChat(kind, url, text, again = "Recrée-la et rebranche l'outil.") {
  if (!text) return { error: "Le message est vide." };
  const names = { slack: "Slack", discord: "Discord", teams: "Teams", gchat: "Google Chat" };
  // Discord refuses messages over 2000 characters: long ones go in several parts.
  const parts = kind === "discord" ? (text.match(/[\s\S]{1,1990}/g) || []).slice(0, 5) : [text.slice(0, kind === "gchat" ? 4000 : 30000)];
  for (const part of parts) {
    let body;
    if (kind === "discord") body = { content: part, username: "Jarvis" };
    else if (kind === "teams") body = { type: "message", attachments: [{ contentType: "application/vnd.microsoft.card.adaptive", contentUrl: null, content: {
      $schema: "http://adaptivecards.io/schemas/adaptive-card.json", type: "AdaptiveCard", version: "1.4", body: [{ type: "TextBlock", text: part, wrap: true }] } }] };
    else body = { text: part };
    const res = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), signal: AbortSignal.timeout(30000) });
    if (!res.ok) {
      if ([401, 403, 404].includes(res.status)) return { error: names[kind] + " ne reconnaît pas cette adresse : elle a peut-être été supprimée. " + again };
      const detail = (await res.text().catch(() => "")).replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim().slice(0, 160);
      return { error: names[kind] + " refuse le message (" + res.status + ")" + (detail ? " : " + detail : "") + "." };
    }
  }
  return { ok: true, message: "Message publié sur " + names[kind] + "." };
}

async function postWebhook(url, method, args) {
  let res;
  if (method === "GET") {
    const u = new URL(url);
    for (const [k, v] of Object.entries(args)) u.searchParams.set(k, typeof v === "string" ? v : JSON.stringify(v));
    res = await fetch(u, { signal: AbortSignal.timeout(60000) });
  } else {
    res = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ ...args, source: "jarvis" }), signal: AbortSignal.timeout(60000) });
  }
  const body = (await res.text()).slice(0, 2000);
  if (!res.ok) return { error: `Le webhook a répondu une erreur (${res.status}).` };
  let msg = "";
  try { const j = JSON.parse(body); msg = j.message || j.text || j.result || ""; if (typeof msg !== "string") msg = JSON.stringify(msg); } catch (_) { msg = /^\s*</.test(body) ? "" : body; }
  return { ok: true, message: msg ? String(msg).slice(0, 400) : "C'est fait." };
}

const NET_ERRORS = {
  other: ["Le service met trop de temps à répondre.", "Impossible de joindre ce service (vérifie ta connexion)."],
  slack: ["Slack met trop de temps à répondre.", "Impossible de joindre Slack (vérifie ta connexion)."],
  webhook: ["Le webhook met trop de temps à répondre.", "Impossible de joindre le webhook (vérifie ta connexion)."],
};

// sends a message (text) or, for a webhook, the given fields, through a Slack or Webhook connector
async function post(c, text, args) {
  if (!c.url) return { error: "Colle d'abord l'adresse." };
  try {
    if (CHAT.includes(c.type)) return await postChat(c.type, c.url, text, "Recrée-la et colle-la dans le connecteur.");
    return await postWebhook(c.url, c.method, args || { text });
  } catch (e) { return { error: (NET_ERRORS[c.type] || NET_ERRORS.other)[e.name === "TimeoutError" ? 0 : 1] }; }
}

async function test(id) {
  const c = full(id);
  if (!c) return { error: "Connecteur introuvable.", status: 404 };
  if (c.type === "email") {
    if (!c.host || !c.fromEmail) return { error: "Configure d'abord le serveur d'envoi dans Réglages > Services." };
    const r = await mailer.send(c, c.password, { to: [c.fromEmail], subject: "Test d'envoi depuis Jarvis", html: "<p>Bonjour,</p><p>Si tu lis ce message, Jarvis sait envoyer des e-mails. 🎉</p>" });
    return r.error ? r : { ok: true, message: "E-mail de test envoyé à " + c.fromEmail + " : vérifie ta boîte." };
  }
  if (c.type === "notion") {
    if (c.mcp) { const r = await notionMcp.check(c); return r.ok ? { ok: true, message: "Notion répond : la connexion fonctionne." } : { error: r.error }; }
    if (!c.token) return { error: "Notion n'est pas encore branché : connecte-le dans Réglages > Services." };
    const r = await connector.checkToken(c.token);
    return r.ok ? { ok: true, message: "Notion répond : la clé fonctionne." } : { error: r.error };
  }
  const r = await post(c, "Test depuis Jarvis : ce connecteur fonctionne.", { event: "test", text: "Test depuis Jarvis : ce connecteur fonctionne." });
  return r.error ? r : { ok: true, message: CHAT.includes(c.type) ? r.message : "Le webhook a bien reçu le test." };
}

module.exports = { TYPES, CHAT, notion, linkNotion, relink, adopt, fillTemplate, init, migrate, list, full, firstFull, create, update, remove, test, post, postChat, postWebhook, textToHtml, keyName };
