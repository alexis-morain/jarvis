// Plain node check of what the Dialogue sends, through server.js with a mocked Gemini (test/fixtures/fetch-mock-dialog.js):
// stable start and the date at the end (#199), a custom prompt with {{date}}, meeting notes only when the question is about
// meetings (#198), the memo and [[LIRE_REUNION: id]] read in the same turn, a clearly cited meeting injected directly (#200).
// Run: node test/dialog-context.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-dialog-"));

(async () => {
  const data = path.join(tmp, "data");
  fs.mkdirSync(data);
  fs.writeFileSync(path.join(data, "MES_CLES.txt"), "GEMINI_API_KEY=fake-gemini-key-000000000\n");
  fs.writeFileSync(path.join(data, "reglages.json"), JSON.stringify({ provider: "gemini", model: "auto", learnAsk: false, prompts: { dialog: "Tu es Jarvis, mon assistant.\nNous sommes le {{date}} (heure de Paris).\nLONGUEUR : {{longueur}}" } }));
  fs.writeFileSync(path.join(data, "memoire.json"), JSON.stringify([{ text: "Il s'appelle Alex.", at: "2026-12-01T00:00:00Z" }]));
  const port = 47900 + Math.floor(Math.random() * 80);
  const srv = spawn(process.execPath, ["-r", path.join(__dirname, "fixtures", "fetch-mock-dialog.js"), path.join(__dirname, "..", "server.js")],
    { env: { ...process.env, JARVIS_DATA: data, JARVIS_PORT: String(port) }, stdio: ["ignore", "pipe", "pipe"] });
  let out = "";
  srv.stdout.on("data", (d) => { out += d; });
  srv.stderr.on("data", (d) => { out += d; });
  try {
    for (let i = 0; i < 100 && !/en ligne/.test(out); i++) await new Promise((ok) => setTimeout(ok, 100));
    const call = (method, url, body) => new Promise((ok, ko) => {
      const req = http.request({ host: "127.0.0.1", port, path: url, method, headers: { Host: `127.0.0.1:${port}`, "Content-Type": "application/json" } }, (res) => {
        let s = ""; res.on("data", (d) => { s += d; }); res.on("end", () => { try { ok({ status: res.statusCode, body: JSON.parse(s) }); } catch (e) { ko(e); } });
      });
      req.on("error", ko);
      req.end(body ? JSON.stringify(body) : undefined);
    });
    const logFile = path.join(data, "prompts.log");
    const prompts = () => (fs.existsSync(logFile) ? fs.readFileSync(logFile, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
    const ask = (text) => call("POST", "/api/chat", { history: [{ role: "user", text }] });

    // meetings: one with Paul about the budget, one with Zoé
    const m1 = (await call("POST", "/api/meeting/new", { title: "Point pour le budget", attendees: [{ name: "Paul Martin" }] })).body;
    await call("PUT", "/api/meeting/" + m1.id, { notes: "On garde 12 000 euros pour le salon. Le reste est reporté." });
    const m2 = (await call("POST", "/api/meeting/new", { title: "Recrutement", attendees: [{ name: "Zoé Bernard" }] })).body;
    await call("PUT", "/api/meeting/" + m2.id, { notes: "Zoé propose deux candidats." });

    // 1. not about meetings: no memo, no note, one call; the date is at the end, the start is the same each time
    let x = await ask("un bon livre pour l'été ?");
    assert.strictEqual(x.status, 200, JSON.stringify(x.body));
    assert.strictEqual(x.body.text, "Il est midi.");
    assert.deepStrictEqual(x.body.memorized, ["aime les livres"]);
    let p = prompts();
    assert.strictEqual(p.length, 1);
    const sys = p[0];
    assert.ok(!sys.includes("SES RÉUNIONS (mémo") && !sys.includes("Point pour le budget") && !sys.includes("NOTE_REUNION"), "nothing about meetings");
    assert.match(sys, /^Tu es Jarvis, mon assistant\.\n+LONGUEUR : /, sys.slice(0, 120));
    assert.ok(!sys.includes("{{") && !/Nous sommes le/.test(sys), "custom prompt with {{date}}: sentence dropped");
    const dateAt = sys.indexOf("DATE ET HEURE : nous sommes le ");
    assert.ok(dateAt > sys.indexOf("PETITES ACTIONS") && dateAt > sys.indexOf("CE QUE TU AS RETENU"), "date after the stable part");
    assert.ok(dateAt > sys.length - 300, "date near the end");
    assert.ok(sys.indexOf("PETITES ACTIONS") < sys.indexOf("CE QUE TU AS RETENU"), "actions before memories");
    await ask("quelle heure est-il ?");
    x = await ask("et demain ?");
    p = prompts();
    const start = (s) => s.slice(0, s.indexOf("DATE ET HEURE"));
    assert.strictEqual(start(p[2]), start(p[1]), "stable start");
    assert.ok(start(p[1]).includes("aime les livres"), "a new memory changes the start, as expected");
    assert.match(out, /Tokens gemini-flash-latest : 1234 envoyés, dont 1000 en cache/);

    // 2. about meetings: the memo; the model asks for a note, Jarvis reads it and calls again in the same turn
    x = await ask("qu'est-ce qu'on s'était dit en réunion ?");
    p = prompts();
    assert.strictEqual(p.length, 5, "two calls for this turn");
    assert.match(p[3], /SES RÉUNIONS[\s\S]*« Point pour le budget »[\s\S]*avec Paul Martin — On garde 12 000 euros pour le salon\./);
    assert.ok(!p[3].includes("<<<NOTE_REUNION>>>"), "no full note before it is asked");
    assert.match(p[4], /NOTES DE RÉUNION QUE TU AS DEMANDÉES[\s\S]*<<<NOTE_REUNION>>>\nNotes :\n/);
    assert.strictEqual(x.body.text, "Vous gardez douze mille euros.");
    assert.deepStrictEqual(x.body.memorized, [], "no memory written after reading a note");
    assert.strictEqual(x.body.reads.length, 1);
    assert.match(x.body.reads[0].label, /^réunion « (Recrutement|Point pour le budget) »$/);
    assert.match(out, /Contexte réunions ajouté \(mot-clé\) : mémo de 2 réunion\(s\)/);
    assert.match(out, /Notes de réunion lues à la demande : 1/);
    assert.ok(!/12 000 euros/.test(out), "the log holds no meeting content");

    // 3. one meeting clearly cited: injected directly, a single call
    x = await ask("et Zoé, elle avait dit quoi déjà ?");
    p = prompts();
    assert.strictEqual(p.length, 6, "one call");
    assert.match(p[5], /NOTE DE LA RÉUNION DONT IL PARLE[\s\S]*« Recrutement »[\s\S]*Zoé propose deux candidats\./);
    assert.strictEqual(x.body.text, "Vous gardez douze mille euros.");
    assert.deepStrictEqual(x.body.reads, []);
    console.log("dialog-context: ok");
  } catch (e) {
    console.error(out.slice(-3000));
    throw e;
  } finally {
    srv.kill();
    fs.rmSync(tmp, { recursive: true, force: true });
  }
})().catch((e) => { console.error(e); process.exit(1); });
