// Preloaded into server.js by test/apps.js (node -r): no request leaves the machine.
// Every Gemini call is appended to calls.jsonl in the data folder ({ model, system }); the answer names the model.
const fs = require("fs");
const path = require("path");
const log = path.join(process.env.JARVIS_DATA, "calls.jsonl");
const json = (status, body) => ({ status, ok: status === 200, url: "", headers: new Map(), json: async () => body, text: async () => JSON.stringify(body) });
global.fetch = async (url, opts = {}) => {
  url = String(url);
  const m = url.match(/\/models\/([^:]+):generateContent/);
  if (/generativelanguage/.test(url) && m) {
    const body = JSON.parse(opts.body);
    const system = body.systemInstruction.parts[0].text;
    fs.appendFileSync(log, JSON.stringify({ model: decodeURIComponent(m[1]), system }) + "\n");
    return json(200, { candidates: [{ content: { parts: [{ text: "Réponse de " + decodeURIComponent(m[1]) + "." }] } }], usageMetadata: { promptTokenCount: 10, cachedContentTokenCount: 0 } });
  }
  if (/generativelanguage/.test(url)) return json(200, { models: [] });
  return json(404, {});
};
