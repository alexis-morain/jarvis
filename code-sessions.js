// App Code harnesses (#437, #549): how each one is started in its terminal, resumed by its own session id, and how it
// tells Jarvis where it stands. Jarvis keeps no copy of the discussion: the harness shows it, reglages.json only holds
// the card (app-code.js, normalizeSessions). The permissions are the harness's: the signals below only inform, none
// of them ever answers for the user, and none touches the user's own files. Zero npm dependency.
const fs = require("fs");
const fsp = fs.promises;
const os = require("os");
const path = require("path");
const crypto = require("crypto");
const net = require("net");
const { execFile } = require("child_process");
const { spawnSpec, baseName, titleOf } = require("./app-code");

const SID_RE = /^[A-Za-z0-9][A-Za-z0-9_-]{7,99}$/;
const MODEL_RE = /^[A-Za-z0-9][\w.:\/@\[\]-]{0,119}$/;
const jsonOf = (s) => { try { return JSON.parse(s); } catch (_) { return null; } };
const samePath = (a, b) => { const n = (p) => { const r = path.resolve(String(p || "")); return process.platform === "linux" ? r : r.toLowerCase(); }; return n(a) === n(b); };
const dirs = async (d) => { try { return (await fsp.readdir(d, { withFileTypes: true })).filter((e) => e.isDirectory() || e.isSymbolicLink()).map((e) => e.name); } catch (_) { return []; } };
const names = async (d) => { try { return await fsp.readdir(d); } catch (_) { return []; } };

// ---- the agent's instructions: an option of the harness when it has one, otherwise before the first message ----
const personaOf = (agent) => `Pour toute cette session, tu joues « ${agent.name} », un agent défini par l'utilisateur :\n${String(agent.persona).replace(/<\/?consignes-jarvis>/g, "")}`;
function withInstructions(text, agent) {
  if (!agent || !agent.persona) return text;
  return `<consignes-jarvis>\n${personaOf(agent)}\n</consignes-jarvis>${text ? "\n\n" + text : ""}`;
}
// the title of a session started without a message: the first thing asked in its terminal
const asked = (text) => { const s = String(text || "").replace(/^\s*<consignes-jarvis>[\s\S]*?<\/consignes-jarvis>\s*/, ""); return /^\s*[/<]/.test(s) ? "" : titleOf(s); };

// ---- the signals of each harness ----
// Claude Code: hooks given at launch by --settings (a file only this user reads: it holds the token). It calls Jarvis
// itself, and an empty answer decides nothing.
const CLAUDE_STATE = { UserPromptSubmit: "running", PostToolUse: "running", PostToolUseFailure: "running", PermissionRequest: "waiting", Stop: "done", StopFailure: "done" };
const CLAUDE_WATCH = {
  files({ url, token, dir }) {
    const h = (name, matcher) => ({ [name]: [{ ...(matcher ? { matcher } : {}), hooks: [{ type: "http", url: `${url}?e=${name}`, headers: { "X-Jarvis-Session": token }, timeout: 5 }] }] });
    const file = path.join(dir, "claude.json");
    fs.writeFileSync(file, JSON.stringify({ hooks: {
      ...h("UserPromptSubmit"), ...h("PermissionRequest", "*"), ...h("PostToolUse", "*"), ...h("PostToolUseFailure", "*"), ...h("Stop"), ...h("StopFailure"),
      ...h("Notification", "permission_prompt|elicitation_dialog|idle_prompt"),
    } }), { mode: 0o600 });
    return { settings: file };
  },
  hook(name, b) {
    const state = name === "Notification" ? (b.notification_type === "idle_prompt" ? "done" : "waiting") : CLAUDE_STATE[name];
    // /clear and /resume change the session: the id follows what is really said
    const sid = name === "UserPromptSubmit" && SID_RE.test(String(b.session_id || "")) ? b.session_id : "";
    return { state, sid, title: name === "UserPromptSubmit" ? asked(b.prompt) : "" };
  },
};
// Codex: its own log of the session says when a turn starts and ends; its terminal notifications, limited here to
// the moments it needs the user, say when it waits. Its hooks would ask the user to approve them first.
const CODEX_ASKS = ["approval-requested", "user-input-requested", "plan-mode-prompt", "async-question"];
const codexRoot = (env) => path.join(env.CODEX_HOME || path.join(env.HOME_DIR, ".codex"), "sessions");
async function codexFile(t, env) {
  const root = codexRoot(env), days = [];
  for (const y of await dirs(root)) for (const m of await dirs(path.join(root, y))) for (const d of await dirs(path.join(root, y, m))) days.push(path.join(root, y, m, d));
  days.sort().reverse();
  if (t.sid) { for (const d of days) { const f = (await names(d)).find((n) => n.endsWith(t.sid + ".jsonl")); if (f) return { file: path.join(d, f), sid: t.sid }; } return null; }
  for (const d of days.slice(0, 2)) for (const n of await names(d)) {
    const file = path.join(d, n);
    const st = await fsp.stat(file).catch(() => null);
    if (!n.endsWith(".jsonl") || !st || st.mtimeMs < t.at - 1000) continue;
    const p = (jsonOf(await firstLine(file)) || {}).payload || {};
    if (Date.parse(p.timestamp) >= t.at - 1000 && p.source !== "exec" && typeof p.source !== "object" && samePath(p.cwd, t.o.cwd) && SID_RE.test(String(p.id || "")) && !t.taken(p.id)) return { file, sid: p.id };
  }
  return null;
}
async function readFrom(file, pos, max) {
  const h = await fsp.open(file, "r");
  try { const b = Buffer.alloc(max); const { bytesRead } = await h.read(b, 0, max, pos); return b.subarray(0, bytesRead); } finally { await h.close(); }
}
const firstLine = async (file) => { const s = (await readFrom(file, 0, 512 * 1024)).toString("utf8"); return s.slice(0, Math.max(0, s.indexOf("\n"))); };
const CODEX_WATCH = {
  notify() { return { state: "waiting" }; },
  async poll(t) {
    const m = t.mem = t.mem || {};
    if (t.state !== "waiting") m.since = 0; else if (!m.since) m.since = Date.now();
    if (!m.file) {
      const f = await codexFile(t, placesOf(t.o));
      if (!f) return null;
      m.file = f.file;
      m.pos = t.sid ? (await fsp.stat(f.file)).size : 0;   // a resumed session: only what is new
      if (!t.sid) return { sid: f.sid };
    }
    const out = {};
    for (;;) {
      const b = await readFrom(m.file, m.pos, 4 * 1024 * 1024), end = b.lastIndexOf(10) + 1;
      if (!end) { if (b.length === 4 * 1024 * 1024) m.pos += b.length; break; }   // one enormous line: its end is enough
      m.pos += end;
      for (const l of b.toString("utf8", 0, end).split("\n")) {
        const e = jsonOf(l), p = (e && e.payload) || {};
        if (!e) continue;
        if (p.type === "task_started") out.state = "running";
        else if (p.type === "task_complete" || p.type === "turn_aborted") out.state = "done";
        // it waited, and wrote something since: it works again
        else if (m.since && e.type === "response_item" && Date.parse(e.timestamp) > m.since + 500 && out.state !== "done") out.state = "running";
        if (p.type === "item_completed" && p.item && p.item.type === "UserMessage" && !out.title) out.title = asked((p.item.content || []).map((c) => c.text || "").join(" "));
        else if (p.type === "user_message" && !out.title) out.title = asked(p.message);
      }
      if (b.length < 4 * 1024 * 1024) break;
    }
    return out;
  },
};
// OpenCode: its own local server, on a port and with a password given at launch, tells what happens (a plugin would
// make it write in the user's folders).
const freePort = () => new Promise((resolve, reject) => { const s = net.createServer(); s.on("error", reject); s.listen(0, "127.0.0.1", () => { const { port } = s.address(); s.close(() => resolve(port)); }); });
const OPENCODE_WATCH = {
  async files({ token, dir, agent }) {
    const env = { OPENCODE_SERVER_PASSWORD: token, OPENCODE_SERVER_USERNAME: "opencode" };
    if (agent && agent.persona) {
      const own = jsonOf(process.env.OPENCODE_CONFIG_CONTENT || "") || {}, rules = path.join(dir, "agent.md");
      fs.writeFileSync(rules, personaOf(agent), { mode: 0o600 });
      env.OPENCODE_CONFIG_CONTENT = JSON.stringify({ ...own, instructions: [...(own.instructions || []), rules] });
    }
    return { env, port: await freePort() };
  },
  async follow(t, emit) {
    const headers = { Authorization: "Basic " + Buffer.from("opencode:" + t.token).toString("base64") };
    while (!t.ended) {
      const stop = new AbortController();
      // while it starts, its server may take a request and never answer it: ask again
      const late = setTimeout(() => stop.abort(), 3000);
      const gone = setInterval(() => { if (t.ended) stop.abort(); }, 1000);
      gone.unref();
      try {
        const r = await fetch(`http://127.0.0.1:${t.files.port}/event`, { headers, signal: stop.signal });
        clearTimeout(late);
        const dec = new TextDecoder();
        let buf = "";
        if (r.ok) for await (const c of r.body) {
          buf += dec.decode(c, { stream: true });
          const parts = buf.split("\n");
          buf = parts.pop();
          for (const l of parts) { const e = l.startsWith("data:") ? jsonOf(l.slice(5)) : null; if (e && e.type) emit(OPENCODE_WATCH.hook(e.type, e.properties || {}, t)); }
        }
      } catch (_) {}
      clearTimeout(late);
      clearInterval(gone);
      if (!t.ended) await new Promise((res) => setTimeout(res, 500).unref());
    }
  },
  hook(name, b, t) {
    const info = b.info || {}, id = info.id || b.sessionID || "";
    const m = t.mem = t.mem || { sub: new Set() };
    if (info.parentID) m.sub.add(id);   // a subagent's session: its questions count, not its end
    if (/^(permission|question)\.(v\d+\.)?asked$/.test(name)) return { state: "waiting" };
    if (/^(permission|question)\./.test(name)) return { state: "running" };
    if (!/^session\.(created|updated|status|idle)$/.test(name) || m.sub.has(id)) return null;
    const out = { sid: SID_RE.test(id) ? id : "" };
    if (name === "session.status") out.state = (b.status || {}).type === "idle" ? "done" : t.state === "waiting" ? "" : "running";
    if (name === "session.idle") out.state = "done";
    if (info.title && !/^New session/i.test(info.title)) out.title = titleOf(info.title);
    return out;
  },
};
// Vibe CLI and Antigravity: no signal that can be asked for without changing the user's own files. The session is shown
// as open; only its id is looked for, to resume it.
const agyRoot = (env) => path.join(env.HOME_DIR, ".gemini", "antigravity-cli", "brain");
const AGY_WATCH = {
  async poll(t) {
    const root = agyRoot(placesOf(t.o));
    if (t.sid) return null;
    const found = [];
    for (const d of await dirs(root)) {
      const st = await fsp.stat(path.join(root, d)).catch(() => null);
      if (st && (st.birthtimeMs || st.ctimeMs) >= t.at - 1000 && SID_RE.test(d) && !t.taken(d)) found.push(d);
    }
    return found.length === 1 ? { sid: found[0] } : null;   // two at once: no way to tell which is this one
  },
};
// The id is chosen at launch, and kept once the harness has really saved something under it.
const givenId = (exists, watch = {}) => ({
  ...watch,
  async poll(t) { return !t.sid && t.given.id && (await exists(t.given.id, placesOf(t.o))) ? { sid: t.given.id } : null; },
});
async function claudeHas(sid, env) {
  const root = path.join(env.CLAUDE_CONFIG_DIR || path.join(env.HOME_DIR, ".claude"), "projects");
  for (const d of await dirs(root)) if (fs.existsSync(path.join(root, d, sid + ".jsonl"))) return true;
  return false;
}
const vibeHas = async (sid, env) => fs.existsSync(path.join(env.VIBE_HOME || path.join(env.HOME_DIR, ".vibe"), "logs", "session", "unified", sid));

// ---- the harnesses Jarvis knows how to resume, by program name ----
// args(o): o = { sid, model, extra, text, agent, id, settings }; extra = the user's own options (a profile, a
// permission mode…), id = a new session's,
// settings and port = what its watch prepared.
const DRIVERS = {
  claude: {
    watch: givenId(claudeHas, CLAUDE_WATCH),
    args: (o) => [...o.extra, ...(o.settings ? ["--settings", o.settings] : []), ...(o.model ? ["--model", o.model] : []), ...(o.agent && o.agent.persona ? ["--append-system-prompt", personaOf(o.agent)] : []), ...(o.sid ? ["--resume", o.sid] : ["--session-id", o.id]), ...(o.text ? ["--", o.text] : [])],
    resume: (sid) => ["--resume", sid],
    models: async () => ["opus", "sonnet", "haiku"],
  },
  codex: {
    watch: CODEX_WATCH,
    args: (o) => [...(o.sid ? ["resume"] : []), ...o.extra, "-c", `tui.notifications=${JSON.stringify(CODEX_ASKS)}`, "-c", 'tui.notification_method="osc9"', "-c", 'tui.notification_condition="always"', ...(o.model ? ["--model", o.model] : []), ...(o.sid ? [o.sid] : firstText(o))],
    resume: (sid) => ["resume", sid],
    async models(run) {
      const d = jsonOf(await run(["debug", "models"]));
      return ((d && d.models) || []).filter((m) => m.visibility !== "hide").map((m) => m.slug);
    },
  },
  opencode: {
    watch: OPENCODE_WATCH,
    args: (o) => [...o.extra, ...(o.port ? ["--port", String(o.port), "--hostname", "127.0.0.1"] : []), ...(o.model ? ["--model", o.model] : []), ...(o.sid ? ["--session", o.sid] : []), ...(o.text ? [`--prompt=${o.text}`] : [])],
    resume: (sid) => ["--session", sid],
    models: async (run) => (await run(["models"])).split(/\r?\n/).map((l) => l.trim()).filter((l) => l.includes("/")),
  },
  vibe: {
    watch: givenId(vibeHas),
    args: (o) => [...o.extra, ...(o.sid ? ["--resume", o.sid] : ["--session-id", o.id, ...(o.model ? ["--model", o.model] : []), ...firstText(o)])],
    resume: (sid) => ["--resume", sid],
  },
  agy: {
    watch: AGY_WATCH,
    args: (o) => { const t = firstText(o)[1]; return [...o.extra, ...(o.model ? ["--model", o.model] : []), ...(o.sid ? ["--conversation", o.sid] : []), ...(t && !o.sid ? [`--prompt-interactive=${t}`] : [])]; },
    resume: (sid) => ["--conversation", sid],
    models: async (run) => (await run(["models"])).split(/\r?\n/).map((l) => l.trim().split(/\s+/)[0]).filter((l) => /^[a-z][\w.]*-[\w.-]+$/.test(l)),
  },
};
// "--" first: a message starting with a dash is never read as an option
function firstText(o) { const t = withInstructions(o.text, o.agent); return t ? ["--", t] : []; }
const nameOf = (command) => baseName(command).toLowerCase().replace(/\.(exe|cmd|bat)$/, "");
const driverOf = (harness) => DRIVERS[nameOf(harness && harness.command)] || null;
// The harness's environment, plus where its files are. homeDir is only replaced by the tests.
// PWD follows the folder: OpenCode trusts it over the real working directory.
const envOf = (o) => ({ ...process.env, ...(o.cwd ? { PWD: o.cwd } : {}), ...(o.env || {}) });
const placesOf = (o) => ({ ...envOf(o), HOME_DIR: o.homeDir || os.homedir() });

// What code-terminal.js needs to start a harness. o: { harness, text, agent, sid, model }.
// A free command gets its own options and the message last, and is shown as open.
function launch(o) {
  const d = driverOf(o.harness), extra = o.harness.args || [];
  const sid = d && SID_RE.test(String(o.sid || "")) ? o.sid : "", model = MODEL_RE.test(String(o.model || "")) ? o.model : "";
  const text = sid ? "" : String(o.text || ""), id = sid ? "" : crypto.randomUUID();
  const w = d && d.watch;
  return {
    sid,
    given: { id },
    watch: w && { ...w, ...(w.files ? { files: (x) => w.files({ ...x, agent: o.agent }) } : {}) },
    spec: (files = {}) => spawnSpec(o.harness.command, d ? d.args({ sid, model, extra, text, agent: o.agent, id, settings: files.settings, port: files.port }) : [...extra, ...(text ? [withInstructions(text, o.agent)] : [])]),
  };
}

// A short command of the harness (its models): its output, "" when it fails.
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

module.exports = { DRIVERS, SID_RE, MODEL_RE, driverOf, withInstructions, launch, models };
