// Plain node check of the App Code's discussions (#437): a fake Claude Code run turn after turn (stdin, resume, agent's
// instructions, refused action, stop), a free command, and each harness's stream and files, with lines copied from
// Claude Code 2.1.348, Codex 0.177.3, OpenCode 1.19.6, Vibe 3.2.4 and Antigravity CLI 1.5.30. Run: node test/code-sessions.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const S = require("../code-sessions");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-sessions-"));
const bin = path.join(tmp, "bin"), home = path.join(tmp, "home"), cwd = path.join(tmp, "projet");
for (const d of [bin, home, cwd]) fs.mkdirSync(d);
const WIN = process.platform === "win32";
// the shape npm gives its programs: a .cmd on Windows, an executable script elsewhere
function program(name, js) {
  fs.writeFileSync(path.join(bin, name + ".js"), js);
  if (WIN) fs.writeFileSync(path.join(bin, name + ".cmd"), `@ECHO off\r\n"${process.execPath}" "%~dp0\\${name}.js" %*\r\n`);
  else fs.writeFileSync(path.join(bin, name), `#!/bin/sh\nexec "${process.execPath}" "${path.join(bin, name + ".js")}" "$@"\n`, { mode: 0o755 });
}
process.env.PATH = bin + path.delimiter + process.env.PATH;
const write = (f, rows) => { fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, rows.map((r) => JSON.stringify(r)).join("\n") + "\n"); };

program("claude", `
const fs = require("fs"), path = require("path"), a = process.argv.slice(2);
const say = (o) => process.stdout.write(JSON.stringify(o) + "\\n");
let q = "";
process.stdin.on("data", (d) => { q += d; }).on("end", () => {
  const sid = a.includes("--resume") ? a[a.indexOf("--resume") + 1] : "11111111-2222-4333-8444-555555555555";
  const f = path.join(process.env.CLAUDE_CONFIG_DIR, "projects", "-p", sid + ".jsonl");
  fs.mkdirSync(path.dirname(f), { recursive: true });
  const keep = (o) => fs.appendFileSync(f, JSON.stringify(o) + "\\n");
  say({ type: "system", subtype: "init", session_id: sid, cwd: process.cwd() });
  keep({ type: "user", uuid: "u" + Date.now(), message: { role: "user", content: q } });
  if (q.includes("longtemps")) { say({ type: "stream_event", event: { type: "content_block_delta", delta: { type: "text_delta", text: "Je commence" } } }); setInterval(() => {}, 1000); return; }
  if (q.includes("panne")) { process.stderr.write("pas de réseau"); process.exit(3); }
  if (q.includes("crée")) {
    const t = { type: "assistant", uuid: "w1", message: { id: "m1", content: [{ type: "tool_use", id: "toolu_1", name: "Write", input: { file_path: "b.txt" } }] } };
    say(t); keep(t);
    say({ type: "system", subtype: "permission_denied", tool_name: "Write", tool_use_id: "toolu_1" });
    const r = { type: "user", uuid: "w2", message: { content: [{ type: "tool_result", tool_use_id: "toolu_1", is_error: true, content: "refusé" }] } };
    say(r); keep(r);
  }
  const m = { type: "assistant", uuid: "a" + Date.now(), message: { id: "m" + Date.now(), content: [{ type: "text", text: JSON.stringify({ q, a, cwd: path.basename(process.cwd()), pwd: path.basename(process.env.PWD || "") }) }] } };
  say(m); keep(m);
  say({ type: "result", subtype: "success", is_error: false, session_id: sid });
});`);

const env = { CLAUDE_CONFIG_DIR: path.join(home, "claude-config") };
const claude = { command: "claude", askArgs: ["-p", "--permission-mode", "plan"] };
const turn = (o) => new Promise((ok, ko) => {
  const r = S.start({ key: "k", harness: claude, cwd, env, ...o, onEnd: ok });
  if (r.error) ko(new Error(r.error));
  else if (o.during) o.during();
});

// events of one harness -> its items
function replay(id, rows) {
  const items = [], seen = { refused: [], error: "", sid: "" };
  const t = {
    put(i) { const o = items.find((x) => x.id === i.id); if (o) Object.assign(o, i); else items.push(i); },
    fail(i) { const o = items.find((x) => x.id === i); if (o) o.failed = true; }, refuse(i) { seen.refused.push(i); }, error(m) { seen.error = m; }, partial() {}, sid(s) { seen.sid = s; },
  };
  for (const r of rows) S.DRIVERS[id].event(r, t);
  return { ...seen, items: items.map((i) => [i.role, i.kind || "", i.text, !!i.failed]) };
}
const short = (items) => items.map((i) => [i.role, i.kind || "", i.text, !!i.failed]);

(async () => {
  // ---- a discussion: the second message resumes the session the harness gave ----
  const tricky = 'a & echo PIRATE | "guillemets" %PATH% ^x <y>\nligne 2 é';
  let sid = "";
  let e = await turn({ text: tricky, agent: { name: "Relecteur", persona: "Sois bref." }, model: "opus", onSid: (s) => { sid = s; } });
  assert.strictEqual(e.state, "done", JSON.stringify(e));
  assert.strictEqual(sid, "11111111-2222-4333-8444-555555555555");
  let got = JSON.parse(e.items[1].text);
  assert.ok(got.q.endsWith("\n\n" + tricky), "the text arrives untouched, by stdin: " + got.q);
  assert.match(got.q, /<consignes-jarvis>[\s\S]*« Relecteur »[\s\S]*Sois bref\./, "the agent's instructions go with the first message");
  assert.deepStrictEqual(got.a, ["-p", "--permission-mode", "plan", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--model", "opus"], "the user's own arguments are kept");
  assert.strictEqual(got.cwd, "projet");
  assert.strictEqual(got.pwd, "projet", "PWD follows the folder (OpenCode trusts it)");
  e = await turn({ text: "suite", agent: { name: "Relecteur", persona: "Sois bref." }, sid });
  got = JSON.parse(e.items[1].text);
  assert.strictEqual(got.q, "suite", "the instructions are sent once");
  assert.deepStrictEqual(got.a.slice(-2), ["--resume", sid]);
  let t = await S.transcript(claude, sid, { env, homeDir: home });
  assert.deepStrictEqual(t.map((i) => i.role), ["user", "assistant", "user", "assistant"], "read back from the harness's file");
  assert.strictEqual(t[0].text, tricky, "the instructions are hidden");

  // ---- a refused action: shown as refused, the session waits for the user ----
  e = await turn({ text: "crée b.txt", sid });
  assert.strictEqual(e.state, "waiting");
  assert.strictEqual(e.refused, true);
  assert.deepStrictEqual(short(e.items)[1], ["action", "edit", "b.txt", true]);
  t = await S.transcript(claude, sid, { env, homeDir: home });
  assert.ok(t.some((i) => i.role === "action" && i.failed), "also when read back");

  // ---- a failure, a stop, a silent harness, one turn at a time ----
  e = await turn({ text: "panne", sid });
  assert.strictEqual(e.state, "error");
  assert.match(e.error, /pas de réseau/);
  e = await turn({
    text: "longtemps", sid, during() {
      assert.strictEqual(S.isRunning("k"), true);
      assert.ok(S.start({ key: "k", harness: claude, cwd, env, text: "encore" }).error, "one message at a time");
      const wait = setInterval(() => { const l = S.live("k"); if (l && l.partial) { clearInterval(wait); assert.strictEqual(l.partial, "Je commence"); S.stop("k"); } }, 50);
    },
  });
  assert.deepStrictEqual([e.stopped, e.error, e.items[1].text], [true, "", "Je commence"], "what was written before the stop stays");
  assert.strictEqual(S.isRunning("k"), false);
  e = await turn({ text: "longtemps", sid, idleMs: 1500 });
  assert.match(e.error, /signe de vie/);
  assert.ok(S.start({ key: "k", harness: { command: "jarvis-inconnu-xyz" }, cwd, text: "a" }).error);
  assert.strictEqual(S.isRunning("k"), false);

  // ---- a free command: the message last, plain text back, no session ----
  program("libre", "process.stdout.write(JSON.stringify(process.argv.slice(2)))");
  const one = 'a & echo PIRATE | "guillemets" %PATH% ^caret <x> !bang! 50% C:\\dossier\\ fin\\';
  e = await turn({ harness: { command: "libre", askArgs: ["-q"] }, text: one });
  assert.deepStrictEqual(JSON.parse(e.items[1].text), ["-q", one], "nothing in the message is read as a command");
  assert.strictEqual(S.driverOf({ command: "libre" }), null);
  assert.ok(S.driverOf({ command: "C:\\Outils\\Claude.EXE" }), "a full path is still Claude Code");

  // ---- the streams ----
  assert.deepStrictEqual(replay("codex", [
    { type: "thread.started", thread_id: "01a27ce1-1d70-76e3-a828-f9a6f0863325" },
    { type: "item.started", item: { id: "item_1", type: "command_execution", command: "/bin/bash -lc 'cat a.txt'", aggregated_output: "", exit_code: null, status: "in_progress" } },
    { type: "item.completed", item: { id: "item_1", type: "command_execution", command: "/bin/bash -lc 'cat a.txt'", aggregated_output: "x", exit_code: 0, status: "completed" } },
    { type: "item.completed", item: { id: "item_2", type: "agent_message", text: "Fini." } },
  ]), { refused: [], error: "", sid: "01a27ce1-1d70-76e3-a828-f9a6f0863325", items: [["action", "run", "/bin/bash -lc 'cat a.txt'", false], ["assistant", "", "Fini.", false]] });
  assert.strictEqual(replay("codex", [{ type: "turn.failed", error: { message: "Not inside a trusted directory" } }]).error, "Not inside a trusted directory");
  assert.deepStrictEqual(replay("opencode", [
    { type: "tool_use", sessionID: "ses_d831bd88fffeMQhROazr5j8oVG", part: { id: "prt_1", type: "tool", tool: "read", state: { status: "completed", input: { filePath: "/p/a.txt" } } } },
    { type: "text", sessionID: "ses_d831bd88fffeMQhROazr5j8oVG", part: { id: "prt_2", type: "text", text: "hello" } },
  ]).items, [["action", "read", "/p/a.txt", false], ["assistant", "", "hello", false]]);
  const vibe = (id, at, o) => ({ id, sessionId: "11111111-2222-4333-8444-555555555555", createdAt: at, updatedAt: at, generationStatus: "completed", ...o });
  const vibeRows = [
    vibe("message-a", 1, { type: "message", role: "user", content: [{ type: "text", text: "Lis a.txt" }] }),
    vibe("assistant-b", 2, { type: "message", role: "assistant", content: [{ type: "text", text: "Je lis." }] }),
    vibe("effect-c", 2, { type: "effect", detail: { toolName: "file_system.read_file", input: { path: "/p/a.txt" } } }),
  ];
  assert.deepStrictEqual(replay("vibe", vibeRows).items, [["assistant", "", "Je lis.", false], ["action", "read", "/p/a.txt", false]], "the user's message is not repeated");
  assert.deepStrictEqual(replay("agy", [{ event: "result", result: { conversation_id: "8e79bdd3-e1d1-46ba-b476-52c7b7d12b69", status: "OK", response: "Bonjour" } }]).items, [["assistant", "", "Bonjour", false]]);
  assert.match(replay("agy", [{ event: "result", result: { conversation_id: "", status: "ERROR", error: "authentication failed" } }]).error, /authentication/);

  // ---- the files ----
  const id = "01a27ce1-1d70-76e3-a828-f9a6f0863325", o = { env: { CODEX_HOME: "", VIBE_HOME: "" }, homeDir: home };
  write(path.join(home, ".codex", "sessions", "2026", "12", "16", `rollout-2026-12-16T04-24-18-${id}.jsonl`), [
    { type: "response_item", payload: { type: "message", role: "user", content: [{ type: "input_text", text: "<environment_context>" }] } },
    { type: "event_msg", payload: { type: "item_completed", item: { type: "UserMessage", id: "1", content: [{ type: "text", text: "Lis a.txt" }] } } },
    { type: "event_msg", payload: { type: "item_completed", item: { type: "CommandExecution", id: "2", command: ["/bin/bash", "-lc", "cat a.txt"], exit_code: 1 } } },
    { type: "event_msg", payload: { type: "item_completed", item: { type: "AgentMessage", id: "3", content: [{ type: "Text", text: "Rien." }] } } },
  ]);
  assert.deepStrictEqual(short(await S.transcript({ command: "codex" }, id, o)), [["user", "", "Lis a.txt", false], ["action", "run", "cat a.txt", true], ["assistant", "", "Rien.", false]]);
  const vdir = path.join(home, ".vibe", "logs", "session", "unified", "11111111-2222-4333-8444-555555555555");
  fs.mkdirSync(path.join(vdir, "chunks"), { recursive: true });
  fs.writeFileSync(path.join(vdir, "chunks", "ab.json"), JSON.stringify(vibeRows.slice(0, 1)));
  write(path.join(vdir, "journal", "0000000000000021.jsonl"), [{ payload: { delta: [{ entry: vibeRows[2], op: "append_entry" }, { entry: vibeRows[1], op: "append_entry" }] } }]);
  assert.deepStrictEqual(short(await S.transcript({ command: "vibe" }, "11111111-2222-4333-8444-555555555555", o)), [["user", "", "Lis a.txt", false], ["assistant", "", "Je lis.", false], ["action", "read", "/p/a.txt", false]]);
  write(path.join(home, ".gemini", "antigravity-cli", "brain", id, ".system_generated", "logs", "transcript.jsonl"), [
    { step_index: 0, type: "USER_INPUT", content: "<USER_REQUEST>\nBonjour\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>" },
    { step_index: 1, type: "PLANNER_RESPONSE", tool_calls: [{ name: "read_file", args: { Path: "\"/p/a.txt\"" } }] },
    { step_index: 2, type: "PLANNER_RESPONSE", content: "Salut" },
  ]);
  assert.deepStrictEqual(short(await S.transcript({ command: "agy" }, id, o)), [["user", "", "Bonjour", false], ["action", "read", "/p/a.txt", false], ["assistant", "", "Salut", false]]);
  program("opencode", `process.stdout.write(process.argv[2] === "models" ? "opencode/big-pickle\\n--pas-un/modele\\n" : JSON.stringify({ info: {}, messages: [
    { info: { role: "user" }, parts: [{ type: "text", id: "1", text: "Lis" }] },
    { info: { role: "assistant" }, parts: [{ type: "reasoning", text: "hm" }, { type: "tool", id: "2", tool: "bash", state: { status: "error", input: { command: "ls" } } }, { type: "text", id: "3", text: "Voilà" }] }] }))`);
  assert.deepStrictEqual(short(await S.transcript({ command: "opencode" }, "ses_d831bd88fffe", o)), [["user", "", "Lis", false], ["action", "run", "ls", true], ["assistant", "", "Voilà", false]]);
  assert.deepStrictEqual(await S.models({ command: "opencode" }, o), ["opencode/big-pickle"]);
  // an id is never a path, a lost file is said, not invented
  assert.strictEqual(await S.transcript(claude, "../../secret", { env, homeDir: home }), null);
  assert.strictEqual(await S.transcript(claude, "99999999-2222-4333-8444-555555555555", { env, homeDir: home }), null);
  console.log("code-sessions: ok");
})().catch((e) => { console.error(e); process.exitCode = 1; }).finally(() => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });
