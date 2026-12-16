// App Code terminals (#549): each session's harness runs in a real pseudo-terminal, shown by xterm.js in the page.
// Who opens the pseudo-terminal: jarvis-pty.exe on Windows (ConPTY, installer/Pty.cs), jarvis-pty on macOS
// (installer/macos/jarvis-pty.c), the `script` command on Linux. All three relay it over stdin and stdout.
// The state of a session comes from signals the harness sends (code-sessions.js, `watch`), never from its words.
// What goes through a terminal stays in memory: it is never written to a file nor to a log. Zero npm dependency.
const fs = require("fs");
const os = require("os");
const path = require("path");
const crypto = require("crypto");
const { spawn, execFile, execFileSync } = require("child_process");
const { resolveInPath } = require("./app-code");

const MAX_BUFFER = 2 * 1024 * 1024;   // the end of the display, kept to come back to a session
const MAX_BEHIND = 16 * 1024 * 1024;  // a page this late is dropped, it can attach again
const MAX_ENDED = 10;                 // ended terminals still shown (an error message stays readable)
const MAX_INPUT = 1024 * 1024;
const MIN_WINDOWS_BUILD = 17763;      // the first Windows 10 with ConPTY

const clamp = (v, min, max, def) => { const n = Math.round(+v); return n > 0 ? Math.min(max, Math.max(min, n)) : def; };
const sizeOf = (o) => ({ cols: clamp(o && o.cols, 20, 500, 100), rows: clamp(o && o.rows, 5, 200, 30) });

// ---- the program that opens the pseudo-terminal ----
function helperOf(platform = process.platform, env = process.env) {
  if (platform === "linux") return resolveInPath("script", platform, env) && resolveInPath("stty", platform, env) ? resolveInPath("script", platform, env) : "";
  if (platform === "win32" && !((+os.release().split(".")[2] || 0) >= MIN_WINDOWS_BUILD)) return "";
  const f = env.JARVIS_PTY_HELPER || path.join(__dirname, platform === "win32" ? "jarvis-pty.exe" : "jarvis-pty");
  return fs.existsSync(f) ? f : "";
}
const available = () => !!helperOf();

const shQuote = (s) => `'${String(s).replace(/'/g, "'\\''")}'`;
// one argument, the way the Windows C runtime reads it back
const winQuote = (s) => { const a = String(s); return a && !/[\s"]/.test(a) ? a : `"${a.replace(/(\\*)"/g, '$1$1\\"').replace(/(\\+)$/, "$1$1")}"`; };
const TTY_MARK = /\x1b\]7749;(\/dev\/[\w/]+)\x07/;

// How to start a harness (spec: spawnSpec of app-code.js) inside a pseudo-terminal. Pure: the tests read it.
function ptyCommand(helper, spec, size, platform = process.platform, shell = process.env.SHELL) {
  if (platform === "win32") {
    const line = spec.verbatim ? [spec.cmd, ...spec.args].join(" ") : [spec.cmd, ...spec.args].map(winQuote).join(" ");
    // CreateProcess stops at 32767 characters, cmd.exe at 8191
    if (line.length > (spec.verbatim ? 8000 : 32000)) return { error: "Message trop long pour le lancement : lance la session sans message, puis colle-le dans le terminal." };
    return { cmd: helper, args: [String(size.cols), String(size.rows), "--run", line], verbatim: true, framed: true };
  }
  if (platform === "darwin") return { cmd: helper, args: [String(size.cols), String(size.rows), spec.cmd, ...spec.args], framed: true };
  // script runs its command through $SHELL: sh here, then the user's own shell is given back to the harness.
  // The terminal says its name first, for stty to change its size from outside.
  const back = shell ? `SHELL=${shQuote(shell)}; export SHELL` : "unset SHELL";
  // script does not stop its program when Jarvis is killed outright: a loop beside it watches for that ($$: the harness).
  const watch = `(trap '' HUP; while kill -0 ${process.pid} && kill -0 $$; do sleep 3; done; kill -0 ${process.pid} || { kill -s HUP -- -$$; sleep 2; kill -s KILL -- -$$; }) </dev/null >/dev/null 2>&1 &`;
  const line = `stty cols ${size.cols} rows ${size.rows}; printf '\\033]7749;%s\\007' "$(tty)"; ${watch} ${back}; exec ${[spec.cmd, ...spec.args].map(shQuote).join(" ")}`;
  return { cmd: helper, args: ["-qfec", line, "/dev/null"], shell: "/bin/sh", framed: false };
}
// The helpers read frames: one letter, the length (4 bytes, little endian), the content.
function frame(type, body) {
  const b = Buffer.isBuffer(body) ? body : Buffer.from(body), h = Buffer.alloc(5);
  h.write(type, 0, "latin1");
  h.writeUInt32LE(b.length, 1);
  return Buffer.concat([h, b]);
}

// ---- stopping: everything the harness started leaves with it ----
function descendants(pid) {
  let out = "";
  try { out = execFileSync("ps", ["-A", "-o", "pid=,ppid="], { encoding: "utf8", timeout: 5000 }); } catch (_) { return [pid]; }
  const kids = new Map();
  for (const l of out.split("\n")) { const [p, pp] = l.trim().split(/\s+/).map(Number); if (p) kids.set(pp, [...(kids.get(pp) || []), p]); }
  const all = [pid];
  for (let i = 0; i < all.length; i++) all.push(...(kids.get(all[i]) || []));
  return all;
}
const signalAll = (pids, sig) => { for (const p of pids) try { process.kill(p, sig); } catch (_) {} };
function kill(t, now) {
  if (t.ended) return;
  // Windows: the helper holds a job object, which takes every process down when the helper leaves
  if (process.platform === "win32") { try { t.child.stdin.end(); } catch (_) {} if (now) { try { t.child.kill(); } catch (_) {} } else setTimeout(() => { if (!t.ended) t.child.kill(); }, 3000).unref(); return; }
  const pids = descendants(t.child.pid);
  signalAll(pids.slice(1), "SIGHUP");
  if (now) { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 250); signalAll(pids, "SIGKILL"); return; }
  setTimeout(() => signalAll(pids.filter((p) => p !== t.child.pid || !t.ended), "SIGKILL"), 1500).unref();
}

// ---- the terminals ----
const terms = new Map();    // session id -> terminal
const opening = new Set();  // being prepared
const byToken = new Map();  // token of the harness's signals -> terminal

const MODE_RE = /\x1b\[\?([\d;]+)([hl])/g;
function keep(t, b) {
  t.chunks.push(b);
  t.size += b.length;
  while (t.size > MAX_BUFFER && t.chunks.length > 1) {
    const old = t.chunks.shift();
    t.size -= old.length;
    t.seen = Math.max(0, t.seen - old.length);
    t.cut = true;
    // what leaves the buffer may have switched a screen or an input mode on: it is replayed first
    for (const m of old.toString("latin1").matchAll(MODE_RE)) for (const n of m[1].split(";")) t.modes.set(n, m[2]);
  }
}
const replayOf = (t) => Buffer.concat([Buffer.from([...t.modes].map(([n, v]) => `\x1b[?${n}${v}`).join(""), "latin1"), ...t.chunks]);

function setState(t, state) {
  if (t.ended || t.state === state) return;
  t.state = state;
  if (t.o.onState) t.o.onState(state);
}
// What a harness says of itself: { state, sid, title }. Nothing here ever answers for the user.
function signal(t, s) {
  if (!s || t.ended) return;
  if (s.sid && s.sid !== t.sid) { t.sid = s.sid; if (t.o.onSid) t.o.onSid(s.sid); }
  if (s.title && t.o.onTitle) t.o.onTitle(s.title);
  if (s.state) setState(t, s.state);
}
// Called by the hooks of a harness: the token says which terminal it runs in.
function hook(token, name, body) {
  const t = byToken.get(String(token || ""));
  if (!t) return false;
  if (t.watch && t.watch.hook) try { signal(t, t.watch.hook(name, body && typeof body === "object" ? body : {}, t)); } catch (_) {}
  return true;
}

// o: { key, spec, cwd, env, cols, rows, sid, given, watch, hookUrl, onSid, onTitle, onState, onEnd }.
// spec, sid, given and watch come from launch() in code-sessions.js. watch: { files({ url, token, dir }) writes
// what the launch needs, hook, notify and poll return signals, follow sends them }; spec is given what files returned. Resolves to { error } or { ok }.
async function open(o) {
  if (isLive(o.key) || opening.has(o.key)) return { error: "Cette session est déjà ouverte." };
  const helper = helperOf();
  if (!helper) return { error: "Pas de terminal intégré sur cet ordinateur : ouvre la session dans une fenêtre à part." };
  const token = crypto.randomBytes(24).toString("hex"), size = sizeOf(o), w = o.watch || null;
  let dir = "", given = {};
  const clean = () => { if (dir) { try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) {} dir = ""; } };
  if (w && w.files && o.hookUrl) {
    opening.add(o.key);
    try { dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-code-")); given = (await w.files({ url: o.hookUrl, token, dir })) || {}; }
    catch (_) { clean(); given = {}; }
    finally { opening.delete(o.key); }   // no signal: the session is shown as "open"
  }
  const spec = typeof o.spec === "function" ? o.spec(given) : o.spec;
  const c = spec.error ? spec : ptyCommand(helper, spec, size);
  if (c.error) { clean(); return { error: c.error }; }
  const env = { ...process.env, PWD: o.cwd, ...(o.env || {}), ...(given.env || {}), TERM: "xterm-256color", COLORTERM: "truecolor", ...(c.shell ? { SHELL: c.shell } : {}) };
  let child;
  try { child = spawn(c.cmd, c.args, { cwd: o.cwd, env, windowsHide: true, windowsVerbatimArguments: !!c.verbatim, stdio: ["pipe", "pipe", "pipe"] }); }
  catch (_) { clean(); return { error: "Impossible de lancer l'outil de code." }; }

  const t = { o, child, given: o.given || {}, files: given, taken: (sid) => [...terms.values()].some((x) => x !== t && x.sid === sid), framed: c.framed, watch: w, token, chunks: [], size: 0, seen: 0, modes: new Map(), client: null, state: "open", sid: o.sid || "", at: Date.now(), cols: size.cols, rows: size.rows, tty: "", head: c.framed ? null : "", tail: "", ended: false, code: null };
  terms.delete(o.key);
  terms.set(o.key, t);
  byToken.set(token, t);

  const show = (b) => {
    if (!b.length) return;
    keep(t, b);
    if (t.client) {
      t.seen = t.size;
      t.client.write(b);
      if (t.client.writableLength > MAX_BEHIND) t.client.destroy();
    }
    if (w && w.notify) {
      // a notification of the terminal itself (OSC 9); "9;4;…" is a progress bar
      const s = t.tail + b.toString("latin1");
      let end = 0;
      for (const m of s.matchAll(/\x1b\]9;([^\x07\x1b]*)(?:\x07|\x1b\\)/g)) { end = m.index + m[0].length; if (!/^\d+;/.test(m[1])) signal(t, w.notify(m[1])); }
      t.tail = s.slice(Math.max(end, s.length - 1024));
    }
  };
  child.stdout.on("data", (b) => {
    if (t.head === null) return show(b);
    // Linux: the name of the terminal comes first, it is not part of the display
    t.head += b.toString("latin1");
    const m = t.head.match(TTY_MARK);
    if (!m && t.head.length < 4096) return;
    const rest = Buffer.from(m ? t.head.slice(0, m.index) + t.head.slice(m.index + m[0].length) : t.head, "latin1");
    if (m) t.tty = m[1];
    t.head = null;
    if (t.tty && (t.cols !== size.cols || t.rows !== size.rows)) resize(o.key, t);
    show(rest);
  });
  child.stderr.on("data", show);   // the helper's own message when it cannot start
  child.stdin.on("error", () => {});
  let poll = 0;
  if (w && w.poll) {
    let busy = false;
    poll = setInterval(async () => {
      if (busy || t.ended) return;
      busy = true;
      try { signal(t, await w.poll(t)); } catch (_) {}
      busy = false;
    }, 1000);
    poll.unref();
  }
  if (w && w.follow) w.follow(t, (s) => signal(t, s)).catch(() => {});
  let failed = false;
  const end = async (code, sig) => {
    if (t.ended) return;
    if (t.head) { const rest = Buffer.from(t.head, "latin1"); t.head = null; show(rest); }
    // the last look: the session's id may have been written while it was leaving
    if (w && w.poll) try { signal(t, await w.poll(t, true)); } catch (_) {}
    if (t.ended) return;
    t.ended = true;
    t.code = sig ? null : code;
    clearInterval(poll);
    byToken.delete(token);
    clean();
    if (t.client) { t.client.end(); t.client = null; }
    const ended = [...terms.entries()].filter(([, x]) => x.ended);
    for (const [k] of ended.slice(0, Math.max(0, ended.length - MAX_ENDED))) terms.delete(k);
    // Ctrl + C and a closed terminal are ways to leave, not failures
    const ok = !failed && (t.stopped || !code || [129, 130, 131, 143].includes(code) || (code >>> 0) === 0xC000013A);
    t.state = ok ? "done" : "error";
    if (o.onEnd) o.onEnd({ state: t.state, code: t.code, ms: Date.now() - t.at, sid: t.sid, stopped: !!t.stopped });
    for (const f of t.waiters || []) f();
  };
  child.on("error", () => { failed = true; end(-1); });
  child.on("close", end);
  return { ok: true };
}

const live = (key) => { const t = terms.get(key); return t && !t.ended ? t : null; };
const isLive = (key) => !!live(key);
// "running", "waiting", "done" or "open" while it runs; "" otherwise
const stateOf = (key) => { const t = live(key); return t ? t.state : ""; };

function write(key, data) {
  const t = live(key);
  if (!t) return { error: "L'outil de code de cette session est arrêté." };
  const b = Buffer.from(String(data == null ? "" : data), "utf8");
  if (!b.length) return { ok: true };
  if (b.length > MAX_INPUT) return { error: "Texte trop long pour le terminal." };
  t.child.stdin.write(t.framed ? frame("i", b) : b);
  return { ok: true };
}
function resize(key, o) {
  const t = live(key);
  if (!t) return { error: "L'outil de code de cette session est arrêté." };
  const s = sizeOf(o);
  t.cols = s.cols; t.rows = s.rows;
  if (t.framed) { const b = Buffer.alloc(4); b.writeUInt16LE(s.cols, 0); b.writeUInt16LE(s.rows, 2); t.child.stdin.write(frame("r", b)); }
  else if (t.tty) execFile("stty", ["-F", t.tty, "cols", String(s.cols), "rows", String(s.rows)], { timeout: 5000 }, () => {});
  return { ok: true };
}
// The display, as it comes. One page at a time: two would both answer the questions a program asks its terminal.
// X-Replay: the bytes already shown once, whose questions must not be answered again.
function attach(key, res) {
  const t = terms.get(key);
  if (!t) return false;
  const past = replayOf(t), fresh = t.size - t.seen;
  if (t.client) { t.client.end(); t.client = null; }
  t.seen = t.size;
  res.writeHead(200, { "Content-Type": "application/octet-stream", "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff", "X-Replay": String(past.length - fresh), "X-Live": t.ended ? "0" : "1" });
  res.write(past);
  if (t.ended) { res.end(); return true; }
  res.flushHeaders();
  t.client = res;
  res.on("close", () => { if (t.client === res) t.client = null; });
  res.on("error", () => {});
  // the beginning is gone: a change of size makes the harness draw its whole screen again
  if (t.cut) { const { cols, rows } = t; resize(key, { cols, rows: rows - 1 }); setTimeout(() => { if (t.rows === rows - 1) resize(key, { cols, rows }); }, 150).unref(); }
  return true;
}
// Resolves once everything is stopped.
function close(key) {
  const t = live(key);
  if (!t) return Promise.resolve(false);
  t.stopped = true;
  return new Promise((resolve) => { (t.waiters = t.waiters || []).push(() => resolve(true)); kill(t); });
}
function forget(key) { const t = terms.get(key); if (t && t.ended) terms.delete(key); }

// Jarvis quits: the harnesses stop with it, their sessions are resumed by their id.
process.on("exit", () => { for (const t of terms.values()) kill(t, true); });

module.exports = { available, helperOf, ptyCommand, frame, winQuote, open, live, isLive, stateOf, write, resize, attach, close, forget, hook, descendants, MAX_BUFFER };
