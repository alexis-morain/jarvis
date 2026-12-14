// Notion connector. Each call gets the connector's settings: { id, token, meetingsDb, tasksDb, hidden }.
// The key comes from MES_CLES.txt (connectors-store.js) and never goes back to the page.
const API = process.env.JARVIS_NOTION_API || "https://api.notion.com/v1"; // Overridable for tests only.
const VERSION = "2022-06-28";
const optionsCache = new Map();

function clearCache() { optionsCache.clear(); dbCache.clear(); }

const plain = (rt) => (rt || []).map((t) => t.plain_text || "").join("").trim();
const cleanId = (s) => String(s || "").replace(/-/g, "").toLowerCase();
const idOk = (s) => /^[0-9a-f]{32}$/.test(cleanId(s));

async function api(method, p, body, token, timeout = 45000) {
  if (!token) return { error: "Notion n'est pas encore branché : ajoute ta clé dans Réglages > Connecteurs et outils." };
  try {
    const res = await fetch(API + p, {
      method,
      headers: { Authorization: "Bearer " + token, "Notion-Version": VERSION, "Content-Type": "application/json" },
      body: body ? JSON.stringify(body) : undefined,
      signal: AbortSignal.timeout(timeout),
    });
    const data = await res.json().catch(() => ({}));
    if (res.ok) return data;
    if (res.status === 401) return { error: "Notion refuse la clé : vérifie-la dans les réglages (elle commence par ntn_ ou secret_)." };
    if (res.status === 404) return { error: "Notion ne trouve pas cette page ou cette base : ouvre-la dans Notion, ⋯ > Connexions, et ajoute ton intégration.", status: 404 };
    if (res.status === 429) return { error: "Notion demande de ralentir : réessaie dans une minute." };
    return { error: "Notion : " + (data.message || "erreur " + res.status), status: res.status };
  } catch (e) {
    return { error: e.name === "TimeoutError" ? "Notion met trop de temps à répondre." : "Impossible de joindre Notion (vérifie ta connexion)." };
  }
}

async function queryAll(token, dbId, body = {}, max = 600) {
  const out = [];
  let cursor;
  do {
    const r = await api("POST", `/databases/${dbId}/query`, { page_size: 100, ...body, ...(cursor ? { start_cursor: cursor } : {}) }, token);
    if (r.error) return r;
    out.push(...(r.results || []));
    cursor = r.has_more ? r.next_cursor : null;
  } while (cursor && out.length < max);
  return out;
}

const dbCache = new Map();
// keyed by key and base: two connectors may see the same base through different workspaces
async function getDb(token, id) {
  id = cleanId(id);
  const k = String(token).slice(-12) + ":" + id;
  if (dbCache.has(k)) return dbCache.get(k);
  const r = await api("GET", "/databases/" + id, null, token);
  if (!r.error) dbCache.set(k, r);
  return r;
}

const titleOf = (page) => {
  for (const v of Object.values(page.properties || {})) if (v.type === "title") return plain(v.title);
  return "";
};
const propOfType = (db, type) => Object.entries(db.properties || {}).find(([, v]) => v.type === type);
// a page of a linked base, as the page shows it: links let the page narrow one relation by another (client → its projects)
const pageOption = (p) => ({
  id: cleanId(p.id), name: titleOf(p) || "Sans titre",
  links: Object.values(p.properties || {}).filter((x) => x.type === "relation").flatMap((x) => (x.relation || []).map((r) => cleanId(r.id))),
  state: Object.values(p.properties || {}).filter((x) => x.type === "status").map((x) => (x.status || {}).name || "")[0] || "",
});
// a relation value: one id (older exports) or several (#339); Notion takes at most 100
const relIds = (val) => [...new Set((Array.isArray(val) ? val : [val]).filter(idOk).map(cleanId))].slice(0, 100);
const RELATION_MAX = 600;

async function checkToken(token) {
  const me = await api("GET", "/users/me", null, token);
  if (me.error) return { ok: false, error: me.error };
  return { ok: true, name: (me.bot && me.bot.workspace_name) || me.name || "" };
}

async function databases(token) {
  const out = [];
  let cursor;
  do {
    const r = await api("POST", "/search", { filter: { property: "object", value: "database" }, page_size: 100, ...(cursor ? { start_cursor: cursor } : {}) }, token);
    if (r.error) return { error: r.error };
    for (const d of r.results || []) if (!d.archived && !d.in_trash) out.push({ id: cleanId(d.id), name: plain(d.title) || "Sans titre" });
    cursor = r.has_more ? r.next_cursor : null;
  } while (cursor && out.length < 500);
  return { databases: out.sort((a, b) => a.name.localeCompare(b.name, "fr")) };
}

async function meetingFields(conf) {
  if (!conf.meetingsDb) return { fields: [] };
  const hidden = conf.hidden || [];
  const db = await getDb(conf.token, conf.meetingsDb);
  if (db.error) return { error: db.error };
  const fields = [];
  for (const [name, v] of Object.entries(db.properties || {})) {
    if (v.type === "relation") {
      const target = cleanId(v.relation.database_id);
      const t = await getDb(conf.token, target);
      fields.push({ name, type: "relation", target, targetName: t.error ? "base non partagée" : plain(t.title) || "Sans titre", shown: !hidden.includes(name), shared: !t.error });
    } else if (v.type === "select" || v.type === "multi_select" || v.type === "status") {
      fields.push({ name, type: v.type, shown: !hidden.includes(name), shared: true });
    }
  }
  const date = propOfType(db, "date");
  return { fields, title: plain(db.title), dateField: date ? date[0] : "" };
}

async function status(conf) {
  const token = conf.token;
  const out = { connected: !!token, meetingsDb: conf.meetingsDb || "", tasksDb: conf.tasksDb || "", ready: !!(token && conf.meetingsDb) };
  if (!token) return out;
  const f = await meetingFields(conf);
  if (f.error) out.error = f.error;
  else Object.assign(out, f);
  if (conf.tasksDb) {
    const t = await getDb(token, conf.tasksDb);
    out.tasksName = t.error ? "" : plain(t.title);
    if (t.error) out.tasksError = t.error;
  }
  return out;
}

// checks the non-secret settings sent by the page; returns only the fields given
function cleanConf({ meetingsDb, tasksDb, hidden } = {}) {
  const c = {};
  if (meetingsDb !== undefined) { if (meetingsDb && !idOk(meetingsDb)) return { error: "Base invalide." }; c.meetingsDb = cleanId(meetingsDb); }
  if (tasksDb !== undefined) { if (tasksDb && !idOk(tasksDb)) return { error: "Base invalide." }; c.tasksDb = cleanId(tasksDb); }
  if (Array.isArray(hidden)) c.hidden = hidden.map(String).slice(0, 50);
  return c;
}
const tokenOk = (t) => /^(ntn_|secret_)[A-Za-z0-9]{20,}$/.test(String(t || ""));

async function options(conf, force = false) {
  if (!conf.token) return { ok: false, error: "Notion n'est pas encore branché : ajoute ta clé dans Réglages > Connecteurs et outils." };
  if (!conf.meetingsDb) return { ok: false, error: "Choisis ta base de réunions dans Réglages > Connecteurs et outils." };
  const key = JSON.stringify([conf.token.slice(-12), conf.meetingsDb, conf.hidden || []]);
  const cache = optionsCache.get(conf.id);
  if (!force && cache && cache.key === key && Date.now() - cache.at < 10 * 60 * 1000) return cache.data;
  if (force) dbCache.clear();
  const f = await meetingFields(conf);
  if (f.error) return { ok: false, error: f.error };
  const db = await getDb(conf.token, conf.meetingsDb);
  const fields = [];
  for (const fd of f.fields.filter((x) => x.shown)) {
    const v = db.properties[fd.name];
    if (fd.type === "relation") {
      // a base not shared with the integration used to be skipped silently (#339): the page now says why the field is empty
      if (!fd.shared) { fields.push({ name: fd.name, type: "relation", options: [], error: "Base liée non partagée avec ton intégration : ouvre-la dans Notion, ⋯ > Connexions, et ajoute ton intégration." }); continue; }
      const pages = await queryAll(conf.token, fd.target, {}, RELATION_MAX);
      if (pages.error) { fields.push({ name: fd.name, type: "relation", options: [], error: pages.error }); continue; }
      fields.push({
        name: fd.name, type: "relation", target: fd.targetName,
        options: pages.filter((p) => !p.archived && !p.in_trash).map(pageOption).sort((a, b) => a.name.localeCompare(b.name, "fr")),
        more: pages.length >= RELATION_MAX, // the page then also searches Notion as you type
      });
    } else {
      const opts = (v[v.type] && v[v.type].options) || [];
      fields.push({ name: fd.name, type: fd.type, options: opts.map((o) => ({ id: o.name, name: o.name })) });
    }
  }
  let meetings = [];
  if (f.dateField) {
    const d = (n) => new Date(Date.now() + n * 864e5).toISOString().slice(0, 10);
    const pages = await queryAll(conf.token, conf.meetingsDb, { filter: { and: [{ property: f.dateField, date: { on_or_after: d(-2) } }, { property: f.dateField, date: { on_or_before: d(8) } }] }, sorts: [{ property: f.dateField, direction: "ascending" }] }, 200);
    if (!pages.error) meetings = pages.map((p) => ({ id: cleanId(p.id), name: titleOf(p) || "Sans titre", date: ((p.properties[f.dateField] || {}).date || {}).start || "" }));
  }
  const data = { ok: true, fields, meetings, tasks: !!conf.tasksDb };
  optionsCache.set(conf.id, { at: Date.now(), key, data });
  return data;
}

// Pages of the base linked by one relation of the meetings base whose title contains q (#339), for bases too big to list.
async function searchRelation(conf, field, q) {
  q = String(q || "").trim().slice(0, 100);
  if (!conf.token || !conf.meetingsDb) return { ok: false, error: "Notion n'est pas encore branché : ajoute ta clé dans Réglages > Connecteurs et outils." };
  if (q.length < 2) return { ok: true, options: [] };
  const db = await getDb(conf.token, conf.meetingsDb);
  if (db.error) return { ok: false, error: db.error };
  const p = (db.properties || {})[String(field || "")];
  if (!p || p.type !== "relation") return { ok: false, error: "Propriété introuvable." };
  const target = cleanId(p.relation.database_id);
  const t = await getDb(conf.token, target);
  if (t.error) return { ok: false, error: t.error };
  const title = propOfType(t, "title");
  if (!title) return { ok: true, options: [] };
  const r = await api("POST", `/databases/${target}/query`, { page_size: 25, filter: { property: title[0], title: { contains: q } } }, conf.token, 15000);
  if (r.error) return { ok: false, error: r.error };
  return { ok: true, options: (r.results || []).filter((x) => !x.archived && !x.in_trash).map(pageOption) };
}

const MAX = 1900;
const pieces = (s, ann) => {
  const out = [];
  s = String(s || "");
  for (let i = 0; i < s.length; i += MAX) out.push({ type: "text", text: { content: s.slice(i, i + MAX) }, annotations: ann || {} });
  return out;
};
const inline = (s) => {
  const out = [];
  String(s || "").split(/(\*\*[^*]+\*\*)/).forEach((part) => {
    if (!part) return;
    if (/^\*\*[^*]+\*\*$/.test(part)) out.push(...pieces(part.slice(2, -2), { bold: true }));
    else out.push(...pieces(part.replace(/(^|[^*])\*([^*]+)\*/g, "$1$2")));
  });
  return out.slice(0, 100);
};
const block = (type, text) => ({ object: "block", type, [type]: { rich_text: inline(text) } });
function mdBlocks(md) {
  const out = [];
  for (const raw of String(md || "").replace(/\r/g, "").split("\n")) {
    const line = raw.trimEnd();
    if (!line.trim()) continue;
    let r;
    if ((r = line.match(/^#{1,2}\s+(.*)$/))) out.push(block("heading_3", r[1]));
    else if ((r = line.match(/^#{3,}\s+(.*)$/))) out.push(block("paragraph", "**" + r[1] + "**"));
    else if ((r = line.match(/^\s*[-*+]\s+(.*)$/))) out.push(block("bulleted_list_item", r[1]));
    else if ((r = line.match(/^\s*\d+[.)]\s+(.*)$/))) out.push(block("numbered_list_item", r[1]));
    else if ((r = line.match(/^>\s?(.*)$/))) out.push(block("quote", r[1]));
    else out.push(block("paragraph", line));
  }
  return out;
}
const hhmm = (iso) => new Date(iso).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: "Europe/Paris" });

function meetingBlocks(m) {
  const children = [];
  const who = (m.attendees || []).map((a) => a.name || a.email).filter(Boolean);
  if (who.length) children.push(block("paragraph", "**Participants :** Moi, " + who.join(", ")));
  const summary = String(m.summary || "").replace(/◆\s?/g, "");
  if (summary.trim()) { children.push({ object: "block", type: "heading_2", heading_2: { rich_text: pieces("Notes améliorées") } }); children.push(...mdBlocks(summary)); }
  if (String(m.notes || "").trim()) { children.push({ object: "block", type: "heading_2", heading_2: { rich_text: pieces("Mes notes") } }); children.push(...mdBlocks(m.notes)); }
  const lines = (m.transcript || []).filter((t) => t && t.text);
  if (lines.length) {
    const paras = [];
    let cur = [];
    for (const t of lines) {
      const head = { type: "text", text: { content: (t.speaker || "?") + (t.at ? " (" + hhmm(t.at) + ")" : "") + " : " }, annotations: { bold: true } };
      const body = pieces(String(t.text) + "\n");
      if (cur.length + 1 + body.length > 100) { paras.push(cur); cur = []; }
      cur.push(head, ...body);
    }
    if (cur.length) paras.push(cur);
    children.push({ object: "block", type: "toggle", toggle: { rich_text: pieces("Transcription", { bold: true }), children: paras.slice(0, 100).map((rt) => ({ object: "block", type: "paragraph", paragraph: { rich_text: rt } })) } });
  }
  return children;
}

function valuesToProps(db, values) {
  const props = {};
  for (const [name, val] of Object.entries(values || {})) {
    const p = db.properties[name];
    if (!p || val === "" || val == null) continue;
    if (p.type === "relation") { const ids = relIds(val); if (ids.length) props[name] = { relation: ids.map((id) => ({ id })) }; }
    else if (p.type === "select") props[name] = { select: { name: String(val).slice(0, 100) } };
    else if (p.type === "multi_select") props[name] = { multi_select: [{ name: String(val).slice(0, 100) }] };
    else if (p.type === "status") props[name] = { status: { name: String(val).slice(0, 100) } };
  }
  return props;
}

function pageIdFrom(s) {
  s = String(s || "").trim();
  if (!s) return "";
  const hex = s.replace(/[?#].*$/, "").match(/([0-9a-f]{32})$/i) || s.match(/[?&]p=([0-9a-f]{32})/i) || s.match(/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})/i);
  return hex ? hex[1].replace(/-/g, "").toLowerCase() : null;
}

async function appendBlocks(token, pageId, blocks) {
  for (let i = 0; i < blocks.length; i += 100) {
    const r = await api("PATCH", `/blocks/${pageId}/children`, { children: blocks.slice(i, i + 100) }, token, 90000);
    if (r.error) return r;
  }
  return { ok: true };
}

async function exportMeeting(conf, m, { values, pageUrl, pageId } = {}) {
  const token = conf.token;
  if (!token) return { ok: false, error: "Notion n'est pas encore branché : ajoute ta clé dans les réglages." };
  if (!conf.meetingsDb) return { ok: false, error: "Choisis ta base de réunions dans les réglages." };
  if (pageId && !idOk(pageId)) return { ok: false, error: "Choix invalide." };
  const target = pageId ? cleanId(pageId) : pageIdFrom(pageUrl);
  if (target === null) return { ok: false, error: "Ce lien Notion n'est pas reconnu : copie le lien de la page de la réunion (Partager → Copier le lien)." };
  const db = await getDb(token, conf.meetingsDb);
  if (db.error) return { ok: false, error: db.error };
  const props = valuesToProps(db, values);
  const blocks = meetingBlocks(m);
  if (target) {
    if (Object.keys(props).length) { const u = await api("PATCH", "/pages/" + target, { properties: props }, token); if (u.error) return { ok: false, error: u.error }; }
    const head = [{ object: "block", type: "divider", divider: {} }, { object: "block", type: "heading_2", heading_2: { rich_text: pieces("Compte rendu (Jarvis)") } }];
    const a = await appendBlocks(token, target, head.concat(blocks));
    if (a.error) return { ok: false, error: a.error };
    const pg = await api("GET", "/pages/" + target, null, token);
    return { ok: true, url: pg.url || "https://www.notion.so/" + target, updated: true };
  }
  const title = propOfType(db, "title");
  const date = propOfType(db, "date");
  if (title) props[title[0]] = { title: pieces(m.title || "Réunion") };
  const start = m.eventStart || m.startedAt || m.createdAt;
  if (date && start) props[date[0]] = { date: { start, end: m.eventEnd || m.endedAt || null } };
  const page = await api("POST", "/pages", { parent: { database_id: conf.meetingsDb }, properties: props, children: blocks.slice(0, 100) }, token, 90000);
  if (page.error) return { ok: false, error: page.error };
  if (blocks.length > 100) await appendBlocks(token, cleanId(page.id), blocks.slice(100));
  return { ok: true, url: page.url, updated: false };
}

async function createTasks(conf, tasks, values, meetingTitle) {
  const token = conf.token;
  if (!token) return { ok: false, error: "Notion n'est pas branché (Réglages > Connecteurs et outils)." };
  if (!conf.tasksDb) return { ok: false, error: "Choisis ta base de tâches dans Réglages > Connecteurs et outils." };
  const list = (Array.isArray(tasks) ? tasks : []).filter((t) => t && String(t.title || "").trim()).slice(0, 30);
  if (!list.length) return { ok: false, error: "Aucune tâche à créer." };
  const db = await getDb(token, conf.tasksDb);
  if (db.error) return { ok: false, error: db.error };
  const mdb = conf.meetingsDb ? await getDb(token, conf.meetingsDb) : { properties: {} };
  const links = [];
  for (const [name, val] of Object.entries(values || {})) {
    const p = (mdb.properties || {})[name];
    if (p && p.type === "relation" && relIds(val).length) links.push({ db: cleanId(p.relation.database_id), ids: relIds(val) });
  }
  const title = propOfType(db, "title");
  const date = propOfType(db, "date");
  const text = propOfType(db, "rich_text");
  let created = 0, failed = 0, lastError = "";
  for (const t of list) {
    const props = { [title[0]]: { title: pieces(String(t.title).slice(0, 300)) } };
    if (date && /^\d{4}-\d{2}-\d{2}$/.test(String(t.due || ""))) props[date[0]] = { date: { start: t.due } };
    const desc = [t.description, meetingTitle ? "Issue de la réunion « " + meetingTitle + " »" : ""].filter(Boolean).join(" — ");
    if (text && desc) props[text[0]] = { rich_text: pieces(desc.slice(0, 1900)) };
    for (const [name, v] of Object.entries(db.properties)) {
      if (v.type !== "relation") continue;
      const l = links.find((x) => x.db === cleanId(v.relation.database_id));
      if (l) props[name] = { relation: l.ids.map((id) => ({ id })) };
    }
    const r = await api("POST", "/pages", { parent: { database_id: conf.tasksDb }, properties: props }, token);
    if (r.error) { failed++; lastError = r.error; } else created++;
  }
  if (!created) return { ok: false, error: lastError || "Notion n'a pas créé les tâches." };
  return { ok: true, created, failed };
}

module.exports = { checkToken, tokenOk, databases, status, cleanConf, options, searchRelation, exportMeeting, createTasks, clearCache, pageIdFrom, valuesToProps };
