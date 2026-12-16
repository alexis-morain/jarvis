// Plain node check of the App Code (#344, #457): the harnesses of the settings (presets, free command, no Grok
// preset), the PATH detection without a shell, the session cards in reglages.json (and the folder cards of an older
// Jarvis turned into sessions), the terminal command per system, and the routes of server.js. The discussion with a
// harness is tested in test/code-sessions.js. Through server.js with a mocked fetch
// (test/fixtures/fetch-mock-open-app.js). Run: node test/app-code.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");
const appCode = require("../app-code");

// ---- app-code.js: the settings side ----
assert.deepStrictEqual(appCode.PRESETS.map((p) => p.id), ["claude", "codex", "opencode", "antigravity", "vibe"], "the five presets, no Grok");
assert.strictEqual(appCode.cleanCommand("claude code"), "", "one word, no space");
assert.strictEqual(appCode.cleanCommand("claude && rm -rf /"), "", "no shell metacharacter");
assert.strictEqual(appCode.cleanCommand("cla\u0001ude"), "", "no control character");
assert.strictEqual(appCode.cleanCommand(" opencode "), "opencode", "trimmed");

let hs = appCode.normalizeHarnesses([
  { id: "keep1", name: "Mon Claude", command: "claude" },
  { command: "claude", name: "doublon" },                       // same command: dropped
  { command: "node test" },                                     // invalid: dropped
  { command: "grok", name: "Grok libre" },                      // free command: kept, no preset for it
  { command: "node", args: ["deux mots", "nul\u0000"] },         // a refused option: none is kept
  null, "x",
]);
assert.strictEqual(hs.length, 3, JSON.stringify(hs));
assert.strictEqual(hs[0].id, "keep1", "a valid id is kept");
assert.strictEqual(hs[1].name, "Grok libre", "a free command is kept");
assert.deepStrictEqual(hs[2].args, []);
let st = appCode.settings({ codeHarnesses: hs, codeLastHarness: "fold1" });
assert.strictEqual(st.lastHarness, hs[0].id, "a folder id is not a harness id: fallback");
st = appCode.settings({ codeHarnesses: hs, codeLastHarness: "keep1" });
assert.strictEqual(st.lastHarness, "keep1", "the last chosen harness is kept");
assert.deepStrictEqual(appCode.settings({ codeHarnesses: [] }).harnesses.map((h) => h.id), appCode.PRESETS.map((p) => p.id), "nothing chosen yet: every known harness");
assert.strictEqual(appCode.settings({ codeHarnesses: hs }).lastHarness, hs[0].id, "one harness: it is the last one");
// saved before the terminal (#549): the words of the question mode leave, the user's own options stay
hs = appCode.normalizeHarnesses([{ command: "claude", askArgs: ["-p", "--permission-mode", "plan"] }, { command: "node", askArgs: ["-e", "script"] }, { command: "codex", args: ["exec"] }]);
assert.deepStrictEqual(hs.map((h) => h.args), [["--permission-mode", "plan"], [], ["exec"]]);

let cards = appCode.normalizeFolders([
  { id: "fold1", path: "C:\\projets\\jarvis", harnessId: "keep1" },
  { path: "c:\\projets\\JARVIS", name: "autre" },               // same folder: dropped
  { path: 'C:\\avec "guillemets"' },                            // refused: a quote would break the terminal line
  { path: "C:\\ctrl\u0001x" },                                  // no control character either
  null,
]);
assert.strictEqual(cards.length, 1, JSON.stringify(cards));
assert.strictEqual(cards[0].id, "fold1", "a valid id is kept");
assert.strictEqual(cards[0].name, "jarvis", "name defaults to the folder's own");

// the sessions (#436): several per folder, and the folder cards of an older Jarvis read as sessions with nothing said
let sess = appCode.normalizeSessions([
  { id: "s1", path: "/p", title: " Un\n titre ", harnessId: "keep1", model: "opus[1m]", sid: "abcd-1234", state: "waiting", createdAt: 5, updatedAt: 9 },
  { id: "s1", path: "/p", model: "--dangerous", sid: "../../etc", state: "bizarre" },   // same id: another one is given
  { path: 'a"b' }, null,
]);
assert.strictEqual(sess.length, 2, JSON.stringify(sess));
assert.deepStrictEqual(sess[0], { id: "s1", path: "/p", title: "Un titre", harnessId: "keep1", agentId: "jarvis", model: "opus[1m]", sid: "abcd-1234", state: "done", createdAt: 5, updatedAt: 9 });
assert.ok(sess[1].id !== "s1" && sess[1].model === "" && sess[1].sid === "" && sess[1].state === "idle", "what could become an argument is checked");
st = appCode.settings({ codeHarnesses: hs, codeFolders: [{ id: "fold1", path: "/p", harnessId: "keep1", addedAt: 7 }] });
assert.deepStrictEqual(st.sessions.map((x) => [x.id, x.path, x.harnessId, x.state, x.createdAt]), [["fold1", "/p", "keep1", "idle", 7]], "an older card is kept");
assert.deepStrictEqual(appCode.settings({ codeFolders: [{ id: "fold1", path: "/p" }], codeSessions: [] }).sessions, [], "removed sessions do not come back");
assert.strictEqual(appCode.titleOf("x".repeat(90)).length, 70);

// ---- app-code.js: the PATH detection (plain walk of PATH, no `where`, no shell) ----
const fakeBin = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-code-bin-"));
fs.writeFileSync(path.join(fakeBin, "fakebin"), "");
fs.writeFileSync(path.join(fakeBin, "fakebin.exe"), "");
fs.writeFileSync(path.join(fakeBin, "fakebin.cmd"), "");   // lower case: detectInPath lowers PATHEXT, and Linux file names are case-sensitive
fs.writeFileSync(path.join(fakeBin, "wt.exe"), "");   // a Windows Terminal that cannot run (the server test uses it)
const fakeBin2 = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-code-bin2-"));
fs.writeFileSync(path.join(fakeBin2, "misterm"), "");
fs.writeFileSync(path.join(fakeBin2, "gnome-terminal"), "");
fs.writeFileSync(path.join(fakeBin2, "Terminal.app"), "");   // for the darwin check (JARVIS_APPS_DIR)
// a Linux PATH is split on ":", which also splits a Windows drive letter (CI runs on Windows)
if (process.platform !== "win32") {
  assert.strictEqual(appCode.detectInPath("fakebin", "linux", { PATH: fakeBin }), true);
  assert.strictEqual(appCode.detectInPath("fakebin", "linux", { PATH: path.join(fakeBin, "nope") }), false, "not installed elsewhere");
}
assert.strictEqual(appCode.detectInPath("fakebin", "win32", { PATH: fakeBin }), true, "the .exe is found");
assert.strictEqual(appCode.detectInPath("fakebin", "win32", { PATH: fakeBin, PATHEXT: ".CMD" }), true, "PATHEXT too");
assert.strictEqual(appCode.detectInPath("", "linux", {}), false);

// ---- app-code.js: the terminal command, per system (voice A) ----
const D = "C:\\projets\\jarvis";
let t = appCode.terminalCommand("claude", D, "win32", { PATH: fakeBin });
assert.deepStrictEqual(t, { cmd: "wt", args: ["-d", D, "claude"] }, "Windows Terminal first");
t = appCode.terminalCommand("claude", D, "win32", { PATH: "", PATHEXT: "" });
assert.deepStrictEqual(t, { cmd: "cmd.exe", args: ["/K", "claude"], cwd: D }, "cmd keeps the window open, the folder is the cwd");
t = appCode.terminalCommand("claude", "/home/moi/jarvis", "darwin", { JARVIS_APPS_DIR: fakeBin2 });
assert.deepStrictEqual(appCode.terminalCommand("claude", D, "win32", { PATH: "", PATHEXT: "" }, ["--resume", "abc"]).args, ["/K", "claude --resume abc"], "the same session, resumed");
assert.strictEqual(t.cmd, "osascript", "Terminal.app through osascript");
assert.match(t.args[1], /tell application "Terminal" to do script "cd \/home\/moi\/jarvis && claude"/);
if (process.platform !== "win32") {   // Linux PATHs (":") again
  t = appCode.terminalCommand("claude", "/home/moi/jarvis", "linux", { TERMINAL: "misterm", PATH: fakeBin2 + ":" + fakeBin });
  assert.deepStrictEqual(t, { cmd: "misterm", args: ["-e", "claude"], cwd: "/home/moi/jarvis" }, "$TERMINAL first");
  t = appCode.terminalCommand("claude", "/home/moi/jarvis", "linux", { PATH: fakeBin2 + ":" + fakeBin });
  assert.strictEqual(t.cmd, "gnome-terminal", "then the well-known ones");
  assert.deepStrictEqual(t.args, ["--working-directory=/home/moi/jarvis", "--", "claude"]);
  t = appCode.terminalCommand("claude", "/home/moi/jarvis", "linux", { PATH: fakeBin });
  assert.strictEqual(t.error, "Aucun terminal trouvé sur cet ordinateur.", "nothing found: a clear error");
}

// ---- app-code.js: a message and the program that gets it ----
assert.strictEqual(appCode.checkQuestion("  bonjour  ").text, "bonjour");
assert.ok(appCode.checkQuestion("").error);
// line breaks and tabs are part of a question (#432); the other control characters are not
assert.strictEqual(appCode.checkQuestion("deux\nlignes\r\net\tune tabulation").text, "deux\nlignes\r\net\tune tabulation");
assert.ok(appCode.checkQuestion("cloche\u0007").error, "no other control character");
assert.ok(appCode.checkQuestion("nul\u0000").error);
// the full path of the program (#433): found in PATH, never in the discussion's folder
assert.strictEqual(appCode.resolveInPath("fakebin", "win32", { PATH: fakeBin, PATHEXT: ".CMD" }), path.join(fakeBin, "fakebin.cmd"));
assert.strictEqual(appCode.resolveInPath("jarvis-inconnu-xyz", "win32", { PATH: fakeBin }), "");
// a .cmd goes through cmd.exe with every argument escaped: nothing of the question is a command
let spec = appCode.spawnSpec("fakebin", ["-p", "a & calc | \"b\" %PATH% ^ <c>\nd"], "win32", { PATH: fakeBin, PATHEXT: ".CMD", ComSpec: "C:\\Windows\\system32\\cmd.exe" });
assert.strictEqual(spec.cmd, "C:\\Windows\\system32\\cmd.exe");
assert.deepStrictEqual(spec.args.slice(0, 3), ["/d", "/s", "/c"]);
assert.strictEqual(spec.verbatim, true);
assert.ok(!/[^^]&|[^^]\||[^^]%|[^^]</.test(spec.args[3].slice(1, -1)), "every cmd character is escaped: " + spec.args[3]);
assert.ok(!spec.args[3].includes("\n"), "no line break on a cmd.exe line");
// an .exe is started directly, the question as one argument
spec = appCode.spawnSpec("fakebin", ["-p", "a & b"], "win32", { PATH: fakeBin });
assert.deepStrictEqual(spec, { cmd: path.join(fakeBin, "fakebin.exe"), args: ["-p", "a & b"], verbatim: false });
assert.ok(appCode.spawnSpec("jarvis-inconnu-xyz", ["a"], "win32", { PATH: fakeBin }).error);
assert.ok(appCode.checkQuestion("x".repeat(20001)).error);

// ---- through server.js ----
(async () => {
  const wait = (p) => p.catch((e) => { console.error(e); process.exit(1); });
  // a harness that says what it was given, then waits
  const script = "console.log('REP:' + process.argv[process.argv.length - 1]); process.stdin.on('data', (d) => console.log('LU:' + String(d).trim()))";
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-code-"));
  const fichier = path.join(tmp, "fichier.txt");
  fs.writeFileSync(fichier, "");
  assert.strictEqual(appCode.checkFolder(fichier).error, "Ce chemin n'est pas un dossier.");
  assert.strictEqual(appCode.checkFolder(path.join(tmp, "rien")).error, "Ce dossier n'existe pas sur cet ordinateur.");
  assert.strictEqual(appCode.checkFolder('C:\\dit "bonjour"').error, "Dossier refusé : chemin invalide.");
  assert.strictEqual(appCode.checkFolder(tmp).path, path.resolve(tmp), "a real folder resolves");
  // the launch itself: detached (the terminal survives Jarvis), seen through the injected spawn
  let launched = null;
  await wait(appCode.launchTerminal("claude", D, {
    platform: "win32", env: { PATH: "", PATHEXT: "" },
    spawnImpl: (cmd, args, opts) => { launched = { cmd, args, opts }; return { on() {}, unref() {} }; },
  })).then((r) => {
    assert.strictEqual(launched.cmd, "cmd.exe");
    assert.strictEqual(launched.opts.detached, true, "detached: it survives Jarvis");
    assert.strictEqual(r.ok, true);
  });

  const data = path.join(tmp, "data");
  fs.mkdirSync(data);
  fs.writeFileSync(path.join(data, "MES_CLES.txt"), "GEMINI_API_KEY=fake-gemini-key-000000000\n");
  const port = 48300 + Math.floor(Math.random() * 80);
  const srv = spawn(process.execPath, ["-r", path.join(__dirname, "fixtures", "fetch-mock-open-app.js"), path.join(__dirname, "..", "server.js")],
    // fakeBin first on PATH: the fake wt.exe cannot run, so the launch fails without opening any window
    { env: { ...process.env, JARVIS_DATA: data, JARVIS_PORT: String(port), PATH: fakeBin + path.delimiter + process.env.PATH, PATHEXT: ".COM;.EXE;.BAT;.CMD" }, stdio: ["ignore", "pipe", "pipe"] });
  let out = "";
  srv.stdout.on("data", (d) => { out += d; });
  srv.stderr.on("data", (d) => { out += d; });
  try {
    for (let i = 0; i < 100 && !/en ligne/.test(out); i++) await new Promise((ok) => setTimeout(ok, 100));
    const call = (method, url, body) => new Promise((ok, ko) => {
      const headers = { Host: `127.0.0.1:${port}`, "Content-Type": "application/json", Origin: `http://127.0.0.1:${port}`, "X-Jarvis": "1" };
      const req = http.request({ host: "127.0.0.1", port, path: url, method, headers }, (res) => {
        let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => { try { ok({ status: res.statusCode, body: JSON.parse(s) }); } catch (e) { ko(e); } });
      });
      req.on("error", ko);
      req.end(body ? JSON.stringify(body) : undefined);
    });
    const settings = () => JSON.parse(fs.readFileSync(path.join(data, "reglages.json"), "utf8"));
    const log = () => fs.readFileSync(path.join(data, "jarvis.log"), "utf8");

    // GET /api/code: the presets, nothing saved yet
    let x = await call("GET", "/api/code");
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(x.body.presets.map((p) => p.id), ["claude", "codex", "opencode", "antigravity", "vibe"]);
    assert.strictEqual(x.body.harnesses.length, 5, "nothing chosen: every known harness");
    assert.deepStrictEqual(x.body.sessions, []);

    // PUT /api/code/harnesses: normalized, the invalid ones dropped, "installed" from the real PATH
    x = await call("PUT", "/api/code/harnesses", { harnesses: [
      { name: "Node test", command: "node", args: ["-e", script] },
      { name: "Nul", command: "deux mots" },
      { name: "Absent", command: "jarvis-absent-xyz" },
    ] });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(x.body.harnesses.map((h) => h.command), ["node", "jarvis-absent-xyz"]);
    assert.strictEqual(x.body.harnesses[0].installed, true, "node is on this computer");
    assert.strictEqual(x.body.harnesses[1].installed, false, "this one is not");
    assert.strictEqual(x.body.lastHarness, x.body.harnesses[0].id);
    assert.deepStrictEqual(settings().codeHarnesses.map((h) => h.command), ["node", "jarvis-absent-xyz"], "kept in reglages.json");

    // POST /api/code/sessions: a real folder, a known harness, a message (#436, #439)
    const hid = x.body.harnesses[0].id;
    x = await call("POST", "/api/code/sessions", { path: path.join(tmp, "rien-ici"), harnessId: hid, text: "salut" });
    assert.strictEqual(x.status, 400, "a folder that does not exist is refused");
    x = await call("POST", "/api/code/sessions", { path: tmp, harnessId: "autre", text: "salut" });
    assert.strictEqual(x.status, 400, "an unknown harness is refused");
    x = await call("POST", "/api/code/sessions", { path: tmp, harnessId: hid, text: "nul\u0000" });
    assert.strictEqual(x.status, 400, "no control character in a message");
    x = await call("POST", "/api/code/sessions", { path: tmp, harnessId: hid, text: "salut toi", model: "--yolo" });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    const id = x.body.id;
    assert.strictEqual(x.body.sessions[0].model, "", "a model is never an option");
    x = await call("POST", "/api/code/sessions", { path: tmp, harnessId: hid, text: "" });
    assert.strictEqual(x.status, 200, "the first message is optional (#549)");
    assert.strictEqual(x.body.sessions.length, 2, "two sessions in the same folder");
    assert.strictEqual(x.body.folders.length, 1, "one known folder");
    const second = x.body.id;
    const terminal = x.body.terminal;   // no helper on the Windows and macOS runs of this test
    if (terminal) {
      assert.deepStrictEqual(x.body.sessions.map((s) => [s.state, s.live]), [["open", true], ["open", true]]);
      // the display comes as a stream; what is typed and the size go the other way
      let shown = "";
      const stream = http.get({ host: "127.0.0.1", port, path: "/api/code/terminal?id=" + id, headers: { Host: `127.0.0.1:${port}`, "X-Jarvis": "1" } }, (res) => res.on("data", (d) => { shown += d; }));
      stream.on("error", () => {});
      const seen = async (re) => { for (let i = 0; i < 100; i++) { if (re.test(shown)) return; await new Promise((ok) => setTimeout(ok, 100)); } throw new Error("never shown: " + re + "\n" + shown); };
      await seen(/REP:salut toi/);
      x = await call("POST", "/api/code/terminal/input", { id, data: "deux\r" });
      assert.strictEqual(x.status, 200, JSON.stringify(x.body));
      await seen(/LU:deux/);
      assert.strictEqual((await call("POST", "/api/code/terminal/size", { id, cols: 70, rows: 20 })).status, 200);
      x = await call("POST", "/api/code/sessions/stop", { id });
      assert.deepStrictEqual(x.body.sessions.filter((s) => s.id === id).map((s) => [s.state, s.live]), [["done", false]]);
      assert.strictEqual((await call("POST", "/api/code/terminal/input", { id, data: "x" })).status, 400, "stopped: nothing to type in");
      x = await call("POST", "/api/code/terminal/open", { id, cols: 80, rows: 24 });
      assert.strictEqual(x.body.sessions.find((s) => s.id === id).live, true, "and opened again");
    }
    // a harness that is not there: no card is left behind
    x = await call("GET", "/api/code");
    x = await call("POST", "/api/code/sessions", { path: tmp, harnessId: x.body.harnesses[1].id, text: "salut" });
    assert.strictEqual(x.status, 400);
    assert.match(x.body.error, /introuvable/);
    assert.strictEqual(settings().codeSessions.length, 2);
    x = await call("POST", "/api/code/terminal/open", { id: "inconnu999" });
    assert.strictEqual(x.status, 400, "an unknown session is refused");

    // POST /api/code/open: the fake wt.exe cannot run, so the route answers an error and
    // jarvis.log keeps the harness and the folder
    x = await call("POST", "/api/code/open", { id });
    assert.strictEqual(x.status, 400, JSON.stringify(x.body));
    assert.ok(x.body.error, "the fake terminal cannot start: a clear error");
    assert.match(log(), /App Code : terminal à part lancé — .*, en échec/);
    x = await call("POST", "/api/code/open", { id: "inconnu999" });
    assert.strictEqual(x.status, 400, "an unknown card is refused");

    // the log and the settings: the harness, the folder, the duration — never what is said (the title is the card's)
    if (terminal) assert.match(log(), /App Code : terminal ouvert — Node test, /);
    assert.ok(!/salut|REP:|LU:|deux/.test(log()), "the log never keeps the messages: " + log());
    assert.ok(!/REP:/.test(JSON.stringify(settings().codeSessions)), "nor does reglages.json");

    // a settings save from elsewhere: the cards stay
    x = await call("PUT", "/api/update/settings", { enabled: true });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(settings().codeHarnesses.map((h) => h.command), ["node", "jarvis-absent-xyz"], "still there after another settings save");
    assert.deepStrictEqual(settings().codeSessions.map((f) => f.id).sort(), [id, second].sort());
    assert.strictEqual(settings().codeLastHarness, hid, "the last harness used is kept");

    x = await call("POST", "/api/code/sessions/remove", { id });
    assert.deepStrictEqual(x.body.sessions.map((f) => f.id), [second]);

    // Jarvis's own page only: no Origin or a foreign one, refused
    const raw = (method, url, body, headers = {}) => new Promise((ok, ko) => {
      const req = http.request({ host: "127.0.0.1", port, path: url, method, headers: { Host: `127.0.0.1:${port}`, "Content-Type": "application/json", ...headers } }, (res) => {
        let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => ok({ status: res.statusCode, body: s }));
      });
      req.on("error", ko);
      req.end(body ? JSON.stringify(body) : undefined);
    });
    x = await raw("POST", "/api/code/open", { id: second });
    assert.strictEqual(x.status, 403, "no Origin: refused");
    x = await raw("GET", "/api/code/terminal?id=" + second, null, {});
    assert.strictEqual(x.status, 403, "the display of a terminal: refused too");
    x = await raw("POST", "/api/code/hook?e=Stop", {}, { "X-Jarvis-Session": "faux" });
    assert.strictEqual(x.status, 403, "a signal without the token of a terminal: refused");
    x = await raw("POST", "/api/code/hook?e=Stop", {}, { Origin: `http://127.0.0.1:${port}` });
    assert.strictEqual(x.status, 403, "a signal never comes from a page");
    x = await raw("POST", "/api/code/terminal/input", { id: second, data: "salut" }, { Origin: "http://evil.example" });
    assert.strictEqual(x.status, 403, "a foreign Origin: refused");
    // the browser sends no Origin on a same-origin GET (#427): the read is accepted with X-Jarvis alone
    x = await raw("GET", "/api/code", null, { "X-Jarvis": "1" });
    assert.strictEqual(x.status, 200, "same-origin read without Origin: accepted");
    assert.ok(Array.isArray(JSON.parse(x.body).harnesses), "the read returns the harnesses");
    x = await raw("GET", "/api/code", null, { "X-Jarvis": "1", Origin: "http://evil.example" });
    assert.strictEqual(x.status, 403, "a read from a foreign Origin: refused");
    x = await raw("GET", "/api/code", null, {});
    assert.strictEqual(x.status, 403, "a read without X-Jarvis: refused");
    x = await raw("PUT", "/api/code/harnesses", { harnesses: [] }, { "X-Jarvis": "1" });
    assert.strictEqual(x.status, 403, "a write without Origin: still refused");

    console.log("app-code: ok");
  } catch (e) {
    console.error(out.slice(-3000));
    throw e;
  } finally {
    srv.kill();
    fs.rmSync(tmp, { recursive: true, force: true });
    fs.rmSync(fakeBin, { recursive: true, force: true });
    fs.rmSync(fakeBin2, { recursive: true, force: true });
  }
})().catch((e) => { console.error(e); process.exit(1); });
