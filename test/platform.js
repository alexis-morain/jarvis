// Plain node check of public/platform.js (#177, #179) and open-url.js: Mac key names, links sent to the default browser.
// Run: node test/platform.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const openUrl = require("../open-url");

const code = fs.readFileSync(path.join(__dirname, "..", "public", "platform.js"), "utf8");
function load(platform) {
  const calls = { fetch: [], open: [] };
  const win = {
    navigator: { platform },
    location: { href: "http://127.0.0.1:47821/", host: "127.0.0.1:47821" },
    document: { documentElement: { dataset: {} }, readyState: "loading", addEventListener() {} },
    fetch: (url, opts) => { calls.fetch.push({ url, body: JSON.parse(opts.body), headers: opts.headers }); return Promise.resolve({ ok: true }); },
    AbortSignal: { timeout: () => null },
    URL,
  };
  win.window = win;
  win.open = (...a) => { calls.open.push(a); return "native"; };
  vm.runInNewContext(code, win);
  return { win, calls };
}

// Mac: combinations and lists of keys only
const { win: mac } = load("MacIntel");
assert.strictEqual(mac.JARVIS_OS, "mac");
assert.strictEqual(mac.document.documentElement.dataset.os, "mac");
const k = mac.macKeys;
assert.strictEqual(k("Clique sur la sphère, ou maintiens Ctrl + Windows pour parler"), "Clique sur la sphère, ou maintiens ⌃ + ⌘ pour parler");
assert.strictEqual(k("Hold Alt + Windows and ask"), "Hold ⌥ + ⌘ and ask");
assert.strictEqual(k("utilise Ctrl, Alt, Maj, Windows, une lettre"), "utilise ⌃, ⌥, ⇧, ⌘, une lettre");
assert.strictEqual(k("en plus de Ctrl, Alt, Maj ou Windows."), "en plus de ⌃, ⌥, ⇧ ou ⌘.");
assert.strictEqual(k("Удерживай Ctrl + Windows, говори"), "Удерживай ⌃ + ⌘, говори");
assert.strictEqual(k("Sur Windows : ouvre Paramètres"), "Sur Windows : ouvre Paramètres");
assert.strictEqual(k("Windows et Mac"), "Windows et Mac");
assert.strictEqual(k("Gras (Ctrl+B)"), "Gras (Ctrl+B)");
assert.strictEqual(mac.macKey("Win"), "⌘");
assert.strictEqual(load("Win32").win.macKey("Win"), "");
assert.strictEqual(load("Win32").win.macKeys, undefined);
assert.strictEqual(load("Linux x86_64").win.JARVIS_OS, "linux");

// window.open: web pages go to the server, Jarvis's own pages stay in Chrome
const { win, calls } = load("Win32");
assert.strictEqual(win.open("https://aistudio.google.com/apikey", "_blank", "noopener"), null);
assert.strictEqual(calls.fetch.length, 1);
assert.strictEqual(calls.fetch[0].url, "/api/open-url");
assert.strictEqual(calls.fetch[0].body.url, "https://aistudio.google.com/apikey");
assert.strictEqual(calls.fetch[0].headers["X-Jarvis"], "1");
assert.strictEqual(win.open("/index.html"), "native");
assert.strictEqual(win.open("javascript:alert(1)"), "native");
assert.strictEqual(calls.fetch.length, 1);

// open-url.js: http(s) only, never through a shell
const c = openUrl.checkUrl;
assert.strictEqual(c("https://aistudio.google.com/apikey"), "https://aistudio.google.com/apikey");
assert.strictEqual(c(" http://example.com/a b?q=1&r=\"x\" "), "http://example.com/a%20b?q=1&r=%22x%22");
assert.strictEqual(c("file:///etc/passwd"), "");
assert.strictEqual(c("javascript:alert(1)"), "");
assert.strictEqual(c("ms-settings:privacy"), "");
assert.strictEqual(c("https://user:pw@example.com/"), "");
assert.strictEqual(c("notaurl"), "");
assert.strictEqual(c("https://x.com/" + "a".repeat(7000)), "");
assert.strictEqual(c(""), "");
assert.deepStrictEqual(openUrl.command("https://a.b/", "win32"), { cmd: "rundll32.exe", args: ["url.dll,FileProtocolHandler", "https://a.b/"] });
assert.deepStrictEqual(openUrl.command("https://a.b/", "darwin"), { cmd: "open", args: ["https://a.b/"] });
assert.deepStrictEqual(openUrl.command("https://a.b/", "linux"), { cmd: "xdg-open", args: ["https://a.b/"] });
openUrl.openUrl("file:///etc/passwd").then((r) => {
  assert.ok(r.error);
  console.log("ok");
});
