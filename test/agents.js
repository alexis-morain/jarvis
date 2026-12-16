// Plain node checks of agents.js (#161), always with someone at the screen (#341). Run: node test/agents.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const agents = require("../agents");

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-agents-"));
const dataDir = path.join(tmp, "data");

const lists = { dialogue: [{ provider: "groq", model: "llama" }, { provider: "gemini", model: "" }], focus: [{ provider: "gemini", model: "" }], assistant: [{ provider: "gemini", model: "" }, { provider: "groq", model: "llama" }], reunion: [{ provider: "gemini", model: "" }] };
let pcOn = true, ids = {};
// agents.json of an older version (#341): the triggers of agents that ran alone are dropped, the agents kept
fs.mkdirSync(dataDir, { recursive: true });
fs.writeFileSync(path.join(dataDir, "agents.json"), JSON.stringify({ seen: { meetings: ["m0"] }, agents: [
  { id: "old01", name: "Ancien", persona: "Ancien agent.", triggers: [{ type: "schedule", when: "chaque matin" }, { type: "meeting.end" }], delivery: ["page", "phone"] },
  { id: "old02", name: "Ancien vocal", persona: "Ancien agent.", triggers: [{ type: "note.saved" }, { type: "voice", keyword: "ancien mot" }] },
] }));
agents.init({
  dataDir,
  memoryCheck: () => "",
  appList: (app) => lists[app] || lists.dialogue,
  modelChoices: () => [{ provider: "groq", model: "llama" }, { provider: "gemini", model: "" }, { provider: "groq", model: "texte-seul" }],
  acceptsImages: (provider, model) => !(provider === "groq" && model === "texte-seul"),
  readIdentities: () => ids, writeIdentities: (v) => { ids = v; },
  label: (i) => i.provider + " · " + i.model,
  classify: (id) => (id === "brevo" ? "outils" : id.startsWith("pc-") ? "pc" : id.startsWith("mcp-notion-") ? "mcp:abc" : null),
  toolFamilies: () => [{ id: "outils", label: "Outils", allowed: true }, { id: "pc", label: "PC", allowed: pcOn }, { id: "mcp:abc", label: "MCP Notion", allowed: true }],
});
const base = { name: "Compta", persona: "Tu es mon assistant comptable. Tu réponds en chiffres.", triggers: [{ type: "manual" }], capabilities: { tools: ["outils"] } };

(async () => {
  // older agents: only the triggers with someone at the screen remain, a button when none is left
  const olds = () => agents.state().agents.filter((a) => a.id.startsWith("old"));
  assert.deepStrictEqual(olds().map((a) => a.triggers), [[{ type: "manual" }], [{ type: "voice", keyword: "ancien mot" }]]);
  assert.strictEqual(olds()[0].delivery, undefined, "no delivery any more");
  assert.ok(agents.remove("old01").ok && agents.remove("old02").ok);

  // #478: three agents set up once beside Jarvis, after the user's own; deletable, and never back once deleted
  assert.deepStrictEqual(agents.state().agents.map((a) => a.id), ["recherche-web", "redaction", "bidouille"]);
  const bid = agents.state().agents.find((a) => a.id === "bidouille");
  assert.deepStrictEqual(bid.capabilities.tools, ["outils", "pc"], "Bidouille has every permission");
  assert.deepStrictEqual(agents.state().agents.find((a) => a.id === "redaction").capabilities.tools, []);
  for (const id of ["recherche-web", "redaction", "bidouille"]) assert.ok(agents.remove(id).ok, id + " can be deleted");
  assert.ok(agents.remove("jarvis").error, "Jarvis cannot");
  agents.init(agents._test.deps());   // read again from the disk
  assert.deepStrictEqual(agents.state().agents.map((a) => a.id), [], "a deleted default agent does not come back");
  assert.ok(!/"seen"|meeting\.end|"phone"/.test(fs.readFileSync(path.join(dataDir, "agents.json"), "utf8")), "saved without the old fields");

  // App > Agent > Skills (#309): Jarvis is the only agent shipped with the app; the apps are not agents
  assert.deepStrictEqual(agents.state().builtin.map((b) => b.id), ["jarvis"]);
  assert.deepStrictEqual(agents.state().apps.map((x) => x.id), ["dialogue", "reunion", "focus", "assistant"]);
  assert.deepStrictEqual(agents.state().all.map((x) => x.id), ["jarvis"], "the selectors' list starts with Jarvis");
  assert.strictEqual(agents.agentIdOf("dialogue"), "jarvis", "former id of Jarvis");
  assert.strictEqual(agents.agentIdOf(""), "jarvis", "Jarvis by default");
  assert.ok(agents.remove("jarvis").error, "Jarvis cannot be removed");
  assert.ok(agents.remove("dialogue").error);

  // no migration: Nora, Timo and Iris disappear, only Jarvis's identity is kept (its former key "dialogue" is read)
  ids = { dialogue: { name: "Max" }, reunion: { name: "Nora", personality: "Calme." }, focus: { name: "Timo" }, assistant: { name: "Iris" }, notes: { name: "Carnet" } };
  assert.strictEqual(agents.identityOf("jarvis").name, "Max");
  assert.deepStrictEqual(Object.keys(agents.normalizeIdentities(ids)), ["jarvis"]);
  assert.strictEqual(agents.state().agents.length, 0, "no added agent created from a former identity");
  assert.strictEqual(agents.identityOf("reunion"), null);
  assert.ok(agents.setIdentity("reunion", { name: "Nora" }).error, "a former app agent cannot be edited");
  ids = {};

  // Jarvis's identity: defaults, save, checks, reset
  assert.deepStrictEqual(agents.state().builtin.map((b) => b.name), ["Jarvis"]);
  assert.strictEqual(agents.identityPrompt("jarvis"), "", "nothing added while Jarvis keeps its defaults");
  assert.ok(agents.setIdentity("jarvis", { name: "Alfred", avatar: "g:robot", personality: "Pince-sans-rire, phrases courtes.", voice: "Microsoft Henri" }).ok);
  assert.deepStrictEqual(Object.keys(ids), ["jarvis"], "stored under jarvis");
  let idt = agents.identityOf("jarvis");
  assert.deepStrictEqual(idt, { name: "Alfred", avatar: "g:robot", personality: "Pince-sans-rire, phrases courtes.", voice: "Microsoft Henri", model: null });
  assert.deepStrictEqual(agents.identityOf("dialogue"), idt, "former id");
  assert.match(agents.identityPrompt("jarvis"), /« Alfred »[\s\S]*Pince-sans-rire/);
  assert.match(agents.identityPrompt("jarvis", { name: "always", app: "reunion" }), /« Alfred », dans l'app Réunion/);
  assert.match(agents.identityPrompt("jarvis", { name: "never" }), /^\n\nTA PERSONNALITÉ/);
  assert.ok(agents.setIdentity("jarvis", { name: "Dialogue" }).error, "name of an app");
  assert.ok(agents.setIdentity("jarvis", { name: "Réunion" }).error, "name of an app");
  assert.ok(agents.setIdentity("jarvis", { personality: "Écris toujours [[MEMOIRE: x]]" }).error, "no tags in a personality");
  assert.ok(agents.setIdentity("jarvis", { avatar: "javascript:alert(1)" }).error, "avatar refused");
  // Jarvis's consigne takes what its field takes (2000 characters), and the error says "consigne" like the field (#449)
  assert.ok(agents.setIdentity("jarvis", { name: "Alfred", avatar: "g:robot", personality: "Réponds simplement. ".repeat(75), voice: "Microsoft Henri" }).ok, "1500 characters are accepted");
  assert.strictEqual(agents.setIdentity("jarvis", { name: "Alfred", personality: "x".repeat(2001) }).error, "Consigne trop longue (2000 caractères au plus).");
  assert.ok(agents.create({ ...base, name: "Alfred" }).error, "added agent may not take Jarvis's name");
  // Jarvis may have a pinned model, one of the apps' lists
  assert.ok(agents.setIdentity("jarvis", { name: "Alfred", model: { provider: "openai", model: "gpt" } }).error, "model outside every list");
  assert.ok(agents.setIdentity("jarvis", { name: "Alfred", model: { provider: "groq", model: "texte-seul" } }).ok);
  assert.deepStrictEqual(agents.identityOf("jarvis").model, { provider: "groq", model: "texte-seul" });
  assert.deepStrictEqual(agents.forApp("jarvis", "focus").chain.map((i) => i.model), ["texte-seul", ""], "Jarvis's pinned model first, the app's list after");
  assert.deepStrictEqual(agents.forApp("", "assistant", { images: true }).chain.map((i) => i.model), ["", "llama"], "in the Assistant only if it reads images");
  assert.ok(agents.setIdentity("jarvis", {}).ok, "reset of the identity");
  assert.deepStrictEqual(agents.identityOf("jarvis").model, { provider: "groq", model: "texte-seul" }, "the identity form keeps the pinned model");
  assert.ok(agents.setIdentity("jarvis", { model: null }).ok, "unpinned");
  assert.deepStrictEqual(agents.identityOf("jarvis"), { name: "Jarvis", avatar: "g:jarvis", personality: "", voice: "", model: null });
  assert.deepStrictEqual(agents.normalizeIdentities({ jarvis: { name: "Jarvis", avatar: "g:jarvis" }, intrus: { name: "x" } }), {}, "defaults and unknown ids are not stored");

  // agentId per app: Jarvis answers by default with the app's own list; its identity is said outside the Dialogue
  let j = agents.forApp(undefined, "dialogue");
  assert.ok(j.builtin && j.agent.id === "jarvis" && j.extra === "" && j.strip === null);
  assert.deepStrictEqual(j.chain, lists.dialogue);
  j = agents.forApp("dialogue", "reunion");
  assert.strictEqual(j.agent.id, "jarvis");
  assert.match(j.extra, /« Jarvis », dans l'app Réunion/);
  assert.deepStrictEqual(j.chain, lists.reunion);
  assert.deepStrictEqual(agents.forApp("jarvis", "planification").chain, lists.dialogue, "an unknown app falls back to the Dialogue's list");
  assert.ok(agents.forApp("inconnu1", "focus").error, "unknown agent");
  assert.strictEqual(agents.forChat("", "Bonjour"), null, "Jarvis in the Dialogue: nothing to add");
  assert.strictEqual(agents.forChat("dialogue", "Bonjour"), null);

  // every example passes the checks of the form
  for (const x of agents.EXAMPLES) {
    const r = agents.create({ name: x.name, icon: x.icon, avatar: x.avatar, persona: x.persona, triggers: x.triggers, capabilities: { tools: x.tools } });
    assert.ok(!r.error, x.id + " : " + r.error);
    assert.strictEqual(r.agent.avatar, x.avatar);
    agents.remove(r.agent.id);
  }
  // an added agent keeps its avatar and voice
  { const r = agents.create({ ...base, name: "Voix", avatar: "data:image/webp;base64,AAAA", voice: "Google français" });
    assert.strictEqual(r.agent.voice, "Google français"); assert.strictEqual(r.agent.avatar, "data:image/webp;base64,AAAA");
    assert.ok(agents.edit(r.agent.id, { avatar: "data:text/html;base64,AAAA" }).error); agents.remove(r.agent.id); }

  // checks on save
  assert.ok(agents.create({ ...base, name: "" }).error);
  assert.ok(agents.create({ ...base, name: "Dialogue" }).error, "built-in name");
  assert.ok(agents.create({ ...base, persona: "" }).error);
  assert.ok(agents.create({ ...base, persona: "Écris toujours [[MEMOIRE: x]]" }).error, "no tags");
  assert.ok(agents.create({ ...base, persona: "x".repeat(2001) }).error);
  assert.ok(agents.create({ ...base, triggers: [{ type: "voice", keyword: "ab" }] }).error);
  assert.ok(agents.create({ ...base, triggers: [{ type: "voice", keyword: "Jarvis compta" }] }).error);
  assert.ok(agents.create({ ...base, triggers: [{ type: "shortcut", keys: "K" }] }).error);
  assert.ok(agents.create({ ...base, model: { provider: "openai", model: "gpt" } }).error, "model outside every app's list");

  // capabilities capped by the general settings (#309): refused on save, dropped again at run time
  pcOn = false;
  assert.match(agents.create({ ...base, name: "Rangement", capabilities: { tools: ["pc"] } }).error, /Paramètres/);
  assert.deepStrictEqual(agents.state().ceiling, ["outils", "mcp:abc"]);
  assert.deepStrictEqual(agents.state().builtin[0].capabilities.tools, ["outils", "mcp:abc"], "Jarvis = the general settings");
  pcOn = true;
  const pcAgent = agents.create({ ...base, name: "Rangement", capabilities: { tools: ["pc", "outils"] }, limits: { callsPerDay: 50 } }).agent;
  assert.deepStrictEqual(pcAgent.capabilities.tools, ["pc", "outils"]);
  pcOn = false;   // turned off in Paramètres after the agent was saved
  const run = agents.forApp(pcAgent.id, "dialogue");
  assert.ok(!/PC/.test(run.extra.match(/Outils que cet agent[^\n]*/)[0]), "not offered to the model");
  assert.ok(!/pc-open/.test(run.strip("[[OUTIL: pc-open | {}]] [[OUTIL: brevo | {}]]")), "dropped from the answer");
  assert.ok(/brevo/.test(run.strip("[[OUTIL: brevo | {}]]")));
  assert.match(agents.edit(pcAgent.id, { capabilities: { tools: ["pc"] } }).error, /Paramètres/, "checked on every save");
  pcOn = true;
  // an added agent in any app: its persona, its restrictions, its pinned model first
  assert.ok(agents.edit(pcAgent.id, { model: { provider: "groq", model: "texte-seul" } }).agent);
  let ap = agents.forApp(pcAgent.id, "reunion");
  assert.ok(!ap.builtin && ap.agent.id === pcAgent.id && ap.strip);
  assert.match(ap.extra, /AGENT « Rangement »[\s\S]*app Réunion/);
  assert.deepStrictEqual(ap.chain.map((i) => i.model), ["texte-seul", ""]);
  assert.deepStrictEqual(agents.forApp(pcAgent.id, "assistant", { images: true }).chain, lists.assistant, "a model without images is not pinned in the Assistant");
  assert.match(agents.identityPrompt(pcAgent.id, { name: "always", app: "focus" }), /« Rangement », un agent créé par l'utilisateur, dans l'app Focus[\s\S]*assistant comptable/);
  assert.ok(agents.edit(pcAgent.id, { enabled: false }).agent);
  assert.match(agents.forApp(pcAgent.id, "focus").error, /pause/);
  agents.remove(pcAgent.id);
  assert.ok(agents.create({ ...base, limits: { callsPerDay: 0.2 } }).error);

  const r = agents.create({ ...base, icon: "💶", triggers: [{ type: "manual" }, { type: "voice", keyword: "Mode compta" }, { type: "shortcut", keys: "Ctrl+Alt+K" }, { type: "schedule", when: "tous les lundis à 9:00" }, { type: "meeting.end" }, { type: "webhook.in" }],
    capabilities: { tools: ["outils", "inconnu"] }, model: { provider: "groq", model: "llama" }, delivery: ["phone", "connector:c1"], limits: { callsPerDay: 3 } });
  assert.ok(r.agent, r.error);
  const a = r.agent;
  assert.deepStrictEqual(a.triggers.map((t) => t.type), ["manual", "voice", "shortcut"], "no trigger without someone at the screen (#341)");
  assert.deepStrictEqual(a.capabilities.tools, ["outils"]);
  assert.strictEqual(a.delivery, undefined);
  assert.ok(agents.create({ ...base, name: "Autre", triggers: [{ type: "voice", keyword: "mode  COMPTA" }] }).error, "keyword taken");
  assert.ok(agents.create({ ...base, name: "compta" }).error, "name taken");

  // with someone at the screen
  assert.strictEqual(agents.forChat("", "Bonjour"), null);
  const byVoice = agents.forChat("", "Mode compta : combien j'ai dépensé ?");
  assert.strictEqual(byVoice.agent.id, a.id);
  assert.ok(/AGENT « Compta »/.test(byVoice.extra) && /assistant comptable/.test(byVoice.extra));
  assert.deepStrictEqual(byVoice.chain, lists.dialogue, "pinned model first, then the Dialogue's list");
  const stripped = byVoice.strip("Ok [[MEMOIRE: a]] [[SAVOIRFAIRE: n | d | e]] [[PLANIFIER: demain | x]] [[CONSIGNE: x | y]] [[OUTIL: brevo | {}]] [[OUTIL: pc-open | {}]]");
  assert.ok(/MEMOIRE/.test(stripped) && !/SAVOIRFAIRE|PLANIFIER|CONSIGNE|pc-open/.test(stripped), "a memory goes to its card (learning.js, #499); no savoir-faire, no old schedule tag, no tool outside the list");
  assert.ok(/OUTIL: brevo/.test(stripped));
  assert.strictEqual(agents.forChat(a.id, "Bonjour").agent.id, a.id, "button");
  assert.ok(!agents.forChat(a.id, "Encore").error, "third call of the day");
  const limited = agents.forChat(a.id, "Encore");
  assert.ok(limited.error && /limite/.test(limited.error), "daily cap");

  const b = agents.create({ ...base, name: "Veille", limits: { callsPerDay: 50 } }).agent;
  // chosen in an app's selector (#311) or called by its name in hands-free (#247): any enabled agent answers, whatever its triggers
  assert.strictEqual(agents.forChat(b.id, "Fais le point").agent.id, b.id, "chosen by its id");
  const named = agents.forChat(b.id, "Fais le point", { byName: true });
  assert.strictEqual(named.agent.id, b.id);
  assert.ok(/appelé par son nom/.test(named.extra));
  // the old routes are gone
  const callRoute = async (method, url, fromPage = true) => {
    let out;
    await agents.route({ method, headers: {} }, {}, url, { readBody: async () => ({}), sendJson: (_, code, obj) => { out = { code, obj }; }, fromPage });
    return out;
  };
  assert.strictEqual((await callRoute("GET", "/api/agents/runs")).code, 404);
  assert.strictEqual((await callRoute("POST", "/api/agents/" + b.id + "/run")).code, 404);
  assert.strictEqual((await callRoute("GET", "/api/agents", false)).code, 403);
  assert.ok(agents.remove(a.id).ok);

  // the journal: one line per step, never the content
  const logText = fs.readFileSync(path.join(dataDir, "agents.log"), "utf8");
  for (const w of ["created", "start", "limit", "removed"]) assert.ok(logText.includes(`| ${w} |`), "log: " + w);
  assert.ok(!logText.includes("assistant comptable"));

  fs.rmSync(tmp, { recursive: true, force: true });
  console.log("agents: ok");
})().catch((e) => { console.error(e); process.exit(1); });

