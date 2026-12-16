// Notion through its MCP server (#545): the same functions as connector.js, for a Notion connected in one click.
// No AI here: Jarvis calls the server's tools itself. conf: { id, mcp (server id), call(tool, args), meetingsDb, tasksDb, hidden }.
const K = require("./connector");
const { cleanId, idOk, relIds } = K;

const dbCache = new Map(), optionsCache = new Map();
const clearCache = () => { dbCache.clear(); optionsCache.clear(); };
const idOf = (url) => ((String(url || "").replace(/[?#].*$/, "").match(/([0-9a-f]{32})$/i) || [])[1] || "").toLowerCase();

// Every tool answers one JSON object as text.
async function tool(conf, name, args, timeout) {
  const r = await conf.call(name, args, timeout);
  if (r.error) return { error: /^(La connexion|Impossible)/.test(r.error) ? r.error : "Notion : " + r.error };
  try { return JSON.parse(r.text); } catch (_) { return { error: "Notion n'a pas répondu comme prévu." }; }
}

// A base or a data source, as { id, source, title, properties: { name: { type, target, options } } }
async function getDb(conf, id) {
  const k = conf.mcp + ":" + id;
  if (dbCache.has(k)) return dbCache.get(k);
  const r = await tool(conf, "notion-fetch", { id });
  if (r.error) return r;
  const m = String(r.text || "").match(/<data-source-state>\s*([\s\S]*?)\s*<\/data-source-state>/);
  let state = null;
  try { state = JSON.parse(m[1]); } catch (_) {}
  if (!state || !state.schema) return { error: "Jarvis ne peut pas lire cette base Notion." };
  const properties = {};
  for (const [name, p] of Object.entries(state.schema)) {
    const groups = p.groups ? Object.values(p.groups).flat() : p.options || [];
    properties[name] = { type: p.type, target: p.dataSourceUrl || "", readOnly: !!p.readOnly, options: groups.map((o) => o && o.name).filter(Boolean) };
  }
  const db = { id, source: state.url, url: r.url, text: String(r.text), title: r.title || state.name || "Sans titre", properties };
  dbCache.set(k, db);
  return db;
}
const propOfType = (db, ...types) => (Object.entries(db.properties).find(([, p]) => types.includes(p.type) && !p.readOnly) || [])[0] || "";

// The view to read a base through. Notion counts the other ways of listing rows against a small hourly allowance shared by
// the whole workspace, not this one. A view may hide rows: one without filter is preferred, else `partial` is set.
async function viewOf(conf, db) {
  if (db.view) return db.view;
  let text = db.text;
  if (!/<views>/.test(text)) { const r = await tool(conf, "notion-fetch", { id: db.url }); if (r.error) return r; text = String(r.text || ""); }
  const views = [];
  for (const [, url, json] of text.matchAll(/<view url="(view:[^"]+)">\s*([\s\S]*?)\s*<\/view>/g)) {
    try { const v = JSON.parse(json); if (v.dataSourceUrl === db.source) views.push({ url, partial: !!((v.simpleFilters || []).length || v.advancedFilter || v.filter) }); } catch (_) {}
  }
  const v = views.find((x) => !x.partial) || views[0];
  if (!v) return { error: "Jarvis ne peut pas lire cette base Notion." };
  return (db.view = v);
}
async function rows(conf, db, props, max) {
  const v = await viewOf(conf, db);
  if (v.error) return v;
  const out = [];
  let cursor;
  do {
    const r = await tool(conf, "notion-query-data-sources", { data: { mode: "view", view_url: v.url, page_size: 100, filter_properties: props, ...(cursor ? { start_cursor: cursor } : {}) } });
    if (r.error) return r;
    out.push(...(r.results || []));
    cursor = r.has_more ? r.next_cursor : null;
  } while (cursor && out.length < max);
  out.partial = !!cursor || v.partial;
  return out;
}

async function check(conf) {
  const r = await tool(conf, "notion-get-self", {});
  return r.error ? { ok: false, error: r.error } : { ok: true, name: (r.workspace && r.workspace.name) || "" };
}

// The server has no "list every base": it searches. Without words, what people call these two bases.
async function databases(conf, q) {
  const words = String(q || "").trim().slice(0, 100);
  const found = await Promise.all((words ? [words] : ["Réunions", "Meetings", "Tâches", "Tasks"]).map((query) => tool(conf, "notion-search", { query, page_size: 50, max_highlight_length: 0 })));
  if (found.every((r) => r.error)) return { error: found[0].error };
  const out = new Map();
  for (const r of found) for (const d of r.results || []) if (d.type === "database") out.set(cleanId(d.id), { id: cleanId(d.id), name: d.title || "Sans titre" });
  // the chosen ones always stay in the list
  for (const id of [conf.meetingsDb, conf.tasksDb]) if (id && !out.has(id)) { const db = await getDb(conf, id); if (!db.error) out.set(id, { id, name: db.title }); }
  return { databases: [...out.values()].sort((a, b) => a.name.localeCompare(b.name, "fr")) };
}

async function meetingFields(conf) {
  if (!conf.meetingsDb) return { fields: [] };
  const db = await getDb(conf, conf.meetingsDb);
  if (db.error) return db;
  const hidden = conf.hidden || [], fields = [];
  for (const [name, p] of Object.entries(db.properties)) {
    if (p.readOnly || !["relation", "select", "multi_select", "status"].includes(p.type)) continue;
    const f = { name, type: p.type, shown: !hidden.includes(name), shared: true };
    if (p.type === "relation") {
      const t = await getDb(conf, p.target);
      Object.assign(f, { target: p.target, shared: !t.error, targetName: t.error ? "base non partagée" : t.title });
    }
    fields.push(f);
  }
  return { fields, title: db.title, dateField: propOfType(db, "date") };
}

async function status(conf) {
  const out = { connected: true, meetingsDb: conf.meetingsDb || "", tasksDb: conf.tasksDb || "", ready: !!conf.meetingsDb };
  const f = await meetingFields(conf);
  if (f.error) out.error = f.error; else Object.assign(out, f);
  if (conf.tasksDb) { const t = await getDb(conf, conf.tasksDb); out.tasksName = t.error ? "" : t.title; if (t.error) out.tasksError = t.error; }
  return out;
}

const RELATION_MAX = 600;
// a page of a linked base: links let the page narrow one relation by another (client → its projects)
async function pages(conf, source, max) {
  const t = await getDb(conf, source);
  if (t.error) return t;
  const title = propOfType(t, "title"), st = propOfType(t, "status"), rels = Object.entries(t.properties).filter(([, p]) => p.type === "relation").map(([n]) => n);
  const r = await rows(conf, t, [title, ...(st ? [st] : []), ...rels], max);
  if (r.error) return r;
  const list = r.map((p) => ({
    id: idOf(p.url), name: p[title] || "Sans titre", state: (st && p[st]) || "",
    links: rels.flatMap((n) => { try { return JSON.parse(p[n] || "[]").map(idOf); } catch (_) { return []; } }),
  })).filter((p) => p.id);
  list.partial = r.partial;
  return list;
}

async function options(conf, force = false) {
  if (!conf.meetingsDb) return { ok: false, error: "Choisis ta base de réunions dans les réglages de l'app Réunions." };
  const key = JSON.stringify([conf.mcp, conf.meetingsDb, conf.tasksDb, conf.hidden || []]);
  const cache = optionsCache.get(conf.id);
  if (!force && cache && cache.key === key && Date.now() - cache.at < 10 * 60000) return cache.data;
  if (force) dbCache.clear();
  const f = await meetingFields(conf);
  if (f.error) return { ok: false, error: f.error };
  const db = await getDb(conf, conf.meetingsDb);
  const fields = await Promise.all(f.fields.filter((x) => x.shown).map(async (fd) => {
    if (fd.type !== "relation") return { name: fd.name, type: fd.type, options: db.properties[fd.name].options.map((n) => ({ id: n, name: n })) };
    const list = await pages(conf, fd.target, RELATION_MAX);
    if (list.error) return { name: fd.name, type: "relation", options: [], error: list.error };
    return { name: fd.name, type: "relation", target: fd.targetName, options: list.sort((a, b) => a.name.localeCompare(b.name, "fr")), more: !!list.partial };
  }));
  let meetings = [];
  if (f.dateField) {
    const d = (n) => new Date(Date.now() + n * 864e5).toISOString().slice(0, 10), title = propOfType(db, "title");
    const r = await rows(conf, db, [title, f.dateField], 1000);
    if (!r.error) meetings = r.map((p) => ({ id: idOf(p.url), name: p[title] || "Sans titre", date: p["date:" + f.dateField + ":start"] || "" })).filter((p) => p.date >= d(-2) && p.date < d(9)).sort((a, b) => a.date.localeCompare(b.date));
  }
  const data = { ok: true, fields, meetings, tasks: !!conf.tasksDb };
  optionsCache.set(conf.id, { at: Date.now(), key, data });
  return data;
}

async function searchRelation(conf, field, q) {
  q = String(q || "").trim().slice(0, 100);
  if (q.length < 2) return { ok: true, options: [] };
  const db = await getDb(conf, conf.meetingsDb);
  if (db.error) return { ok: false, error: db.error };
  const p = db.properties[String(field || "")];
  if (!p || p.type !== "relation") return { ok: false, error: "Propriété introuvable." };
  const r = await tool(conf, "notion-search", { query: q, data_source_url: p.target, page_size: 25, max_highlight_length: 0 });
  return r.error ? { ok: false, error: r.error } : { ok: true, options: (r.results || []).filter((x) => x.type === "page").map((x) => ({ id: cleanId(x.id), name: x.title || "Sans titre", links: [], state: "" })) };
}

// ---- writing ----
// "id" and "url" are kept by Notion for itself
const propKey = (n) => (/^(id|url)$/i.test(n) ? "userDefined:" + n : n);
function setDate(props, name, start, end) {
  const whole = /^\d{4}-\d{2}-\d{2}$/.test(start);
  props["date:" + name + ":start"] = start;
  if (end) props["date:" + name + ":end"] = end;
  props["date:" + name + ":is_datetime"] = whole ? 0 : 1;
}
function valuesToProps(db, values) {
  const props = {};
  for (const [name, val] of Object.entries(values || {})) {
    const p = db.properties[name];
    if (!p || p.readOnly || val === "" || val == null) continue;
    if (p.type === "relation") { const ids = relIds(val); if (ids.length) props[propKey(name)] = ids; }
    else if (p.type === "multi_select") props[propKey(name)] = [String(val).slice(0, 100)];
    else if (p.type === "select" || p.type === "status") props[propKey(name)] = String(val).slice(0, 100);
  }
  return props;
}
// said or written by people, never Notion's own tags
const safe = (s) => String(s || "").replace(/\r/g, "").replace(/</g, "\\<");
const PART = 60000; // characters sent in one call: a long meeting goes in several

// the note as blocks of text: one per paragraph of the transcript, so that it can be cut anywhere between two
function noteParts(m) {
  const head = [];
  const who = (m.attendees || []).map((a) => a.name || a.email).filter(Boolean);
  if (who.length) head.push("**Participants :** Moi, " + safe(who.join(", ")));
  const enhanced = String(m.summary || "").replace(/◆\s?/g, "");
  if (enhanced.trim()) head.push("## Notes améliorées\n\n" + safe(enhanced));
  if (String(m.notes || "").trim()) head.push("## Mes notes\n\n" + safe(m.notes));
  const said = (m.transcript || []).filter((t) => t && t.text).map((t) => `**${safe(t.speaker || "?")}${t.at ? " (" + K.hhmm(t.at) + ")" : ""} :** ${safe(t.text).replace(/\s*\n\s*/g, " ")}`);
  const parts = [head.join("\n\n")];
  const toggles = [];
  let cur = [], size = 0;
  for (const p of said) { if (size + p.length > PART && cur.length) { toggles.push(cur); cur = []; size = 0; } cur.push(p); size += p.length + 2; }
  if (cur.length) toggles.push(cur);
  toggles.forEach((t, i) => parts.push("<toggle>\n**Transcription" + (toggles.length > 1 ? ` (${i + 1}/${toggles.length})` : "") + "**\n\n" + t.join("\n\n") + "\n</toggle>"));
  return parts.filter(Boolean);
}
async function append(conf, page, parts) {
  for (const content of parts) {
    const r = await tool(conf, "notion-update-page", { page_id: page, command: "insert_content", content, position: { type: "end" } }, 120000);
    if (r.error) return r;
  }
  return { ok: true };
}

async function exportMeeting(conf, m, { values, pageUrl, pageId } = {}) {
  if (!conf.meetingsDb) return { ok: false, error: "Choisis ta base de réunions dans les réglages de l'app Réunions." };
  if (pageId && !idOk(pageId)) return { ok: false, error: "Choix invalide." };
  const target = pageId ? cleanId(pageId) : K.pageIdFrom(pageUrl);
  if (target === null) return { ok: false, error: "Ce lien Notion n'est pas reconnu : copie le lien de la page de la réunion (Partager → Copier le lien)." };
  const db = await getDb(conf, conf.meetingsDb);
  if (db.error) return { ok: false, error: db.error };
  const props = valuesToProps(db, values), parts = noteParts(m);
  if (target) {
    if (Object.keys(props).length) { const u = await tool(conf, "notion-update-page", { page_id: target, command: "update_properties", properties: props }); if (u.error) return { ok: false, error: u.error }; }
    const a = await append(conf, target, ["---\n\n## Compte rendu (Jarvis)\n\n" + (parts[0] || ""), ...parts.slice(1)]);
    return a.error ? { ok: false, error: a.error } : { ok: true, url: "https://www.notion.so/" + target, updated: true };
  }
  props[propKey(propOfType(db, "title"))] = m.title || "Réunion";
  const date = propOfType(db, "date"), start = m.eventStart || m.startedAt || m.createdAt;
  if (date && start) setDate(props, date, start, m.eventEnd || m.endedAt || "");
  const r = await tool(conf, "notion-create-pages", { parent: { type: "data_source_id", data_source_id: db.source.replace(/^collection:\/\//, "") }, pages: [{ properties: props, content: parts[0] || "" }] }, 120000);
  if (r.error) return { ok: false, error: r.error };
  const url = ((r.pages || [])[0] || {}).url || "", id = idOf(url);
  if (!id) return { ok: false, error: "Notion n'a pas répondu comme prévu." };
  const a = await append(conf, id, parts.slice(1));
  return a.error ? { ok: false, error: "La fiche est créée, mais il manque la fin de la transcription." } : { ok: true, url, updated: false };
}

async function createTasks(conf, tasks, values, meetingTitle) {
  if (!conf.tasksDb) return { ok: false, error: "Choisis ta base de tâches dans les réglages de l'app Réunions." };
  const list = (Array.isArray(tasks) ? tasks : []).filter((t) => t && String(t.title || "").trim()).slice(0, 30);
  if (!list.length) return { ok: false, error: "Aucune tâche à créer." };
  const db = await getDb(conf, conf.tasksDb);
  if (db.error) return { ok: false, error: db.error };
  const mdb = conf.meetingsDb ? await getDb(conf, conf.meetingsDb) : { properties: {} };
  const common = {};
  for (const [name, val] of Object.entries(values || {})) {
    const p = (mdb.properties || {})[name], ids = p && p.type === "relation" ? relIds(val) : [];
    const same = ids.length && Object.entries(db.properties).find(([, x]) => x.type === "relation" && !x.readOnly && x.target === p.target);
    if (same) common[propKey(same[0])] = ids;
  }
  const title = propOfType(db, "title"), date = propOfType(db, "date"), text = propOfType(db, "text", "rich_text");
  const made = list.map((t) => {
    const props = { ...common, [propKey(title)]: String(t.title).slice(0, 300) };
    if (date && /^\d{4}-\d{2}-\d{2}$/.test(String(t.due || ""))) setDate(props, date, t.due, "");
    const desc = [t.description, meetingTitle ? "Issue de la réunion « " + meetingTitle + " »" : ""].filter(Boolean).join(" — ");
    if (text && desc) props[propKey(text)] = desc.slice(0, 1900);
    return { properties: props };
  });
  const r = await tool(conf, "notion-create-pages", { parent: { type: "data_source_id", data_source_id: db.source.replace(/^collection:\/\//, "") }, pages: made }, 120000);
  if (r.error) return { ok: false, error: r.error };
  const created = (r.pages || []).length;
  return created ? { ok: true, created, failed: list.length - created } : { ok: false, error: "Notion n'a pas répondu comme prévu." };
}

module.exports = { check, databases, status, options, searchRelation, exportMeeting, createTasks, clearCache, _test: { noteParts, valuesToProps } };
