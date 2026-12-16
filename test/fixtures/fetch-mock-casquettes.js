// Preloaded into server.js by test/casquettes.js (node -r): no request leaves the machine.
// Gemini asks for a casquette, answers with it, asks a clarifying question, or tries to write the memory;
// each system prompt is appended to prompts.log (one JSON string per line) in the data folder.
const fs = require("fs");
const path = require("path");
const log = path.join(process.env.JARVIS_DATA, "prompts.log");
const json = (status, body) => ({ status, ok: status === 200, url: "", headers: new Map(), json: async () => body, text: async () => JSON.stringify(body) });
global.fetch = async (url, opts = {}) => {
  url = String(url);
  if (/generativelanguage/.test(url) && /:generateContent/.test(url)) {
    const body = JSON.parse(opts.body);
    const turn = require("./gemini-turn")(body), { sys } = turn;
    fs.appendFileSync(log, JSON.stringify(sys) + "\n");
    const question = turn.contents[turn.contents.length - 1].parts.map((p) => p.text || "").join(" ");
    let text = "Il est midi.";
    if (/seo/i.test(question)) text = sys.includes("<<<CASQUETTE>>>") ? "Voici trois mots-clés." : "[[CASQUETTE: Expert SEO]]";
    else if (/brouillon/.test(question)) text = "Quel ton veux-tu ? [[QUESTION: Quel ton ? | Formel | Amical | Formel]]";
    else if (/retiens/.test(question)) text = "C'est noté. [[MEMOIRE: Il aime le rouge.]]";
    else if (/relis/.test(question)) text = "Voici un skill.\n[[CREER_SKILL: Relecteur | quand un texte doit être relu | Tu corriges sans changer le ton.]]";
    return json(200, { candidates: [{ content: { parts: [{ text }] } }], usageMetadata: { promptTokenCount: 10, cachedContentTokenCount: 0 } });
  }
  if (/generativelanguage/.test(url)) return json(200, { models: [] });
  return json(404, {});
};
