// What Jarvis does during a question (#520), and what the AI was given to answer it (#522).
// Steps: askGemini (server.js) calls step() as each reading, search or hand-over starts; the page that asked listens on
// GET /api/turn/<id> (an event stream). The id is drawn by the page and sent with the question.
// Sent: the last calls, in memory only: nothing is written to disk, and the keys are masked.
const { AsyncLocalStorage } = require("async_hooks");

const store = new AsyncLocalStorage();
const turns = new Map();       // id -> { events, clients, at }
const ID = /^[a-z0-9]{6,40}$/i;
const KEEP_MS = 3 * 60000;     // a page that connects late still gets the first steps
const STEPS_MAX = 60;

function get(id) {
  if (!ID.test(String(id || ""))) return null;
  for (const [k, t] of turns) if (Date.now() - t.at > KEEP_MS && !t.clients.size) turns.delete(k);
  if (!turns.has(id)) { if (turns.size > 100) return null; turns.set(id, { events: [], clients: new Set(), at: Date.now() }); }
  return turns.get(id);
}
function emit(event) {
  const t = store.getStore();
  if (!t || t.events.length >= STEPS_MAX) return;
  t.at = Date.now();
  t.events.push(event);
  for (const res of t.clients) res.write(`data: ${JSON.stringify(event)}\n\n`);
}
// Everything fn does, however deep, reports to the turn `id`; without a valid id, it just runs.
const run = (id, fn) => { const t = get(id); return t ? store.run(t, fn) : fn(); };
const step = (text) => emit({ step: String(text).slice(0, 200) });
const model = (label) => emit({ model: String(label).slice(0, 160) });   // the AI being asked, to name it when it does not answer

function stream(req, res, id) {
  const t = get(id);
  if (!t) { res.writeHead(404); return res.end(); }
  res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-store", Connection: "keep-alive" });
  res.write(": ok\n\n");
  for (const e of t.events) res.write(`data: ${JSON.stringify(e)}\n\n`);
  t.clients.add(res);
  const ping = setInterval(() => res.write(": ping\n\n"), 25000);
  req.on("close", () => { clearInterval(ping); t.clients.delete(res); });
}

// ---- what was sent ----
const SENT_MAX = 30;
let sent = [];   // the last answers: { id, at, model, sections }

// The sections of the prompts, by the capital letters that head them (server.js, mcp.js, learning.js, memory.js…).
const KINDS = [
  [/^PROFIL DE L'UTILISATEUR/, "Ton profil"],
  [/^SES PRÉFÉRENCES/, "Tes préférences"],
  [/^CE QUE TU AS RETENU|^CE QU'IL T'A DEMANDÉ DE RETENIR/, "Souvenirs"],
  [/^(SES RÉUNIONS \(|NOTES? DE (LA )?RÉUNION|PASSAGES DE SES RÉUNIONS)/, "Réunions"],
  [/^CONVERSATIONS PASSÉES QUE|^SOUVENIRS ARCHIVÉS/, "Conversations passées"],
  [/^SON AGENDA/, "Agenda"],
  [/^DATE ET HEURE/, "Date et heure"],
  [/^FENÊTRE MONTRÉE|^L'utilisateur te montre son écran/, "Fenêtre montrée"],
  [/^TU PORTES LA CASQUETTE/, "Casquette"],
  [/^SAVOIR-FAIRE QUE TU AS OUVERTS/, "Savoir-faire lu"],
  [/^SES SAVOIR-FAIRE \(/, "Savoir-faire connus"],
  [/^(TA PERSONNALITÉ|TON NOM)/, "Agent"],
  [/^RÉSULTATS? D|^RÉPONSE DE L'AGENT|^DÉTAIL DES OUTILS/, "Résultats lus"],
];
const HEAD = /^[A-ZÀ-Þ][A-ZÀ-Þ'’]{2,}[ ,:(]/;

// A prompt cut at its headings, never inside outside data (<<<X>>> … <<<FIN>>>), which may hold capital letters too.
function cut(text, other) {
  const out = [];
  let open = false, cur = null;
  for (const block of String(text || "").split(/\n\n/)) {
    const t = block.trimStart();
    const kind = open ? null : KINDS.find(([re]) => re.test(t));
    if (!open && (kind || HEAD.test(t) || !cur)) { cur = { name: kind ? kind[1] : other, text: "" }; out.push(cur); }
    cur.text += (cur.text ? "\n\n" : "") + block;
    for (const m of block.matchAll(/<<<(FIN)?[A-Z_]*>>>/g)) open = !m[1];
  }
  return out;
}

// secrets: every saved key; a value found in a text is masked
function record({ system, context, history, model: label, secrets = [] }) {
  const masks = secrets.filter((s) => typeof s === "string" && s.length >= 8);
  const hide = (t) => masks.reduce((x, s) => x.split(s).join("•••"), t);
  const merged = new Map();
  const add = (name, text) => { if (String(text || "").trim()) merged.set(name, merged.has(name) ? merged.get(name) + "\n\n" + text.trim() : text.trim()); };
  const last = history.length - 1;
  add("Ta question", history[last] && history[last].text);
  for (const s of cut(context, "Autres informations du moment")) add(s.name, s.text);
  const parts = cut(system, "Consignes de Jarvis");
  for (const s of parts) if (s.name !== "Consignes de Jarvis") add(s.name, s.text);
  add("Conversation en cours", history.slice(0, last).map((m) => (m.role === "assistant" ? "Jarvis : " : "Toi : ") + m.text).join("\n\n"));
  for (const s of parts) if (s.name === "Consignes de Jarvis") add(s.name, s.text);
  const files = history.reduce((n, m) => n + (m.files ? m.files.length : m.image ? 1 : 0), 0);
  const sections = [...merged].map(([name, text]) => ({ name, size: text.length, text: hide(text) }));
  const id = Math.random().toString(36).slice(2, 12);
  sent.push({ id, at: new Date().toISOString(), model: label, files, size: sections.reduce((n, s) => n + s.size, 0), sections });
  sent = sent.slice(-SENT_MAX);
  return id;
}
const read = (id) => sent.find((s) => s.id === id) || null;

module.exports = { run, step, model, stream, record, read, _test: { cut } };
