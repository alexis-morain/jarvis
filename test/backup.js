// Plain node check of #512: backup and restore in one .zip, keys only when asked, this computer's kept otherwise,
// damaged or newer files refused with nothing changed, names that leave the folders ignored, and the routes.
// Run: node test/backup.js
const assert = require("assert");
const { spawn } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const net = require("net");
const b = require("../backup");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-backup-"));
let child = null, successor = 0;
process.on("exit", () => { if (child) child.kill(); if (successor) try { process.kill(successor); } catch (_) {} try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });
const put = (f, v) => { fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, typeof v === "string" ? v : JSON.stringify(v)); };
const get = (f) => JSON.parse(fs.readFileSync(f, "utf8"));
const refused = (p, re) => assert.rejects(p, (e) => e.user === true && re.test(e.message));
const places = (n) => ({ data: path.join(tmp, n), notes: path.join(tmp, n, "reunions") });
const zip = async (name, opts) => { const f = path.join(tmp, name); await b.create(fs.createWriteStream(f), opts); return f; };
const V = "1.55.0";

(async () => {
  assert.equal(b.crc32(Buffer.from("123456789")), 0xcbf43926);
  for (const n of ["reglages.json", "sessions/a.json", "reunions/2026-1/audio/r1/0.wav"]) assert.ok(b.allowed(n), n);
  for (const n of ["server.js", "../x", "sessions/../server.js", "sessions/..", "sessions", "/etc/passwd", "sessions\\a.json", "sessions/a:b", "sessions/con.json", "whisper/x", "sessions//x", "harnais/a"]) assert.ok(!b.allowed(n), n);

  // the first computer, its meetings in a folder of their own
  const A = { data: path.join(tmp, "a"), notes: path.join(tmp, "mes notes") };
  const exists = path.join(tmp, "projet"); fs.mkdirSync(exists);
  put(path.join(A.data, "reglages.json"), { profile: "Alex", harnais: { dir: "/la-bas" }, codeFolders: [{ id: "f1", path: exists }, { id: "f2", path: path.join(tmp, "absent") }], codeHarnesses: [{ id: "h1", command: "claude" }, { id: "h2", command: path.join(tmp, "absent", "x") }] });
  put(path.join(A.data, "memoire.json"), [{ id: "m1", text: "aime le thé" }]);
  put(path.join(A.data, "agents.json"), { agents: [{ id: "a1" }, { id: "a2" }] });
  put(path.join(A.data, "connectors.json"), { connectors: [{ id: "c1", type: "slack" }] });
  put(path.join(A.data, "actions.json"), { enabled: true, folders: [exists, path.join(tmp, "absent")], apps: [{ name: "X", exe: path.join(tmp, "absent", "x.exe") }] });
  put(path.join(A.data, "mcp.json"), { servers: [{ id: "s1", url: "https://x.test/?token=SECRET-MCP" }] });
  put(path.join(A.data, "agenda.json"), { icalUrl: "https://x.test/SECRET-AGENDA" });
  put(path.join(A.data, "MES_CLES.txt"), "﻿GEMINI_API_KEY=SECRET-A\n");
  put(path.join(A.data, "sessions", "s-1.json"), { id: "s-1", v: "a" });
  put(path.join(A.data, "savoir-faire", "note-de-frais", "SKILL.md"), "---\nname: x\n---\nétapes");
  put(path.join(A.data, "jarvis.log"), "journal");
  put(path.join(A.data, "whisper", "big.bin"), "x");
  put(path.join(A.notes, "2026-01-01-abc", "reunion.json"), { id: "2026-01-01-abc", title: "Été" });
  put(path.join(A.notes, "2026-01-01-abc", "audio", "r1", "0.wav"), "son".repeat(50000));
  put(path.join(A.notes, "perso", "impots.txt"), "rien à voir");   // the notes' folder may hold other things

  const plain = await zip("sans.zip", { places: A, version: V });
  const full = await zip("avec.zip", { places: A, version: V, keys: true });
  const info = await b.inspect(plain, { version: V });
  assert.equal(info.keys, false);
  assert.deepEqual(info.counts, { meetings: 1, sessions: 1, memories: 1, agents: 2, skills: 0, knowHow: 1 });
  assert.equal(info.version, V);
  assert.equal((await b.inspect(full, { version: V })).keys, true);
  const names = [];
  await b.inspect(plain, { version: V, each: (n, d) => { names.push(n); assert.ok(!/SECRET/.test(d.toString("latin1")), n); } });
  assert.ok(names.includes("reunions/2026-01-01-abc/audio/r1/0.wav"));
  assert.ok(!names.some((n) => /impots|log|whisper|MES_CLES|mcp|agenda/.test(n)), names.join());

  // a computer already in use, without keys in the file: its keys, accesses and own paths stay
  const B = places("b");
  put(path.join(B.data, "MES_CLES.txt"), "GEMINI_API_KEY=cle-b\nMISTRAL_API_KEY=mistral-b\n");
  put(path.join(B.data, "mcp.json"), { servers: [{ id: "s2" }] });
  put(path.join(B.data, "connectors.json"), { connectors: [{ id: "c2", type: "notion" }] });
  put(path.join(B.data, "reglages.json"), { profile: "Sam", harnais: { dir: "/ici" } });
  put(path.join(B.data, "memoire.json"), []);
  put(path.join(B.data, "sessions", "s-1.json"), { id: "s-1", v: "b" });
  put(path.join(B.data, "sessions", "s-2.json"), { id: "s-2" });
  put(path.join(B.notes, "2026-02-02-def", "reunion.json"), { id: "2026-02-02-def" });
  const r = await b.restore(plain, { places: B, version: V });
  assert.equal(fs.readFileSync(path.join(B.data, "MES_CLES.txt"), "utf8"), "GEMINI_API_KEY=cle-b\nMISTRAL_API_KEY=mistral-b\n");
  assert.deepEqual(get(path.join(B.data, "mcp.json")).servers.map((s) => s.id), ["s2"]);
  assert.deepEqual(get(path.join(B.data, "connectors.json")).connectors.map((s) => s.id), ["c1", "c2"]);
  const st = get(path.join(B.data, "reglages.json"));
  assert.equal(st.profile, "Alex");
  assert.equal(st.harnais.dir, "/ici");
  assert.deepEqual(st.codeFolders.map((f) => f.id), ["f1"]);
  assert.deepEqual(st.codeHarnesses.map((f) => f.id), ["h1"]);
  const act = get(path.join(B.data, "actions.json"));
  assert.deepEqual(act.folders, [exists]);
  assert.deepEqual(act.apps, []);
  assert.equal(get(path.join(B.data, "sessions", "s-1.json")).v, "a");
  assert.ok(fs.existsSync(path.join(B.data, "sessions", "s-2.json")), "a conversation made since is kept");
  assert.equal(fs.readdirSync(B.notes).length, 2);
  assert.equal(fs.readFileSync(path.join(B.notes, "2026-01-01-abc", "audio", "r1", "0.wav"), "utf8"), "son".repeat(50000));
  assert.deepEqual(fs.readdirSync(path.join(B.data, "sauvegardes")), [path.basename(r.saved)]);

  // the copy made before brings the former state back, keys included
  const back = await b.inspect(r.saved, { version: V });
  assert.equal(back.keys, true);
  await b.restore(r.saved, { places: B, version: V, now: new Date(Date.now() + 5000) });
  assert.equal(get(path.join(B.data, "reglages.json")).profile, "Sam");
  assert.equal(get(path.join(B.data, "sessions", "s-1.json")).v, "b");

  // a new computer, keys in the file: nothing to type again
  const C = places("c");
  await b.restore(full, { places: C, version: "1.60.0" });
  assert.match(fs.readFileSync(path.join(C.data, "MES_CLES.txt"), "utf8"), /^GEMINI_API_KEY=SECRET-A\n$/);
  assert.equal(get(path.join(C.data, "mcp.json")).servers.length, 1);
  assert.match(get(path.join(C.data, "agenda.json")).icalUrl, /SECRET/);
  assert.equal(b.mergeKeys("A=1\n", "A=2\nB=3\n# x\n"), "A=1\nB=3\n");

  // refused, nothing changed
  const same = () => assert.equal(get(path.join(C.data, "reglages.json")).profile, "Alex");
  await refused(b.inspect(full, { version: "1.54.9" }), /plus récente.*1\.55\.0/);
  await refused(b.restore(full, { places: C, version: "1.54.9" }), /plus récente/);
  const bytes = fs.readFileSync(full), bad = path.join(tmp, "abime.zip");
  for (const broken of [bytes.subarray(0, bytes.length - 400), bytes.subarray(200), Buffer.from("bonjour"), Buffer.alloc(0), (() => { const x = Buffer.from(bytes); x[Math.floor(x.length / 3)] ^= 0xff; x[700] ^= 0xff; return x; })()]) {
    fs.writeFileSync(bad, broken);
    await refused(b.restore(bad, { places: C, version: V }), /abîmé/);
    same();
  }
  const make = async (entries) => { const f = path.join(tmp, "fait.zip"); await b.writeZip(fs.createWriteStream(f), entries.map(([name, d]) => ({ name, data: Buffer.from(d) }))); return f; };
  const man = JSON.stringify({ app: "jarvis", format: 1, version: V });
  await refused(b.inspect(await make([["photo.jpg", "x"]]), { version: V }), /abîmé/);
  await refused(b.inspect(await make([[b.MANIFEST, man], ["reglages.json", "{pas du json"]]), { version: V }), /abîmé/);
  await b.restore(await make([[b.MANIFEST, man], ["../evade.txt", "x"], ["sessions/../../evade.txt", "x"], ["server.js", "x"]]), { places: C, version: V });
  assert.ok(!fs.existsSync(path.join(tmp, "evade.txt")) && !fs.existsSync(path.join(C.data, "server.js")));
  assert.ok(fs.readdirSync(path.join(C.data, "sauvegardes")).length <= 3 + 1);
  // a swap that fails half way puts everything back
  const rename = fs.renameSync;
  fs.renameSync = (from, to) => { if (/sessions/.test(to) && /en-cours/.test(from)) throw Object.assign(new Error("locked"), { code: "EPERM" }); return rename(from, to); };
  await refused(b.restore(plain, { places: B, version: V, now: new Date(Date.now() + 9000) }), /rien n'a changé/);
  fs.renameSync = rename;
  assert.equal(get(path.join(B.data, "reglages.json")).profile, "Sam");
  assert.equal(get(path.join(B.data, "sessions", "s-1.json")).v, "b");

  // the routes, on a real engine that starts again after a restoration
  const port = await new Promise((ok) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => ok(p)); }); });
  const D = places("d"), base = "http://127.0.0.1:" + port, state = path.join(tmp, "state");
  put(path.join(D.data, "reglages.json"), { profile: "Dom", updateCheck: false });
  put(path.join(state, "server.pid"), "0\n");
  child = spawn(process.execPath, [path.join(__dirname, "..", "server.js")], { env: { ...process.env, JARVIS_PORT: String(port), JARVIS_DATA: D.data, JARVIS_STATE: state }, stdio: "ignore" });
  const up = async (not) => { for (let i = 0; i < 150; i++) { try { const x = await (await fetch(base + "/api/backup")).json(); if (x.boot !== not) return x.boot; } catch (_) {} await new Promise((ok) => setTimeout(ok, 200)); } throw new Error("the engine did not answer"); };
  const boot = await up();
  const H = { "X-Jarvis": "1", Origin: base };
  const post = async (u, body, headers = H) => { const x = await fetch(base + "/api/backup" + u, { method: "POST", headers, body }); return [x.status, await x.json()]; };
  assert.equal((await post("", "{}", {}))[0], 403);
  const [, made] = await post("", "{}");
  assert.ok(made.url, JSON.stringify(made));
  const got = await fetch(base + made.url);
  assert.match(got.headers.get("content-disposition"), /Jarvis-sauvegarde-.*\.zip/);
  fs.writeFileSync(path.join(tmp, "telecharge.zip"), Buffer.from(await got.arrayBuffer()));
  assert.equal((await b.inspect(path.join(tmp, "telecharge.zip"), { version: "99.0.0" })).keys, false);
  assert.equal((await fetch(base + made.url)).status, 404, "the address is single-use");
  assert.equal((await post("/check", "bonjour"))[0], 400);
  assert.equal((await post("/restore", JSON.stringify({ id: "x" })))[0], 400);
  const old = await zip("ancien.zip", { places: A, version: "1.0.0", keys: true });
  const [code, seen] = await post("/check", fs.readFileSync(old));
  assert.equal(code, 200);
  assert.equal(seen.info.keys, true);
  const [ok, done] = await post("/restore", JSON.stringify({ id: seen.id }));
  assert.equal(ok, 200, JSON.stringify(done));
  await up(boot);
  successor = +fs.readFileSync(path.join(state, "server.pid"), "utf8");
  assert.equal((await (await fetch(base + "/api/settings")).json()).profile, "Alex");
  assert.ok(fs.existsSync(done.saved));
  assert.ok(!fs.existsSync(path.join(D.data, "sauvegardes", "recue.zip")));
  console.log("backup: OK");
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
