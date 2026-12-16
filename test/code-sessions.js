// Plain node check of the App Code's harnesses (#437, #549): the launch arguments of each one, and the signals read from
// them, with events copied from Claude Code 2.1.348, Codex 0.177.3 and OpenCode 1.19.6. Run: node test/code-sessions.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const S = require("../code-sessions");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-sessions-"));
const D = S.DRIVERS, agent = { name: "Relecteur", persona: "Sois bref." }, id = "11111111-2222-4333-8444-555555555555";
const args = (n, o) => D[n].args({ sid: "", model: "", extra: [], text: "", agent: null, id, ...o });

// ---- the launch ----
assert.strictEqual(S.driverOf({ command: "C:\\npm\\claude.cmd" }), D.claude);
assert.strictEqual(S.driverOf({ command: "libre" }), null);
assert.deepStrictEqual(args("claude", { text: "-v ?", model: "opus", extra: ["--permission-mode", "plan"], settings: "/t/c.json" }),
  ["--permission-mode", "plan", "--settings", "/t/c.json", "--model", "opus", "--session-id", id, "--", "-v ?"], "a message is never an option");
assert.deepStrictEqual(args("claude", { sid: "abcd-1234" }), ["--resume", "abcd-1234"]);
assert.ok(args("claude", { agent })[1].includes("Sois bref."), "the agent's instructions as a system prompt");
let a = args("codex", { sid: "abcd-1234", model: "gpt-6" });
assert.strictEqual(a[0], "resume");
assert.deepStrictEqual(a.slice(-3), ["--model", "gpt-6", "abcd-1234"]);
a = args("codex", { text: "salut", agent });
assert.strictEqual(a[a.length - 2], "--");
assert.match(a[a.length - 1], /^<consignes-jarvis>[\s\S]*Sois bref\.[\s\S]*<\/consignes-jarvis>\n\nsalut$/);
assert.deepStrictEqual(args("opencode", { text: "-x", port: 4242 }), ["--port", "4242", "--hostname", "127.0.0.1", "--prompt=-x"]);
assert.deepStrictEqual(args("vibe", { text: "salut" }), ["--session-id", id, "--", "salut"]);
assert.deepStrictEqual(args("agy", { text: "-x" }), ["--prompt-interactive=-x"]);
let l = S.launch({ harness: { command: process.execPath, args: ["-e", "1"] }, text: "salut", sid: "abcd-1234", model: "--yolo" });
assert.strictEqual(l.sid, "", "a free command has no session to resume");
assert.deepStrictEqual(l.spec().args, ["-e", "1", "salut"]);
l = S.launch({ harness: { command: "claude", args: [] }, text: "salut", sid: "abcd-1234" });
assert.strictEqual(l.sid, "abcd-1234");

(async () => {
  // ---- Claude Code: the hooks it is given, and what they say ----
  const f = D.claude.watch.files({ url: "http://127.0.0.1:1/api/code/hook", token: "secret", dir: tmp });
  const hooks = JSON.parse(fs.readFileSync(f.settings, "utf8")).hooks;
  for (const [name, [h]] of Object.entries(hooks)) {
    assert.deepStrictEqual([h.hooks[0].type, h.hooks[0].url, h.hooks[0].headers["X-Jarvis-Session"]], ["http", "http://127.0.0.1:1/api/code/hook?e=" + name, "secret"]);
  }
  const claude = (name, b = {}) => D.claude.watch.hook(name, b);
  assert.deepStrictEqual(claude("UserPromptSubmit", { session_id: id, prompt: "Corrige\nle bug" }), { state: "running", sid: id, title: "Corrige le bug" });
  assert.strictEqual(claude("UserPromptSubmit", { prompt: "/clear" }).title, "", "a command is not a title");
  assert.strictEqual(claude("PermissionRequest", { tool_name: "Bash" }).state, "waiting");
  assert.strictEqual(claude("PostToolUse").state, "running");
  assert.strictEqual(claude("Stop").state, "done");
  assert.strictEqual(claude("Notification", { notification_type: "idle_prompt" }).state, "done", "interrupted: no Stop comes");
  assert.strictEqual(claude("Notification", { notification_type: "permission_prompt" }).state, "waiting");
  // its id is kept once it has saved something
  const t = { sid: "", given: { id }, o: { homeDir: tmp, env: { CLAUDE_CONFIG_DIR: path.join(tmp, "claude") } } };
  assert.strictEqual(await D.claude.watch.poll(t), null);
  fs.mkdirSync(path.join(tmp, "claude", "projects", "-p"), { recursive: true });
  fs.writeFileSync(path.join(tmp, "claude", "projects", "-p", id + ".jsonl"), "{}\n");
  assert.deepStrictEqual(await D.claude.watch.poll(t), { sid: id });

  // ---- Codex: its own log of the session, found by its folder and its time ----
  const now = Date.now(), at = (ms) => new Date(now + ms).toISOString();
  const day = path.join(tmp, "codex", "sessions", "2026", "12", "16");
  fs.mkdirSync(day, { recursive: true });
  const write = (n, rows) => fs.appendFileSync(path.join(day, n), rows.map((r) => JSON.stringify(r)).join("\n") + "\n");
  const meta = (sid, cwd, source) => ({ timestamp: at(5), type: "session_meta", payload: { id: sid, timestamp: at(5), cwd, source } });
  const mine = "01a27f0f-f689-7411-b721-082738fd2087", file = `rollout-x-${mine}.jsonl`;
  write("rollout-x-01a27f0f-f689-7411-b721-000000000001.jsonl", [meta("01a27f0f-f689-7411-b721-000000000001", os.homedir(), "cli")]);
  write("rollout-x-01a27f0f-f689-7411-b721-000000000002.jsonl", [meta("01a27f0f-f689-7411-b721-000000000002", tmp, "exec")]);
  const c = { sid: "", at: now, state: "open", taken: () => false, o: { cwd: tmp, homeDir: tmp, env: { CODEX_HOME: path.join(tmp, "codex") } } };
  const poll = () => D.codex.watch.poll(c);
  assert.strictEqual(await poll(), null, "another folder, or a run without a screen: not this one");
  write(file, [meta(mine, tmp, "cli"), { timestamp: at(6), type: "event_msg", payload: { type: "task_started" } }, { timestamp: at(7), type: "event_msg", payload: { type: "item_completed", item: { type: "UserMessage", content: [{ type: "text", text: "<consignes-jarvis>\nx\n</consignes-jarvis>\n\nBonjour" }] } } }]);
  assert.deepStrictEqual(await poll(), { sid: mine });
  c.sid = mine;
  assert.deepStrictEqual(await poll(), { state: "running", title: "Bonjour" });
  c.state = D.codex.watch.notify("Approval requested: ls").state;
  assert.strictEqual(c.state, "waiting");
  write(file, [{ timestamp: at(0), type: "response_item", payload: { type: "custom_tool_call" } }]);
  assert.strictEqual((await poll()).state, undefined, "written before the question: it still waits");
  write(file, [{ timestamp: at(60000), type: "response_item", payload: { type: "custom_tool_call_output" } }]);
  assert.strictEqual((await poll()).state, "running", "it works again");
  fs.appendFileSync(path.join(day, file), JSON.stringify({ timestamp: at(61000), type: "event_msg", payload: { type: "task_complete" } }).slice(0, 30));
  assert.strictEqual((await poll()).state, undefined, "half a line: not read yet");

  // ---- OpenCode: the events of its local server ----
  const o = { state: "open" }, oc = (name, b) => D.opencode.watch.hook(name, b, o);
  assert.deepStrictEqual(oc("session.created", { info: { id: "ses_12345678", title: "New session - 2026" } }), { sid: "ses_12345678" });
  assert.strictEqual(oc("message.updated", { info: { id: "msg_12345678" } }), null, "a message is not a session");
  assert.strictEqual(oc("session.status", { sessionID: "ses_12345678", status: { type: "busy" } }).state, "running");
  assert.strictEqual(oc("permission.asked", { sessionID: "ses_12345678" }).state, "waiting");
  assert.strictEqual(oc("permission.replied", { sessionID: "ses_12345678" }).state, "running");
  oc("session.created", { info: { id: "ses_enfant123", parentID: "ses_12345678" } });
  assert.strictEqual(oc("session.idle", { sessionID: "ses_enfant123" }), null, "the end of a subagent is not the end");
  assert.strictEqual(oc("session.idle", { sessionID: "ses_12345678" }).state, "done");
  const w = await D.opencode.watch.files({ token: "secret", dir: tmp, agent });
  assert.ok(w.port > 1023 && w.env.OPENCODE_SERVER_PASSWORD === "secret");
  assert.ok(fs.readFileSync(JSON.parse(w.env.OPENCODE_CONFIG_CONTENT).instructions[0], "utf8").includes("Sois bref."));
  console.log("code-sessions: ok");
})().catch((e) => { console.error(e); process.exitCode = 1; }).finally(() => fs.rmSync(tmp, { recursive: true, force: true }));
