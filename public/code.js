// App Code (#344): the view of the Code card. The left column lists the discussions (one real folder of the
// computer + one harness), "+ Nouvelle discussion" creates a card, the harness selector under the list shows
// only from two harnesses on (same idea as the agent picker, #311). "Ouvrir dans le terminal" asks the server
// to launch the computer's terminal in the folder (voice A), "Demander" runs one quick question (voice C).
// The settings modal (the pencil of the home card) keeps the harnesses: name, launch command, and the
// arguments of its non-interactive mode for the quick question. Jarvis never sees the exchanges.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // paths and commands stay as they are

  let state = { presets: [], harnesses: [], folders: [], lastHarness: "" };
  let chosen = "";   // folder card id shown on the right

  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      const d = await r.json();
      return d && d.error ? { error: T(d.error) } : d;
    } catch (_) { return { error: T("Impossible de joindre le moteur de Jarvis.") }; }
  }

  const harnessOf = (id) => state.harnesses.find((h) => h.id === id) || state.harnesses[0] || null;

  async function refresh(keep) {
    const d = await api("GET", "/api/code");
    if (d.error) {
      // say it instead of an empty list that looks like "no discussion yet" (#427)
      const box = $("code-folders");
      box.innerHTML = "";
      const p = el("p", "code-load-error small");
      p.append(el("span", "", "Impossible de lire les discussions et les harnais de l'app Code."), " ", el("span", "", d.error));
      box.append(p);
      return;
    }
    state = d;
    if (keep !== false && chosen && !state.folders.some((f) => f.id === chosen)) chosen = "";
    render();
  }

  function render() {
    renderFolders();
    renderSelector();
    renderDetail();
  }

  // ---- the left column: the discussions ----
  function renderFolders() {
    const box = $("code-folders");
    box.innerHTML = "";
    for (const f of state.folders) {
      const h = harnessOf(f.harnessId);
      const b = el("button", "code-folder" + (f.id === chosen ? " on" : ""));
      b.type = "button";
      b.append(own("strong", "", f.name || f.path), own("small", "code-folder-sub", (h ? h.name : "—") + " · " + f.path));
      b.addEventListener("click", () => { chosen = f.id; render(); });
      box.append(b);
    }
    if (!state.folders.length) box.append(el("p", "muted small", "Aucune discussion : crée-en une avec « + Nouvelle discussion »."));
  }

  // the harness selector, bottom-left: only from two harnesses on (#344, like the agent picker #311)
  function renderSelector() {
    const bar = $("code-harness-bar"), sel = $("code-harness-select");
    bar.hidden = state.harnesses.length < 2;
    sel.innerHTML = "";
    for (const h of state.harnesses) {
      const o = document.createElement("option");
      o.value = h.id;
      o.textContent = h.name + (h.installed ? "" : " — " + T("non trouvé"));
      sel.append(o);
    }
    // the open discussion's own harness first, the last one used otherwise (#430)
    sel.value = pickHarness();
  }

  // The harness a discussion runs with: its own (#430), then the last one used, then the first.
  function pickHarness() {
    const f = state.folders.find((x) => x.id === chosen);
    const own = f && state.harnesses.find((h) => h.id === f.harnessId);
    if (own) return own.id;
    return (harnessOf(state.lastHarness) || {}).id || "";
  }

  // The selector changed: with a discussion open, the choice is saved on it (and becomes the last one used).
  async function chooseHarness() {
    const id = $("code-harness-select").value;
    const f = state.folders.find((x) => x.id === chosen);
    if (!f) { await api("POST", "/api/code/last-harness", { id }); state.lastHarness = id; return; }
    const d = await api("POST", "/api/code/folders", { path: f.path, harnessId: id });
    if (d.error) { flashState(d.error); renderSelector(); return; }
    state = d;
    render();
  }

  // ---- the right side: the chosen discussion ----
  let shown = "";   // the discussion whose answer, state and question are on screen
  function renderDetail() {
    const f = state.folders.find((x) => x.id === chosen);
    $("code-empty").hidden = !!f;
    $("code-detail").hidden = !f;
    // another discussion: nothing of the previous one stays on screen (#431)
    if ((f ? f.id : "") !== shown) {
      shown = f ? f.id : "";
      $("code-ask-out").hidden = true;
      $("code-ask-out").textContent = "";
      $("code-ask-input").value = "";
      $("code-ask-btn").disabled = false;
      flashState("");
    }
    if (!f) return;
    $("code-folder-name").textContent = f.name || f.path;
    $("code-folder-path").textContent = f.path;
  }

  function flashState(text) {
    const p = $("code-ask-state");
    if (!text) { p.hidden = true; p.textContent = ""; return; }
    p.hidden = false;
    p.textContent = text;
  }

  // + Nouvelle discussion: a real folder and a harness; the server checks the folder exists
  function toggleNewForm(on) {
    $("code-new-form").hidden = !on;
    if (!on) return;
    const sel = $("code-new-harness");
    sel.innerHTML = "";
    for (const h of state.harnesses) {
      const o = document.createElement("option");
      o.value = h.id;
      o.textContent = h.name + (h.installed ? "" : " — " + T("non trouvé"));
      sel.append(o);
    }
    sel.value = pickHarness();
    $("code-new-path").value = "";
    $("code-new-path").focus();
  }

  async function createFolder() {
    const path = $("code-new-path").value.trim();
    if (!path) { $("code-new-path").focus(); return; }
    const d = await api("POST", "/api/code/folders", { path, harnessId: $("code-new-harness").value });
    if (d.error) { flashState(d.error); return; }
    state = d;
    const created = d.folders.find((f) => f.path.toLowerCase() === path.toLowerCase());
    chosen = created ? created.id : chosen;
    toggleNewForm(false);
    flashState("");
    render();
  }

  async function removeFolder() {
    if (!chosen) return;
    const d = await api("POST", "/api/code/folders/remove", { id: chosen });
    if (d.error) { flashState(d.error); return; }
    state = d;
    chosen = "";
    render();
  }

  // Voice A: the computer's own terminal, opened in the folder with the harness command
  async function openTerminal() {
    const f = state.folders.find((x) => x.id === chosen);
    if (!f) return;
    const d = await api("POST", "/api/code/open", { id: f.id, harnessId: pickHarness() });
    if (d.error) { flashState(d.error); return; }
    flashState(T("Terminal lancé : la suite se passe dans ta fenêtre de terminal."));
  }

  // Voice C: one question, one answer, without leaving Jarvis
  async function askQuestion() {
    const input = $("code-ask-input"), out = $("code-ask-out"), btn = $("code-ask-btn");
    const q = input.value.trim();
    if (!q || !chosen) return;
    const asked = chosen;
    btn.disabled = true;
    out.hidden = true;
    flashState(T("Le harnais réfléchit…"));
    const d = await api("POST", "/api/code/ask", { id: asked, harnessId: pickHarness(), question: q });
    if (chosen !== asked) return;   // the user moved to another discussion meanwhile: this answer is not its (#431)
    btn.disabled = false;
    if (d.error) { flashState(d.error); return; }
    flashState("");
    out.hidden = false;
    out.textContent = d.text || "";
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
    if (d.error) {
      err.textContent = "";
      err.append(el("span", "", "Impossible de lire les harnais enregistrés : l'enregistrement est bloqué pour ne pas les effacer."), " ", el("span", "", d.error));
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
    if (d.error) { alert(d.error); return; }
    state = d;
    $("code-settings").hidden = true;
    render();
  }

  // ---- wiring ----
  $("code-new").addEventListener("click", () => toggleNewForm($("code-new-form").hidden));
  $("code-new-cancel").addEventListener("click", () => toggleNewForm(false));
  $("code-new-create").addEventListener("click", createFolder);
  $("code-new-path").addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); createFolder(); } });
  $("code-forget").addEventListener("click", removeFolder);
  $("code-open").addEventListener("click", openTerminal);
  $("code-ask-btn").addEventListener("click", askQuestion);
  $("code-ask-input").addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); askQuestion(); } });
  $("code-harness-select").addEventListener("change", chooseHarness);
  $("code-settings-x").addEventListener("click", () => { $("code-settings").hidden = true; });
  $("code-settings").addEventListener("click", (e) => { if (e.target === $("code-settings")) $("code-settings").hidden = true; });
  $("code-harness-add").addEventListener("click", () => { edit.push({ name: "", command: "", askArgs: [] }); renderSettings(); });
  $("code-settings-save").addEventListener("click", saveSettings);
  // the harnesses' common folder lives in the Settings (#372): one click there instead of a reference to an issue (#435)
  $("code-settings-harnais").addEventListener("click", () => { $("code-settings").hidden = true; if (window.openSetup) window.openSetup("", "harnais"); });

  window.openCodeSettings = openSettings;
  window.CodeView = { refresh };

  // the harnesses' "installé" state can change while Jarvis runs: a fresh read each time the view shows
  refresh(false);
})();
