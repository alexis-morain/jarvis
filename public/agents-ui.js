// Agents (#161): the bar of the Dialogue (active agent, agents with a button, ways to the agents and the connectors),
// the agents' page (an agent runs a project: its form, its sessions, the examples to start from) and the in-page shortcuts. The server (agents.js) keeps, checks and runs everything;
// the chosen agent goes with each chat request as agentId (app.js).
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const memo = (t) => (typeof addMsg === "function" ? addMsg("memo", t) : null);
  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // the user's own words
  const btn = (cls, text, title) => { const b = el("button", cls, text); b.type = "button"; if (title) b.title = title; return b; };

  let data = { agents: [], builtin: [], families: [], models: [] };
  let active = null;      // { id, name, icon }
  let editing = null;     // agent being edited, or {} for a new one
  let editingBuiltin = false;

  async function load() {
    const d = await api("GET", "/api/agents");
    if (!d.error) apply(d);
  }
  // identity.js keeps the one copy of the agents; this file redraws when it changes
  function apply(d) {
    if (!d || !d.agents) return;
    if (window.Identity) window.Identity.set(d); else onData(d);
  }
  if (window.Identity) window.Identity.onChange(onData);
  function onData(d) {
    data = d;
    if (active && !data.agents.some((a) => a.id === active.id && a.enabled)) active = null;
    renderBar();
  }

  // ---- Dialogue ----
  window.activeAgentId = () => (active ? active.id : "");
  window.onAgentReply = (a) => { if (!active || active.id !== a.id) memo(T("Agent") + " : " + (a.icon ? a.icon + " " : "") + a.name); };
  const face = (a, size) => (window.Identity ? window.Identity.avatarEl(a, size) : el("span", "", a.icon || ""));
  function activate(a) {
    active = a && (!active || active.id !== a.id) ? { id: a.id, name: a.name, icon: a.icon, avatar: a.avatar } : null;
    renderBar();
    if (active) memo(T("Agent activé") + " : " + active.name);
  }
  function renderBar() {
    const chips = $("agents-chips"), act = $("agents-active");
    if (!chips || !act) return;
    chips.innerHTML = "";
    for (const a of data.agents) {
      if (!a.enabled || !a.triggers.some((t) => t.type === "manual") || (active && active.id === a.id)) continue;
      const b = btn("chip agent-chip", "", T("Parler à cet agent"));
      b.append(face(a, 20), own("span", "", a.name));
      b.addEventListener("click", () => activate(a));
      chips.append(b);
    }
    act.hidden = !active;
    act.innerHTML = "";
    if (active) {
      act.append(el("span", "", "Agent"), " ", face(active, 20), " ", own("strong", "", active.name));
      const x = btn("link-btn", "✕", T("Revenir au Dialogue habituel"));
      x.setAttribute("aria-label", T("Revenir au Dialogue habituel"));
      x.addEventListener("click", () => activate(null));
      act.append(" ", x);
    }
  }
  if ($("agents-connectors")) $("agents-connectors").addEventListener("click", () => { if (window.openSetup) window.openSetup("", "connecteurs"); });

  // shortcuts of the agents, while Nemos's window is in front (Nemos.exe's global shortcuts are not concerned)
  const comboOf = (e) => {
    const k = e.key.length === 1 ? e.key.toUpperCase() : /^F([1-9]|1[0-2])$/.test(e.key) ? e.key : "";
    if (!k || !/^[A-Z0-9]$|^F/.test(k)) return "";
    const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Meta"].filter(Boolean);
    return mods.length ? mods.join("+") + "+" + k : "";
  };
  document.addEventListener("keydown", (e) => {
    if (e.target && e.target.id === "ag-keys") return;
    const c = comboOf(e);
    if (!c) return;
    const a = data.agents.find((x) => x.enabled && x.triggers.some((t) => t.type === "shortcut" && t.keys === c));
    if (!a) return;
    e.preventDefault();
    if (window.showView) window.showView("dialog");
    if (!active || active.id !== a.id) activate(a);
    const input = $("text-input");
    if (input) input.focus();
  });

  // ---- the page ----
  let from = "notes";   // the page the user came from: "← Retour" goes back there
  function show() { const v = document.documentElement.dataset.view; if (v !== "agents") from = v; window.showView("agents"); }
  function leave() { editing = null; window.showView(from); }
  window.activateAgent = (id) => { const a = data.agents.find((x) => x.id === id); if (a && (!active || active.id !== a.id)) activate(a); };
  window.openAgentForm = (id) => { const a = data.agents.find((x) => x.id === id) || data.builtin.find((x) => x.id === id); if (a) { show(); showForm(a); } };
  window.openAgentExamples = () => { show(); showExamples(); };

  // ---- the page: start from an example or a blank page ----

  function showExamples() {
    editing = null;
    $("agents-form").hidden = true;
    $("agents-examples-view").hidden = false;
    document.querySelector("#agents-examples-view [data-agents-back]").focus({ preventScroll: true });
    const grid = $("agents-examples");
    grid.innerHTML = "";
    for (const x of data.examples || []) {
      const b = btn("ex-card", "");
      b.append(face(x, 36));
      const t = el("span", "ex-text");
      t.append(el("b", "", x.name), el("span", "muted small", x.about));
      b.append(t);
      const fromExample = (name) => showForm({ name, icon: x.icon, avatar: x.avatar, persona: x.persona, triggers: x.triggers, capabilities: { tools: x.tools || [] },
        limits: { callsPerDay: 20 }, model: null });
      b.addEventListener("click", () => fromExample(x.name));
      // Remix: same prefilled form, but the name is already distinct so it can't clash with the example's agent
      const remix = btn("btn-ghost small", T("Remix"));
      remix.addEventListener("click", () => fromExample(x.name + " " + T("(remix)")));
      const item = el("div", "ex-item");
      remix.classList.add("ex-remix");
      item.append(b, remix);
      grid.append(item);
    }
  }
  const importMsg = $("agents-import-msg");
  const importFiles = $("agents-claude-files");
  $("agents-import-claude").addEventListener("click", () => { importMsg.textContent = ""; importFiles.click(); });
  // the same header reader as the skills import and the server (public/frontmatter.js, #446): a description on several lines is read whole
  const frontmatter = (text) => window.Frontmatter.parse(text);
  const projectDocs = (p) => {
    const docs = p.documents || p.knowledgeDocuments || p.knowledge || [];
    return (Array.isArray(docs) ? docs : Object.values(docs || {})).map((d, i) => typeof d === "string"
      ? { name: `Document ${i + 1}`, text: d }
      : { name: String(d.name || d.title || `Document ${i + 1}`), text: String(d.content || d.text || d.body || "") }).filter((d) => d.text.trim());
  };
  async function createImportedAgent(name, persona, docs = []) {
    const known = new Set(data.agents.map((a) => a.id));
    const result = await api("POST", "/api/agents", {
      name, persona, triggers: [{ type: "manual" }], capabilities: { tools: [] },
      limits: { callsPerDay: 20 }, model: null,
    });
    if (result.error) throw new Error(result.error);
    apply(result);
    const agent = (result.agents || []).find((a) => !known.has(a.id) && a.name === name);
    if (!agent) throw new Error(T("Impossible de joindre le moteur de Nemos."));
    // Casquettes carry project knowledge while keeping each stored instruction within its size limit.
    const chunks = docs.flatMap((d) => {
      const full = `${d.name}\n\n${d.text}`;
      const out = [];
      for (let i = 0; i < full.length; i += 3500) out.push(full.slice(i, i + 3500));
      return out;
    });
    for (let i = 0; i < chunks.length; i++) {
      const r = await api("POST", "/api/casquettes", {
        name: (name + " · doc " + (i + 1)).slice(0, 40), about: "Document de connaissance importé depuis Claude.",
        consigne: chunks[i], agents: [agent.id], model: null,
      });
      if (r.error) throw new Error(r.error);
    }
  }
  async function importClaude(files) {
    if (!files.length) return;
    importMsg.textContent = T("Import en cours…");
    let imported = 0, failed = [];
    for (const file of files) {
      try {
        const content = await file.text();
        if (file.name.toLowerCase().endsWith(".md")) {
          const parsed = frontmatter(content), name = parsed.meta.name || file.name.replace(/\.md$/i, "");
          const persona = [parsed.meta.description, parsed.body].filter(Boolean).join("\n\n");
          if (!persona.trim()) throw new Error(T("Impossible de lire le fichier."));
          await createImportedAgent(name, persona, []);
          imported++;
          continue;
        }
        const json = JSON.parse(content), projects = Array.isArray(json) ? json : (json.projects || (json.data && json.data.projects));
        if (!Array.isArray(projects)) throw new Error(T("Impossible de lire le fichier."));
        for (const p of projects) {
          const name = String(p.name || p.title || "").trim();
          const persona = [p.description, p.instructions || p.prompt].filter(Boolean).join("\n\n").trim();
          if (!name || !persona) { failed.push(`${name || file.name} : ${T("Impossible de lire le fichier.")}`); continue; }
          await createImportedAgent(name, persona, projectDocs(p));
          imported++;
        }
      } catch (e) { failed.push(`${file.name} : ${e.message}`); }
    }
    importMsg.textContent = [imported ? T("Import terminé.") + " " + imported : "", ...failed].filter(Boolean).join(" · ") || T("Aucun agent importé.");
    importFiles.value = "";
    load();
  }
  importFiles.addEventListener("change", () => importClaude([...importFiles.files || []]));
  // Claude Code agents found on this computer (#353): a list to tick, then the same import as the .md files
  const found = $("agents-claude-found");
  $("agents-claude-scan").addEventListener("click", async () => {
    importMsg.textContent = T("Recherche en cours…");
    const r = await api("GET", "/api/agents/claude-local");
    found.innerHTML = "";
    found.hidden = true;
    if (r.error) { importMsg.textContent = T(r.error); return; }
    const list = r.agents || [];
    if (!list.length) { importMsg.textContent = T("Aucun agent Claude Code trouvé sur cet ordinateur."); return; }
    importMsg.textContent = "";
    const known = new Set(data.agents.map((a) => a.name.toLowerCase()));
    const boxes = list.map((x) => {
      const row = el("label", "claude-found-item");
      const cb = el("input");
      cb.type = "checkbox";
      cb.checked = !known.has(x.name.toLowerCase());
      const txt = el("span");
      const name = el("strong", "", x.name);
      name.setAttribute("data-noi18n", "");   // names and descriptions are the user's own
      const meta = el("span", "muted small", (x.scope ? x.scope + " · " : "") + x.file);
      meta.setAttribute("data-noi18n", "");
      txt.append(name, meta);
      if (x.description) { const d = el("span", "muted small", x.description); d.setAttribute("data-noi18n", ""); txt.append(d); }
      if (known.has(x.name.toLowerCase())) txt.append(el("span", "muted small", T("Déjà dans Nemos")));
      row.append(cb, txt);
      found.append(row);
      return { cb, x };
    });
    const go = btn("btn-primary small", T("Importer la sélection"));
    go.addEventListener("click", async () => {
      const picked = boxes.filter((b) => b.cb.checked).map((b) => b.x);
      if (!picked.length) return;
      go.disabled = true;
      importMsg.textContent = T("Import en cours…");
      let imported = 0;
      const failed = [];
      for (const x of picked) {
        try { await createImportedAgent(x.name, x.persona, []); imported++; } catch (e) { failed.push(`${x.name} : ${e.message}`); }
      }
      importMsg.textContent = [imported ? T("Import terminé.") + " " + imported : "", ...failed].filter(Boolean).join(" · ") || T("Aucun agent importé.");
      found.hidden = true;
      load();
    });
    found.append(go);
    found.hidden = false;
  });
  $("agents-blank").addEventListener("click", () => showForm(null));

  // ---- the page: an agent ----

  const trigBox = (type) => document.querySelector('#agents-form [data-trig="' + type + '"]');
  function syncSubs() {
    for (const sub of document.querySelectorAll("#agents-form .ag-sub")) sub.hidden = !trigBox(sub.dataset.for).checked;
  }
  let avatarPick = null, voicePick = null;
  // short or common names are hard to call by voice (#247): said while typing, never refused
  function nameHint() {
    const h = $("ag-name-hint"), t = window.WakeWords && $("ag-name").value.trim() ? window.WakeWords.issueText($("ag-name").value) : "";
    h.textContent = T(t);
    h.hidden = !t;
  }
  $("ag-name").addEventListener("input", nameHint);
  // characters left in the consigne, amber near the limit
  function personaCount() {
    const t = $("ag-persona"), max = +t.maxLength || 2000, n = t.value.length;
    $("ag-persona-count").textContent = n + " / " + max;
    $("ag-persona-count").classList.toggle("ag-count-full", n > max * 0.9);
  }
  $("ag-persona").addEventListener("input", personaCount);
  function showForm(a) {
    editing = a || {};
    editingBuiltin = !!(a && a.id === "nemos");
    $("agents-examples-view").hidden = true;
    $("agents-form").hidden = false;
    $("agents").scrollTop = 0;
    $("ag-msg").textContent = "";
    // only a saved agent has sessions, can start one, be paused or removed
    const saved = !!(a && a.id);
    $("ag-start").hidden = !saved;
    $("ag-sessions-card").hidden = !saved;
    $("ag-danger").hidden = !saved || editingBuiltin;
    $("agent-folder").hidden = editingBuiltin;
    $("ag-pause").textContent = a && a.enabled === false ? "Reprendre cet agent" : "Mettre en pause";
    $("ag-face").replaceChildren(face(a || {}, 48));
    folder = (a && a.folder) || "";
    renderFolder();
    if (saved) renderSessions(a.id);
    // Nemos has an avatar, not an icon: hide that field only, its name stays editable (#451)
    $("ag-icon").hidden = editingBuiltin;
    $("agent-triggers").hidden = editingBuiltin;
    $("agent-limits").hidden = editingBuiltin;
    $("ag-icon").value = (a && a.icon) || "";
    $("ag-name").value = (a && a.name) || "";
    nameHint();
    $("ag-persona").value = (a && (a.personality || a.persona)) || "";
    personaCount();
    if (window.Identity) {
      avatarPick = window.Identity.avatarPicker((a && a.avatar) || "", a || {});
      voicePick = window.Identity.voicePicker((a && a.voice) || "", () => $("ag-name").value);
      $("ag-avatar").replaceChildren(avatarPick.el);
      $("ag-voice").replaceChildren(voicePick.el);
    }
    const trig = (type) => (a && a.triggers || []).find((t) => t.type === type);
    for (const box of document.querySelectorAll("#agents-form [data-trig]")) box.checked = a ? !!trig(box.dataset.trig) : box.dataset.trig === "manual";
    $("ag-keyword").value = (trig("voice") || {}).keyword || "";
    $("ag-keys").value = (trig("shortcut") || {}).keys || "";
    syncSubs();
    const tools = $("ag-tools");
    tools.innerHTML = "";
    const allowed = new Set(a && a.capabilities ? a.capabilities.tools : []);
    for (const f of data.families) {
      const l = el("label", "check-row");
      const c = document.createElement("input");
      c.type = "checkbox"; c.value = f.id; c.checked = allowed.has(f.id);
      const ceiling = new Set(data.ceiling || []);
      if (editingBuiltin || !ceiling.has(f.id)) { c.disabled = true; l.classList.add("muted"); }
      l.append(c, " ", f.id.startsWith("mcp:") ? own("span", "", f.label) : el("span", "", f.label));
      // greyed: say why, so the user knows where to turn it on (#478)
      if (!editingBuiltin && !ceiling.has(f.id)) l.append(el("span", "muted small ag-tool-off", "désactivé dans les Réglages"));
      tools.append(l);
    }
    tools.append(el("p", "muted small", editingBuiltin ? "Nemos a les autorisations choisies dans les Réglages." : "Ses actions sur l'ordinateur suivent le mode choisi dans Réglages > Contrôle de l'ordinateur > Autorisations."));
    loadAgentSkills(a && a.id);
    const sel = $("ag-model");
    sel.innerHTML = "";
    sel.append(new Option(T("Ta liste de conversation (recommandé)"), ""));
    for (const m of data.models) { const o = new Option(window.AiSetup.optionText(m), m.provider + "|" + m.model); o.dataset.noi18n = ""; sel.append(o); }
    sel.value = a && a.model ? a.model.provider + "|" + (a.model.model || "") : "";
    if (sel.selectedIndex < 0) sel.value = "";
    $("ag-calls").value = (a && a.limits && a.limits.callsPerDay) || 20;
    if (!saved) $("ag-name").focus();
  }
  // ---- the project: its folder, its latest sessions, a new one ----
  let folder = "";
  const lastPart = (p) => p.replace(/[\\/]+$/, "").split(/[\\/]/).pop();
  function renderFolder() {
    const p = $("ag-folder");
    p.textContent = folder ? lastPart(folder) : T("Aucun dossier");
    p.title = folder;
    p.classList.toggle("muted", !folder);
    $("ag-folder-clear").hidden = !folder;
    const about = $("ag-about");
    about.replaceChildren();
    if (editingBuiltin) about.textContent = "Assistant personnel";
    else if (folder) about.append(el("span", "", "Dirige le projet du dossier"), " ", own("span", "", lastPart(folder)));
  }
  $("ag-folder-pick").addEventListener("click", async () => {
    const d = await api("POST", "/api/code/pick-folder", { start: folder });
    if (d.error) { $("ag-msg").textContent = d.error; return; }
    const dir = d.unsupported ? (window.prompt("Chemin du dossier sur cet ordinateur :", folder) || "").trim() : d.dir;
    if (dir) { folder = dir; renderFolder(); }
  });
  $("ag-folder-clear").addEventListener("click", () => { folder = ""; renderFolder(); });
  async function renderSessions(id) {
    const box = $("ag-sessions");
    box.replaceChildren();
    const found = window.agentSessions ? await window.agentSessions(id, 6) : [];
    if (!editing || editing.id !== id) return;
    for (const s of found) {
      const b = btn("ag-session", "");
      b.append(s.icon, own("span", "ag-session-title", s.title), own("span", "muted small", s.when));
      b.addEventListener("click", s.open);
      box.append(b);
    }
    if (!found.length) box.append(el("p", "muted small", "Aucune session pour l'instant."));
  }
  for (const b of document.querySelectorAll("#ag-start [data-start]")) b.addEventListener("click", () => window.startSession(b.dataset.start, editing.id));
  $("ag-pause").addEventListener("click", async () => {
    const r = await api("PUT", "/api/agents/" + editing.id, { enabled: editing.enabled === false });
    if (r.error) { $("ag-msg").textContent = r.error; return; }
    apply(r);
    showForm(data.agents.find((x) => x.id === editing.id));
  });
  $("ag-delete").addEventListener("click", async () => {
    if (!confirm(T("Supprimer cet agent ?") + " " + T("Ses sessions restent, rangées avec Nemos."))) return;
    const r = await api("DELETE", "/api/agents/" + editing.id);
    if (r.error) { $("ag-msg").textContent = r.error; return; }
    apply(r);
    leave();
  });
  let skillSnapshot = [];
  let skillAgentId = "";
  async function loadAgentSkills(agentId) {
    const root = $("ag-skills"); root.replaceChildren(); skillSnapshot = [];
    skillAgentId = agentId || "";
    if (!agentId) { root.append(el("p", "muted small", "Enregistre l'agent pour lui choisir des skills.")); return; }
    const r = await api("GET", "/api/casquettes");
    if (r.error) { root.textContent = r.error; return; }
    const wearers = ["nemos", ...data.agents.map(x => x.id)];
    skillSnapshot = r.items || [];
    for (const skill of skillSnapshot) {
      const label = el("label", "check-row"), cb = document.createElement("input");
      cb.type = "checkbox"; cb.value = skill.id;
      cb.checked = !skill.agents || !skill.agents.length || skill.agents.includes(agentId);
      label.append(cb, " ", own("span", "", (skill.icon ? skill.icon + " " : "") + skill.name)); root.append(label);
    }
    if (!skillSnapshot.length) root.append(el("p", "muted small", "Aucun skill pour l'instant : crée-en dans Réglages > Skills."));
    root.dataset.agentId = agentId; root.dataset.wearers = JSON.stringify(wearers);
  }
  for (const box of document.querySelectorAll("#agents-form [data-trig]")) box.addEventListener("change", syncSubs);
  $("ag-keys").addEventListener("keydown", (e) => {
    if (e.key === "Tab") return;
    e.preventDefault();
    if (e.key === "Backspace" || e.key === "Delete") { e.target.value = ""; return; }
    const c = comboOf(e);
    if (c) e.target.value = c;
  });
  for (const b of document.querySelectorAll("[data-agents-back]")) b.addEventListener("click", leave);
  $("agents-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const triggers = [];
    for (const box of document.querySelectorAll("#agents-form [data-trig]")) {
      if (!box.checked) continue;
      const t = { type: box.dataset.trig };
      if (t.type === "voice") t.keyword = $("ag-keyword").value;
      if (t.type === "shortcut") t.keys = $("ag-keys").value;
      triggers.push(t);
    }
    const [provider, model] = $("ag-model").value ? $("ag-model").value.split("|") : ["", ""];
    const body = editingBuiltin ? {
      name: $("ag-name").value, avatar: avatarPick ? avatarPick.value() : "", personality: $("ag-persona").value,
      voice: voicePick ? voicePick.value() : "", model: provider ? { provider, model } : null,
    } : {
      name: $("ag-name").value, icon: $("ag-icon").value, persona: $("ag-persona").value, triggers, folder,
      avatar: avatarPick ? avatarPick.value() : undefined, voice: voicePick ? voicePick.value() : undefined,
      capabilities: { tools: [...document.querySelectorAll("#ag-tools input:checked")].map((c) => c.value) },
      model: provider ? { provider, model } : null, limits: { callsPerDay: +$("ag-calls").value || 20 },
    };
    $("ag-save").disabled = true;
    const known = new Set(data.agents.map((x) => x.id));
    const r = editingBuiltin ? await api("PUT", "/api/agents/nemos/identity", body) : editing && editing.id ? await api("PUT", "/api/agents/" + editing.id, body) : await api("POST", "/api/agents", body);
    $("ag-save").disabled = false;
    if (r.error) { $("ag-msg").textContent = r.error; return; }
    if (skillAgentId) {
      const wearers = JSON.parse($("ag-skills").dataset.wearers || "[]");
      for (const skill of skillSnapshot) {
        const cb = [...$("ag-skills").querySelectorAll("input")].find(x => x.value === skill.id);
        if (!cb) continue;
        const old = !skill.agents || !skill.agents.length ? true : skill.agents.includes(skillAgentId);
        if (old === cb.checked) continue;
        const agents = skill.agents && skill.agents.length ? skill.agents.slice() : wearers.slice();
        if (cb.checked && !agents.includes(skillAgentId)) agents.push(skillAgentId);
        if (!cb.checked) { const i = agents.indexOf(skillAgentId); if (i >= 0) agents.splice(i, 1); }
        const saved = await api("PUT", "/api/casquettes/" + encodeURIComponent(skill.id), { ...skill, agents });
        if (saved.error) { $("ag-msg").textContent = saved.error; return; }
      }
    }
    const id = editingBuiltin ? "nemos" : (editing && editing.id) || ((r.agents || []).find((x) => !known.has(x.id)) || {}).id;
    apply(r);
    const saved = data.agents.find((x) => x.id === id) || data.builtin.find((x) => x.id === id);
    if (saved) showForm(saved);
    $("ag-save").textContent = "✓ Enregistré";
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => { $("ag-save").textContent = "Enregistrer"; }, 2000);
  });
  let savedTimer = 0;

  load();
})();
