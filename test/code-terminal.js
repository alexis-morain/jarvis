// Plain node check of the App Code's terminals (#549): a fake harness in a real pseudo-terminal (its size, accents, a
// change of size, the display read again, what it started stopped with it, its exit code), and the launch line of each
// system. The pseudo-terminal needs `script` on Linux, and JARVIS_PTY_HELPER (or the built helper) on Windows and macOS:
// without it only the launch lines are checked, unless JARVIS_PTY_REQUIRED=1 (CI). Run: node test/code-terminal.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const T = require("../code-terminal");

// ---- the launch lines ----
let c = T.ptyCommand("/usr/bin/script", { cmd: "/opt/l'outil", args: ["a b", "$(x)"] }, { cols: 90, rows: 20 }, "linux", "/usr/bin/fish");
assert.strictEqual(c.args[0], "-qfec");
assert.ok(c.args[1].includes("stty cols 90 rows 20"), c.args[1]);
assert.ok(c.args[1].endsWith("exec '/opt/l'\\''outil' 'a b' '$(x)'"), "every word quoted for sh: " + c.args[1]);
assert.ok(c.args[1].includes("SHELL='/usr/bin/fish'"), "the harness gets the user's own shell back");
c = T.ptyCommand("C:\\J\\jarvis-pty.exe", { cmd: "C:\\Program Files\\x.exe", args: ['dit "oui"', "fin\\", ""] }, { cols: 90, rows: 20 }, "win32");
assert.deepStrictEqual(c.args, ["90", "20", "--run", '"C:\\Program Files\\x.exe" "dit \\"oui\\"" fin\\ ""']);
assert.ok(T.ptyCommand("h", { cmd: "cmd.exe", args: ["/c", "x".repeat(9000)], verbatim: true }, { cols: 90, rows: 20 }, "win32").error, "longer than a cmd.exe line");
assert.deepStrictEqual(T.ptyCommand("/h", { cmd: "/x", args: ["a"] }, { cols: 90, rows: 20 }, "darwin").args, ["90", "20", "/x", "a"]);
assert.deepStrictEqual([...T.frame("i", "é")], [105, 2, 0, 0, 0, 0xc3, 0xa9]);

// ---- a real one ----
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch (_) { return false; } };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
async function until(what, f, ms = 20000) { for (const end = Date.now() + ms; Date.now() < end; await sleep(50)) { const v = f(); if (v) return v; } throw new Error("never came: " + what); }
// a page: what it was sent, as text
function page() {
  const p = { head: null, bytes: [], over: false, listeners: {}, writableLength: 0, writeHead(code, h) { p.head = h; }, flushHeaders() {}, write(b) { p.bytes.push(Buffer.from(b)); return true; }, end() { p.over = true; }, destroy() { p.over = true; }, on(e, f) { p.listeners[e] = f; } };
  p.text = () => Buffer.concat(p.bytes).toString("utf8").replace(/\x1b\[[\d;?<>=]*[A-Za-z]/g, "").replace(/\x1b\][^\x07]*\x07/g, "");
  return p;
}
const HARNESS = `
const { spawn } = require("child_process");
const size = () => "[" + process.stdout.columns + "x" + process.stdout.rows + "]";
console.log("tty=" + (process.stdin.isTTY && process.stdout.isTTY) + " " + size() + " arg=" + process.argv[2]);
const kid = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore" });
console.log("kid=" + kid.pid + ";");
process.stdin.setRawMode(true);
process.stdout.on("resize", () => console.log("size=" + size()));
process.stdin.on("data", (d) => { const s = d.toString("utf8"); if (s.includes("q")) { kid.kill(); console.log("bye"); process.exit(3); } console.log("got=" + s.replace(/\\r/g, "<cr>") + "."); });
`;
(async () => {
  if (!T.available()) {
    if (process.env.JARVIS_PTY_REQUIRED === "1") throw new Error("no pseudo-terminal helper");
    console.log("code-terminal: ok (launch lines only: no helper here)");
    return;
  }
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-terminal-")), file = path.join(tmp, "harnais.js");
  fs.writeFileSync(file, HARNESS);
  const states = [], ends = [], sids = [];
  let token = "", dir = "";
  const start = (key) => T.open({
    key, cwd: tmp, cols: 90, rows: 20, hookUrl: "http://127.0.0.1:1/h",
    spec: (files) => ({ cmd: process.execPath, args: [file, files.word], verbatim: false }),
    watch: {
      files(x) { token = x.token; dir = x.dir; fs.writeFileSync(path.join(dir, "secret"), token); return { word: "deux mots" }; },
      hook: (name, b) => ({ state: name, sid: b.sid }),
    },
    onState: (s) => states.push(s), onSid: (s) => sids.push(s), onEnd: (e) => ends.push(e),
  });
  try {
    assert.deepStrictEqual(await start("a"), { ok: true });
    assert.ok((await start("a")).error, "one harness at a time on a session");
    const p1 = page();
    assert.ok(T.attach("a", p1));
    await until("the first screen", () => /kid=\d+;/.test(p1.text()));
    assert.match(p1.text(), /tty=true \[90x20\] arg=deux mots/, p1.text());
    assert.strictEqual(T.stateOf("a"), "open", "nothing said yet: open");
    T.write("a", "été ✓\r");
    await until("the typed text", () => /got=été ✓<cr>\./.test(p1.text().replace(/<cr>\.?\s*got=/g, "<cr>")) || /été ✓/.test(p1.text()));
    T.resize("a", { cols: 120, rows: 31 });
    await until("the new size", () => p1.text().includes("size=[120x31]"));

    // signals: only with the token of this terminal
    assert.strictEqual(T.hook("autre", "waiting", {}), false);
    assert.strictEqual(T.hook(token, "waiting", { sid: "sess-12345678" }), true);
    assert.strictEqual(T.stateOf("a"), "waiting");
    assert.deepStrictEqual([states, sids], [["waiting"], ["sess-12345678"]]);

    // another page takes over: the same display, marked as already seen
    const p2 = page();
    T.attach("a", p2);
    assert.ok(p1.over, "one page at a time");
    assert.ok(p2.text().includes("tty=true"), "the display is read again");
    assert.strictEqual(+p2.head["X-Replay"], Buffer.concat(p2.bytes).length, "all of it was shown before");
    p2.listeners.close();
    T.write("a", "z");   // nobody looks
    await sleep(700);
    const p3 = page();
    T.attach("a", p3);
    assert.ok(+p3.head["X-Replay"] < Buffer.concat(p3.bytes).length, "what came meanwhile was never shown");

    // stopped: what it started goes too, and the files given to it
    const kid = +p3.text().match(/kid=(\d+);/)[1];
    assert.ok(alive(kid));
    assert.strictEqual(await T.close("a"), true);
    await until("the end of what it started", () => !alive(kid), 5000);
    assert.strictEqual(ends[0].state, "done", "stopped by the user: not an error");
    assert.ok(!fs.existsSync(dir), "the temporary files are removed");
    assert.strictEqual(T.hook(token, "running", {}), false, "its token is no longer worth anything");
    assert.ok(T.write("a", "x").error);

    // it leaves by itself, with an error: the last screen stays readable
    await start("b");
    const p4 = page();
    T.attach("b", p4);
    await until("the second one", () => /kid=\d+;/.test(p4.text()));
    T.write("b", "q");
    await until("its end", () => ends.length === 2);
    assert.deepStrictEqual([ends[1].state, ends[1].code], ["error", 3]);
    const p5 = page();
    assert.ok(T.attach("b", p5));
    assert.strictEqual(p5.head["X-Live"], "0");
    assert.ok(p5.over && p5.text().includes("bye"), p5.text());
    T.forget("b");
    assert.strictEqual(T.attach("b", page()), false);

    // a program that does not exist: an end in error, not a crash
    await T.open({ key: "c", cwd: tmp, spec: { cmd: path.join(tmp, "absent"), args: [] }, onEnd: (e) => ends.push(e) });
    await until("the failure", () => ends.length === 3);
    assert.strictEqual(ends[2].state, "error");

    // Jarvis killed outright, with no time to clean: nothing is left behind
    const host = require("child_process").spawn(process.execPath, ["-e", `
      const T = require(${JSON.stringify(path.join(__dirname, "..", "code-terminal.js"))});
      T.open({ key: "k", cwd: ${JSON.stringify(tmp)}, spec: { cmd: process.execPath, args: [${JSON.stringify(file)}, "x"] } });
      T.attach("k", { writeHead() {}, flushHeaders() {}, on() {}, end() {}, destroy() {}, writableLength: 0, write(b) { process.stdout.write(b); } });`], { stdio: ["ignore", "pipe", "inherit"] });
    let out = "";
    host.stdout.on("data", (d) => { out += d; });
    const left = +(await until("the harness of the killed Jarvis", () => out.match(/kid=(\d+);/)))[1];
    host.kill("SIGKILL");
    await until("the end of the harness of the killed Jarvis", () => !alive(left), 10000).finally(() => { try { process.kill(left); } catch (_) {} });
    console.log("code-terminal: ok");
  } finally { fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); }
})().then(() => process.exit(0), (e) => { console.error(e); process.exit(1); });
