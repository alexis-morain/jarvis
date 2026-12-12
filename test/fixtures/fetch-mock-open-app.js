// Preloaded into server.js by test/open-app.js (node -r): no request leaves the machine.
// The model's raw answer comes from next-answer.txt in the data folder (one call), or names the model.
const fs = require("fs");
const path = require("path");
const next = () => path.join(process.env.JARVIS_DATA, "next-answer.txt");
const json = (status, body) => ({ status, ok: status === 200, url: "", headers: new Map(), json: async () => body, text: async () => JSON.stringify(body) });
global.fetch = async (url, opts = {}) => {
  url = String(url);
  const m = url.match(/\/models\/([^:]+):generateContent/);
  if (/generativelanguage/.test(url) && m) {
    let text = "Réponse de " + decodeURIComponent(m[1]) + ".";
    try { text = fs.readFileSync(next(), "utf8"); fs.unlinkSync(next()); } catch (_) {}
    return json(200, { candidates: [{ content: { parts: [{ text }] } }], usageMetadata: { promptTokenCount: 10, cachedContentTokenCount: 0 } });
  }
  if (/generativelanguage/.test(url)) return json(200, { models: [] });
  return json(404, {});
};
