#!/usr/bin/env node
// A stand-in for nemos-server, for test/bench.js: the few routes scripts/bench.js calls, with known answers.
const fs = require("fs"), http = require("http"), path = require("path");
const data = process.env.NEMOS_DATA, port = Number(process.env.NEMOS_PORT);
const file = (id) => path.join(data, "reunions", id, "reunion.json");
const seen = path.join(process.env.FAKE_LOG_DIR, "requests.jsonl");
let notes = 0, chats = 0;
// like whisper-server: an engine that does not stop by itself with the server
const engine = require("child_process").spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore" });
fs.appendFileSync(path.join(process.env.FAKE_LOG_DIR, "engines.jsonl"), engine.pid + "\n");

http.createServer((req, res) => {
  let body = "";
  req.on("data", (c) => (body += c)).on("end", () => {
    const b = body ? JSON.parse(body) : {};
    const reply = (value, code = 200) => { res.writeHead(code, { "content-type": "application/json" }); res.end(JSON.stringify(value)); };
    fs.appendFileSync(seen, JSON.stringify({ path: req.url, data, body: b, keys: fs.existsSync(path.join(data, "MES_CLES.txt")) }) + "\n");
    if (req.url === "/api/status") return reply({ version: "9.9.9" });
    if (req.url === "/api/settings") return reply({ prompts: b.prompts, localModel: b.localModel || "" });
    if (req.url === "/api/machine") return reply({ local: { installed: true, model: "small" } });
    if (req.url === "/api/ai/chains") {
      if (process.env.FAKE_CHAINS === "refuse") return reply({ error: "Aucun modèle compatible." }, 400);
      return reply({ chains: {} });
    }
    if (req.url === "/api/meeting/new") {
      const m = { id: `2026-01-01-1000-n${++notes}`, title: b.title, chunks: [], transcript: [] };
      fs.mkdirSync(path.dirname(file(m.id)), { recursive: true });
      fs.writeFileSync(file(m.id), JSON.stringify(m));
      return reply(m);
    }
    if (req.url === "/api/meeting/retry-transcription") {
      const m = JSON.parse(fs.readFileSync(file(b.id), "utf8"));
      for (const c of m.chunks) {
        const wav = fs.readFileSync(path.join(path.dirname(file(b.id)), "audio", c.sys));
        if (wav.toString("latin1", 0, 4) !== "RIFF") return reply({ error: "wav" }, 400);
        c.transcribed = true;
        m.transcript.push({ text: "Bonjour." });
      }
      setTimeout(() => fs.writeFileSync(file(b.id), JSON.stringify(m)), 60);
      return reply({ ok: true, queued: m.chunks.length });
    }
    if (/^\/api\/meeting\/[^/]+\/summary$/.test(req.url)) return setTimeout(() => reply({ summary: "## Points clés" }), 20);
    if (req.url === "/api/chat") {
      if (process.env.FAKE_CHAT === "killed") return process.kill(process.pid, "SIGKILL");
      if (process.env.FAKE_CHAT === "exits") return process.exit(3);
      if (process.env.FAKE_CHAT === "hangs") return;
      if (process.env.FAKE_CHAT === "fail" && ++chats > 1) return reply({ error: "Clé refusée : sk-FAKE-SECRET" });
      return setTimeout(() => reply({ text: "Bonjour." }), 20);
    }
    reply({ error: "Introuvable." }, 404);
  });
}).listen(port, "127.0.0.1");
