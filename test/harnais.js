// Plain node check of the harnesses' common folder (#372, study #389): harnais-store.js alone (copy → verify →
// switch → archive, junction of the old folder, .bak of the settings, refusals that change nothing), then the
// /api/harnais routes of server.js: Jarvis's own page only (403 otherwise), the folder chosen at installation
// (JARVIS_HARNAIS_DIR, kept at the first launch) and a real redirection through the server.
// Run: node test/harnais.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");
const store = require("../harnais-store");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-harnais-"));

process.on("exit", () => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });   // no jarvis-* folder left in %TEMP% (#409)
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const write = (f, c = "x") => { fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, c); };
const listFiles = (root) => {
  const out = [];
  const walk = (dir) => { for (const n of fs.readdirSync(dir)) { const f = path.join(dir, n); if (fs.statSync(f).isDirectory()) walk(f); else out.push(f); } };
  walk(root);
  return out.sort();
};

// ---- the store alone, on a fake home and a fake data folder ----
{
  const home = path.join(tmp, "home"), data = path.join(tmp, "data");
  fs.mkdirSync(data, { recursive: true });
  const settingsFile = path.join(data, "reglages.json");
  write(settingsFile, "{}");
  const raw = {};
  const claude = path.join(home, ".claude");
  const env = { CLAUDE_CONFIG_DIR: "", VIBE_HOME: "", OPENCODE_CONFIG_DIR: "", XDG_CONFIG_HOME: "", APPDATA: path.join(home, "AppData", "Roaming") };
  const harnais = store.createHarnesses({
    dataDir: data,
    settingsFile,
    getSettings: () => raw.harnais,
    save: (h) => { raw.harnais = h; },
    log: () => {},
    home,
    env,
    platform: process.platform,
  });
  write(path.join(claude, "skills", "a.md"), "skill a");
  write(path.join(claude, "agents", "deep", "b.md"), "agent b");
  const originOf = (id) => store.defaultDirOf(store.HARNESS.find((h) => h.id === id), { home, env, platform: process.platform === "win32" ? "win32" : "linux" });

  // state before anything: the harness is found on this computer, nothing is pointed
  let st = harnais.state();
  assert.strictEqual(st.harnesses.length, 4);
  const cc = st.harnesses.find((h) => h.id === "claude-code");
  assert.strictEqual(cc.detected, true);
  assert.strictEqual(cc.redirected, false);
  assert.strictEqual(cc.envVar, "CLAUDE_CONFIG_DIR");
  assert.strictEqual(cc.origin, path.join(home, ".claude"));
  assert.deepStrictEqual(harnais.envFor("claude-code"), {});

  // refusals: nothing is saved, nothing is created
  for (const bad of ["chemin/relatif", path.parse(data).root, home, path.join(claude, "sous-dossier"), claude]) {
    assert.ok(harnais.validateDir(bad), "refuses " + bad);
    assert.ok(harnais.setDir(bad).error, "setDir refuses " + bad);
  }
  assert.strictEqual(raw.harnais, undefined, "no folder saved after refusals");
  assert.ok(harnais.redirect("nope").error, "unknown harness refused");
  assert.ok(harnais.redirect("antigravity").error, "antigravity without its folder is refused");

  // the folder is saved, dated .bak of the settings beside
  const dir1 = path.join(tmp, "commun-1");
  assert.deepStrictEqual(harnais.setDir(dir1), { ok: true, dir: dir1 });
  assert.strictEqual(raw.harnais.dir, dir1);
  const baks = listFiles(path.join(data, "harnais-backups"));
  assert.strictEqual(baks.length, 1, "one .bak of reglages.json");
  assert.ok(baks[0].includes("reglages.json") && baks[0].endsWith(".bak"), baks[0]);

  // firstRun: the folder chosen at installation is kept only while nothing is saved yet
  assert.strictEqual(store.createHarnesses({ dataDir: data, settingsFile, getSettings: () => raw.harnais, save: () => {}, log: () => {} }).firstRun(path.join(tmp, "autre")), false);

  // redirect: copy → verify → switch → archive, and the old folder becomes a junction
  const r = harnais.redirect("claude-code");
  assert.strictEqual(r.error, undefined, JSON.stringify(r));
  const target1 = path.join(dir1, "claude-code");
  assert.deepStrictEqual(listFiles(target1).map((f) => path.relative(target1, f).replace(/\\/g, "/")).sort(), ["agents/deep/b.md", "skills/a.md"], "copied tree");
  const archives = fs.readdirSync(home).filter((n) => n.startsWith(".claude.jarvis-archive-"));
  assert.strictEqual(archives.length, 1, "one dated archive");
  assert.deepStrictEqual(listFiles(path.join(home, archives[0])).length, 2, "the archive holds the original files");
  assert.strictEqual(fs.lstatSync(claude).isSymbolicLink(), true, "the old folder is now a link");
  assert.strictEqual(fs.realpathSync(claude), fs.realpathSync(target1), "the link points at the Jarvis folder");
  assert.strictEqual(fs.readFileSync(path.join(claude, "skills", "a.md"), "utf8"), "skill a", "the harness still sees its files");
  const rec = raw.harnais.harnesses["claude-code"];
  assert.strictEqual(rec.redirected, true);
  assert.strictEqual(rec.envVar, "CLAUDE_CONFIG_DIR");
  assert.strictEqual(rec.envValue, target1);
  assert.strictEqual(rec.archive, path.join(home, archives[0]));
  // the link is enough: with the variable, Claude Code would look for another .claude.json (#518)
  assert.deepStrictEqual(harnais.envFor("claude-code"), {});
  assert.deepStrictEqual(listFiles(path.join(data, "harnais-backups")).length, 2, "a second .bak after the redirect");
  st = harnais.state();
  assert.strictEqual(st.harnesses.find((h) => h.id === "claude-code").redirected, true);

  // redirect again: nothing left to do
  const again = harnais.redirect("claude-code");
  assert.strictEqual(again.ok, true);
  assert.strictEqual(again.already, true);
  assert.strictEqual(fs.readdirSync(home).filter((n) => n.startsWith(".claude.jarvis-archive-")).length, 1, "no new archive");

  // a destination that already exists and is not empty: refused, nothing changes
  write(path.join(dir1, "vibe", "deja-la.txt"), "x");
  const blocked = harnais.redirect("vibe");
  assert.ok(blocked.error && blocked.error.includes("pas vide"), blocked.error || "");
  assert.strictEqual(raw.harnais.harnesses["vibe"], undefined, "not recorded");
  assert.strictEqual(fs.existsSync(path.join(home, ".vibe")), false, "no archive made");

  // a harness with no folder yet: the variable is recorded, the files to come will land in the Jarvis folder
  const fresh = harnais.redirect("opencode");
  assert.strictEqual(fresh.error, undefined, JSON.stringify(fresh));
  assert.strictEqual(fresh.copied, false);
  assert.strictEqual(raw.harnais.harnesses["opencode"].envVar, "OPENCODE_CONFIG_DIR");
  assert.strictEqual(fs.existsSync(path.join(home, ".config", "opencode")), false, "no folder created for a harness that has none");

  // verifyTree: every file compared, a difference is a message, a match is null
  assert.strictEqual(store.verifyTree(target1, path.join(home, archives[0])), null, "the copy matched its original");
  write(path.join(target1, "skills", "a.md"), "contenu different");
  assert.ok(store.verifyTree(path.join(home, archives[0]), target1).includes("skills/a.md"), "a changed file is reported");
  write(path.join(target1, "skills", "a.md"), "skill a");
  write(path.join(target1, "en-trop.txt"), "x");
  assert.ok(store.verifyTree(path.join(home, archives[0]), target1).includes("en-trop"), "an extra file is reported");

  // the migration to another folder re-points the harness: copy → verify → new junction, old folder archived
  const dir2 = path.join(tmp, "commun-2");
  const m = harnais.migrateAll(dir2);
  assert.strictEqual(m.error, undefined, JSON.stringify(m));
  const target2 = path.join(dir2, "claude-code");
  assert.strictEqual(fs.readFileSync(path.join(target2, "skills", "a.md"), "utf8"), "skill a", "the newest content followed");
  assert.strictEqual(fs.realpathSync(claude), fs.realpathSync(target2), "the junction follows the new folder");
  assert.ok(raw.harnais.harnesses["claude-code"].archive.includes("commun-1"), "the previous Jarvis folder is archived");
  assert.strictEqual(fs.readdirSync(home).filter((n) => n.startsWith(".claude.jarvis-archive-")).length, 1, "still one archive beside the original");
  assert.strictEqual(raw.harnais.dir, dir2, "the migrate button saved the folder");
  // antigravity (no environment variable) is migrated through the junction alone
  const agDir = originOf("antigravity");
  write(path.join(agDir, "data.json"), "{}");
  const ag = harnais.redirect("antigravity");
  assert.strictEqual(ag.error, undefined, JSON.stringify(ag));
  assert.strictEqual(fs.realpathSync(agDir), fs.realpathSync(path.join(dir2, "antigravity")), "junction for a harness without an env variable");
  assert.strictEqual(raw.harnais.harnesses["antigravity"].envVar, "", "no variable recorded for it");

  // cleanSettings drops the unknown shapes
  assert.deepStrictEqual(store.cleanSettings({ dir: " " }), { dir: "", harnesses: {} });
  assert.deepStrictEqual(Object.keys(store.cleanSettings({ harnesses: { nope: { redirected: true }, "claude-code": { redirected: true, envValue: "x" } } }).harnesses), ["claude-code"]);
}

// ---- the way back, and folders moved by an older Jarvis (#518) ----
{
  const home = path.join(tmp, "home3"), data = path.join(tmp, "data3"), dir = path.join(tmp, "commun-3"), raw = {};
  const claude = path.join(home, ".claude"), usual = path.join(home, ".claude.json"), target = path.join(dir, "claude-code");
  const make = () => store.createHarnesses({ dataDir: data, settingsFile: path.join(data, "reglages.json"), getSettings: () => raw.harnais, save: (h) => { raw.harnais = h; }, home, env: {} });
  const read = (f) => JSON.parse(fs.readFileSync(f, "utf8"));
  write(path.join(data, "reglages.json"), "{}");
  write(path.join(claude, "agents", "a.md"), "agent");
  write(path.join(home, "ailleurs", "SKILL.md"), "lié");
  fs.symlinkSync(path.join(home, "ailleurs"), path.join(claude, "skill-lie"), process.platform === "win32" ? "junction" : "dir");
  write(usual, JSON.stringify({ mcpServers: { garde: { command: "a" } }, projects: { "/p": { mcpServers: { x: {} }, seen: 1 } } }));
  const h = make();
  assert.ok(h.restore("claude-code").error, "nothing to undo yet");
  h.setDir(dir);
  assert.ok(h.redirect("claude-code").ok);
  assert.strictEqual(fs.readFileSync(path.join(claude, "skill-lie", "SKILL.md"), "utf8"), "lié", "a linked skill is still there");

  // an older Jarvis set the variable: Claude Code wrote a second .claude.json in the moved folder
  write(path.join(target, ".claude.json"), JSON.stringify({ oauthAccount: { id: 1 }, mcpServers: { garde: { command: "b" }, neuf: {} }, projects: { "/p": { mcpServers: { y: {} }, seen: 2 }, "/q": {} } }));
  fs.unlinkSync(claude);   // and its link was lost
  assert.ok(h.envFor("claude-code").CLAUDE_CONFIG_DIR, "without the link, the variable is what leads there");
  assert.strictEqual(make().repair(), true);
  assert.strictEqual(fs.realpathSync(claude), fs.realpathSync(target));
  let j = read(usual);
  assert.deepStrictEqual([j.mcpServers, j.oauthAccount, j.projects], [{ garde: { command: "a" }, neuf: {} }, { id: 1 }, { "/p": { mcpServers: { y: {}, x: {} }, seen: 1 }, "/q": {} }]);
  assert.ok(!fs.existsSync(path.join(target, ".claude.json")) && fs.readdirSync(target).some((n) => n.startsWith(".claude.json.jarvis-archive-")), "set aside, not deleted");
  assert.strictEqual(make().repair(), false, "once");

  // back: a real folder again, with what was added since; the Jarvis folder is archived
  write(path.join(claude, "agents", "nouveau.md"), "ajouté depuis");
  const back = h.restore("claude-code");
  assert.ok(back.ok, back.error);
  assert.strictEqual(fs.lstatSync(claude).isSymbolicLink(), false);
  assert.strictEqual(fs.readFileSync(path.join(claude, "agents", "nouveau.md"), "utf8"), "ajouté depuis");
  assert.strictEqual(fs.readFileSync(path.join(claude, "skill-lie", "SKILL.md"), "utf8"), "lié");
  assert.ok(fs.existsSync(path.join(back.archive, "agents", "a.md")) && !fs.existsSync(target));
  assert.deepStrictEqual([raw.harnais.harnesses, h.envFor("claude-code"), h.state().harnesses[0].redirected], [{}, {}, false]);
  assert.ok(!fs.readdirSync(home).some((n) => n.includes("jarvis-retour")));
  // there and back again
  assert.ok(h.redirect("claude-code").ok);
  // a real folder took the place of the link: refused, nothing moves
  fs.unlinkSync(claude);
  write(path.join(claude, "x"), "x");
  assert.ok(/autre dossier/.test(h.restore("claude-code").error));
  assert.ok(fs.existsSync(path.join(target, "agents", "a.md")));

  // a Claude Code never started: the link is made at once, so one .claude.json
  const home4 = path.join(tmp, "home4"), raw4 = {};
  const n = store.createHarnesses({ dataDir: data, settingsFile: path.join(data, "reglages.json"), getSettings: () => raw4.harnais, save: (x) => { raw4.harnais = x; }, home: home4, env: {} });
  n.setDir(path.join(tmp, "commun-4"));
  assert.ok(n.redirect("claude-code").ok);
  assert.ok(fs.lstatSync(path.join(home4, ".claude")).isSymbolicLink());
  assert.deepStrictEqual(n.envFor("claude-code"), {});
  assert.ok(n.restore("claude-code").ok);

  // a variable set by the user names the folder itself
  assert.strictEqual(store.defaultDirOf(store.HARNESS[0], { home, env: { CLAUDE_CONFIG_DIR: "/cc" } }), "/cc");
}

// ---- the server routes ----
let srv = null;
(async () => {
  const home = path.join(tmp, "home2"), data = path.join(tmp, "data2");
  fs.mkdirSync(data, { recursive: true });
  const claude = path.join(home, ".claude");
  write(path.join(claude, "skills", "s.md"), "skill");
  const winEnv = process.platform === "win32" ? { APPDATA: path.join(home, "AppData", "Roaming"), LOCALAPPDATA: path.join(home, "AppData", "Local") } : {};
  const harnaisDir = path.join(tmp, "commun-installe");
  const port = 47940 + Math.floor(Math.random() * 20);
  let out = "";
  srv = spawn(process.execPath, [path.join(__dirname, "..", "server.js")], {
    env: { ...process.env, HOME: home, USERPROFILE: home, ...winEnv, CLAUDE_CONFIG_DIR: "", VIBE_HOME: "", OPENCODE_CONFIG_DIR: "", CODEX_HOME: "", JARVIS_DATA: data, JARVIS_PORT: String(port), JARVIS_HARNAIS_DIR: harnaisDir },
    stdio: ["ignore", "pipe", "pipe"],
  });
  srv.stdout.on("data", (d) => { out += d; });
  srv.stderr.on("data", (d) => { out += d; });
  for (let i = 0; i < 100 && !/en ligne/.test(out); i++) await wait(100);
  const call = (method, url, body, headers = { "X-Jarvis": "1", Origin: `http://127.0.0.1:${port}` }) => new Promise((ok, ko) => {
    const req = http.request({ host: "127.0.0.1", port, path: url, method, headers: { Host: `127.0.0.1:${port}`, "Content-Type": "application/json", ...headers } }, (res) => {
      let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => { try { ok({ status: res.statusCode, body: s ? JSON.parse(s) : {}, raw: s }); } catch (e) { ko(e); } });
    });
    req.on("error", ko);
    req.end(body ? JSON.stringify(body) : undefined);
  });

  // the folder chosen at installation is kept at the first launch
  let st = await call("GET", "/api/harnais");
  assert.strictEqual(st.status, 200, out);
  assert.strictEqual(st.body.dir, harnaisDir, "JARVIS_HARNAIS_DIR persisted at the first launch");
  assert.strictEqual(st.body.harnesses.length, 4);
  assert.strictEqual(st.body.harnesses.find((h) => h.id === "claude-code").detected, true);

  // Jarvis's own page only: a foreign call is refused, whatever the method
  assert.strictEqual((await call("GET", "/api/harnais", null, {})).status, 403);
  // what the settings page sends (#440): X-Jarvis, and no Origin on a same-origin GET
  assert.strictEqual((await call("GET", "/api/harnais", null, { "X-Jarvis": "1" })).status, 200, "the page's read is accepted");
  assert.strictEqual((await call("POST", "/api/harnais/dir", { dir: "/x" }, { Origin: "http://evil.example", "X-Jarvis": "1" })).status, 403);
  assert.strictEqual((await call("POST", "/api/harnais/redirect", { id: "claude-code" }, { "X-Jarvis": "1" })).status, 403, "no Origin, no redirect");
  assert.strictEqual((await call("GET", "/api/harnais/other")).status, 404);

  // a bad folder is refused with the reason
  const bad = await call("POST", "/api/harnais/dir", { dir: "relatif" });
  assert.strictEqual(bad.status, 400);
  assert.ok(bad.body.error, bad.raw);

  // the migration through the server: the harness is copied, archived, linked
  const mig = await call("POST", "/api/harnais/migrate", { dir: harnaisDir });
  assert.strictEqual(mig.status, 200, mig.raw);
  assert.strictEqual(mig.body.results["claude-code"].error, undefined, mig.raw);
  const target = path.join(harnaisDir, "claude-code");
  assert.strictEqual(fs.readFileSync(path.join(target, "skills", "s.md"), "utf8"), "skill");
  assert.strictEqual(fs.lstatSync(claude).isSymbolicLink(), true, "junction made through the server");
  assert.ok(fs.readdirSync(home).some((n) => n.startsWith(".claude.jarvis-archive-")), "original archived");
  const bak = listFiles(path.join(data, "harnais-backups")).filter((f) => f.includes("reglages"));
  assert.ok(bak.length >= 1, "settings backed up as .bak");
  st = await call("GET", "/api/harnais");
  assert.strictEqual(st.body.harnesses.find((h) => h.id === "claude-code").redirected, true);
  assert.deepStrictEqual(st.body.harnesses.find((h) => h.id === "claude-code").envVar, "CLAUDE_CONFIG_DIR");

  // and back, through the server (#518)
  assert.strictEqual((await call("POST", "/api/harnais/restore", { id: "claude-code" }, { "X-Jarvis": "1" })).status, 403);
  const undo = await call("POST", "/api/harnais/restore", { id: "claude-code" });
  assert.strictEqual(undo.status, 200, undo.raw);
  assert.strictEqual(fs.lstatSync(claude).isSymbolicLink(), false);

  // an unknown harness is refused with 400
  assert.strictEqual((await call("POST", "/api/harnais/redirect", { id: "autre" })).status, 400);

  console.log("test/harnais.js OK");
})().catch((e) => { console.error(e); process.exitCode = 1; }).finally(() => { if (srv) try { srv.kill(); } catch (_) {} });
