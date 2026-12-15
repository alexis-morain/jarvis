// Plain node check of the App Code (#344): the harnesses of the settings (presets, free command, no Grok
// preset), the PATH detection without a shell, the folder cards in reglages.json, the terminal command per
// system (voice A), and the quick question run by the server (voice C) — jarvis.log keeps the harness, the
// folder, the duration and the answer's size, never the question nor the answer. Through server.js with a
// mocked fetch (test/fixtures/fetch-mock-open-app.js). Run: node test/app-code.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");
const appCode = require("../app-code");

// ---- app-code.js: the settings side ----
assert.deepStrictEqual(appCode.PRESETS.map((p) => p.id), ["claude", "opencode", "antigravity", "vibe"], "the four presets, no Grok");
assert.strictEqual(appCode.cleanCommand("claude code"), "", "one word, no space");
assert.strictEqual(appCode.cleanCommand("claude && rm -rf /"), "", "no shell metacharacter");
assert.strictEqual(appCode.cleanCommand("cla\u0001ude"), "", "no control character");
assert.strictEqual(appCode.cleanCommand(" opencode "), "opencode", "trimmed");

let hs = appCode.normalizeHarnesses([
  { id: "keep1", name: "Mon Claude", command: "claude" },
  { command: "claude", name: "doublon" },                       // same command: dropped
  { command: "node test" },                                     // invalid: dropped
  { command: "grok", name: "Grok libre" },                      // free command: kept, no preset for it
  { command: "node", askArgs: null },                           // unknown command: no askArgs of its own
  null, "x",
]);
assert.strictEqual(hs.length, 3, JSON.stringify(hs));
assert.strictEqual(hs[0].id, "keep1", "a valid id is kept");
assert.strictEqual(hs[0].askArgs.join(" "), "-p", "claude answers with -p");
assert.strictEqual(hs[1].name, "Grok libre", "a free command is kept");
assert.deepStrictEqual(hs[2].askArgs, [], "node is unknown: no askArgs");
let st = appCode.settings({ codeHarnesses: hs, codeLastHarness: "fold1" });
assert.strictEqual(st.lastHarness, hs[0].id, "a folder id is not a harness id: fallback");
st = appCode.settings({ codeHarnesses: hs, codeLastHarness: "keep1" });
assert.strictEqual(st.lastHarness, "keep1", "the last chosen harness is kept");
assert.strictEqual(appCode.settings({}).harnesses.length, 0, "defaults: nothing");
assert.strictEqual(appCode.settings({ codeHarnesses: hs }).lastHarness, hs[0].id, "one harness: it is the last one");
hs = appCode.normalizeHarnesses([{ command: "node", askArgs: ["-e", "script"] }]);
assert.deepStrictEqual(hs[0].askArgs, ["-e", "script"], "the user's askArgs win");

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

// ---- app-code.js: the quick question (voice C) ----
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
let spec = appCode.spawnSpec({ command: "fakebin", askArgs: ["-p"] }, "a & calc | \"b\" %PATH% ^ <c>\nd", "win32", { PATH: fakeBin, PATHEXT: ".CMD", ComSpec: "C:\\Windows\\system32\\cmd.exe" });
assert.strictEqual(spec.cmd, "C:\\Windows\\system32\\cmd.exe");
assert.deepStrictEqual(spec.args.slice(0, 3), ["/d", "/s", "/c"]);
assert.strictEqual(spec.verbatim, true);
assert.ok(!/[^^]&|[^^]\||[^^]%|[^^]</.test(spec.args[3].slice(1, -1)), "every cmd character is escaped: " + spec.args[3]);
assert.ok(!spec.args[3].includes("\n"), "no line break on a cmd.exe line");
// an .exe is started directly, the question as one argument
spec = appCode.spawnSpec({ command: "fakebin", askArgs: ["-p"] }, "a & b", "win32", { PATH: fakeBin });
assert.deepStrictEqual(spec, { cmd: path.join(fakeBin, "fakebin.exe"), args: ["-p", "a & b"], verbatim: false });
assert.ok(appCode.spawnSpec({ command: "jarvis-inconnu-xyz" }, "a", "win32", { PATH: fakeBin }).error);
assert.ok(appCode.checkQuestion("x".repeat(4001)).error);

// ---- through server.js ----
(async () => {
  // the real spawns of the quick question (voice C)
  const wait = (p) => p.catch((e) => { console.error(e); process.exit(1); });
  const script = "process.stdout.write('REP:' + process.argv[process.argv.length - 1])";
  const nodeHarness = { command: process.execPath, askArgs: ["-e", script] };
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-code-"));
  await wait(appCode.quickAsk(nodeHarness, tmp, "salut")).then((r) => {
    assert.strictEqual(r.text, "REP:salut", JSON.stringify(r));
    assert.ok(r.bytes > 0 && r.ms >= 0);
  });
  await wait(appCode.quickAsk(nodeHarness, tmp, "salut\u0000rm -rf /")).then((r) => assert.ok(r.error, "refused before any spawn"));
  await wait(appCode.quickAsk(nodeHarness, tmp, "deux\nlignes")).then((r) => assert.strictEqual(r.text, "REP:deux\nlignes", "a line break reaches the harness (#432)"));
  // a harness that reads its input to the end answers at once (#434): stdin is closed, not left open
  const readsStdin = { command: process.execPath, askArgs: ["-e", "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>process.stdout.write('FIN:'+s.length))"] };
  await wait(appCode.quickAsk(readsStdin, tmp, "salut", { timeoutMs: 5000 })).then((r) => assert.strictEqual(r.text, "FIN:0", JSON.stringify(r)));
  // a real .cmd on Windows (what npm installs, #433): it runs, and the question arrives as it was typed
  if (process.platform === "win32") {
    const cmdDir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-code-cmd-"));
    fs.writeFileSync(path.join(cmdDir, "echo-args.js"), "process.stdout.write(JSON.stringify(process.argv.slice(2)))");
    // the same shape as npm's shims: node, the script next to the .cmd, then %*
    fs.writeFileSync(path.join(cmdDir, "fauxharnais.cmd"), `@ECHO off\r\n"${process.execPath}" "%~dp0\\echo-args.js" %*\r\n`);
    const env = { ...process.env, PATH: cmdDir + ";" + process.env.PATH };
    const saved = process.env.PATH;
    process.env.PATH = env.PATH;
    const tricky = 'a & echo PIRATE | "guillemets" %PATH% ^caret <x> !bang! 50% C:\\dossier\\ fin\\';
    await wait(appCode.quickAsk({ command: "fauxharnais", askArgs: ["-p"] }, tmp, tricky, { timeoutMs: 20000 })).then((r) => {
      assert.ok(r.text, JSON.stringify(r));
      assert.deepStrictEqual(JSON.parse(r.text), ["-p", tricky], "the question arrives untouched: " + r.text);
    });
    await wait(appCode.quickAsk({ command: "fauxharnais", askArgs: [] }, tmp, "ligne 1\nligne 2", { timeoutMs: 20000 })).then((r) => {
      assert.deepStrictEqual(JSON.parse(r.text), ["ligne 1 ligne 2"], "line breaks become spaces for cmd.exe");
    });
    process.env.PATH = saved;
  }
  await wait(appCode.quickAsk({ command: "jarvis-inconnu-xyz" }, tmp, "salut")).then((r) => assert.ok(r.error, "unknown command"));
  await wait(appCode.quickAsk({ command: process.execPath, askArgs: ["-e", "setTimeout(() => {}, 30000)"] }, tmp, "salut", { timeoutMs: 5000 }))
    .then((r) => assert.match(r.error, /n'a pas répondu en 5 s/, "the timeout kills the child"));
  await wait(appCode.quickAsk(nodeHarness, tmp, "salut")).then((r) => assert.ok(r.text, "still fine after the killed one"));
  const fichier = path.join(tmp, "fichier.txt");
  fs.writeFileSync(fichier, "");
  await wait(appCode.quickAsk(nodeHarness, fichier, "salut")).then((r) => assert.ok(r.error, "the cwd must be a folder"));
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
    assert.deepStrictEqual(x.body.presets.map((p) => p.id), ["claude", "opencode", "antigravity", "vibe"]);
    assert.deepStrictEqual(x.body.harnesses, []);
    assert.deepStrictEqual(x.body.folders, []);

    // PUT /api/code/harnesses: normalized, the invalid ones dropped, "installed" from the real PATH
    x = await call("PUT", "/api/code/harnesses", { harnesses: [
      { name: "Node test", command: "node", askArgs: ["-e", script] },
      { name: "Nul", command: "deux mots" },
      { name: "Absent", command: "jarvis-absent-xyz" },
    ] });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(x.body.harnesses.map((h) => h.command), ["node", "jarvis-absent-xyz"]);
    assert.strictEqual(x.body.harnesses[0].installed, true, "node is on this computer");
    assert.strictEqual(x.body.harnesses[1].installed, false, "this one is not");
    assert.strictEqual(x.body.lastHarness, x.body.harnesses[0].id);
    assert.deepStrictEqual(settings().codeHarnesses.map((h) => h.command), ["node", "jarvis-absent-xyz"], "kept in reglages.json");

    // POST /api/code/folders: a real folder only, one card per folder
    x = await call("POST", "/api/code/folders", { path: tmp, harnessId: x.body.harnesses[0].id });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.strictEqual(x.body.folders.length, 1);
    const folder = x.body.folders[0];
    assert.strictEqual(folder.name, path.basename(tmp));
    assert.strictEqual(folder.harnessId, x.body.harnesses[0].id);
    x = await call("POST", "/api/code/folders", { path: path.join(tmp, "rien-ici") });
    assert.strictEqual(x.status, 400, "a folder that does not exist is refused");
    x = await call("POST", "/api/code/folders", { path: tmp, harnessId: "autre" });
    assert.strictEqual(x.body.folders.length, 1, "same folder: the card is updated, not doubled");
    assert.strictEqual(x.body.folders[0].harnessId, "autre");

    // POST /api/code/open: the fake wt.exe cannot run, so the route answers an error and
    // jarvis.log keeps the harness and the folder
    x = await call("POST", "/api/code/open", { id: folder.id });
    assert.strictEqual(x.status, 400, JSON.stringify(x.body));
    assert.ok(x.body.error, "the fake terminal cannot start: a clear error");
    assert.match(log(), /App Code : terminal lancé — .*, en échec/);
    x = await call("POST", "/api/code/open", { id: "inconnu999" });
    assert.strictEqual(x.status, 400, "an unknown card is refused");

    // POST /api/code/ask: one question, one answer, from the folder
    x = await call("POST", "/api/code/ask", { id: folder.id, question: "salut" });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.strictEqual(x.body.text, "REP:salut", "the question went as the last argument");
    x = await call("POST", "/api/code/ask", { id: folder.id, question: "deux\nlignes" });
    assert.strictEqual(x.body.text, "REP:deux\nlignes", "a question on several lines is accepted (#432)");
    x = await call("POST", "/api/code/ask", { id: folder.id, question: "nul\u0000" });
    assert.strictEqual(x.status, 400, "no other control character in a question");
    x = await call("POST", "/api/code/ask", { id: folder.id, question: "" });
    assert.strictEqual(x.status, 400);

    // the log: the harness, the folder, the duration and the size — never the content
    const l = log();
    assert.match(l, /App Code : question rapide — Node test, /, JSON.stringify(l));
    assert.match(l, /réponse de \d+ caractères/);
    assert.ok(!/salut|REP:|deux/.test(l), "the log never keeps the question nor the answer: " + l);

    // the harness selector's choice and a settings save from elsewhere: the cards stay
    x = await call("GET", "/api/code");
    const nodeHarnessId = x.body.harnesses[0].id;
    x = await call("POST", "/api/code/last-harness", { id: nodeHarnessId });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    x = await call("POST", "/api/code/last-harness", { id: "inconnu999" });
    assert.strictEqual(x.status, 400, "an unknown harness is refused");
    x = await call("PUT", "/api/update/settings", { enabled: true });
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.deepStrictEqual(settings().codeHarnesses.map((h) => h.command), ["node", "jarvis-absent-xyz"], "still there after another settings save");
    assert.deepStrictEqual(settings().codeFolders.map((f) => f.id), [folder.id]);
    assert.strictEqual(settings().codeLastHarness, nodeHarnessId, "the selector's choice is kept");

    // POST /api/code/folders/remove
    x = await call("POST", "/api/code/folders/remove", { id: folder.id });
    assert.deepStrictEqual(x.body.folders, []);

    // Jarvis's own page only: no Origin or a foreign one, refused
    const raw = (method, url, body, headers = {}) => new Promise((ok, ko) => {
      const req = http.request({ host: "127.0.0.1", port, path: url, method, headers: { Host: `127.0.0.1:${port}`, "Content-Type": "application/json", ...headers } }, (res) => {
        let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => ok({ status: res.statusCode, body: s }));
      });
      req.on("error", ko);
      req.end(body ? JSON.stringify(body) : undefined);
    });
    x = await raw("POST", "/api/code/open", { id: folder.id });
    assert.strictEqual(x.status, 403, "no Origin: refused");
    x = await raw("POST", "/api/code/ask", { id: folder.id, question: "salut" }, { Origin: "http://evil.example" });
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
