// App Code (#344, #457): the view of the Code card. The left bar lists the sessions by folder; "+ Nouvelle" opens the
// arrival screen: one field, and the folder, harness, agent and model of the session to start. Then the discussion goes
// on here: the server runs the harness on each message (code-sessions.js) and reads the discussion back from its files.
// The permissions are the harness's own: "Ouvrir dans le terminal" resumes the same session there.
// The settings modal (the pencil of the home card) keeps the harnesses: name, launch command, and the
// arguments of its non-interactive mode.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // paths, names and commands stay as they are

  const STATE = { running: "En cours", waiting: "Attend ta réponse", done: "Terminée", error: "Erreur", idle: "Pas commencée" };
  const KIND = { read: "Lecture", search: "Recherche", edit: "Modification", run: "Commande", web: "Web", other: "Action" };
  const PICK = "+pick", MANAGE = "+manage", OTHER = "+other";   // menu entries that open something instead of being a value
  let state = { presets: [], harnesses: [], folders: [], sessions: [], lastHarness: "" };
  let chosen = "";        // session shown; "" = the arrival screen
  let folder = "";        // folder chosen on the arrival screen
  let harness = "";
  let model = "";
  let past = [];          // the discussion before the turn in progress
  let poll = 0, asking = 0;

  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      const d = await r.json();
      return d && d.error && !r.ok ? { failed: T(d.error) } : d;
    } catch (_) { return { failed: T("Impossible de joindre le moteur de Jarvis.") }; }
  }
  const harnessOf = (id) => state.harnesses.find((h) => h.id === id) || null;
  const sessionOf = (id) => state.sessions.find((s) => s.id === id) || null;
  const baseName = (p) => String(p || "").replace(/[\\/]+$/, "").split(/[\\/]/).pop() || p;
  function flash(id, text) { const p = $(id); p.hidden = !text; p.textContent = text || ""; }

  async function refresh() {
    const d = await api("GET", "/api/code");
    if (d.failed) {
      // say it instead of an empty list that looks like "no session yet" (#427)
      const box = $("code-sessions");
      box.innerHTML = "";
      const p = el("p", "code-load-error small");
      p.append(el("span", "", "Impossible de lire les discussions et les harnais de l'app Code."), " ", el("span", "", d.failed));
      box.append(p);
      return;
    }
    state = d;
    render();
    watch();
  }
  // a session answering in the background: its state in the bar follows
  let timer = 0;
  function watch() {
    clearTimeout(timer);
    if (!$("code").hidden && state.sessions.some((s) => s.state === "running")) timer = setTimeout(refresh, 3000);
  }

  function render() {
    if (chosen && !sessionOf(chosen)) chosen = "";
    renderSessions();
    $("code-start").hidden = !!chosen;
    $("code-detail").hidden = !chosen;
    if (chosen) renderHead(); else renderStart();
  }

  // ---- the left bar: the sessions, grouped by folder, the latest first ----
  function renderSessions() {
    const box = $("code-sessions");
    box.innerHTML = "";
    const groups = new Map();
    for (const s of [...state.sessions].sort((a, b) => b.updatedAt - a.updatedAt)) {
      const k = s.path.toLowerCase();
      if (!groups.has(k)) groups.set(k, []);
      groups.get(k).push(s);
    }
    for (const list of groups.values()) {
      const g = el("section", "code-group");
      const h = own("h3", "", baseName(list[0].path));
      h.title = list[0].path;
      g.append(h);
      for (const s of list) {
        const b = el("button", "code-session" + (s.id === chosen ? " on" : ""));
        b.type = "button";
        if (s.id === chosen) b.setAttribute("aria-current", "true");
        const sub = el("small", "code-session-sub");
        const hs = harnessOf(s.harnessId);
        sub.append(el("span", "code-dot " + s.state), own("span", "", hs ? hs.name : "—"), " · ", el("span", "", STATE[s.state] || STATE.idle));
        b.append(s.title ? own("strong", "", s.title) : el("strong", "", "Nouvelle session"), sub);
        b.addEventListener("click", () => openSession(s.id));
        g.append(b);
      }
      box.append(g);
    }
    if (!state.sessions.length) box.append(el("p", "muted small", "Aucune session pour l'instant."));
  }

  // ---- the arrival screen: the four menus ----
  function setOptions(sel, options, value) {
    sel.innerHTML = "";
    for (const o of options) {
      const e = document.createElement("option");
      e.value = o.value; e.textContent = o.label; e.disabled = !!o.disabled;
      sel.append(e);
    }
    sel.value = value;
    if (window.richSelect) window.richSelect(sel);
    if (sel._richSelect) sel._richSelect.refresh();
  }
  // the folders of the sessions, the latest first, then the other known ones
  function recentFolders() {
    const seen = new Set(), out = [];
    for (const p of [folder, ...[...state.sessions].sort((a, b) => b.updatedAt - a.updatedAt).map((s) => s.path), ...state.folders.map((f) => f.path)]) {
      if (!p || seen.has(p.toLowerCase())) continue;
      seen.add(p.toLowerCase());
      out.push(p);
    }
    return out.slice(0, 12);
  }
  function renderStart() {
    const paths = recentFolders();
    if (!folder) folder = paths[0] || "";
    // two folders of the same name: the path tells them apart
    const label = (p) => (paths.filter((x) => baseName(x) === baseName(p)).length > 1 ? p : baseName(p));
    setOptions($("code-folder"), [...(folder ? [] : [{ value: "", label: T("Choisir un dossier") }]), ...paths.map((p) => ({ value: p, label: label(p) })), { value: PICK, label: T("Choisir un autre dossier…") }], folder);
    $("code-folder").title = folder;
    const usable = state.harnesses.filter((h) => h.installed);
    if (!usable.some((h) => h.id === harness)) harness = (usable.find((h) => h.id === state.lastHarness) || usable[0] || {}).id || "";
    setOptions($("code-harness"), [
      ...(harness ? [] : [{ value: "", label: T("Aucun harnais installé") }]),
      ...state.harnesses.map((h) => ({ value: h.id, label: h.name + (h.installed ? "" : " — " + T("non trouvé")), disabled: !h.installed })),
      { value: MANAGE, label: T("Gérer les harnais…") },
    ], harness);
    loadModels();
  }

  const modelsOf = new Map();   // harness id -> its list
  function renderModels() {
    const h = harnessOf(harness), list = modelsOf.get(harness) || [];
    $("code-model").disabled = !h || !h.follows;
    setOptions($("code-model"), [
      { value: "", label: T("Modèle par défaut") },
      ...[...new Set([...(model ? [model] : []), ...list])].map((m) => ({ value: m, label: m })),
      ...(h && h.follows ? [{ value: OTHER, label: T("Autre modèle…") }] : []),
    ], model);
  }
  async function loadModels() {
    renderModels();
    const id = harness;
    if (!id || modelsOf.has(id)) return;
    modelsOf.set(id, []);
    const d = await api("GET", "/api/code/models?harness=" + encodeURIComponent(id));
    if (d.failed || !d.models || !d.models.length) { modelsOf.delete(id); return; }
    modelsOf.set(id, d.models);
    if (id === harness && !chosen) renderModels();
  }

  async function chooseFolder() {
    const v = $("code-folder").value;
    if (v !== PICK) { folder = v; $("code-folder").title = folder; return; }
    const d = await api("POST", "/api/code/pick-folder", { start: folder });
    if (d.failed) flash("code-start-state", d.failed);
    const dir = d.unsupported ? (window.prompt("Chemin du dossier sur cet ordinateur :", folder) || "").trim() : d.dir;
    if (dir) folder = dir;
    renderStart();
  }
  function chooseHarness() {
    const v = $("code-harness").value;
    if (v === MANAGE) { renderStart(); openSettings(); return; }
    harness = v;
    model = "";
    loadModels();
  }
  function chooseModel() {
    const v = $("code-model").value;
    if (v === OTHER) model = (window.prompt("Nom du modèle, comme dans le harnais :", model) || "").trim() || model;
    else model = v;
    renderModels();
  }

  async function startSession() {
    const input = $("code-start-input"), btn = $("code-start-send"), text = input.value.trim();
    if (!text) { input.focus(); return; }
    if (!folder) { flash("code-start-state", T("Choisis d'abord un dossier.")); return; }
    if (!harness) { flash("code-start-state", T("Installe d'abord un harnais (Claude Code, Codex…), puis rouvre cette page.")); return; }
    btn.disabled = true;
    flash("code-start-state", "");
    const d = await api("POST", "/api/code/sessions", { path: folder, harnessId: harness, agentId: agent ? agent.value : "jarvis", model, text });
    btn.disabled = false;
    if (d.failed) { flash("code-start-state", d.failed); return; }
    input.value = "";
    state = d;
    openSession(d.id);
    watch();
  }

  // ---- a session ----
  function renderHead() {
    const s = sessionOf(chosen), h = harnessOf(s.harnessId);
    $("code-title").textContent = s.title || T("Nouvelle session");
    const who = agent && s.agentId !== "jarvis" && window.Identity ? (window.Identity.get(s.agentId) || {}).name : "";
    $("code-about").textContent = [s.path, h ? h.name : "", who, s.model].filter(Boolean).join(" · ");
    $("code-about").title = s.path;
  }
  function openSession(id) {
    chosen = id;
    past = [];
    $("code-thread").innerHTML = "";
    $("code-input").value = "";
    flash("code-state", "");
    render();
    load(false);
  }
  function openStart() {
    chosen = "";
    clearTimeout(poll);
    render();
    $("code-start-input").focus();
  }

  // live: only the turn in progress, the past is already here
  async function load(live) {
    clearTimeout(poll);
    const id = chosen, n = ++asking;
    const d = await api("GET", `/api/code/session?id=${encodeURIComponent(id)}${live ? "&live=1" : ""}`);
    if (chosen !== id || n !== asking) return;   // the user moved to another session meanwhile (#431)
    if (d.failed) { flash("code-state", d.failed); return; }
    if (d.items) past = d.items;
    const turn = d.live || { items: [], partial: "" };
    // a live answer asked for, but the turn just ended: its messages are now in the harness's file
    if (live && !d.running && !d.items) return load(false);
    renderThread([...past, ...turn.items, ...(turn.partial.trim() ? [{ id: "partial", role: "assistant", text: turn.partial }] : [])]);
    $("code-send").hidden = d.running;
    $("code-stop").hidden = !d.running;
    flash("code-state", d.running ? T("Le harnais travaille…")
      : d.error ? d.error
        : d.refused ? T("Le harnais a refusé une action, selon ses réglages : ouvre la session dans le terminal pour l'autoriser.")
          : d.unreadable ? T("Impossible de relire cette discussion dans les fichiers du harnais : ouvre-la dans le terminal.") : "");
    $("code-state").classList.toggle("code-load-error", !d.running && !!(d.error || d.unreadable));
    const s = sessionOf(id);
    if (s && s.state !== d.state) { s.state = d.state; renderSessions(); if (!d.running) refresh(); else watch(); }
    if (d.running && !$("code").hidden) poll = setTimeout(() => load(true), 700);
  }

  // Code blocks apart: the Markdown of the notes has none
  function markdown(text) {
    const box = el("div", "md-view");
    String(text).split(/^[ \t]*```[^\n]*$/m).forEach((part, i) => {
      if (i % 2) { const pre = el("pre"); pre.append(el("code", "", part.replace(/^\n|\n$/g, ""))); box.append(pre); }
      else if (part.trim()) { const d = el("div"); d.innerHTML = window.mdToHtml(part.trim().replace(/\n{2,}/g, "\n")); box.append(d); }
    });
    return box;
  }
  function itemEl(i) {
    if (i.role !== "action") {
      const d = el("div", "code-msg " + i.role);
      if (i.role === "user") d.textContent = i.text; else d.append(markdown(i.text));
      return d;
    }
    const d = el("div", "code-action" + (i.failed ? " failed" : ""));
    d.append(el("span", "code-action-kind", T(KIND[i.kind] || KIND.other)), el("code", "", (i.tool ? i.tool + " · " : "") + i.text));
    if (i.failed) d.append(el("span", "code-action-failed", T("refusée ou en échec")));
    return d;
  }
  // Only what changed is drawn again: a selection or a scroll in the past survives the answer being written
  function renderThread(items) {
    const box = $("code-thread");
    const low = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
    items.forEach((i, n) => {
      const sig = JSON.stringify([i.role, i.kind, i.tool, i.text, i.failed]), old = box.children[n];
      if (old && old._sig === sig) return;
      const e = itemEl(i);
      e._sig = sig;
      if (old) old.replaceWith(e); else box.append(e);
    });
    while (box.children.length > items.length) box.lastChild.remove();
    if (low) box.scrollTop = box.scrollHeight;
  }

  async function send() {
    const input = $("code-input"), text = input.value.trim(), id = chosen;
    if (!text || !id || $("code-send").hidden) return;
    $("code-send").disabled = true;
    const d = await api("POST", "/api/code/sessions/send", { id, text });
    $("code-send").disabled = false;
    if (chosen !== id) { refresh(); return; }
    if (d.failed) { flash("code-state", d.failed); return; }
    input.value = "";
    state = d;
    render();
    $("code-thread").scrollTop = $("code-thread").scrollHeight;
    // the past without the message just sent: the server sorts it out
    load(false);
  }
  async function stop() {
    await api("POST", "/api/code/sessions/stop", { id: chosen });
    load(false);
  }
  async function forget() {
    const s = sessionOf(chosen);
    if (!s) return;
    if (s.state === "running" && !window.confirm("Le harnais travaille encore : l'arrêter et retirer cette session ?")) return;
    const d = await api("POST", "/api/code/sessions/remove", { id: chosen });
    if (d.failed) { flash("code-state", d.failed); return; }
    state = d;
    openStart();
  }
  // the same session, in the computer's own terminal
  async function openTerminal() {
    const d = await api("POST", "/api/code/open", { id: chosen });
    flash("code-state", d.failed || T("Terminal lancé : la suite se passe dans ta fenêtre de terminal."));
  }

  // ---- the settings modal (the pencil of the home card) ----
  let edit = [];   // the harnesses being edited in the modal
  let editLoaded = false;   // the saved list was read: saving replaces the whole list, so never from an unread one (#428)
  async function openSettings() {
    editLoaded = false;
    edit = [];
    const err = $("code-settings-error"), save = $("code-settings-save"), add = $("code-harness-add");
    err.hidden = true;
    save.disabled = add.disabled = true;
    renderSettings();
    $("code-settings").hidden = false;
    // a fresh read each time: the list in memory may never have been read (#428)
    const d = await api("GET", "/api/code");
    if (d.failed) {
      err.textContent = "";
      err.append(el("span", "", "Impossible de lire les harnais enregistrés : l'enregistrement est bloqué pour ne pas les effacer."), " ", el("span", "", d.failed));
      err.hidden = false;
      return;
    }
    state = d;
    render();
    edit = state.harnesses.map((h) => ({ ...h }));
    editLoaded = true;
    save.disabled = add.disabled = false;
    renderSettings();
  }
  function renderSettings() {
    const list = $("code-harness-list");
    list.innerHTML = "";
    edit.forEach((h, i) => {
      // one card per harness: three titled fields, short examples as placeholders (#435)
      const row = el("div", "code-harness-row");
      const field = (label, value, example) => {
        const wrap = el("label", "code-harness-field");
        const input = document.createElement("input");
        input.type = "text"; input.value = value; input.placeholder = example; input.spellcheck = false;
        input.dataset.noi18n = "";
        wrap.append(el("span", "field-label", label), input);
        return { wrap, input };
      };
      const nameF = field("Nom affiché", h.name, "Claude Code");
      const commandF = field("Commande", h.command, "claude");
      const askF = field("Mode question", (h.askArgs || []).join(" "), "-p");
      const name = nameF.input, command = commandF.input, ask = askF.input;
      const del = el("button", "icon-btn", "✕");
      del.type = "button";
      del.title = T("Retirer ce harnais");
      del.setAttribute("aria-label", T("Retirer ce harnais"));
      name.addEventListener("input", () => { edit[i].name = name.value; });
      command.addEventListener("input", () => { edit[i].command = command.value; });
      ask.addEventListener("input", () => { edit[i].askArgs = ask.value.trim().split(/\s+/).filter(Boolean); });
      del.addEventListener("click", () => { edit.splice(i, 1); renderSettings(); });
      row.append(nameF.wrap, commandF.wrap, askF.wrap, del);
      list.append(row);
    });
    const presets = $("code-presets");
    presets.innerHTML = "";
    if (!editLoaded) return;
    for (const p of state.presets) {
      if (edit.some((h) => h.command.toLowerCase() === p.command.toLowerCase())) continue;
      const b = el("button", "pill-btn code-preset", "+ " + p.name);
      b.type = "button";
      b.addEventListener("click", () => { edit.push({ ...p, askArgs: (p.askArgs || []).slice() }); renderSettings(); });
      presets.append(b);
    }
  }
  async function saveSettings() {
    if (!editLoaded) return;
    const d = await api("PUT", "/api/code/harnesses", { harnesses: edit });
    if (d.failed) { alert(d.failed); return; }
    state = d;
    $("code-settings").hidden = true;
    render();
  }

  // ---- wiring ----
  const agent = window.AgentPicker ? window.AgentPicker({ app: "code" }) : null;
  if (agent) $("code-agent").append(agent.el);
  const onEnter = (id, fn) => $(id).addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); fn(); } });
  $("code-new").addEventListener("click", openStart);
  $("code-folder").addEventListener("change", chooseFolder);
  $("code-harness").addEventListener("change", chooseHarness);
  $("code-model").addEventListener("change", chooseModel);
  $("code-start-send").addEventListener("click", startSession);
  onEnter("code-start-input", startSession);
  $("code-send").addEventListener("click", send);
  onEnter("code-input", send);
  $("code-stop").addEventListener("click", stop);
  $("code-forget").addEventListener("click", forget);
  $("code-open").addEventListener("click", openTerminal);
  $("code-settings-x").addEventListener("click", () => { $("code-settings").hidden = true; });
  $("code-settings").addEventListener("click", (e) => { if (e.target === $("code-settings")) $("code-settings").hidden = true; });
  $("code-harness-add").addEventListener("click", () => { edit.push({ name: "", command: "", askArgs: [] }); renderSettings(); });
  $("code-settings-save").addEventListener("click", saveSettings);
  // the harnesses' common folder lives in the Settings (#372): one click there instead of a reference to an issue (#435)
  $("code-settings-harnais").addEventListener("click", () => { $("code-settings").hidden = true; if (window.openSetup) window.openSetup("", "harnais"); });

  window.openCodeSettings = openSettings;
  window.CodeView = { refresh: async () => { await refresh(); if (chosen) load(false); } };

  // the harnesses' "installé" state can change while Jarvis runs: a fresh read each time the view shows
  refresh();
})();
