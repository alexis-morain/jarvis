// App Code (#344): the harnesses (Claude Code, OpenCode, Antigravity, Vibe CLI, free command), the folder
// cards (one discussion = one real folder + one harness) and the two ways in: the computer's own terminal
// opened on the folder (child_process.spawn, detached) and the "quick question" run non-interactively.
// Zero npm dependency, and Jarvis never reads the exchanges: the terminal keeps them, the quick question
// only carries back the answer. The cards live in reglages.json (readSettings / saveSettings in server.js).
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const { spawn } = require("child_process");

// The presets of the issue. No Grok preset (#344). askArgs is how the harness answers one question
// without its interactive screen (claude -p, opencode run); a free command starts with no extra argument.
const PRESETS = [
  { id: "claude", name: "Claude Code", command: "claude", askArgs: ["-p"] },
  { id: "opencode", name: "OpenCode", command: "opencode", askArgs: ["run"] },
  { id: "antigravity", name: "Antigravity", command: "antigravity", askArgs: [] },
  { id: "vibe", name: "Vibe CLI", command: "vibe", askArgs: [] },
];

const MAX_HARNESSES = 12;
const MAX_FOLDERS = 50;
const MAX_QUESTION = 4000;
const MAX_ANSWER = 20000;
const ASK_TIMEOUT_MS = 120000;   // one question, one answer: past two minutes Jarvis gives up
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

// One optional argument list for the quick question, given by the user for a free command.
function cleanAskArgs(args) {
  if (!Array.isArray(args)) return [];
  const out = [];
  for (const a of args.slice(0, 8)) {
    const s = String(a || "").slice(0, 300);
    if (!s || CONTROL_RE.test(s)) return null;   // one bad argument: refuse the whole list
    out.push(s);
  }
  return out;
}

// The saved harnesses: id, name, command, optional askArgs. Known commands (the presets and the ones
// Jarvis already knows) keep their askArgs even when the user did not repeat them.
function normalizeHarnesses(raw) {
  const list = Array.isArray(raw) ? raw : [];
  const out = [];
  for (const h of list.slice(0, MAX_HARNESSES)) {
    if (!h || typeof h !== "object") continue;
    const command = cleanCommand(h.command);
    if (!command) continue;
    if (out.some((x) => x.command.toLowerCase() === command.toLowerCase())) continue;
    let askArgs = cleanAskArgs(h.askArgs);
    if (askArgs === null) askArgs = [];
    if (!askArgs.length) {
      const known = PRESETS.find((p) => p.command.toLowerCase() === command.toLowerCase()) || out.find((x) => x.command.toLowerCase() === command.toLowerCase());
      if (known) askArgs = known.askArgs.slice();
    }
    const id = /^[a-z0-9-]{1,40}$/i.test(String(h.id || "")) && !out.some((x) => x.id === h.id) ? h.id : newId();
    out.push({ id, name: String(h.name || "").trim().slice(0, 60) || baseName(command), command, askArgs });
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

// The whole app's part of reglages.json, with defaults.
function settings(s) {
  const st = s && typeof s === "object" ? s : {};
  const harnesses = normalizeHarnesses(st.codeHarnesses);
  const folders = normalizeFolders(st.codeFolders);
  const last = String(st.codeLastHarness || "");
  return {
    harnesses,
    folders,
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

// The quick question: plain text — line breaks and tabs allowed, no other control character (#432).
// It goes as one argument of a spawn, never interpreted by a shell (see spawnSpec for .cmd and .bat).
function checkQuestion(raw) {
  const s = String(raw || "").trim();
  if (!s) return { error: "Écris d'abord ta question." };
  if (s.length > MAX_QUESTION) return { error: `Question trop longue (${s.length} caractères, ${MAX_QUESTION} au plus).` };
  if (QUESTION_CONTROL_RE.test(s)) return { error: "Question refusée : caractères de contrôle interdits." };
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

// How to start the harness (#433): its full path, never a lookup in the discussion's folder. A .cmd or .bat
// (what npm installs on Windows) cannot be spawned without cmd.exe: the line is built with every argument
// escaped, so nothing in the question (& | % " …) is ever read as a command. cmd.exe cannot carry a line
// break inside an argument: there, line breaks become spaces.
function spawnSpec(harness, question, platform = process.platform, env = process.env) {
  const file = resolveInPath(harness && harness.command, platform, env);
  if (!file) return { error: "Impossible de lancer le harnais : commande introuvable." };
  const args = [...askArgsOf(harness), question];
  if (platform === "win32" && /\.(cmd|bat)$/i.test(file)) {
    const line = [file.replace(CMD_META_RE, "^$1"), ...args.map((a) => cmdArg(String(a).replace(/\r?\n|\r/g, " ")))].join(" ");
    return { cmd: env.ComSpec || env.COMSPEC || "cmd.exe", args: ["/d", "/s", "/c", `"${line}"`], verbatim: true };
  }
  return { cmd: file, args, verbatim: false };
}

// The question goes as the last argument, after the harness's own non-interactive arguments.
function askArgsOf(harness) {
  return (harness && Array.isArray(harness.askArgs) ? harness.askArgs : []).slice();
}

// One question -> one answer. Resolves { text, ms, bytes } or { error }; the child is killed at the timeout,
// and only sizes and durations ever leave this function (the caller logs them, never the content).
function quickAsk(harness, folder, question, opts = {}) {
  const timeoutMs = Math.min(Math.max(+opts.timeoutMs || ASK_TIMEOUT_MS, 5000), 600000);
  const q = checkQuestion(question);
  if (q.error) return Promise.resolve(q);
  return new Promise((resolve) => {
    let done = false;
    const end = (r) => { if (!done) { done = true; resolve(r); } };
    const t0 = Date.now();
    let out = "", err = "";
    const spec = spawnSpec(harness, q.text);
    if (spec.error) return end({ error: spec.error });
    let child;
    try {
      // stdin closed (#434): a harness that reads its input to the end gets it at once instead of waiting 2 min
      child = spawn(spec.cmd, spec.args, { cwd: folder, windowsHide: true, windowsVerbatimArguments: spec.verbatim, stdio: ["ignore", "pipe", "pipe"] });
    } catch (e) {
      return end({ error: "Impossible de lancer le harnais." });
    }
    const timer = setTimeout(() => {
      try { child.kill(); } catch (_) {}
      end({ error: `Le harnais n'a pas répondu en ${Math.round(timeoutMs / 1000)} s : question abandonnée.` });
    }, timeoutMs);
    timer.unref && timer.unref();
    child.stdout && child.stdout.on("data", (d) => { if (out.length < MAX_ANSWER * 4) out += d; });
    child.stderr && child.stderr.on("data", (d) => { if (err.length < 4000) err += d; });
    child.on("error", () => { clearTimeout(timer); end({ error: "Impossible de lancer le harnais." }); });
    child.on("close", (code) => {
      clearTimeout(timer);
      const ms = Date.now() - t0;
      const text = out.slice(0, MAX_ANSWER).trim();
      if (text) return end({ text, ms, bytes: Buffer.byteLength(text) });
      if (code === null) return;   // killed by the timeout, already answered
      end({ error: (err ? err.slice(-300).trim() + " " : "") + `(code ${code})`.trim(), ms });
    });
  });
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
function terminalCommand(command, folder, platform = process.platform, env = process.env) {
  if (platform === "win32") {
    if (detectInPath("wt", platform, env)) return { cmd: "wt", args: ["-d", folder, command] };
    return { cmd: "cmd.exe", args: ["/K", command], cwd: folder };
  }
  if (platform === "darwin") {
    const shell = `cd ${folder.replace(/\\/g, "\\\\").replace(/"/g, "")} && ${command}`;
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
  if (found === "gnome-terminal") return { cmd: found, args: ["--working-directory=" + folder, "--", command] };
  if (found === "konsole") return { cmd: found, args: ["--workdir", folder, "-e", command] };
  return { cmd: found, args: ["-e", command], cwd: folder };
}

// Launches the terminal, detached so it survives Jarvis; resolves { ok } or { error }.
function launchTerminal(command, folder, opts = {}) {
  const platform = opts.platform || process.platform;
  const env = opts.env || process.env;
  const doSpawn = opts.spawnImpl || spawn;
  const t = terminalCommand(command, folder, platform, env);
  if (t.error) return Promise.resolve(t);
  return new Promise((resolve) => {
    let done = false;
    const end = (r) => { if (!done) { done = true; resolve(r); } };
    try {
      const child = doSpawn(t.cmd, t.args, { cwd: t.cwd || folder, detached: true, stdio: "ignore", windowsHide: false });
      child.on("error", () => end({ error: "Impossible d'ouvrir le terminal." }));
      child.unref();
      setTimeout(() => end({ ok: true, via: t.cmd }), 1500);
    } catch (_) {
      end({ error: "Impossible d'ouvrir le terminal." });
    }
  });
}

module.exports = { PRESETS, MAX_HARNESSES, MAX_FOLDERS, MAX_QUESTION, MAX_ANSWER, newId, baseName, cleanCommand, cleanAskArgs, normalizeHarnesses, normalizeFolders, settings, detectInPath, resolveInPath, spawnSpec, checkQuestion, checkFolder, quickAsk, terminalCommand, launchTerminal };
