// App Code sessions (#437, study in discussion #489): one message at a time to a harness run without its screen, in
// the session it keeps itself, and the discussion read back from the harness's own files. Jarvis keeps no copy: the
// messages of the turn in progress live in memory, reglages.json only holds the card (app-code.js, normalizeSessions).
// The permissions are the harness's, with its own settings: an action it refuses is shown as refused.
// Text goes through stdin whenever the harness reads it: no cmd.exe quoting, no length limit. Zero npm dependency.
const fs = require("fs");
const fsp = fs.promises;
const os = require("os");
const path = require("path");
const { spawn, execFile, execFileSync } = require("child_process");
const { StringDecoder } = require("string_decoder");
const { spawnSpec, baseName } = require("./app-code");

const IS_WIN = process.platform === "win32";
const IDLE_MS = 15 * 60000;        // a harness silent for that long is stopped: a build may be quiet for minutes
const MAX_ITEMS = 400;             // messages and actions shown, the latest ones
const MAX_TEXT = 40000;
const MAX_FILE = 12 * 1024 * 1024; // the end of a very long discussion is enough
const SID_RE = /^[A-Za-z0-9][A-Za-z0-9_-]{7,99}$/;
const MODEL_RE = /^[A-Za-z0-9][\w.:\/@\[\]-]{0,119}$/;

const clip = (s, n) => { const t = String(s == null ? "" : s); return t.length > n ? t.slice(0, n - 1) + "…" : t; };
const jsonOf = (s) => { try { return JSON.parse(s); } catch (_) { return null; } };
const textOf = (content) => typeof content === "string" ? content
  : (Array.isArray(content) ? content : []).filter((c) => c && typeof c.text === "string" && /text/i.test(String(c.type || ""))).map((c) => c.text).join("\n");

// ---- the agent's instructions, sent once with the first message and hidden when the discussion is read back ----
const INTRO_RE = /^\s*<consignes-jarvis>[\s\S]*?<\/consignes-jarvis>\s*/;
function withInstructions(text, agent) {
  if (!agent || !agent.persona) return text;
  const persona = String(agent.persona).replace(/<\/?consignes-jarvis>/g, "");
  return `<consignes-jarvis>\nPour toute cette session, tu joues « ${agent.name} », un agent défini par l'utilisateur :\n${persona}\n</consignes-jarvis>\n\n${text}`;
}

// ---- items: { id, role: "user" | "assistant" | "action", text, kind, failed } ----
const user = (text, id) => ({ id, role: "user", text: clip(String(text).replace(INTRO_RE, "").trim(), MAX_TEXT) });
const said = (text, id) => ({ id, role: "assistant", text: clip(String(text).trim(), MAX_TEXT) });
// What an action does, from the tool's name: each harness has its own names for the same five things.
function kindOf(name) {
  const n = String(name || "").toLowerCase();
  if (/web|fetch|browser|http|url/.test(n)) return "web";
  if (/edit|write|patch|replace|create|file_change|notebook/.test(n)) return "edit";
  if (/grep|glob|search|find|list|\bls\b/.test(n)) return "search";
  if (/read|view|cat\b/.test(n)) return "read";
  if (/bash|shell|command|exec|run|terminal|powershell/.test(n)) return "run";
  return "other";
}
const unquote = (v) => { const s = String(v); const j = /^".*"$/s.test(s) ? jsonOf(s) : null; return typeof j === "string" ? j : s; };
function targetOf(input) {
  const i = input && typeof input === "object" ? input : {};
  for (const k of ["file_path", "filePath", "path", "Path", "AbsolutePath", "TargetFile", "notebook_path", "command", "CommandLine", "cmd", "pattern", "Query", "query", "url", "Url", "description"]) {
    const v = Array.isArray(i[k]) ? i[k].join(" ") : i[k];
    if (typeof v === "string" && v.trim()) return clip(unquote(v).replace(/\s+/g, " ").trim(), 300);
  }
  return "";
}
const action = (name, input, id, failed) => {
  const kind = kindOf(name), target = targetOf(input);
  return { id, role: "action", kind, text: target || clip(name, 120), ...(kind === "other" && target ? { tool: clip(name, 80) } : {}), ...(failed ? { failed: true } : {}) };
};

// ---- Claude Code: the same message blocks in the stream and in its file ----
function claudeBlocks(m, put, fail) {
  const msg = m.message || {}, content = typeof msg.content === "string" ? [{ type: "text", text: msg.content }] : Array.isArray(msg.content) ? msg.content : [];
  content.forEach((c, i) => {
    const id = c.id || `${msg.id || m.uuid}-${m.uuid || ""}-${i}`;
    if (m.type === "user" && c.type === "tool_result") { if (c.is_error) fail(c.tool_use_id); return; }
    if (c.type === "text" && String(c.text || "").trim()) put(m.type === "user" ? user(c.text, id) : said(c.text, id));
    else if (c.type === "tool_use") put(action(c.name, c.input, id));
  });
}
// Commands typed in the terminal and their output are kept as user messages: not part of what was said
const CLAUDE_NOISE = /^\s*<(command-|local-command|bash-|system-reminder|task-notification)/;

// ---- the harnesses Jarvis can hold a discussion with, by program name ----
// args(o): o = { sid, model, extra, text }; extra = the user's own arguments ("Mode question" without its base).
// event(d, t): one JSON line of the stream -> t.put / t.fail / t.sid / t.partial / t.error.
const DRIVERS = {
  claude: {
    base: ["-p"],
    args: (o) => ["-p", ...o.extra, "--output-format", "stream-json", "--verbose", "--include-partial-messages", ...(o.model ? ["--model", o.model] : []), ...(o.sid ? ["--resume", o.sid] : [])],
    event(d, t) {
      if (d.session_id) t.sid(d.session_id);
      if (d.parent_tool_use_id) return;   // a subagent's own exchanges
      if (d.type === "stream_event") {
        const e = d.event || {};
        if (e.type === "message_start") t.partial("");
        if (e.type === "content_block_delta" && e.delta && e.delta.type === "text_delta") t.partial(e.delta.text, true);
      } else if (d.type === "assistant") { t.partial(""); claudeBlocks(d, t.put, t.fail); }
      else if (d.type === "user") claudeBlocks({ ...d, message: { ...d.message, content: (Array.isArray((d.message || {}).content) ? d.message.content : []).filter((c) => c.type === "tool_result") } }, t.put, t.fail);
      else if (d.type === "system" && d.subtype === "permission_denied") t.refuse(d.tool_use_id);
      else if (d.type === "result" && d.is_error) t.error(d.result || (Array.isArray(d.errors) ? d.errors.join(" ") : "") || d.subtype);
    },
    resume: (sid) => ["--resume", sid],
    models: async () => ["opus", "sonnet", "haiku"],
    async read(sid, env) {
      const root = path.join(env.CLAUDE_CONFIG_DIR || path.join(env.HOME_DIR, ".claude"), "projects");
      for (const d of await dirs(root)) {
        const f = path.join(root, d, sid + ".jsonl");
        if (!fs.existsSync(f)) continue;
        const out = collector();
        for (const l of await lines(f)) {
          if (l.isSidechain || l.isMeta || l.isCompactSummary || (l.type !== "user" && l.type !== "assistant")) continue;
          if (l.type === "user" && CLAUDE_NOISE.test(textOf((l.message || {}).content))) continue;
          claudeBlocks(l, out.put, out.fail);
        }
        return out.items;
      }
      return null;
    },
  },
  codex: {
    base: ["exec"],
    args: (o) => ["exec", ...o.extra, ...(o.sid ? ["resume", o.sid] : []), "--json", ...(o.model ? ["--model", o.model] : []), "-"],
    event(d, t) {
      if (d.thread_id) t.sid(d.thread_id);
      if (d.type === "turn.failed") return t.error((d.error || {}).message);
      if (d.type === "error") return t.error(d.message);
      const i = d.item;
      if (!i) return;
      if (i.type === "agent_message") t.put(said(i.text, i.id));
      else if (i.type === "command_execution") t.put(action("shell", { command: i.command }, i.id, i.status === "failed" || i.status === "declined" || i.exit_code > 0));
      else if (i.type === "file_change") t.put(action("edit", { path: (i.changes || []).map((c) => c.path).join(", ") }, i.id, i.status === "failed"));
      else if (i.type === "web_search") t.put(action("web", { query: i.query }, i.id));
      else if (i.type === "mcp_tool_call") t.put(action(`${i.server}.${i.tool}`, i.arguments, i.id, i.status === "failed"));
    },
    resume: (sid) => ["resume", sid],
    async models(run) {
      const d = jsonOf(await run(["debug", "models"]));
      return ((d && d.models) || []).filter((m) => m.visibility !== "hide").map((m) => m.slug);
    },
    async read(sid, env) {
      const root = path.join(env.CODEX_HOME || path.join(env.HOME_DIR, ".codex"), "sessions");
      const newest = async (d) => (await dirs(d)).sort().reverse();
      for (const y of await newest(root)) for (const m of await newest(path.join(root, y))) for (const day of await newest(path.join(root, y, m))) {
        const dir = path.join(root, y, m, day);
        const f = (await fsp.readdir(dir)).find((n) => n.endsWith(sid + ".jsonl"));
        if (!f) continue;
        const out = collector();
        for (const l of await lines(path.join(dir, f))) {
          const p = l.payload || {};
          if (l.type !== "event_msg") continue;
          // older Codex versions
          if (p.type === "user_message") out.put(user(p.message, "u" + l.timestamp));
          else if (p.type === "agent_message") out.put(said(p.message, "a" + l.timestamp));
          if (p.type !== "item_completed" || !p.item) continue;
          const i = p.item;
          if (i.type === "UserMessage") out.put(user(textOf(i.content), i.id));
          else if (i.type === "AgentMessage") out.put(said(textOf(i.content), i.id));
          else if (i.type === "CommandExecution") out.put(action("shell", { command: Array.isArray(i.command) ? i.command[i.command.length - 1] : i.command }, i.id, i.exit_code > 0));
          else if (i.type === "FileChange") out.put(action("edit", { path: (Array.isArray(i.changes) ? i.changes.map((c) => c.path) : Object.keys(i.changes || {})).join(", ") }, i.id));
          else if (i.type === "WebSearch") out.put(action("web", { query: i.query }, i.id));
          else if (i.type === "McpToolCall") out.put(action(`${i.server}.${i.tool}`, i.arguments, i.id));
        }
        return out.items;
      }
      return null;
    },
  },
  opencode: {
    base: ["run"],
    args: (o) => ["run", ...o.extra, "--format", "json", ...(o.model ? ["--model", o.model] : []), ...(o.sid ? ["--session", o.sid] : [])],
    event(d, t) {
      if (d.sessionID) t.sid(d.sessionID);
      const p = d.part || {};
      if (d.type === "text") t.put(said(p.text, p.id));
      else if (d.type === "tool_use") t.put(action(p.tool, (p.state || {}).input, p.id || p.callID, (p.state || {}).status === "error"));
      else if (d.type === "error") t.error((((d.error || {}).data) || {}).message || (d.error || {}).name);
    },
    resume: (sid) => ["--session", sid],
    models: async (run) => (await run(["models"])).split(/\r?\n/).map((l) => l.trim()).filter((l) => l.includes("/")),
    async read(sid, env, run) {
      const raw = await run(["export", sid]), d = jsonOf(raw.slice(Math.max(0, raw.indexOf("{"))));
      if (!d || !Array.isArray(d.messages)) return null;
      const out = collector();
      for (const m of d.messages) for (const p of m.parts || []) {
        if (p.type === "text" && !p.synthetic && String(p.text || "").trim()) out.put((m.info || {}).role === "user" ? user(p.text, p.id) : said(p.text, p.id));
        else if (p.type === "tool") out.put(action(p.tool, (p.state || {}).input, p.id, (p.state || {}).status === "error"));
      }
      return out.items;
    },
  },
  vibe: {
    base: ["-p"],
    args: (o) => ["-p", ...o.extra, "--output", "streaming", ...(o.model && !o.sid ? ["--model", o.model] : []), ...(o.sid ? ["--resume", o.sid] : [])],
    event(d, t) { if (d.sessionId) t.sid(d.sessionId); const i = vibeItem(d); if (i && i.role !== "user") t.put(i); },
    resume: (sid) => ["--resume", sid],
    // its entries move from the journal to content-addressed chunks as the session grows: take them wherever they are
    async read(sid, env) {
      const dir = path.join(env.VIBE_HOME || path.join(env.HOME_DIR, ".vibe"), "logs", "session", "unified", sid);
      if (!fs.existsSync(dir)) return null;
      const found = new Map();
      const walk = (v, depth) => {
        if (!v || typeof v !== "object" || depth > 12) return;
        if (Array.isArray(v)) { for (const x of v) walk(x, depth + 1); return; }
        if (v.sessionId === sid && v.id && v.createdAt && (v.type === "message" || v.type === "effect")) {
          const old = found.get(v.id);
          if (!old || (v.updatedAt || 0) >= (old.updatedAt || 0)) found.set(v.id, v);
          return;
        }
        for (const x of Object.values(v)) walk(x, depth + 1);
      };
      for (const f of await names(path.join(dir, "chunks"))) { const s = await tail(path.join(dir, "chunks", f)); walk(jsonOf(s), 0); }
      for (const f of await names(path.join(dir, "journal"))) for (const l of await lines(path.join(dir, "journal", f))) walk(l, 0);
      // same millisecond: the message comes before the action it announces
      return [...found.values()].sort((a, b) => a.createdAt - b.createdAt || (a.type === b.type ? 0 : a.type === "message" ? -1 : 1)).map(vibeItem).filter(Boolean);
    },
  },
  agy: {
    base: ["-p"],
    textArg: true,
    args: (o) => [...o.extra, "--output-format", "stream-json", ...(o.model ? ["--model", o.model] : []), ...(o.sid ? ["--conversation", o.sid] : []), "-p", o.text],
    event(d, t) {
      const r = d.result && typeof d.result === "object" ? d.result : d;
      const sid = r.conversation_id || d.conversation_id;
      if (sid) t.sid(sid);
      if (d.event !== "result" && d.type !== "result") return;
      if (r.error) t.error(r.error);
      else if (r.response) t.put(said(r.response, "result"));
    },
    resume: (sid) => ["--conversation", sid],
    models: async (run) => (await run(["models"])).split(/\r?\n/).map((l) => l.trim().split(/\s+/)[0]).filter((l) => /^[a-z][\w.]*-[\w.-]+$/.test(l)),
    async read(sid, env) {
      const f = path.join(env.HOME_DIR, ".gemini", "antigravity-cli", "brain", sid, ".system_generated", "logs", "transcript.jsonl");
      if (!fs.existsSync(f)) return null;
      const out = collector();
      for (const l of await lines(f)) {
        const id = "s" + l.step_index;
        if (l.type === "USER_INPUT" && l.content) out.put(user((String(l.content).match(/<USER_REQUEST>\s*([\s\S]*?)\s*<\/USER_REQUEST>/) || [0, l.content])[1], id));
        else if (l.type === "PLANNER_RESPONSE") {
          if (String(l.content || "").trim()) out.put(said(l.content, id));
          (l.tool_calls || []).forEach((c, n) => out.put(action(c.name, c.args, `${id}-${n}`)));
        }
      }
      return out.items;
    },
  },
};
function vibeItem(e) {
  if (e.type === "message") { const s = textOf(e.content); return s.trim() ? (e.role === "user" ? user(s, e.id) : said(s, e.id)) : null; }
  if (e.type !== "effect" || !e.detail || !e.detail.toolName) return null;
  return action(String(e.detail.toolName).split(".").pop(), e.detail.input, e.id, e.generationStatus === "failed");
}
const nameOf = (command) => baseName(command).toLowerCase().replace(/\.(exe|cmd|bat)$/, "");
const driverOf = (harness) => DRIVERS[nameOf(harness && harness.command)] || null;
// What the user added to the question mode (a profile, a permission mode…) still applies: these are the harness's own settings.
function extraOf(harness, driver) {
  const a = Array.isArray(harness.askArgs) ? harness.askArgs : [];
  return driver.base.every((x, i) => a[i] === x) ? a.slice(driver.base.length) : a.filter((x) => !driver.base.includes(x));
}

// ---- files ----
const dirs = async (d) => { try { return (await fsp.readdir(d, { withFileTypes: true })).filter((e) => e.isDirectory() || e.isSymbolicLink()).map((e) => e.name); } catch (_) { return []; } };
const names = async (d) => { try { return (await fsp.readdir(d)).sort(); } catch (_) { return []; } };
async function tail(f) {
  const h = await fsp.open(f, "r");
  try {
    const { size } = await h.stat(), from = Math.max(0, size - MAX_FILE), b = Buffer.alloc(size - from);
    const { bytesRead } = await h.read(b, 0, b.length, from);
    const s = b.toString("utf8", 0, bytesRead);
    return from ? s.slice(s.indexOf("\n") + 1) : s;
  } finally { await h.close(); }
}
const lines = async (f) => (await tail(f)).split("\n").map(jsonOf).filter((x) => x && typeof x === "object");
// Items in order, one per id: an action announced, then finished, stays one line.
function collector() {
  const items = [], at = new Map();
  return {
    items,
    put(i) {
      if (!i || !i.text) return;
      if (at.has(i.id)) { Object.assign(at.get(i.id), i); return; }
      at.set(i.id, i);
      items.push(i);
    },
    fail(id) { const i = at.get(id); if (i) i.failed = true; },
  };
}

// The harness's environment, plus where its files are. homeDir is only replaced by the tests.
// PWD follows the folder: OpenCode trusts it over the real working directory.
const envOf = (o) => ({ ...process.env, ...(o.cwd ? { PWD: o.cwd } : {}), ...(o.env || {}) });
const placesOf = (o) => ({ ...envOf(o), HOME_DIR: o.homeDir || os.homedir() });

// A short command of the harness (its models, an export): its output, "" when it fails.
function runner(harness, o) {
  return (args) => new Promise((resolve) => {
    const s = spawnSpec(harness.command, args);
    if (s.error) return resolve("");
    execFile(s.cmd, s.args, { cwd: o.cwd || undefined, env: envOf(o), windowsHide: true, windowsVerbatimArguments: s.verbatim, timeout: 30000, maxBuffer: 64 * 1024 * 1024, encoding: "utf8" },
      (err, out) => resolve(err ? "" : String(out || ""))).stdin.end();
  });
}

async function models(harness, o = {}) {
  const d = driverOf(harness);
  if (!d || !d.models) return [];
  try { return [...new Set(await d.models(runner(harness, o)))].filter((m) => MODEL_RE.test(m)).slice(0, 200); } catch (_) { return []; }
}

// The discussion as the harness kept it; null when it cannot be read.
async function transcript(harness, sid, o = {}) {
  const d = driverOf(harness);
  if (!d || !d.read || !SID_RE.test(String(sid || ""))) return null;
  try { const items = await d.read(sid, placesOf(o), runner(harness, o)); return items && items.slice(-MAX_ITEMS); } catch (_) { return null; }
}

// ---- one turn ----
const turns = new Map();   // session id -> turn
function killTree(child) {
  if (!child || child.exitCode !== null || !child.pid) return;
  if (IS_WIN) execFile("taskkill", ["/pid", String(child.pid), "/T", "/F"], { windowsHide: true }, () => {});
  else try { process.kill(-child.pid, "SIGKILL"); } catch (_) { try { child.kill("SIGKILL"); } catch (__) {} }
}

// Starts the harness on one message. o: { key, harness, cwd, text, agent, sid, model, env, idleMs, onSid, onEnd }.
// Returns { error } or { ok }; onEnd({ state, error, ms, sid, items }) comes once, at the end.
function start(o) {
  if (turns.has(o.key)) return { error: "Le harnais répond encore : attends la fin ou arrête-le." };
  const d = driverOf(o.harness);
  const sid = d && SID_RE.test(String(o.sid || "")) ? o.sid : "";
  const model = MODEL_RE.test(String(o.model || "")) ? o.model : "";
  const text = sid ? o.text : withInstructions(o.text, o.agent);
  // a free command: its own arguments, the question last, plain text back, no session
  const args = d ? d.args({ sid, model, text, extra: extraOf(o.harness, d) }) : [...(o.harness.askArgs || []), text];
  const spec = spawnSpec(o.harness.command, args);
  if (spec.error) return { error: spec.error };
  const stdin = d && !d.textArg;
  let child;
  try {
    child = spawn(spec.cmd, spec.args, { cwd: o.cwd, env: envOf(o), windowsHide: true, windowsVerbatimArguments: spec.verbatim, detached: !IS_WIN, stdio: [stdin ? "pipe" : "ignore", "pipe", "pipe"] });
  } catch (_) { return { error: "Impossible de lancer le harnais." }; }

  const c = collector();
  const turn = { child, items: c.items, asked: { id: "q" + Date.now(), role: "user", text: o.text }, partial: "", sid, at: Date.now(), stopped: false };
  turns.set(o.key, turn);
  let error = "", err = "", plain = "", buf = "", refused = false, ended = false, idle;
  const api = {
    put: c.put, fail: c.fail,
    refuse(id) { refused = true; c.fail(id); },
    error(m) { error = clip(m || "Le harnais a signalé une erreur.", 600); },
    partial(s, add) { turn.partial = clip(add ? turn.partial + s : s, MAX_TEXT); },
    sid(s) { if (!turn.sid && SID_RE.test(String(s))) { turn.sid = String(s); if (o.onSid) o.onSid(turn.sid); } },
  };
  const line = (l) => { const e = l.trim() && jsonOf(l); if (e && typeof e === "object") try { d.event(e, api); } catch (_) {} };
  const alive = () => { clearTimeout(idle); idle = setTimeout(() => { error = "Le harnais ne donnait plus signe de vie : arrêté."; killTree(child); }, o.idleMs || IDLE_MS); };
  const end = (code) => {
    if (ended) return;
    ended = true;
    clearTimeout(idle);
    turns.delete(o.key);
    if (d) line(buf); else if (plain.trim()) c.put(said(plain, "plain"));
    if (turn.partial.trim()) c.put(said(turn.partial, "partial"));   // stopped in the middle of a sentence
    const last = [...c.items].reverse().find((i) => i.role === "assistant");
    if (!turn.stopped && !error && (code !== 0 || !last)) error = clip(err.trim().split(/\r?\n/).slice(-4).join(" "), 600) || (last ? "" : "Le harnais n'a rien répondu.");
    if (turn.stopped) error = "";
    // "waiting": it refused an action for lack of permission, or ends with a question
    const state = error ? "error" : refused || (last && /\?\s*$/.test(last.text)) ? "waiting" : "done";
    if (o.onEnd) o.onEnd({ state, error, refused, stopped: turn.stopped, ms: Date.now() - turn.at, sid: turn.sid, items: [turn.asked, ...c.items] });
  };
  const dec = new StringDecoder("utf8"), dec2 = new StringDecoder("utf8");
  child.stdout.on("data", (b) => {
    alive();
    const s = dec.write(b);
    if (!d) { if (plain.length < MAX_TEXT) plain += s; return; }
    buf += s;
    const parts = buf.split("\n");
    buf = parts.pop();
    for (const l of parts) line(l);
  });
  child.stderr.on("data", (b) => { alive(); err = (err + dec2.write(b)).slice(-4000); });
  child.on("error", () => { error = "Impossible de lancer le harnais."; end(-1); });
  child.on("close", end);
  if (stdin) { child.stdin.on("error", () => {}); child.stdin.end(text); }
  alive();
  return { ok: true };
}
const live = (key) => { const t = turns.get(key); return t ? { items: [t.asked, ...t.items].map((i) => ({ ...i })), partial: t.partial } : null; };
const isRunning = (key) => turns.has(key);
function stop(key) { const t = turns.get(key); if (!t) return false; t.stopped = true; killTree(t.child); return true; }
// Jarvis quits: no harness goes on working with nobody to read it
process.on("exit", () => {
  for (const t of turns.values()) {
    if (IS_WIN) { try { execFileSync("taskkill", ["/pid", String(t.child.pid), "/T", "/F"], { windowsHide: true, stdio: "ignore" }); } catch (_) {} } else killTree(t.child);
  }
});

module.exports = { DRIVERS, SID_RE, MODEL_RE, driverOf, extraOf, kindOf, withInstructions, models, transcript, start, live, isRunning, stop };
