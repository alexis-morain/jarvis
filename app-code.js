// App Code (#344, #457, #549): the harnesses (Claude Code, Codex, OpenCode, Antigravity, Vibe CLI, free command), the cards
// of the sessions (title, folder, harness, agent, model, state, the harness's own session id: never the discussion),
// and the computer's own terminal opened on the folder (child_process.spawn, detached). The terminal inside Jarvis is
// code-terminal.js. Zero npm dependency. The cards live in reglages.json (readSettings / saveSettings in server.js).
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const { spawn } = require("child_process");

// The presets of the issue. No Grok preset (#344).
const PRESETS = [
  { id: "claude", name: "Claude Code", command: "claude", args: [] },
  { id: "codex", name: "Codex", command: "codex", args: [] },
  { id: "opencode", name: "OpenCode", command: "opencode", args: [] },
  { id: "antigravity", name: "Antigravity", command: "agy", args: [] },   // its command line, not the editor
  { id: "vibe", name: "Vibe CLI", command: "vibe", args: [] },
];
// Before #549, a harness kept the arguments of its question mode (askArgs): what started it without its screen.
const QUESTION_MODE = { claude: ["-p", "--print"], codex: ["exec"], opencode: ["run"], agy: ["-p"], vibe: ["-p"] };

const MAX_HARNESSES = 12;
const MAX_FOLDERS = 50;
const MAX_SESSIONS = 200;
const MAX_QUESTION = 20000;
const STATES = ["done", "error", "idle"];   // "running", "waiting" and "open" only exist while a terminal runs
// No control character ever reaches a command line or an argument (spawn with an array of args, never a shell).
const CONTROL_RE = /[\u0000-\u001f\u007f]/;
// A question may hold line breaks and tabs (Maj + Entrée, #432); every other control character stays refused.
const QUESTION_CONTROL_RE = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/;

const newId = () => crypto.randomUUID().replace(/-/g, "").slice(0, 12);
const baseName = (p) => String(p || "").replace(/[\\/]+$/, "").split(/[\\/]/).pop() || String(p || "");

// The launch command: one word, no space, no quote, no shell metacharacter — it goes first on the command
// line of the terminal, so it must stay a bare program name (or a full path without spaces).
function cleanCommand(raw) {
  const s = String(raw || "").trim().slice(0, 200);
  if (!s || CONTROL_RE.test(s) || /[\s"'`|<>;&$(){}[\]!]/.test(s)) return "";
  return s;
}

// The options the user adds to the launch command (a profile, a permission mode…).
function cleanArgs(args) {
  if (!Array.isArray(args)) return [];
  const out = [];
  for (const a of args.slice(0, 8)) {
    const s = String(a || "").slice(0, 300);
    if (!s || CONTROL_RE.test(s)) return null;   // one bad argument: refuse the whole list
    out.push(s);
  }
  return out;
}

// The saved harnesses: id, name, command, options. Options saved before #549 lose the words of the question mode;
// those of a free command were that mode altogether.
function normalizeHarnesses(raw) {
  const list = Array.isArray(raw) ? raw : [];
  const out = [];
  for (const h of list.slice(0, MAX_HARNESSES)) {
    if (!h || typeof h !== "object") continue;
    const command = cleanCommand(h.command);
    if (!command) continue;
    if (out.some((x) => x.command.toLowerCase() === command.toLowerCase())) continue;
    const mode = QUESTION_MODE[baseName(command).toLowerCase().replace(/\.(exe|cmd|bat)$/, "")];
    const args = cleanArgs(Array.isArray(h.args) ? h.args : mode && Array.isArray(h.askArgs) ? h.askArgs.filter((x) => !mode.includes(x)) : []) || [];
    const id = /^[a-z0-9-]{1,40}$/i.test(String(h.id || "")) && !out.some((x) => x.id === h.id) ? h.id : newId();
    out.push({ id, name: String(h.name || "").trim().slice(0, 60) || baseName(command), command, args });
  }
  return out;
}

// The folder cards: one real folder of the computer + one harness. Structural checks only here (no disk
// access): the route checks the folder exists before saving, so a removed folder keeps its card.
function normalizeFolders(raw) {
  const list = Array.isArray(raw) ? raw : [];
  const out = [];
  for (const f of list.slice(0, MAX_FOLDERS)) {
    if (!f || typeof f !== "object") continue;
    const p = String(f.path || "").trim().slice(0, 500);
    if (!p || CONTROL_RE.test(p) || p.includes('"')) continue;
    if (out.some((x) => x.path.toLowerCase() === p.toLowerCase())) continue;
    const id = /^[a-z0-9-]{1,40}$/i.test(String(f.id || "")) && !out.some((x) => x.id === f.id) ? f.id : newId();
    out.push({ id, path: p, name: String(f.name || "").trim().slice(0, 120) || baseName(p), harnessId: String(f.harnessId || "").slice(0, 40), addedAt: +f.addedAt > 0 ? +f.addedAt : Date.now() });
  }
  return out;
}

// The session cards (#436): several per folder. "idle" = nothing sent yet (a card from before the sessions).
function normalizeSessions(raw) {
  const out = [], ids = new Set();
  for (const f of Array.isArray(raw) ? raw : []) {
    if (!f || typeof f !== "object" || out.length >= MAX_SESSIONS) continue;
    const p = String(f.path || "").trim().slice(0, 500);
    if (!p || CONTROL_RE.test(p) || p.includes('"')) continue;
    const id = /^[a-z0-9-]{1,40}$/i.test(String(f.id || "")) && !ids.has(f.id) ? f.id : newId();
    ids.add(id);
    const createdAt = +f.createdAt > 0 ? +f.createdAt : +f.addedAt > 0 ? +f.addedAt : Date.now();
    out.push({
      id, path: p, title: String(f.title || "").replace(/\s+/g, " ").trim().slice(0, 120),
      harnessId: String(f.harnessId || "").slice(0, 40), agentId: String(f.agentId || "jarvis").slice(0, 60),
      model: /^[A-Za-z0-9][\w.:\/@\[\]-]{0,119}$/.test(String(f.model || "")) ? f.model : "",
      sid: /^[A-Za-z0-9][A-Za-z0-9_-]{7,99}$/.test(String(f.sid || "")) ? f.sid : "",
      state: f.state === "waiting" ? "done" : STATES.includes(f.state) ? f.state : "idle",
      createdAt, updatedAt: +f.updatedAt > 0 ? +f.updatedAt : createdAt,
    });
  }
  return out;
}
const titleOf = (text) => { const t = String(text || "").replace(/\s+/g, " ").trim(); return t.length > 70 ? t.slice(0, 69).trim() + "…" : t; };

// The whole app's part of reglages.json, with defaults.
function settings(s) {
  const st = s && typeof s === "object" ? s : {};
  const own = normalizeHarnesses(st.codeHarnesses);
  // nothing chosen yet: every known harness, the page greys the ones that are not installed
  const harnesses = own.length ? own : normalizeHarnesses(PRESETS);
  const folders = normalizeFolders(st.codeFolders);
  const last = String(st.codeLastHarness || "");
  return {
    harnesses,
    folders,   // the known folders, for the folder menu
    // before the sessions, a card was one folder and one harness: each becomes a session with nothing said yet
    sessions: normalizeSessions(Array.isArray(st.codeSessions) ? st.codeSessions : folders),
    lastHarness: harnesses.some((h) => h.id === last) ? last : (harnesses[0] || {}).id || "",
  };
}

// The full path of the command: a plain walk of PATH (+ PATHEXT on Windows), no `where`, no shell, no exec.
// A command given as a full path is kept when the file exists. "" when not found.
function resolveInPath(command, platform = process.platform, env = process.env) {
  const p = platform === "win32" ? path.win32 : path.posix;
  const raw = String(command || "").trim();
  // a full path may hold spaces (C:\Program Files\…); a bare name must stay a clean program name
  const c = p.isAbsolute(raw) && !CONTROL_RE.test(raw) && !raw.includes('"') ? raw : cleanCommand(raw);
  if (!c) return "";
  const isFile = (f) => { try { return fs.statSync(f).isFile(); } catch (_) { return false; } };
  const exts = platform === "win32"
    ? String(env.PATHEXT || ".COM;.EXE;.BAT;.CMD").split(";").filter((x) => x && x.startsWith("."))
    : [""];
  if (p.isAbsolute(c)) {
    if (isFile(c)) return c;
    for (const ext of exts) if (ext && isFile(c + ext.toLowerCase())) return c + ext.toLowerCase();
    return "";
  }
  const dirs = String(env.PATH || env.Path || "").split(platform === "win32" ? ";" : ":").filter(Boolean);
  for (const dir of dirs) {
    for (const ext of exts) {
      const f = path.join(dir, c + ext.toLowerCase());   // the native join: the tests read a Windows PATH on Linux too
      if (isFile(f)) return f;
    }
  }
  return "";
}
const detectInPath = (command, platform, env) => !!resolveInPath(command, platform, env);

// A message: plain text — line breaks and tabs allowed, no other control character (#432).
// It goes as one argument of a spawn, never interpreted by a shell (see spawnSpec for .cmd and .bat).
function checkQuestion(raw) {
  const s = String(raw || "").trim();
  if (!s) return { error: "Écris d'abord ton message." };
  if (s.length > MAX_QUESTION) return { error: `Message trop long (${s.length} caractères, ${MAX_QUESTION} au plus).` };
  if (QUESTION_CONTROL_RE.test(s)) return { error: "Message refusé : caractères de contrôle interdits." };
  return { text: s };
}

// cmd.exe's own characters, escaped with ^ (the scheme of the cross-spawn package, rewritten here: no npm dependency).
const CMD_META_RE = /([()\][%!^"`<>&|;, *?])/g;
// One argument for a cmd.exe line: quoted the way the C runtime reads it, then every cmd character escaped twice,
// because an npm shim (.cmd) passes %* on to node, and that second line is read by cmd.exe again.
function cmdArg(arg) {
  let a = String(arg);
  a = a.replace(/(\\*)"/g, '$1$1\\"');   // backslashes before a quote are doubled, the quote escaped
  a = a.replace(/(\\*)$/, "$1$1");       // trailing backslashes doubled: the closing quote must stay a quote
  return `"${a}"`.replace(CMD_META_RE, "^$1").replace(CMD_META_RE, "^$1");
}

// How to start a harness (#433): its full path, never a lookup in the discussion's folder. A .cmd or .bat
// (what npm installs on Windows) cannot be spawned without cmd.exe: the line is built with every argument
// escaped, so nothing in them (& | % " …) is ever read as a command. cmd.exe cannot carry a line
// break inside an argument: there, line breaks become spaces.
function spawnSpec(command, args, platform = process.platform, env = process.env) {
  const file = resolveInPath(command, platform, env);
  if (!file) return { error: "Impossible de lancer l'outil de code : commande introuvable." };
  if (platform === "win32" && /\.(cmd|bat)$/i.test(file)) {
    const line = [file.replace(CMD_META_RE, "^$1"), ...args.map((a) => cmdArg(String(a).replace(/\r?\n|\r/g, " ")))].join(" ");
    return { cmd: env.ComSpec || env.COMSPEC || "cmd.exe", args: ["/d", "/s", "/c", `"${line}"`], verbatim: true };
  }
  return { cmd: file, args: args.slice(), verbatim: false };
}

// The folder path a discussion may open: a real directory of this computer, no quote, no control character.
function checkFolder(raw) {
  const p = String(raw || "").trim().slice(0, 500);
  if (!p || CONTROL_RE.test(p) || p.includes('"')) return { error: "Dossier refusé : chemin invalide." };
  let real;
  try { real = fs.statSync(path.resolve(p)); } catch (_) { return { error: "Ce dossier n'existe pas sur cet ordinateur." }; }
  if (!real.isDirectory()) return { error: "Ce chemin n'est pas un dossier." };
  return { path: path.resolve(p) };
}

// Voie A: the terminal command to run, per system. Pure: the caller spawns it, and the tests read it.
// Windows: Windows Terminal when present, otherwise cmd keeping the window open. macOS: Terminal.app,
// fallback iTerm. Linux: $TERMINAL, gnome-terminal, konsole or xterm, first found.
// extra: the arguments that resume the session (plain words: --resume and an id checked by SID_RE).
function terminalCommand(command, folder, platform = process.platform, env = process.env, extra = []) {
  const line = [command, ...extra].join(" ");
  if (platform === "win32") {
    if (detectInPath("wt", platform, env)) return { cmd: "wt", args: ["-d", folder, command, ...extra] };
    return { cmd: "cmd.exe", args: ["/K", line], cwd: folder };
  }
  if (platform === "darwin") {
    const shell = `cd ${folder.replace(/\\/g, "\\\\").replace(/"/g, "")} && ${line}`;
    // Terminal.app first; iTerm is the fallback when it is not installed (a plain folder check, no shell).
    // JARVIS_APPS_DIR replaces /Applications in the tests only.
    const dirs = [String(env.JARVIS_APPS_DIR || ""), "/Applications", "/System/Applications/Utilities", "/Applications/Utilities"].filter(Boolean);
    const has = (a) => dirs.some((d) => { try { return fs.existsSync(path.join(d, a)); } catch (_) { return false; } });
    const app = has("Terminal.app") ? "Terminal" : has("iTerm.app") ? "iTerm" : "";
    if (!app) return { error: "Aucun terminal trouvé sur cet ordinateur." };
    return { cmd: "osascript", args: ["-e", `tell application "${app}" to do script "${shell}"`] };
  }
  const names = [String(env.TERMINAL || "").trim(), "gnome-terminal", "konsole", "xterm"].filter(Boolean);
  const found = names.find((n) => detectInPath(n, platform, env));
  if (!found) return { error: "Aucun terminal trouvé sur cet ordinateur." };
  if (found === "gnome-terminal") return { cmd: found, args: ["--working-directory=" + folder, "--", command, ...extra] };
  if (found === "konsole") return { cmd: found, args: ["--workdir", folder, "-e", command, ...extra] };
  return { cmd: found, args: ["-e", command, ...extra], cwd: folder };
}

// Launches the terminal, detached so it survives Jarvis; resolves { ok } or { error }.
function launchTerminal(command, folder, opts = {}) {
  const platform = opts.platform || process.platform;
  const env = opts.env || process.env;
  const doSpawn = opts.spawnImpl || spawn;
  const t = terminalCommand(command, folder, platform, env, opts.extra || []);
  if (t.error) return Promise.resolve(t);
  return new Promise((resolve) => {
    let done = false;
    const end = (r) => { if (!done) { done = true; resolve(r); } };
    try {
      const child = doSpawn(t.cmd, t.args, { cwd: t.cwd || folder, env: { ...env, PWD: folder }, detached: true, stdio: "ignore", windowsHide: false });
      child.on("error", () => end({ error: "Impossible d'ouvrir le terminal." }));
      child.unref();
      setTimeout(() => end({ ok: true, via: t.cmd }), 1500);
    } catch (_) {
      end({ error: "Impossible d'ouvrir le terminal." });
    }
  });
}

module.exports = { PRESETS, MAX_HARNESSES, MAX_FOLDERS, MAX_SESSIONS, MAX_QUESTION, newId, baseName, cleanCommand, cleanArgs, normalizeHarnesses, normalizeFolders, normalizeSessions, titleOf, settings, detectInPath, resolveInPath, spawnSpec, checkQuestion, checkFolder, terminalCommand, launchTerminal };
