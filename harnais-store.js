// The common folder for the harnesses' skills, agents and conversation memory (#372, study #389).
// Claude Code, OpenCode and Vibe accept another folder through an environment variable (CLAUDE_CONFIG_DIR,
// OPENCODE_CONFIG_DIR, VIBE_HOME): Jarvis records it and sets it for its own launches and reads. Antigravity has
// no documented variable, so only a junction of its data folder works. Either way the old location keeps working
// through a junction (Windows: fs.symlinkSync(..., "junction"), no administrator rights needed for folders).
// Migration is always "copy → verify → switch → archive", never a straight move: the old content is renamed to a
// dated archive next to itself, nothing is deleted. Any failure leaves everything in place.
// Nothing moves on its own: every action comes from an explicit click in the settings (#372), the way back too (#518).
const fs = require("fs");
const os = require("os");
const path = require("path");

const MAX_PATH = 500;

// Harnesses and where they keep their files on this computer (same env variables mcp-import.js reads, #389).
// envVar: the variable that moves the whole config when the harness starts; null: junction only (Antigravity).
const HARNESS = [
  { id: "claude-code", label: "Claude Code", envVar: "CLAUDE_CONFIG_DIR" },
  { id: "opencode", label: "OpenCode", envVar: "OPENCODE_CONFIG_DIR" },
  { id: "vibe", label: "Mistral Vibe", envVar: "VIBE_HOME" },
  { id: "antigravity", label: "Antigravity", envVar: null },
];
const HARNESS_IDS = HARNESS.map((h) => h.id);

// The harness's own folder (where its files live today, before any redirection)
function defaultDirOf(h, o = {}) {
  const home = o.home || os.homedir(), env = o.env || process.env;
  // a variable set by the user names the folder itself, not its parent (#518)
  if (h.id === "claude-code") return env.CLAUDE_CONFIG_DIR || path.join(home, ".claude");
  if (h.id === "opencode") return env.OPENCODE_CONFIG_DIR || path.join(env.XDG_CONFIG_HOME || path.join(home, ".config"), "opencode");
  if (h.id === "vibe") return env.VIBE_HOME || path.join(home, ".vibe");
  // Antigravity keeps its data in the roaming app data (Windows) or in ~/.gemini (elsewhere), study #389
  const plat = o.platform || process.platform;
  if (plat === "win32") {
    const appData = env.APPDATA || path.join(home, "AppData", "Roaming");
    return path.join(appData, "Antigravity IDE");
  }
  return path.join(home, ".gemini", "antigravity-ide");
}

// what the settings keep, read back from reglages.json (unknown ids and shapes are dropped)
function cleanSettings(raw) {
  const r = raw && typeof raw === "object" && !Array.isArray(raw) ? raw : {};
  const out = { dir: typeof r.dir === "string" && r.dir.trim() && r.dir.trim().length <= MAX_PATH ? r.dir.trim() : "", harnesses: {} };
  const hs = r.harnesses && typeof r.harnesses === "object" ? r.harnesses : {};
  for (const h of HARNESS) {
    const e = hs[h.id];
    if (!e || typeof e !== "object" || e.redirected !== true) continue;
    out.harnesses[h.id] = {
      redirected: true,
      source: typeof e.source === "string" ? e.source : "",
      envVar: e.envVar === h.envVar ? h.envVar : "",
      envValue: typeof e.envValue === "string" ? e.envValue : "",
      archive: typeof e.archive === "string" ? e.archive : "",
      at: typeof e.at === "string" ? e.at.slice(0, 32) : "",
    };
  }
  return out;
}

const existsDir = (f) => { try { return fs.statSync(f).isDirectory(); } catch (_) { return false; } };
const stamp = () => { const d = new Date(), p = (n) => String(n).padStart(2, "0"); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`; };

// a dated name next to the original, never one already taken
function aside(f) { const base = f + ".jarvis-archive-" + stamp(); let out = base; for (let n = 1; fs.existsSync(out); n++) out = base + "-" + n; return out; }

// ---- copy and verify: plain node walks, no dependency (#372) ----
// live: where the harness will see these files; a link to something inside src is written as living there (#518)
function copyTree(src, dst, live = src) {
  let files = 0, bytes = 0;
  const walk = (from, to) => {
    fs.mkdirSync(to, { recursive: true });
    for (const n of fs.readdirSync(from)) {
      const a = path.join(from, n), b = path.join(to, n);
      const st = fs.lstatSync(a);
      if (st.isSymbolicLink()) { copyLink(a, b, src, live); continue; }
      if (st.isDirectory()) walk(a, b);
      else if (st.isFile()) { fs.copyFileSync(a, b); files++; bytes += st.size; }
    }
  };
  walk(src, dst);
  return { files, bytes };
}

// A skill kept elsewhere and linked here stays a link. One that can't be made (files, on Windows) is left out: the archive has it.
function copyLink(a, b, src, live) {
  try {
    let to = path.resolve(path.dirname(a), fs.readlinkSync(a));
    if (to === src || to.startsWith(src + path.sep)) to = path.join(live, path.relative(src, to));
    let dir = false;
    try { dir = fs.statSync(a).isDirectory(); } catch (_) {}
    fs.symlinkSync(to, b, dir ? (process.platform === "win32" ? "junction" : "dir") : "file");
  } catch (_) {}
}

// every file of src is in dst with the same size, and dst holds nothing more: null when it matches, else why not
function verifyTree(src, dst) {
  const list = (root) => {
    const out = new Map();
    const walk = (dir, rel) => {
      for (const n of fs.readdirSync(dir)) {
        const f = path.join(dir, n), r = rel ? rel + "/" + n : n;
        const st = fs.lstatSync(f);
        if (st.isSymbolicLink()) continue;
        if (st.isDirectory()) walk(f, r);
        else if (st.isFile()) out.set(r, st.size);
      }
    };
    walk(root, "");
    return out;
  };
  let a, b;
  try { a = list(src); } catch (e) { return "dossier source illisible : " + e.message; }
  try { b = list(dst); } catch (e) { return "dossier copié illisible : " + e.message; }
  for (const [r, size] of a) if (b.get(r) !== size) return "fichier différent ou manquant : " + r;
  for (const r of b.keys()) if (!a.has(r)) return "fichier en trop dans la copie : " + r;
  return null;
}

function removeTree(f) { try { fs.rmSync(f, { recursive: true, force: true }); } catch (_) {} }

function createJunction(target, linkPath) {
  fs.symlinkSync(target, linkPath, process.platform === "win32" ? "junction" : "dir");
}
// true when linkPath is itself a link (junction or symlink), whatever it points to
function isLink(f) { try { return fs.lstatSync(f).isSymbolicLink(); } catch (_) { return false; } }

// ---- the store: one instance per Jarvis server, wired to the settings and the log ----
// home / env / platform are for the tests: the real ones are used when they are not given.
function createHarnesses({ dataDir, settingsFile, getSettings, save, log = () => {}, home, env, platform }) {
  const where = { home, env, platform };
  const backupDir = path.join(dataDir, "harnais-backups");
  const raw = () => cleanSettings(getSettings());
  const dirOf = () => raw().dir;
  const record = (id) => raw().harnesses[id] || null;
  const originOf = (h) => defaultDirOf(h, where);

  // a .bak of any config file Jarvis is about to touch, dated, in the data folder (#372)
  function backupFile(f) {
    try {
      if (!f || !fs.existsSync(f)) return "";
      fs.mkdirSync(backupDir, { recursive: true });
      let dst = "";
      for (let n = 0; !dst || fs.existsSync(dst); n++) dst = path.join(backupDir, path.basename(f) + "." + stamp() + (n ? "-" + n : "") + ".bak");
      fs.copyFileSync(f, dst);
      return dst;
    } catch (_) { return ""; }
  }

  const harness = (id) => HARNESS.find((h) => h.id === String(id || ""));
  // where the harness's files live now: the Jarvis folder once redirected, its own folder before
  const sourceOf = (h) => { const r = record(h.id); return r && r.redirected && r.envValue ? r.envValue : originOf(h); };

  function state() {
    const dir = dirOf(), effective = dir || path.join(dataDir, "harnais");
    return {
      dir,
      effectiveDir: effective,
      harnesses: HARNESS.map((h) => {
        const r = record(h.id), origin = originOf(h);
        return {
          id: h.id, label: h.label, envVar: h.envVar,
          origin,
          source: r && r.redirected && r.envValue ? r.envValue : origin,
          target: path.join(effective, h.id),
          redirected: !!(r && r.redirected),
          detected: existsDir(origin) || !!(r && r.redirected),
          at: r ? r.at : "",
        };
      }),
    };
  }

  // the old location is the link to the Jarvis folder, as Jarvis left it
  function linked(r) { try { return isLink(r.source) && fs.realpathSync(r.source) === fs.realpathSync(r.envValue); } catch (_) { return false; } }

  // the environment Jarvis sets when it starts a harness or reads its files (empty before any redirection)
  function envFor(id) {
    const h = harness(id), r = h && record(h.id);
    // Claude Code also keeps ~/.claude.json (its MCP servers, its projects) next to its folder, and looks for another one
    // when the variable is set (#518). The link leads to the same files: without the variable, it is the same Claude Code everywhere.
    if (h && r && h.id === "claude-code" && linked(r)) return {};
    return h && r && r.redirected && h.envVar && r.envValue ? { [h.envVar]: r.envValue } : {};
  }
  function envAll(extra) { return { ...extra, ...HARNESS.reduce((m, h) => ({ ...m, ...envFor(h.id) }), {}) }; }

  function validateDir(dir, { forState } = {}) {
    const d = String(dir || "").trim();
    if (!d || d.length > MAX_PATH) return "Chemin de dossier vide ou trop long.";
    if (!path.isAbsolute(d)) return "Donne un chemin complet (ex. " + (process.platform === "win32" ? "D:\\Jarvis\\harnais" : "/home/moi/Jarvis/harnais") + ").";
    if (path.parse(d).root === d) return "Ce dossier est la racine du disque : choisis un sous-dossier.";
    const home = os.homedir();
    if (path.resolve(d) === path.resolve(home)) return "Ce dossier est ton dossier personnel : choisis un sous-dossier.";
    for (const h of HARNESS) {
      const src = path.resolve(sourceOf(h));
      const w = path.resolve(d);
      if (src === w) return "Ce dossier est celui de " + h.label + " : choisis-en un autre.";
      // one inside the other would nest the junctions and the copies into each other
      if (w.startsWith(src + path.sep) || src.startsWith(w + path.sep)) return "Ce dossier empiète sur le dossier de " + h.label + " (" + src + ").";
    }
    return "";
  }

  // the folder is only saved: the files move when the harnesses are pointed (explicit clicks, #372)
  function setDir(dir) {
    const err = validateDir(dir);
    if (err) return { error: err };
    backupFile(settingsFile);
    const d = String(dir).trim();
    const prev = raw();
    save({ dir: d, harnesses: prev.harnesses });
    log("Harnais : dossier commun réglé sur " + d);
    return { ok: true, dir: d };
  }

  // the choice made at installation (JARVIS_HARNAIS_DIR), kept on the first launch only
  function firstRun(dir) {
    const d = String(dir || "").trim();
    if (!d || dirOf()) return false;
    if (validateDir(d)) return false;
    save({ dir: d, harnesses: raw().harnesses });
    log("Harnais : dossier commun choisi à l'installation, réglé sur " + d);
    return true;
  }

  // copy → verify → switch → archive. When a step fails, everything stays as before.
  function redirect(id) {
    const h = harness(id);
    if (!h) return { error: "Outil de code inconnu." };
    const dir = dirOf() || path.join(dataDir, "harnais");
    const target = path.join(dir, h.id);
    const r = record(h.id);
    const repoint = !!(r && r.redirected && r.envValue && r.source);
    const linkPath = repoint ? r.source : originOf(h);
    const from = repoint ? r.envValue : linkPath;

    if (repoint && path.resolve(from) === path.resolve(target)) return { ok: true, already: true, target };
    if (existsDir(target) && fs.readdirSync(target).length) return { error: "Le dossier de destination existe déjà et n'est pas vide : " + target };
    if (repoint && !existsDir(from)) {
      // the folder it pointed at is gone: just record the new destination, nothing to move
      backupFile(settingsFile);
      save({ dir: dirOf(), harnesses: { ...raw().harnesses, [h.id]: { redirected: true, source: linkPath, envVar: h.envVar || "", envValue: target, archive: r.archive || "", at: new Date().toISOString() } } });
      log("Harnais " + h.id + " : ancien dossier " + from + " introuvable, nouveau dossier enregistré : " + target);
      return { ok: true, copied: false, target };
    }
    if (!repoint && !existsDir(from)) {
      if (h.id === "claude-code") {
        // the link right away, so that Claude Code keeps one .claude.json whoever starts it (#518)
        try { fs.mkdirSync(target, { recursive: true }); fs.mkdirSync(path.dirname(linkPath), { recursive: true }); createJunction(target, linkPath); } catch (_) { /* the variable does it */ }
      }
      if (h.envVar) {
        // nothing to move yet: the variable is enough, the files the harness writes next will land in the Jarvis folder
        backupFile(settingsFile);
        save({ dir: dirOf(), harnesses: { ...raw().harnesses, [h.id]: { redirected: true, source: linkPath, envVar: h.envVar, envValue: target, archive: "", at: new Date().toISOString() } } });
        log("Harnais " + h.id + " : dossier " + linkPath + " introuvable, variable " + h.envVar + " enregistrée pour le dossier Jarvis");
        return { ok: true, copied: false, target };
      }
      return { error: "Dossier introuvable : " + linkPath };
    }
    if (linkPath && path.resolve(dir).startsWith(path.resolve(from) + path.sep)) return { error: "Le dossier commun est à l'intérieur du dossier de " + h.label + "." };

    // 1. copy (never move)
    let copied;
    try { copied = copyTree(from, target, linkPath); } catch (e) { removeTree(target); return { error: "Copie impossible : " + e.message }; }
    // 2. verify: count and compare every file; on failure everything stays in place
    const bad = verifyTree(from, target);
    if (bad) { removeTree(target); return { error: "Vérification échouée, rien n'a changé (" + bad + ")." }; }
    // 3. switch: the old content is renamed to a dated archive next to itself, never deleted
    const archive = aside(from);
    const hadLink = repoint && isLink(linkPath);
    try {
      if (repoint && hadLink) fs.unlinkSync(linkPath);   // the old junction only, never the folder behind it
      fs.renameSync(from, archive);
    } catch (e) { removeTree(target); return { error: "Archivage impossible, rien n'a changé : " + e.message }; }
    // 4. the old location now points to the Jarvis folder: any launcher (inside or outside Jarvis) sees the same files
    try {
      createJunction(target, linkPath);
    } catch (e) {
      // roll back: the archive goes back where it was, the old junction too
      try { fs.renameSync(archive, from); } catch (_) {}
      try { if (repoint && hadLink) createJunction(from, linkPath); } catch (_) {}
      removeTree(target);
      return { error: "Lien impossible, retour en arrière fait : " + e.message };
    }
    backupFile(settingsFile);
    save({
      dir: dirOf(),
      harnesses: { ...raw().harnesses, [h.id]: { redirected: true, source: linkPath, envVar: h.envVar || "", envValue: target, archive, at: new Date().toISOString() } },
    });
    log("Harnais " + h.id + " : " + copied.files + " fichier(s) copiés vers " + target + ", original archivé, " + (h.envVar ? h.envVar + " enregistrée et " : "") + "lien posé de " + linkPath);
    return { ok: true, copied: true, files: copied.files, target, archive };
  }

  // "Revenir en arrière" (#518): the harness's folder is a real one again, where it was, with everything added since.
  // Same order as on the way there: copy → verify → switch → archive. Nothing is deleted.
  function restore(id) {
    const h = harness(id), r = h && record(h.id);
    if (!h) return { error: "Outil de code inconnu." };
    if (!r || !r.source) return { error: "Cet outil de code est déjà à son emplacement d'origine." };
    const link = isLink(r.source);
    if (!link && existsDir(r.source) && fs.readdirSync(r.source).length) return { error: "Un autre dossier existe déjà à l'emplacement d'origine, rien n'a changé : " + r.source };
    mergeClaudeJson(h, r);
    // the Jarvis folder; should it be gone, what was archived on the way there
    const from = existsDir(r.envValue) ? r.envValue : existsDir(r.archive) ? r.archive : "";
    const back = r.source + ".jarvis-retour-" + stamp();
    let files = 0;
    if (from) {
      try { files = copyTree(from, back, r.source).files; } catch (e) { removeTree(back); return { error: "Copie impossible : " + e.message }; }
      const bad = verifyTree(from, back);
      if (bad) { removeTree(back); return { error: "Vérification échouée, rien n'a changé (" + bad + ")." }; }
    }
    const archive = from === r.envValue ? aside(from) : "";
    let archived = false;
    try {
      if (link) fs.unlinkSync(r.source);   // the link only, never the folder behind it
      else if (existsDir(r.source)) fs.rmdirSync(r.source);   // empty
      if (archive) { fs.renameSync(from, archive); archived = true; }
      if (from) fs.renameSync(back, r.source);
    } catch (e) {
      try { if (archived) fs.renameSync(archive, from); } catch (_) {}
      try { if (link) createJunction(r.envValue, r.source); } catch (_) {}
      removeTree(back);
      return { error: "Retour impossible, rien n'a changé. Ferme " + h.label + ", puis réessaie (" + e.message + ")." };
    }
    backupFile(settingsFile);
    const harnesses = { ...raw().harnesses };
    delete harnesses[h.id];
    save({ dir: dirOf(), harnesses });
    log("Harnais " + h.id + " : revenu à " + r.source + ", " + files + " fichier(s)" + (archive ? ", dossier Jarvis archivé : " + archive : ""));
    return { ok: true, files, source: r.source, archive };
  }

  // Claude Code started by an older Jarvis wrote its own .claude.json inside the moved folder (#518): what it holds and the
  // usual one lacks is added there, then it is set aside. Both are backed up first.
  function mergeClaudeJson(h, r) {
    const inside = path.join(r.envValue || "", ".claude.json");
    if (h.id !== "claude-code" || !r.envValue || path.basename(r.source) !== ".claude" || !fs.existsSync(inside)) return false;
    const usual = path.join(path.dirname(r.source), ".claude.json");
    try {
      const plain = (o) => o && typeof o === "object" && !Array.isArray(o);
      const theirs = JSON.parse(fs.readFileSync(inside, "utf8"));
      const mine = fs.existsSync(usual) ? JSON.parse(fs.readFileSync(usual, "utf8")) : {};
      if (!plain(theirs) || !plain(mine)) return false;
      for (const [k, v] of Object.entries(theirs)) if (mine[k] === undefined) mine[k] = v;
      if (plain(theirs.mcpServers) && plain(mine.mcpServers)) mine.mcpServers = { ...theirs.mcpServers, ...mine.mcpServers };
      if (plain(theirs.projects) && plain(mine.projects)) for (const [p, v] of Object.entries(theirs.projects)) {
        const had = mine.projects[p];
        if (!plain(had)) mine.projects[p] = v;
        else if (plain(v) && plain(v.mcpServers)) had.mcpServers = { ...v.mcpServers, ...(plain(had.mcpServers) ? had.mcpServers : {}) };
      }
      backupFile(inside);
      backupFile(usual);
      const tmp = usual + ".jarvis-tmp";
      fs.writeFileSync(tmp, JSON.stringify(mine, null, 2), { encoding: "utf8", mode: 0o600 });
      fs.renameSync(tmp, usual);
      fs.renameSync(inside, aside(inside));
      log("Harnais claude-code : MCP et projets de " + inside + " repris dans " + usual);
      return true;
    } catch (e) { log("Harnais claude-code : " + inside + " illisible, laissé en place (" + e.message + ")"); return false; }
  }

  // At start, for folders moved by an older Jarvis (#518): the link back where it should be, one .claude.json.
  function repair() {
    const h = harness("claude-code"), r = record(h.id);
    if (!r || !r.source || !existsDir(r.envValue)) return false;
    let there = true;
    try { fs.lstatSync(r.source); } catch (_) { there = false; }
    if (!there) { try { createJunction(r.envValue, r.source); log("Harnais claude-code : lien remis de " + r.source); } catch (_) {} }
    return linked(r) && mergeClaudeJson(h, r);
  }

  // the "Migrer vers ce dossier" button: the folder is saved, then every harness found is pointed there
  function migrateAll(dir) {
    const first = setDir(dir);
    if (first.error) return { error: first.error };
    const results = {};
    for (const h of HARNESS) {
      const r = record(h.id), src = sourceOf(h);
      if (r && r.redirected && path.resolve(src) === path.resolve(path.join(dir, h.id))) { results[h.id] = { ok: true, already: true }; continue; }
      if (!r && !existsDir(src)) { results[h.id] = { ok: true, absent: true }; continue; }
      results[h.id] = redirect(h.id);
    }
    return { ok: true, dir: dir.trim(), results };
  }

  // Jarvis's own page only: the guard (exact Origin + custom header) is done in server.js, as for the MCP routes
  async function route(req, res, url, { readBody, sendJson }) {
    if (req.method === "GET" && url === "/api/harnais") return sendJson(res, 200, state());
    if (req.method === "POST" && url === "/api/harnais/dir") { const b = await readBody(req); const r = setDir(b.dir); return sendJson(res, r.error ? 400 : 200, r); }
    if (req.method === "POST" && url === "/api/harnais/redirect") { const b = await readBody(req); const r = redirect(b.id); return sendJson(res, r.error ? 400 : 200, r); }
    if (req.method === "POST" && url === "/api/harnais/restore") { const b = await readBody(req); const r = restore(b.id); return sendJson(res, r.error ? 400 : 200, r); }
    if (req.method === "POST" && url === "/api/harnais/migrate") { const b = await readBody(req); const r = migrateAll(b.dir); return sendJson(res, r.error ? 400 : 200, r); }
    return sendJson(res, 404, { error: "Introuvable." });
  }

  return { state, setDir, firstRun, redirect, restore, repair, migrateAll, envFor, envAll, route, backupFile, validateDir };
}

module.exports = { createHarnesses, cleanSettings, defaultDirOf, copyTree, verifyTree, HARNESS, HARNESS_IDS };
