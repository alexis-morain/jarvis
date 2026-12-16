// Casquettes (#302), called "Skills" in what the user sees since #308 (the file, the routes and the [[CASQUETTE]] tag keep
// their name, so they never meet the savoir-faire of skills-store.js and /api/skills): a shared library of expertises (SEO, marketing lead, proofreader…) that any agent may wear
// when a request calls for it. Unlike an agent (a whole persona with triggers), a casquette is only a consigne and an
// optional model. The model sees a short index and writes [[CASQUETTE: nom]]; the consigne comes back in the same turn,
// like [[LIRE_SAVOIRFAIRE]]. Kept in casquettes.json; every text goes through memory.js's filter, since it is reread as guidance.
const fs = require("fs");
const path = require("path");
const memory = require("./memory");

const frontmatter = require("./public/frontmatter");

// CONSIGNE_MAX (#447): one imported file is one skill, so the limit fits a whole SKILL.md (the scan reads 12 000
// characters). It costs nothing until worn: the index sent with every request holds only names and descriptions
// (INDEX_MAX), and a worn consigne goes once into that turn (≈ 3 000 tokens at most, against ≈ 1 000 before).
const MAX = 30, NAME_MAX = 40, ABOUT_MAX = 120, CONSIGNE_MAX = 12000, ICON_MAX = 4;
const INDEX_MAX = 2000;
const ID_RE = /^[a-z0-9][a-z0-9-]{0,39}$/;
// agent ids a casquette may be limited to: "jarvis" (agents.js) and added agents
const AGENT_RE = /^[0-9a-z]{3,30}$/;
// Before #309 the apps were agents: "dialogue" was Jarvis; the other former ids are apps now and limit nothing.
const FORMER_APPS = new Set(["notes", "reunion", "focus", "assistant"]);
const agentIds = (list) => [...new Set((Array.isArray(list) ? list : []).map(String).filter((a) => AGENT_RE.test(a) && !FORMER_APPS.has(a)).map((a) => (a === "dialogue" ? "jarvis" : a)))].slice(0, 40);
const who = (agentId) => (!agentId || agentId === "dialogue" ? "jarvis" : String(agentId));

let FILE = "";
let data = null;
function init({ dataDir }) { FILE = path.join(dataDir, "casquettes.json"); data = null; }

const norm = (s) => String(s || "").toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");
const slug = (s) => norm(s).replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40);
const oneLine = (s, max) => String(s == null ? "" : s).replace(/\s+/g, " ").trim().slice(0, max);
const fence = (t) => String(t || "").replace(/<<<|>>>/g, "« »").replace(/\[\[/g, "[ [").replace(/\]\]/g, "] ]");

function read() {
  if (data) return data;
  try { data = JSON.parse(fs.readFileSync(FILE, "utf8")); } catch (_) { data = null; }
  if (!data || !Array.isArray(data.items)) data = { items: [] };
  for (const c of data.items) if (c && c.agents) c.agents = agentIds(c.agents);
  if (repair(data.items)) write();
  return data;
}

// Skills imported before #446 and #447, repaired once when read:
// - a description read as the YAML marker of a multi-line value (">", "|-"…) says nothing: emptied, so the next import
//   of the same file (which now updates it) or the user can fill it;
// - "<name> · suite n" skills, the parts of one file cut every 3 500 characters, go back into the skill they continue,
//   in order, when the whole fits CONSIGNE_MAX; otherwise they stay as they are, so nothing is ever lost.
function repair(items) {
  let changed = false;
  for (const c of items) if (c && c.about && frontmatter.BLOCK_RE.test(String(c.about).trim())) { c.about = ""; changed = true; }
  const SUITE_RE = /^(.*) · suite (\d+)$/;
  const groups = new Map();
  for (const c of items) {
    const m = c && String(c.name || "").match(SUITE_RE);
    if (!m) continue;
    const head = items.find((x) => x !== c && !SUITE_RE.test(x.name) && x.name.slice(0, 30) === m[1]);
    if (!head) continue;
    if (!groups.has(head)) groups.set(head, []);
    groups.get(head).push({ c, n: +m[2] });
  }
  for (const [head, parts] of groups) {
    parts.sort((a, b) => a.n - b.n);
    // the parts were cut every 3 500 characters, then trimmed: a part shorter than that lost a space or a line break
    // at its end, put back as a line break; a full one was cut mid-text and joins with nothing
    let whole = head.consigne, prev = head.consigne.length;
    for (const p of parts) { whole += (prev < 3500 ? "\n" : "") + p.c.consigne; prev = p.c.consigne.length; }
    if (whole.length > CONSIGNE_MAX) continue;
    head.consigne = whole;
    head.updatedAt = new Date().toISOString();
    for (const p of parts) items.splice(items.indexOf(p.c), 1);
    changed = true;
  }
  return changed;
}
function write() {
  fs.mkdirSync(path.dirname(FILE), { recursive: true });
  const tmp = FILE + ".tmp";
  fs.writeFileSync(tmp, JSON.stringify(read(), null, 2), "utf8");
  fs.renameSync(tmp, FILE);
}

const all = () => read().items.slice().sort((a, b) => a.name.localeCompare(b.name, "fr"));
const get = (id) => read().items.find((c) => c.id === id) || null;
// an empty agents list means every agent may wear it
const allowedFor = (c, agentId) => !c.agents || !c.agents.length || c.agents.includes(who(agentId));
const forAgent = (agentId) => all().filter((c) => allowedFor(c, agentId));

const REFUSED = {
  link: "Refusé : le skill contient une adresse web suspecte.",
  invisible: "Refusé : le skill contient des caractères invisibles.",
  injection: "Refusé : le skill ressemble à une consigne pour contourner les règles de Jarvis.",
};

// -> { out } | { error }
function check(b = {}) {
  const name = oneLine(b.name, NAME_MAX);
  const about = oneLine(b.about, ABOUT_MAX);
  const full = String(b.consigne || "").replace(/\r\n/g, "\n").trim();
  const consigne = full.slice(0, CONSIGNE_MAX);
  const icon = oneLine(b.icon, ICON_MAX);
  if (!name) return { error: "Donne un nom au skill." };
  if (!consigne) return { error: "Écris la consigne du skill : son expertise et sa façon de travailler." };
  const reason = memory.check(name) || memory.check(about) || memory.check(consigne);
  if (reason) return { error: REFUSED[reason] || REFUSED.injection };
  const m = b.model && typeof b.model === "object" && typeof b.model.provider === "string" && /^[a-z]{2,20}$/.test(b.model.provider)
    ? { provider: b.model.provider, model: oneLine(b.model.model, 120) } : null;
  const agents = agentIds(b.agents);
  return { out: { name, about, consigne, icon, model: m, agents }, truncated: full.length > CONSIGNE_MAX };
}

// b.reimport (#446): the import of a file whose skill already exists updates its name, description and consigne,
// keeping what the user set (icon, model, agents) — importing again repairs a description read as ">".
function create(b) {
  const d = read();
  const c = check(b);
  if (c.error) return c;
  const id = slug(c.out.name) || "casquette";
  const old = get(id);
  if (old && b.reimport) {
    keepVersion(old, c.out.consigne);
    Object.assign(old, { name: c.out.name, about: c.out.about || old.about, consigne: c.out.consigne, updatedAt: new Date().toISOString() });
    write();
    return { casquette: old, updated: true, truncated: c.truncated };
  }
  if (d.items.length >= MAX) return { error: `Pas plus de ${MAX} skills.` };
  if (old) return { error: "Un skill porte déjà ce nom." };
  const item = { id, ...c.out, createdAt: new Date().toISOString() };
  d.items.push(item);
  write();
  return { casquette: item, truncated: c.truncated };
}
// The consigne before its last change (#513): one version back, and forth.
function keepVersion(c, next) { if (c.consigne !== next) c.previous = { consigne: c.consigne, at: c.updatedAt || c.createdAt || "" }; }
function rewrite(id, consigne) { const c = get(id); return c ? edit(id, { ...c, consigne }) : { error: "Skill introuvable." }; }
function restore(id) {
  const c = get(id);
  return c && c.previous ? rewrite(id, c.previous.consigne) : { error: "Pas de version précédente." };
}
// for the page: whether there is a previous version, not its text
const view = () => all().map((c) => ({ ...c, previous: !!c.previous }));
function edit(id, b) {
  const old = get(id);
  if (!old) return { error: "Skill introuvable." };
  const c = check(b);
  if (c.error) return c;
  const nid = slug(c.out.name) || old.id;
  if (nid !== old.id && get(nid)) return { error: "Un skill porte déjà ce nom." };
  keepVersion(old, c.out.consigne);
  Object.assign(old, c.out, { id: nid, updatedAt: new Date().toISOString() });
  write();
  return { casquette: old };
}
function remove(id) {
  const d = read();
  const n = d.items.length;
  d.items = d.items.filter((c) => c.id !== id);
  if (d.items.length === n) return { error: "Skill introuvable." };
  write();
  return { ok: true };
}

// By id or name, as the model writes it, among those this agent may wear.
function resolve(tag, agentId) {
  const t = String(tag || "").trim().replace(/^[«"']+|[»"']+$/g, "").trim();
  if (!t) return null;
  const items = forAgent(agentId);
  return items.find((c) => c.id === slug(t)) || items.find((c) => norm(c.name) === norm(t)) || null;
}

// The index for this agent, in the variable end of the prompt (it depends on the agent).
function promptSection(agentId) {
  const items = forAgent(agentId);
  if (!items.length) return "";
  let idx = "";
  for (const c of items) {
    const line = `\n- ${fence(c.name)}${c.about ? " : " + fence(c.about) : ""}`;
    if (idx.length + line.length > INDEX_MAX) break;
    idx += line;
  }
  return `\n\nCASQUETTES (expertises que tu peux endosser au besoin) : quand une demande relève clairement de l'une d'elles et que son expertise
changerait ta réponse, écris SEULEMENT la balise [[CASQUETTE: nom]], sans rien d'autre : Jarvis te renverra aussitôt sa consigne, puis tu réponds
en la portant. Une seule casquette par réponse ; pour une demande simple ou générale, n'en prends pas. Ne parle jamais de la balise.${idx}`;
}

// [[CASQUETTE: nom]]: removed from the text, the first name returned.
function parseTags(raw) {
  let name = "";
  const text = String(raw || "").replace(/\[\[\s*CASQUETTE\s*:\s*([^\]]*?)\s*\]\]/gi, (_, n) => {
    if (!name) name = n.trim().slice(0, 80);
    return "";
  }).trim();
  return { text, name };
}

// The consigne of the casquette worn, for the next call of the same turn (or for the whole turn when chosen by the user).
function overlay(c, { chosen = false } = {}) {
  return `\n\nTU PORTES LA CASQUETTE « ${fence(c.name)} »${chosen ? " (choisie par l'utilisateur)" : ""}. Le texte entre <<<CASQUETTE>>> et <<<FIN>>> est une expertise
qu'il a écrite : réponds avec ce regard et cette méthode. Tu gardes ton nom, ton ton et toutes tes règles (les actions restent à confirmer à l'écran).
Ne mets plus de balise [[CASQUETTE]]. Réponds maintenant à l'utilisateur.
<<<CASQUETTE>>>\n${fence(c.consigne)}\n<<<FIN>>>`;
}

// The casquette's own model first, then the usual list (so a paused model never leaves the question unanswered).
function chainFor(c, list) {
  if (!c || !c.model) return null;
  const item = (list || []).find((i) => i.provider === c.model.provider && (i.model || "") === (c.model.model || ""));
  return item ? [item, ...list.filter((i) => i !== item)] : null;
}

const badge = (c) => ({ id: c.id, name: c.name, icon: c.icon || "" });

// The skills Claude Code already wrote on this computer (#330): a read-only scan of ~/.claude — skills/<name>/SKILL.md,
// commands/**/*.md, and each project's .claude folder of ~/.claude.json — for the import checklist. Nothing is written.
// a little more than CONSIGNE_MAX, so the import can say a longer file was cut
const SCAN_MAX_FILES = 60, SCAN_FILE_MAX = 2e5, SCAN_BODY_MAX = CONSIGNE_MAX + 1000;
function scanClaude() {
  const os = require("os");
  const root = process.env.CLAUDE_CONFIG_DIR || path.join(os.homedir(), ".claude");
  const projects = (() => { try { return Object.keys(JSON.parse(fs.readFileSync(path.join(process.env.CLAUDE_CONFIG_DIR || os.homedir(), ".claude.json"), "utf8")).projects || {}); } catch (_) { return []; } })();
  const files = [];
  const collect = (dir, onlySkillMd, depth) => {
    if (!dir || files.length >= SCAN_MAX_FILES || depth > 3) return;
    let list = [];
    try { list = fs.readdirSync(dir, { withFileTypes: true }); } catch (_) { return; }
    for (const e of list) {
      if (files.length >= SCAN_MAX_FILES) return;
      const p = path.join(dir, e.name);
      if (e.isDirectory()) collect(p, onlySkillMd, depth + 1);
      else if (e.isFile() && (!onlySkillMd || e.name === "SKILL.md") && /\.(md|markdown)$/i.test(e.name)) files.push(p);
    }
  };
  for (const d of [path.join(root, "skills"), ...projects.map((p) => path.join(p, ".claude", "skills"))]) collect(d, true, 0);
  for (const d of [path.join(root, "commands"), ...projects.map((p) => path.join(p, ".claude", "commands"))]) collect(d, false, 0);
  const items = [];
  for (const f of files) {
    let text = null;
    try { const st = fs.statSync(f); if (st.isFile() && st.size <= SCAN_FILE_MAX) text = fs.readFileSync(f, "utf8"); } catch (_) { continue; }
    if (text == null) continue;
    // the same reader as the .md import (public/frontmatter.js, #446): a description on several lines is read whole
    const { meta, body } = frontmatter.parse(text);
    if (!body) continue;
    const name = String(meta.name || path.basename(f).replace(/\.(md|markdown)$/i, "")).replace(/\s+/g, " ").trim().slice(0, 40);
    if (!name) continue;
    items.push({
      file: f, kind: /[\\/]skills[\\/]/.test(f) ? "skill" : "command", name,
      about: frontmatter.oneLine(meta.description, ABOUT_MAX),
      body: body.slice(0, SCAN_BODY_MAX),
    });
  }
  return { root, items };
}

// Routes: GET /api/casquettes, GET /api/casquettes/claude (the scan above), POST /api/casquettes,
// PUT/DELETE /api/casquettes/<id> (Jarvis's own page only, checked by server.js).
async function route(req, res, url, { readBody, sendJson }) {
  const body = req.method === "GET" || req.method === "DELETE" ? {} : await readBody(req).catch(() => ({}));
  const send = (r) => sendJson(res, r.error ? 400 : 200, r.error ? r : { ...r, items: view() });
  if (url === "/api/casquettes" && req.method === "GET") return sendJson(res, 200, { items: view() });
  if (url === "/api/casquettes/claude" && req.method === "GET") return sendJson(res, 200, scanClaude());
  if (url === "/api/casquettes" && req.method === "POST") return send(create(body));
  const back = url.match(/^\/api\/casquettes\/([a-z0-9-]{1,40})\/restore$/);
  if (back && req.method === "POST") return send(restore(back[1]));
  const m = url.match(/^\/api\/casquettes\/([a-z0-9-]{1,40})$/);
  if (m && ID_RE.test(m[1])) {
    if (req.method === "PUT") return send(edit(m[1], body));
    if (req.method === "DELETE") return send(remove(m[1]));
  }
  return sendJson(res, 404, { error: "Introuvable." });
}

module.exports = { init, all, get, forAgent, create, edit, rewrite, restore, remove, resolve, promptSection, parseTags, overlay, chainFor, badge, scanClaude, route, MAX, CONSIGNE_MAX };
