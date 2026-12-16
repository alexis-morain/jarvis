// What a Gemini request body carries, for the mocks (#491): the orders (system), the context Jarvis put in front of the
// last question (context), both together (sys), the question alone, and the messages without that context (contents).
module.exports = (body) => {
  const system = body.systemInstruction.parts[0].text;
  const RE = /^<<<CONTEXTE_JARVIS>>>([\s\S]*?)\n<<<FIN_CONTEXTE>>>\n\n/;
  let context = "";
  const contents = body.contents.map((m) => ({ ...m, parts: m.parts.map((p) => (p.text === undefined ? p : { ...p, text: p.text.replace(RE, (_, c) => { context += c; return ""; }) })) }));
  const last = contents[contents.length - 1].parts;
  return { system, context, sys: system + context, contents, question: last[last.length - 1].text };
};
