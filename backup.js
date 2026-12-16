// Back up and restore Jarvis (#512): one .zip with the user's data, the keys and accesses only when asked.
// Only the names listed here are written or read back, so nothing else of the disk goes in or comes out.
// Left out: engines, caches, logs, the driven browser's profile, and the harnesses' folder (it holds their own sign-ins).
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");
const zlib = require("zlib");
const { promisify } = require("util");
const { newerThan, parseVersion } = require("./updater");

const deflate = promisify(zlib.deflateRaw), inflate = promisify(zlib.inflateRaw);
const FORMAT = 1, MANIFEST = "jarvis-sauvegarde.json";
const FILES = ["reglages.json", "memoire.json", "dictionnaire.json", "casquettes.json", "agents.json", "connectors.json", "outils.json", "actions.json",
  "raccourcis.json", "modeles-synthese.json", "focus.json", "apprentissage.json", "statistiques.json"];
// mcp.json is an access: the addresses and arguments of the servers often carry a token
const SECRET_FILES = ["MES_CLES.txt", "agenda.json", "mcp.json"];
const FOLDERS = ["sessions", "reunions", "savoir-faire", "notes"];
const MAX_ENTRY = 1024 * 1024 * 1024, MAX_ZIP = 0xfffffff0, MAX_ENTRIES = 60000;   // no zip64
const KEEP_AUTO = 3;
const DAMAGED = "Ce fichier est abîmé ou n'est pas une sauvegarde de Jarvis.";
const oops = (message) => Object.assign(new Error(message), { user: true });

const TABLE = new Uint32Array(256).map((_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n; });
function crc32(buf) {
  if (zlib.crc32) return zlib.crc32(buf);
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = TABLE[(c ^ buf[i]) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

// ---- zip ----
// out: any writable stream. Files are read one by one, so a long list of meetings never fills the memory.
async function writeZip(out, entries, now = new Date()) {
  const time = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
  const date = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
  let at = 0, broken = null;
  out.on("error", (e) => { broken = e; });
  const put = async (b) => {
    if (broken || out.destroyed) throw broken || new Error("closed");
    at += b.length;
    if (!out.write(b)) await new Promise((ok) => { const done = () => { for (const e of ["drain", "close", "error"]) out.off(e, done); ok(); }; for (const e of ["drain", "close", "error"]) out.on(e, done); });
  };
  const central = [];
  let count = 0;
  for (const e of entries) {
    let data;
    try { data = e.data || await fs.promises.readFile(e.file); } catch (_) { if (e.needed) throw oops("Impossible de lire " + e.name + "."); continue; }   // deleted meanwhile
    const packed = await deflate(data), raw = packed.length >= data.length, body = raw ? data : packed;
    if (at + body.length > MAX_ZIP) throw oops("Tes données sont trop grosses pour un seul fichier .zip (4 Go).");
    const name = Buffer.from(e.name, "utf8"), h = Buffer.alloc(26);
    h.writeUInt16LE(20, 0); h.writeUInt16LE(0x0800, 2); h.writeUInt16LE(raw ? 0 : 8, 4); h.writeUInt16LE(time, 6); h.writeUInt16LE(date, 8);
    h.writeUInt32LE(crc32(data), 10); h.writeUInt32LE(body.length, 14); h.writeUInt32LE(data.length, 18); h.writeUInt16LE(name.length, 22);
    const tail = Buffer.alloc(14);   // comment length, disk, attributes, then the offset
    tail.writeUInt32LE(at, 10);
    central.push(Buffer.from("PK\x01\x02\x14\x00", "latin1"), h, tail, name);
    await put(Buffer.concat([Buffer.from("PK\x03\x04", "latin1"), h, name]));
    await put(body);
    count++;
  }
  if (count > 65534) throw oops("Tes données sont trop grosses pour un seul fichier .zip (4 Go).");
  const start = at, dir = Buffer.concat(central), end = Buffer.alloc(22);
  await put(dir);
  end.write("PK\x05\x06", 0, "latin1"); end.writeUInt16LE(count, 8); end.writeUInt16LE(count, 10); end.writeUInt32LE(dir.length, 12); end.writeUInt32LE(start, 16);
  await put(end);
  await new Promise((ok, no) => { if (broken) return no(broken); out.once("error", no); out.end(ok); });
  return at;
}

const readAt = async (fd, pos, len) => { const b = Buffer.alloc(len); const { bytesRead } = await fd.read(b, 0, len, pos); if (bytesRead !== len) throw oops(DAMAGED); return b; };
async function listZip(fd) {
  const size = (await fd.stat()).size;
  if (size < 22) throw oops(DAMAGED);
  const tail = await readAt(fd, Math.max(0, size - 65557), Math.min(size, 65557));
  const i = tail.lastIndexOf("PK\x05\x06", undefined, "latin1");
  if (i < 0 || i + 22 > tail.length) throw oops(DAMAGED);
  const count = tail.readUInt16LE(i + 10), len = tail.readUInt32LE(i + 12), start = tail.readUInt32LE(i + 16);
  if (start + len > size || count > MAX_ENTRIES) throw oops(DAMAGED);
  const dir = await readAt(fd, start, len), out = [];
  for (let p = 0, n = 0; n < count; n++) {
    if (p + 46 > dir.length || dir.toString("latin1", p, p + 4) !== "PK\x01\x02") throw oops(DAMAGED);
    const nameLen = dir.readUInt16LE(p + 28), next = p + 46 + nameLen + dir.readUInt16LE(p + 30) + dir.readUInt16LE(p + 32);
    out.push({ name: dir.toString("utf8", p + 46, p + 46 + nameLen), method: dir.readUInt16LE(p + 10), crc: dir.readUInt32LE(p + 16), packed: dir.readUInt32LE(p + 20), size: dir.readUInt32LE(p + 24), at: dir.readUInt32LE(p + 42) });
    p = next;
  }
  return out;
}
async function readEntry(fd, e) {
  if (e.size > MAX_ENTRY || e.packed > MAX_ENTRY || (e.method !== 0 && e.method !== 8)) throw oops(DAMAGED);
  const h = await readAt(fd, e.at, 30);
  if (h.toString("latin1", 0, 4) !== "PK\x03\x04") throw oops(DAMAGED);
  const body = await readAt(fd, e.at + 30 + h.readUInt16LE(26) + h.readUInt16LE(28), e.packed);
  let data = body;
  if (e.method === 8) try { data = await inflate(body, { maxOutputLength: Math.max(1, e.size) }); } catch (_) { throw oops(DAMAGED); }
  if (data.length !== e.size || crc32(data) !== e.crc) throw oops(DAMAGED);
  return data;
}

// ---- what goes in ----
const SEGMENT = /^(?!\.)(?!.*[. ]$)(?!(?:con|prn|aux|nul|com\d|lpt\d)(?:\.|$))[^\\/:*?"<>|\x00-\x1f]{1,150}$/i;
// A name of the zip that Jarvis writes back: a known file, or a file inside a known folder, never a path that leaves it.
function allowed(name) {
  if (FILES.includes(name) || SECRET_FILES.includes(name)) return true;
  const parts = String(name).split("/");
  return parts.length > 1 && parts.length <= 8 && FOLDERS.includes(parts[0]) && parts.slice(1).every((s) => SEGMENT.test(s));
}
function walk(dir, prefix, out) {
  let list = [];
  try { list = fs.readdirSync(dir, { withFileTypes: true }); } catch (_) { return; }
  for (const e of list) {
    const name = prefix + "/" + e.name, full = path.join(dir, e.name);
    if (e.isDirectory()) { if (SEGMENT.test(e.name)) walk(full, name, out); }
    else if (e.isFile() && allowed(name)) out.push({ name, file: full });   // links are never followed
  }
}
const parse = (buf) => JSON.parse(buf.toString("utf8").replace(/^﻿/, ""));
const readJson = (f) => { try { return parse(fs.readFileSync(f)); } catch (_) { return null; } };

// places: { data, notes } = the data folder and the folder of the meetings (it can be elsewhere)
const dirOf = (places, name) => (name === "reunions" ? places.notes : path.join(places.data, name));
function collect(places, keys) {
  const out = [];
  for (const name of [...FILES, ...(keys ? SECRET_FILES : [])]) { const file = path.join(places.data, name); if (fs.existsSync(file)) out.push({ name, file, needed: true }); }
  for (const f of FOLDERS) {
    // the meetings' folder is chosen by the user and may hold anything: only the meetings themselves
    if (f === "reunions") { for (const id of ls(places.notes)) if (fs.existsSync(path.join(places.notes, id, "reunion.json"))) walk(path.join(places.notes, id), "reunions/" + id, out); }
    else walk(dirOf(places, f), f, out);
  }
  return out;
}
const ls = (dir) => { try { return fs.readdirSync(dir).filter((n) => SEGMENT.test(n)); } catch (_) { return []; } };
const list = (x, key) => (Array.isArray(x) ? x : x && Array.isArray(x[key]) ? x[key] : []).length;
function countOf(names, json) {
  const n = (re) => names.filter((x) => re.test(x)).length;
  return {
    meetings: n(/^reunions\/[^/]+\/reunion\.json$/), sessions: n(/^sessions\/[^/]+\.json$/), memories: list(json("memoire.json"), "memories"),
    agents: list(json("agents.json"), "agents"), skills: list(json("casquettes.json"), "items"), knowHow: n(/^savoir-faire\/[^/]+\/SKILL\.md$/),
  };
}
async function create(out, { places, keys = false, version, now = new Date() }) {
  const entries = collect(places, keys);
  const manifest = {
    app: "jarvis", format: FORMAT, version, createdAt: now.toISOString(), platform: process.platform, keys: !!keys,
    counts: countOf(entries.map((e) => e.name), (f) => readJson(path.join(places.data, f))),
  };
  return writeZip(out, [{ name: MANIFEST, data: Buffer.from(JSON.stringify(manifest, null, 2)) }, ...entries], now);
}
const pad = (n) => String(n).padStart(2, "0");
const stamp = (d = new Date()) => d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate()) + "-" + pad(d.getHours()) + "h" + pad(d.getMinutes());
const fileName = (d) => "Jarvis-sauvegarde-" + stamp(d) + ".zip";

// ---- what comes back ----
// Every entry is unpacked and checked here, before anything is asked: a damaged file is refused while nothing has changed.
async function inspect(file, { version, each } = {}) {
  let fd;
  try { fd = await fs.promises.open(file, "r"); } catch (_) { throw oops(DAMAGED); }
  try {
    const entries = await listZip(fd), first = entries.find((e) => e.name === MANIFEST);
    if (!first || first.size > 1e6) throw oops(DAMAGED);
    let m;
    try { m = parse(await readEntry(fd, first)); } catch (_) { throw oops(DAMAGED); }
    if (!m || m.app !== "jarvis" || !parseVersion(String(m.version || ""))) throw oops(DAMAGED);
    if (!(+m.format <= FORMAT) || newerThan(String(m.version), version)) throw oops("Cette sauvegarde vient d'une version plus récente de Jarvis (" + String(m.version).slice(0, 20) + "). Mets d'abord Jarvis à jour.");
    const names = [], json = {};
    for (const e of entries) {
      if (e === first || !allowed(e.name) || names.includes(e.name) && !e.name.includes("/")) continue;
      const data = await readEntry(fd, e);
      if (!e.name.includes("/") && e.name.endsWith(".json")) try { json[e.name] = parse(data); } catch (_) { throw oops(DAMAGED); }
      names.push(e.name);
      if (each) await each(e.name, data);
    }
    const at = new Date(m.createdAt);
    return {
      version: String(m.version).replace(/^v/, ""), createdAt: isNaN(at) ? "" : at.toISOString(), platform: ["win32", "darwin", "linux"].includes(m.platform) ? m.platform : "",
      keys: names.some((n) => SECRET_FILES.includes(n)), counts: countOf(names, (f) => json[f]),
    };
  } finally { await fd.close().catch(() => {}); }
}

const here = (p) => { try { return path.isAbsolute(String(p)) && fs.existsSync(String(p)); } catch (_) { return false; } };
const byId = (from, mine) => { const a = Array.isArray(from) ? from : [], ids = new Set(a.map((x) => x && x.id)); return [...a, ...(Array.isArray(mine) ? mine : []).filter((x) => x && !ids.has(x.id))]; };
// What describes a computer rather than its user stays the one of this computer: paths that do not exist here are dropped
// (a backup can come from another system), and where the harnesses' folder is.
function adapt(name, d, mine) {
  mine = mine && typeof mine === "object" ? mine : {};
  if (!d || typeof d !== "object") return d;
  if (name === "reglages.json") {
    const out = { ...d };
    for (const k of ["harnais", "localModel"]) { delete out[k]; if (k in mine) out[k] = mine[k]; }
    const asCard = (l) => (Array.isArray(l) ? l.filter((x) => x && here(x.path)) : []);
    for (const k of ["codeFolders", "codeSessions"]) if (d[k] || mine[k]) out[k] = byId(asCard(d[k]), mine[k]);
    const harnesses = Array.isArray(d.codeHarnesses) ? d.codeHarnesses.filter((h) => h && (!/[\\/]/.test(String(h.command || "")) || here(h.command))) : [];
    if (d.codeHarnesses || mine.codeHarnesses) out.codeHarnesses = byId(harnesses, mine.codeHarnesses);
    if (d.profileSource === "file" && !here(d.profileFile)) { out.profileFile = mine.profileFile || ""; out.profileSource = mine.profileSource || "text"; }
    return out;
  }
  if (name === "actions.json") {
    const out = { ...d };
    for (const k of ["folders", "fileFolders"]) if (Array.isArray(d[k])) out[k] = [...new Set([...d[k].filter(here), ...(Array.isArray(mine[k]) ? mine[k] : [])])];
    if (Array.isArray(d.apps)) { const apps = d.apps.filter((a) => a && (here(a.exe) || !/[\\/]/.test(String(a.exe || "")))); out.apps = [...apps, ...(Array.isArray(mine.apps) ? mine.apps : []).filter((a) => a && !apps.some((x) => x.name === a.name))]; }
    return out;
  }
  // what is connected on this computer stays connected
  const key = { "connectors.json": "connectors", "outils.json": "tools", "mcp.json": "servers" }[name];
  return key ? { ...mine, ...d, [key]: byId(d[key], mine[key]) } : d;
}
// The keys of the file win, those only this computer has stay.
function mergeKeys(text, mine) {
  const names = new Set(), NAME = /^\s*([A-Za-z0-9_]+)\s*=/;
  for (const l of text.split(/\r?\n/)) { const m = NAME.exec(l); if (m) names.add(m[1]); }
  const extra = String(mine || "").split(/\r?\n/).filter((l) => { const m = NAME.exec(l); return m && !names.has(m[1]); });
  return text.replace(/\s*$/, "\n") + (extra.length ? extra.join("\n") + "\n" : "");
}

function move(from, to) {
  fs.mkdirSync(path.dirname(to), { recursive: true });
  try { fs.renameSync(from, to); }
  catch (e) {
    if (e.code !== "EXDEV") throw e;   // the meetings can be on another drive
    fs.cpSync(from, to, { recursive: true });
    fs.rmSync(from, { recursive: true, force: true });
  }
}
const autoDir = (places) => path.join(places.data, "sauvegardes");
// Conversations, meetings and savoir-faire are added to those of this computer (same one: the file's wins);
// everything else is replaced. beforeSwap: called just before the first change, throws to give up.
async function restore(file, { places, version, beforeSwap = () => {}, now = new Date() }) {
  const dir = autoDir(places), stage = path.join(dir, "en-cours"), aside = path.join(dir, "remplace");
  await fs.promises.mkdir(dir, { recursive: true });
  const clear = () => { for (const d of [stage, aside]) fs.rmSync(d, { recursive: true, force: true }); };
  clear();
  const saved = path.join(dir, "avant-restauration-" + stamp(now) + "-" + pad(now.getSeconds()) + ".zip");
  try {
    await create(fs.createWriteStream(saved, { mode: 0o600 }), { places, keys: true, version, now });
  } catch (e) { fs.rmSync(saved, { force: true }); throw e.user ? e : oops("Impossible de sauvegarder l'état actuel : rien n'a été restauré."); }
  const units = new Map();   // one unit = what is swapped in one go: a file, a conversation, a meeting
  const swapped = [];
  try {
    const info = await inspect(file, { version, each: async (name, data) => {
      const parts = name.split("/");
      if (parts.length === 1) units.set(name, path.join(places.data, name));
      else units.set(parts.slice(0, 2).join("/"), path.join(dirOf(places, parts[0]), parts[1]));
      const to = path.join(stage, ...parts);
      await fs.promises.mkdir(path.dirname(to), { recursive: true });
      await fs.promises.writeFile(to, data);
    } });
    beforeSwap();
    // from here on nothing is awaited: no other request can write between two swaps
    for (const name of units.keys()) {
      const f = path.join(stage, name);
      if (name === "MES_CLES.txt") { let mine = ""; try { mine = fs.readFileSync(units.get(name), "utf8").replace(/^﻿/, ""); } catch (_) {} fs.writeFileSync(f, mergeKeys(fs.readFileSync(f, "utf8").replace(/^﻿/, ""), mine), { mode: 0o600 }); }
      else if (!name.includes("/")) fs.writeFileSync(f, JSON.stringify(adapt(name, readJson(f), readJson(units.get(name))), null, 2));
    }
    for (const [name, to] of units) {
      const old = path.join(aside, name), had = fs.existsSync(to);
      if (had) move(to, old);
      swapped.push({ to, old: had ? old : "" });
      move(path.join(stage, name), to);
    }
    try { clear(); } catch (_) {}
    const autos = ls(dir).filter((n) => /^avant-restauration-.*\.zip$/.test(n)).sort();
    for (const n of autos.slice(0, -KEEP_AUTO)) try { fs.unlinkSync(path.join(dir, n)); } catch (_) {}
    return { ...info, saved };
  } catch (e) {
    let whole = true;
    for (const s of swapped.reverse()) try { fs.rmSync(s.to, { recursive: true, force: true }); if (s.old) move(s.old, s.to); } catch (_) { whole = false; }
    if (whole) try { clear(); } catch (_) {}   // otherwise what was set aside stays in sauvegardes/remplace
    if (e.user) throw e;
    throw oops(whole ? "La restauration a échoué, rien n'a changé. Ferme ce qui utilise les fichiers de Jarvis, puis réessaie." : "La restauration s'est arrêtée en route. Ton état d'avant est dans " + saved + ".");
  }
}

// ---- routes ----
// opts: places(), version, busy() (text when a recording runs), restart(), log(text)
function createBackup(opts) {
  const downloads = new Map(), boot = crypto.randomBytes(6).toString("hex");
  let up = null, working = false;
  const incoming = () => path.join(autoDir(opts.places()), "recue.zip");
  const forget = () => { up = null; fs.rmSync(incoming(), { force: true }); };
  async function receive(req) {
    forget();
    const f = incoming();
    fs.mkdirSync(path.dirname(f), { recursive: true });
    let size = 0;
    req.on("data", (c) => { size += c.length; if (size > MAX_ZIP) req.destroy(new Error("too big")); });
    await require("stream/promises").pipeline(req, fs.createWriteStream(f, { mode: 0o600 }));
    const info = await inspect(f, { version: opts.version });
    up = { id: crypto.randomBytes(12).toString("hex"), file: f };
    return { id: up.id, info };
  }
  // Returns true when the request was one of these routes. fromPage: the request comes from Jarvis's own page.
  async function handle(req, res, url, { fromPage, sendJson, readBody }) {
    if (!url.startsWith("/api/backup")) return false;
    const send = (code, body) => { sendJson(res, code, body); return true; };
    if (req.method === "GET" && url === "/api/backup") return send(200, { boot });
    // a download is a plain navigation, without the page's headers: its address is single-use and comes from the POST below
    const dl = req.method === "GET" && /^\/api\/backup\/file\/([a-f0-9]{24})$/.exec(url);
    if (dl) {
      const d = downloads.get(dl[1]);
      downloads.delete(dl[1]);
      if (!d || Date.now() - d.at > 60000) return send(404, { error: "Cette sauvegarde n'est plus disponible. Recommence." });
      res.writeHead(200, { "Content-Type": "application/zip", "Content-Disposition": `attachment; filename="${fileName(new Date())}"`, "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff" });
      // cut on an error, so the browser reports a failed download instead of keeping half a file
      try { await create(res, { places: opts.places(), keys: d.keys, version: opts.version }); } catch (e) { opts.log("Sauvegarde : " + e.message); res.destroy(); }
      return true;
    }
    if (!fromPage || req.method !== "POST") return send(403, { error: "Refusé." });
    try {
      if (opts.busy()) throw oops("Arrête d'abord l'enregistrement.");
      if (url === "/api/backup") {
        const id = crypto.randomBytes(12).toString("hex");
        for (const [k, d] of downloads) if (Date.now() - d.at > 60000) downloads.delete(k);
        downloads.set(id, { at: Date.now(), keys: (await readBody(req)).keys === true });
        return send(200, { url: "/api/backup/file/" + id });
      }
      if (working) throw oops("Une restauration est déjà en cours.");
      if (url === "/api/backup/cancel") { forget(); return send(200, { ok: true }); }
      working = true;
      try {
        if (url === "/api/backup/check") return send(200, await receive(req));
        if (url === "/api/backup/restore") {
          if (!up || (await readBody(req)).id !== up.id) throw oops("Choisis de nouveau le fichier à restaurer.");
          const r = await restore(up.file, { places: opts.places(), version: opts.version, beforeSwap: () => { if (opts.busy()) throw oops("Arrête d'abord l'enregistrement."); } });
          try { forget(); } catch (_) {}
          opts.log("Restauration de la sauvegarde du " + r.createdAt + " (v" + r.version + "), état d'avant : " + r.saved);
          // what the modules keep in memory is the former state: the engine starts again before it can write it back
          res.on("close", opts.restart);
          return send(200, { ok: true, saved: r.saved });
        }
      } finally { working = false; }
      return send(404, { error: "Introuvable." });
    } catch (e) {
      if (!e.user) opts.log("Sauvegarde : " + e.message);
      if (url === "/api/backup/check") try { forget(); } catch (_) {}
      return send(400, { error: e.user ? e.message : "La lecture du fichier a échoué. Réessaie." });
    }
  }
  return { handle };
}

module.exports = { createBackup, create, inspect, restore, allowed, adapt, mergeKeys, writeZip, crc32, MANIFEST, FILES, SECRET_FILES };
