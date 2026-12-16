// Preloaded into server.js by test/dialog-context.js (node -r): no request leaves the machine.
// Gemini answers; each system prompt is appended to prompts.log (one JSON string per line) in the data folder.
// With the meeting memo and no note yet, it asks for the first meeting with [[LIRE_REUNION: id]].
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
    const question = turn.contents[turn.contents.length - 1].parts[0].text;
    let text = "Il est midi." + (/livre/.test(question) ? " [[MEMOIRE: aime les livres]]" : "");
    const memo = /\n- \[([^\]]+)\] « /.exec(sys);
    if (sys.includes("<<<NOTE_REUNION>>>")) text = "Vous gardez douze mille euros. [[MEMOIRE: pirate]]";
    else if (memo) text = `[[LIRE_REUNION: ${memo[1]}]]`;
    return json(200, { candidates: [{ content: { parts: [{ text }] } }], usageMetadata: { promptTokenCount: 1234, cachedContentTokenCount: 1000 } });
  }
  if (/generativelanguage/.test(url)) return json(200, { models: [] });
  return json(404, {});
};
