// Plain node check of the external profile (issue #107): local file, mocked web address, errors, truncation, HTML.
// Run: node test/profile-source.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { createProfileSource, htmlToText } = require("../profile-source");

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-profile-"));
// every folder of this test goes inside dir, removed at the end (#409)
process.on("exit", () => { try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) {} });
const subDir = () => fs.mkdtempSync(path.join(dir, "sub-"));
const res = (body, type = "text/plain", status = 200) => ({ ok: status < 400, status, headers: { get: (k) => (k.toLowerCase() === "content-type" ? type : null) }, text: async () => body });

(async () => {
  let t = 1000;
  const make = (fetchImpl) => createProfileSource({ dataDir: dir, fetch: fetchImpl, now: () => t, maxChars: 50, ttlMs: 1000 });

  // file: read, re-read when it changes, truncated, errors
  const f = path.join(dir, "profil.md");
  fs.writeFileSync(f, "Je suis Alex.\r\nJ'aime le vélo.");
  const ps = make(async () => { throw new Error("no network"); });
  let r = await ps.read({ profileSource: "file", profileFile: f });
  assert.ok(r.ok && r.text === "Je suis Alex.\nJ'aime le vélo." && !r.truncated);
  assert.strictEqual(ps.promptText({ profileSource: "file", profileFile: f }), r.text);
  fs.writeFileSync(f, "x".repeat(80));
  fs.utimesSync(f, new Date(), new Date(Date.now() + 5000)); // distinct mtime
  r = await ps.read({ profileSource: "file", profileFile: f });
  assert.ok(r.ok && r.truncated && r.size === 50 && r.text.length === 50);
  assert.strictEqual(ps.preview(r).preview.length, 50);
  assert.strictEqual((await ps.read({ profileSource: "file", profileFile: path.join(dir, "nope.md") })).error, "Fichier introuvable.");
  assert.strictEqual((await ps.read({ profileSource: "file", profileFile: dir + "/x.md" })).error, "Fichier introuvable.");
  assert.strictEqual((await ps.read({ profileSource: "file", profileFile: dir })).ok, false);
  assert.ok(/\.md ou un \.txt/.test((await ps.read({ profileSource: "file", profileFile: "/etc/passwd" })).error)); // only text files by extension
  fs.writeFileSync(f, "   ");
  fs.utimesSync(f, new Date(), new Date(Date.now() + 9000));
  assert.strictEqual((await ps.read({ profileSource: "file", profileFile: f })).error, "Le contenu est vide.");
  assert.strictEqual((await ps.read({ profileSource: "file", profileFile: "" })).ok, false);
  assert.strictEqual(ps.promptText({ profileSource: "text" }), "");
  assert.strictEqual((await ps.read({ profileSource: "text" })).ok, false);

  // url: fetched, cached on disk within the TTL, refreshed after it, last good copy kept on failure
  let calls = 0, mode = "ok";
  const web = make(async (u, opts) => {
    calls++;
    assert.ok(opts.signal, "every fetch has a timeout signal");
    if (mode === "404") return res("", "text/html", 404);
    if (mode === "down") throw new Error("ECONNREFUSED");
    if (mode === "timeout") { const e = new Error("t"); e.name = "TimeoutError"; throw e; }
    return res("# Profil\nAlex, coach.");
  });
  const cfg = { profileSource: "url", profileUrl: "https://example.org/profil.md" };
  r = await web.read(cfg);
  assert.ok(r.ok && r.text === "# Profil\nAlex, coach." && calls === 1);
  assert.ok(fs.existsSync(path.join(dir, "profil-source.json")));
  await web.read(cfg);
  assert.strictEqual(calls, 1, "cache hit inside the TTL");
  assert.strictEqual(web.promptText(cfg), "# Profil\nAlex, coach.");
  assert.strictEqual(calls, 1);
  t += 5000; mode = "404";
  r = await web.read(cfg);
  assert.ok(r.ok && r.stale && r.error === "Erreur HTTP 404" && r.text.startsWith("# Profil"), "last good copy kept");
  t += 5000; mode = "timeout";
  r = await web.read(cfg, { force: true });
  assert.ok(r.stale && /Délai dépassé/.test(r.error));
  // a new instance (restart) reads the disk cache
  mode = "down";
  const web2 = make(web === null ? null : async () => { throw new Error("down"); });
  assert.strictEqual(web2.promptText(cfg), "# Profil\nAlex, coach.");
  await new Promise((ok) => setTimeout(ok, 20));
  assert.strictEqual(web2.promptText({ ...cfg, profileUrl: "https://example.org/other" }), "", "cache belongs to one address");

  // url errors without any cached copy, bad schemes
  const bare = createProfileSource({ dataDir: subDir(), fetch: async () => res("", "text/html", 404), now: () => t });
  assert.strictEqual((await bare.read({ profileSource: "url", profileUrl: "https://example.org/x" })).error, "Erreur HTTP 404");
  assert.ok(/http et https/.test((await bare.read({ profileSource: "url", profileUrl: "file:///etc/passwd" })).error));
  assert.ok(/http et https/.test((await bare.read({ profileSource: "url", profileUrl: "ftp://example.org/x" })).error));
  assert.strictEqual((await bare.read({ profileSource: "url", profileUrl: "" })).ok, false);

  // html becomes plain text; truncation applies to web pages too
  const html = "<html><head><title>T</title><style>a{}</style></head><body><script>evil()</script><h1>Alex</h1><p>Coach &amp; papa&nbsp;!</p><ul><li>Vélo</li></ul></body></html>";
  assert.strictEqual(htmlToText(html), "Alex\nCoach & papa !\nVélo");
  const h = createProfileSource({ dataDir: subDir(), fetch: async () => res(html + "<p>" + "y".repeat(100) + "</p>", "text/html; charset=utf-8"), now: () => t, maxChars: 30 });
  r = await h.read({ profileSource: "url", profileUrl: "https://example.org/page" });
  assert.ok(r.ok && r.truncated && r.size === 30 && r.text.startsWith("Alex\nCoach & papa !") && !/script|evil/.test(r.text));

  fs.rmSync(dir, { recursive: true, force: true });
  console.log("profile-source: ok");
})().catch((e) => { console.error(e); process.exit(1); });
