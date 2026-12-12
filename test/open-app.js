// Plain node check of [[OUVRIR_APP: app | demande]] (#313): Jarvis hands a request to an app (Réunion on
// a meeting, Focus, Assistant), the tag leaves the displayed text, a Réunion tag is refused when no meeting
// matches, and jarvis.log keeps the app and the path, never the content. Through server.js with a mocked
// Gemini (test/fixtures/fetch-mock-open-app.js). Run: node test/open-app.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const http = require("http");
const { spawn } = require("child_process");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-open-app-"));
(async () => {
  const data = path.join(tmp, "data");
  fs.mkdirSync(data);
  fs.writeFileSync(path.join(data, "MES_CLES.txt"), "GEMINI_API_KEY=fake-gemini-key-000000000\n");
  const port = 48100 + Math.floor(Math.random() * 80);
  const srv = spawn(process.execPath, ["-r", path.join(__dirname, "fixtures", "fetch-mock-open-app.js"), path.join(__dirname, "..", "server.js")],
    { env: { ...process.env, JARVIS_DATA: data, JARVIS_PORT: String(port) }, stdio: ["ignore", "pipe", "pipe"] });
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
    // the model's next raw answer (one call): the tag the test's scenario needs
    const say = (text) => fs.writeFileSync(path.join(data, "next-answer.txt"), text);
    const chat = async (text) => call("POST", "/api/chat", { history: [{ role: "user", text }] });

    // a meeting to open: the model picks it from the memo and gives its short id
    const m = (await call("POST", "/api/meeting/new", { title: "Point projet" })).body;
    const shortId = String(m.id).split("-").pop();

    // the tag leaves the text, the page receives the app, the full id and the request
    say(`Je t'ouvre la réunion et je t'en fais le résumé.\n[[OUVRIR_APP: reunion | ${shortId} | résume-la]]`);
    let x = await chat("résume la réunion de tout à l'heure");
    assert.strictEqual(x.body.text, "Je t'ouvre la réunion et je t'en fais le résumé.", JSON.stringify(x.body));
    assert.deepStrictEqual(x.body.openApp, { app: "reunion", id: m.id, ask: "résume-la" });

    // the full id works too
    say("[[OUVRIR_APP: reunion | " + m.id + " | qu'a-t-on décidé ?]]");
    x = await chat("ouvre la réunion");
    assert.deepStrictEqual(x.body.openApp, { app: "reunion", id: m.id, ask: "qu'a-t-on décidé ?" });

    // an unknown meeting: the opening is refused, the tag still leaves the text
    say("Voilà.\n[[OUVRIR_APP: reunion | inconnu99999 | résume]]");
    x = await chat("résume la réunion de tout à l'heure");
    assert.strictEqual(x.body.text, "Voilà.");
    assert.strictEqual(x.body.openApp, undefined);

    // no meeting id at all: refused as well
    say("[[OUVRIR_APP: reunion]]");
    x = await chat("résume la réunion");
    assert.strictEqual(x.body.openApp, undefined);

    // Focus and Assistant: the request travels, no id
    say("[[OUVRIR_APP: focus | 25 minutes sur le rapport]]");
    x = await chat("25 minutes sur le rapport");
    assert.deepStrictEqual(x.body.openApp, { app: "focus", id: "", ask: "25 minutes sur le rapport" });
    say("[[OUVRIR_APP: assistant | qu'est-ce que tu vois ?]]");
    x = await chat("qu'est-ce que tu vois ?");
    assert.deepStrictEqual(x.body.openApp, { app: "assistant", id: "", ask: "qu'est-ce que tu vois ?" });

    // an app that is not one (Notes n'est pas une app, #308): stripped, nothing opens
    say("[[OUVRIR_APP: notes | nouvelle note]]");
    x = await chat("nouvelle note");
    assert.strictEqual(x.body.text, "Je n'ai pas de réponse à ça, désolé.");
    assert.strictEqual(x.body.openApp, undefined);

    // jarvis.log: the app and the path, never the content
    const log = fs.readFileSync(path.join(data, "jarvis.log"), "utf8");
    for (const app of ["Réunion", "Focus", "Assistant"]) assert.ok(log.includes(`App ouverte : ${app}, depuis le Dialogue`), log);
    assert.ok(!/résume|rapport|qu'a-t-on|tout à l'heure/i.test(log), "the log never keeps the content: " + log);

    console.log("open-app: ok");
  } catch (e) {
    console.error(out.slice(-3000));
    throw e;
  } finally {
    srv.kill();
    fs.rmSync(tmp, { recursive: true, force: true });
  }
})().catch((e) => { console.error(e); process.exit(1); });
