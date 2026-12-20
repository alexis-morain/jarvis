// App Code (#344, #457, #549): the view of the Code card. A session is its harness, in its own terminal: xterm.js shows
// what code-terminal.js relays, and what is typed goes back to it. The arrival screen starts a session (folder, harness,
// agent, model, and an optional first message); the sessions are in the panel behind the three-bar button.
// The permissions are the harness's own: it asks, and the user answers, in the terminal.
// The settings modal (the pencil of the home card) keeps the harnesses: name, launch command and options.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // paths, names and commands stay as they are

  const STATE = { running: "En cours", waiting: "Attend ta réponse", open: "Ouverte", done: "Terminée", error: "Erreur", idle: "Pas commencée" };
  const PICK = "+pick", MANAGE = "+manage", OTHER = "+other";   // menu entries that open something instead of being a value
  let state = { presets: [], harnesses: [], folders: [], sessions: [], lastHarness: "", terminal: true };
  let chosen = "";        // session shown; "" = the arrival screen
  let folder = "";        // folder chosen on the arrival screen
  let harness = "";
  let model = "";
  const gh = { session: "", checked: false, repo: null, kind: "issues", seq: 0, open: false };   // GitHub menu (#570)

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
  const byDate = () => [...state.sessions].sort((a, b) => b.updatedAt - a.updatedAt);
  function when(t) {
    const d = new Date(t), now = new Date(), lang = document.documentElement.lang || undefined;
    const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 86400000);
    if (days <= 0) return d.toLocaleTimeString(lang, { hour: "2-digit", minute: "2-digit" });
    if (days === 1) return T("Hier");
    return d.toLocaleDateString(lang, days < 7 ? { weekday: "long" } : { day: "numeric", month: "short" });
  }

  async function refresh() {
    const d = await api("GET", "/api/code");
    if (d.failed) {
      // say it instead of an empty list that looks like "no session yet" (#427)
      const box = $("code-sessions");
      box.innerHTML = "";
      const p = el("p", "code-load-error small");
      p.append(el("span", "", "Impossible de lire les discussions et les outils de code de l'app Code."), " ", el("span", "", d.failed));
      box.append(p);
      drawn = "";
      return;
    }
    state = d;
    render();
    watch();
  }
  // the states follow while a harness runs; only what changed is drawn again, and never the menus being used
  let timer = 0;
  function watch() {
    clearTimeout(timer);
    if ($("code").hidden || !state.sessions.some((s) => s.live)) return;
    timer = setTimeout(async () => {
      const d = await api("GET", "/api/code");
      if (!d.failed) { state = d; if (chosen && !sessionOf(chosen)) openStart(); else { renderSessions(); if (chosen) renderHead(); } }
      watch();
    }, 1500);
  }

  function render() {
    if (chosen && !sessionOf(chosen)) { chosen = ""; detach(); }
    renderSessions();
    $("code-start").hidden = !!chosen;
    $("code-detail").hidden = !chosen;
    if (chosen) renderHead(); else renderStart();
    refreshGithubButton();
  }

  // ---- GitHub (#570): issues and open pull requests of the session's repository ----
  // The button is hidden unless the session's folder has a GitHub remote (GET /api/code/github?kind=repo).
  async function refreshGithubButton() {
    const s = chosen ? sessionOf(chosen) : null, btn = $("code-github-btn");
    if (!s) { gh.session = ""; gh.checked = false; gh.repo = null; btn.hidden = true; setGithubPanel(false); return; }
    if (gh.session === s.id && gh.checked) return;
    if (gh.open) setGithubPanel(false);
    gh.session = s.id; gh.checked = false; gh.repo = null;
    const d = await api("GET", "/api/code/github?session=" + encodeURIComponent(s.id) + "&kind=repo");
    if (chosen !== s.id) return;
    gh.repo = d && d.repo ? d.repo : null;
    gh.checked = true;
    btn.hidden = !gh.repo;
    if (!gh.repo) { setGithubPanel(false); return; }
    btn.title = "GitHub — " + gh.repo.fullName;
    btn.setAttribute("aria-label", "GitHub — " + gh.repo.fullName);
    if (gh.open) { $("code-gh-repo").textContent = gh.repo.fullName; loadGithub(false); }
  }
  function setGithubPanel(open) {
    const p = $("code-gh-panel");
    const on = !!open && !!gh.repo;
    gh.open = on;
    p.classList.toggle("open", on);
    p.setAttribute("aria-hidden", String(!on));
    p.inert = !on;
    $("code-github-btn").setAttribute("aria-expanded", String(on));
    if (on) {
      if ($("code-panel").classList.contains("open")) setPanel(false);
      $("code-scrim").hidden = false;
      $("code-gh-repo").textContent = gh.repo.fullName;
      $("code-gh-close").focus();
      loadGithub(false);
    } else if (!$("code-panel").classList.contains("open")) {
      $("code-scrim").hidden = true;
    }
  }
  async function loadGithub(refresh) {
    const s = chosen ? sessionOf(chosen) : null;
    if (!s || !gh.repo) return;
    const seq = ++gh.seq, kind = gh.kind, sid = s.id;
    $("code-gh-issues").classList.toggle("on", kind === "issues");
    $("code-gh-pulls").classList.toggle("on", kind === "pulls");
    $("code-gh-issues").setAttribute("aria-selected", String(kind === "issues"));
    $("code-gh-pulls").setAttribute("aria-selected", String(kind === "pulls"));
    flash("code-gh-state", T("Chargement…"));
    $("code-gh-list").innerHTML = "";
    const d = await api("GET", "/api/code/github?session=" + encodeURIComponent(sid) + "&kind=" + kind + (refresh ? "&refresh=1" : ""));
    if (seq !== gh.seq || !gh.open) return;
    if (d.failed || d.error) { flash("code-gh-state", d.failed || T(d.error)); return; }
    flash("code-gh-state", "");
    renderGithub(d.items || [], kind);
  }
  function renderGithub(items, kind) {
    const box = $("code-gh-list");
    box.innerHTML = "";
    if (!items.length) { box.append(el("p", "muted small", T(kind === "pulls" ? "Aucune PR ouverte." : "Aucune issue ouverte."))); return; }
    for (const it of items) {
      // an item of GitHub is user content: the number and the title stay as they are, only the small line is translated
      const a = el("a", "code-gh-item" + (it.current ? " current" : ""));   // the session's issue or PR: in bold, and first for a PR
      a.href = it.url; a.target = "_blank"; a.rel = "noopener noreferrer";
      const top = el("span", "code-gh-top"), sub = el("span", "code-gh-sub");
      top.append(own("strong", "", "#" + it.number + " " + it.title), own("time", "", it.updatedAt ? when(it.updatedAt) : ""));
      const bits = [];
      if (it.author) bits.push("@" + it.author);
      if (kind === "pulls" && it.draft) bits.push(T("brouillon"));
      if (kind === "pulls" && it.branch) bits.push(it.branch);
      if (it.current) bits.push(T("cette session"));
      if (bits.length) { sub.textContent = bits.join(" · "); sub.dataset.noi18n = ""; }
      a.append(top, sub);
      box.append(a);
    }
  }

  // ---- the panel: the sessions, grouped by folder, the latest first ----
  let drawn = "";
  function renderSessions() {
    const waiting = state.sessions.filter((s) => s.state === "waiting").length, badge = $("code-badge");
    badge.hidden = !waiting;
    badge.textContent = waiting;
    $("code-menu").setAttribute("aria-label", waiting ? `${T("Sessions")} (${T("Attend ta réponse")} : ${waiting})` : T("Sessions"));
    const q = $("code-search").value.trim().toLowerCase();
    const sig = JSON.stringify([q, chosen, state.harnesses.map((h) => [h.id, h.name]), state.sessions.map((s) => [s.id, s.title, s.state, s.updatedAt])]);
    if (sig === drawn) return;
    drawn = sig;
    const box = $("code-sessions"), focused = document.activeElement && document.activeElement.dataset.session;
    box.innerHTML = "";
    const groups = new Map();
    for (const s of byDate()) {
      const hs = harnessOf(s.harnessId);
      if (q && ![s.title, s.path, hs && hs.name].some((x) => String(x || "").toLowerCase().includes(q))) continue;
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
        b.dataset.session = s.id;
        if (s.id === chosen) b.setAttribute("aria-current", "true");
        const top = el("span", "code-session-top"), sub = el("small", "code-session-sub");
        const hs = harnessOf(s.harnessId);
        top.append(s.title ? own("strong", "", s.title) : el("strong", "", "Nouvelle session"), own("time", "", when(s.updatedAt)));
        sub.append(el("span", "code-dot " + s.state), own("span", "", hs ? hs.name : "—"), " · ", el("span", "", STATE[s.state] || STATE.idle));
        b.append(top, sub);
        b.addEventListener("click", () => { setPanel(false); openSession(s.id); });
        g.append(b);
        if (s.id === focused) setTimeout(() => b.focus());
      }
      box.append(g);
    }
    if (!groups.size) box.append(el("p", "muted small", state.sessions.length ? "Aucune session ne correspond." : "Aucune session pour l'instant."));
    renderRecent();
  }
  function setPanel(open) {
    const p = $("code-panel");
    if (open === p.classList.contains("open")) return;
    if (open && gh.open) setGithubPanel(false);
    p.classList.toggle("open", open);
    p.setAttribute("aria-hidden", String(!open));
    p.inert = !open;
    $("code-scrim").hidden = !open;
    $("code-menu").setAttribute("aria-expanded", String(open));
    if (open) { $("code-search").value = ""; renderSessions(); $("code-search").focus(); } else $("code-menu").focus();
  }
  // under the arrival screen: the latest ones, those waiting for the user first
  function renderRecent() {
    const list = byDate().sort((a, b) => (b.state === "waiting") - (a.state === "waiting")).slice(0, 5), box = $("code-recent-list");
    $("code-recent").hidden = !list.length;
    box.innerHTML = "";
    for (const s of list) {
      const b = el("button"), info = el("small");
      b.type = "button";
      info.append(own("span", "", baseName(s.path)), " · ", s.live ? el("span", "", STATE[s.state]) : own("span", "", when(s.updatedAt)));
      b.append(el("span", "code-dot " + s.state), s.title ? own("strong", "", s.title) : el("strong", "", "Nouvelle session"), info);
      b.addEventListener("click", () => openSession(s.id));
      box.append(b);
    }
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
      ...(harness ? [] : [{ value: "", label: T("Aucun outil de code installé") }]),
      ...state.harnesses.map((h) => ({ value: h.id, label: h.name + (h.installed ? "" : " — " + T("non trouvé")), disabled: !h.installed })),
      { value: MANAGE, label: T("Gérer les outils de code…") },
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
    if (v === OTHER) model = (window.prompt("Nom du modèle, comme dans l'outil de code :", model) || "").trim() || model;
    else model = v;
    renderModels();
  }

  async function startSession() {
    const input = $("code-start-input"), btn = $("code-start-send"), text = input.value.trim();
    if (!folder) { flash("code-start-state", T("Choisis d'abord un dossier.")); return; }
    if (!harness) { flash("code-start-state", T("Installe d'abord un outil de code (Claude Code, Codex…), puis rouvre cette page.")); return; }
    btn.disabled = true;
    flash("code-start-state", "");
    const d = await api("POST", "/api/code/sessions", { path: folder, harnessId: harness, agentId: agent ? agent.value : "jarvis", model, text, ...size });
    btn.disabled = false;
    if (d.failed) { flash("code-start-state", d.failed); return; }
    input.value = "";
    state = d;
    openSession(d.id);
  }

  // ---- the terminal: one xterm.js, showing the chosen session ----
  let term = null, fit = null, loading = null;
  let size = { cols: 100, rows: 30 };
  let stream = null;      // { id, ctl }: the display being received
  let mute = false;       // what is shown again must not be answered again (a program asks its terminal questions)
  const DARK = getComputedStyle(document.documentElement).getPropertyValue("--fond-terminal").trim() || "#1f1833";
  const THEME = { background: DARK, foreground: "#f2eefb", cursor: "#b69cff", cursorAccent: DARK, selectionBackground: "#5a4a8a", black: "#2c2445", brightBlack: "#8f86a8", red: "#ff8fa3", brightRed: "#ffb0bd", green: "#7ee2a8", brightGreen: "#a5efc3", yellow: "#ffe08a", brightYellow: "#ffebb3", blue: "#9db4ff", brightBlue: "#bfceff", magenta: "#c9a7ff", brightMagenta: "#dcc6ff", cyan: "#8be0ea", brightCyan: "#b3edf3", white: "#d9d3e8", brightWhite: "#ffffff" };
  const script = (src) => new Promise((ok, ko) => { const s = el("script"); s.src = src; s.onload = ok; s.onerror = ko; document.head.append(s); });
  // loaded with the first session shown: the rest of Jarvis does not need it
  function ready() {
    return loading || (loading = (async () => {
      const css = el("link");
      css.rel = "stylesheet"; css.href = "/xterm.css";
      document.head.append(css);
      await script("/xterm.js");
      await script("/xterm-fit.js");
      term = new window.Terminal({ theme: THEME, fontFamily: '"Cascadia Mono", Consolas, Menlo, "DejaVu Sans Mono", monospace', fontSize: 14, cursorBlink: true, scrollback: 5000 });
      fit = new window.FitAddon.FitAddon();
      term.loadAddon(fit);
      term.open($("code-term"));
      term.onData((d) => { if (!mute) send(d); });
      term.onBinary((d) => { if (!mute) send(d); });
      term.attachCustomKeyEventHandler(onKey);
      let t = 0;
      new ResizeObserver(() => { clearTimeout(t); t = setTimeout(measure, 80); }).observe($("code-term"));
    })().catch((e) => { loading = null; throw e; }));
  }
  function onKey(e) {
    const stop = () => { e.preventDefault(); return false; };
    // out of the terminal without the mouse: it keeps Tab and Escape for the harness
    if (e.key === "F6") { if (e.type === "keydown") (e.shiftKey ? $("code-new") : [...document.querySelectorAll(".code-foot button")].find((b) => !b.hidden)).focus(); return stop(); }
    const c = e.key.toLowerCase();
    // Ctrl + C copies a selection, and interrupts without one; Ctrl + V pastes (the browser's own paste event)
    if (e.ctrlKey && !e.altKey && c === "c" && term.hasSelection()) { if (e.type === "keydown") { navigator.clipboard.writeText(term.getSelection()).catch(() => {}); term.clearSelection(); } return stop(); }
    if (e.ctrlKey && !e.altKey && c === "v") return false;
    // a new line in the message: what terminals send for it to the harnesses
    if (e.key === "Enter" && e.shiftKey && !e.isComposing) { if (e.type === "keydown") send("\x1b\r"); return stop(); }
    return true;
  }
  // one request at a time, so the keys arrive in the order they were typed
  let typed = "", sending = false;
  async function send(data) {
    typed += data;
    if (sending) return;
    sending = true;
    while (typed && stream) {
      const id = stream.id, part = typed;
      typed = "";
      const d = await api("POST", "/api/code/terminal/input", { id, data: part });
      if (d.failed && stream && stream.id === id) flash("code-state", d.failed);
    }
    typed = "";
    sending = false;
  }
  function measure() {
    if (!term || $("code").hidden || $("code-detail").hidden) return;
    fit.fit();
    if (term.cols === size.cols && term.rows === size.rows) return;
    size = { cols: term.cols, rows: term.rows };
    if (stream) api("POST", "/api/code/terminal/size", { id: stream.id, ...size });
  }
  function detach() {
    if (stream) stream.ctl.abort();
    stream = null;
    typed = "";
    if (window.isDictating && window.isDictating() && dictating) window.toggleDictation();
  }
  // Shows the terminal of a session, with what it already displayed.
  async function attach(id) {
    detach();
    const me = stream = { id, ctl: new AbortController() };
    const mine = () => stream === me;
    let live = false;
    ended("");
    try {
      const r = await fetch("/api/code/terminal?id=" + encodeURIComponent(id), { headers: { "X-Jarvis": "1" }, signal: me.ctl.signal });
      if (!mine()) return;
      term.reset();
      if (!r.ok) { stream = null; ended("stopped"); return; }
      live = r.headers.get("X-Live") === "1";
      let again = +r.headers.get("X-Replay") || 0;
      mute = again > 0;
      if (live) api("POST", "/api/code/terminal/size", { id, ...size });
      for (const reader = r.body.getReader(); ;) {
        const { done, value } = await reader.read();
        if (done || !mine()) break;
        const old = value.subarray(0, again);
        again -= old.length;
        if (old.length) { const last = !again; term.write(old, () => { if (last && mine()) mute = false; }); }
        if (value.length > old.length) term.write(value.subarray(old.length));
      }
    } catch (_) {}
    if (!mine()) return;
    stream = null;
    mute = false;
    await refresh();
    if (chosen !== id || stream) return;
    const s = sessionOf(id);
    ended(s && s.live ? "elsewhere" : s && s.state === "error" ? "error" : "stopped");
  }
  // why nothing comes any more, and the button that brings it back; "" = it runs
  function ended(why) {
    flash("code-state", why === "elsewhere" ? T("Cette session est affichée dans une autre fenêtre de Jarvis.")
      : why === "error" ? T("L'outil de code s'est arrêté sur une erreur : son message est dans le terminal.")
        : why === "stopped" ? T("L'outil de code est arrêté. Sa discussion est gardée dans ses fichiers.") : "");
    $("code-state").classList.toggle("code-load-error", why === "error");
    $("code-resume").hidden = !why;
    $("code-resume").textContent = why === "elsewhere" ? T("Afficher ici") : T("Reprendre");
    for (const b of ["code-dictate", "code-attach"]) $(b).hidden = !!why;
  }

  // ---- a session ----
  function renderHead() {
    const s = sessionOf(chosen), h = harnessOf(s.harnessId);
    $("code-title").textContent = s.title || T("Nouvelle session");
    const who = agent && s.agentId !== "jarvis" && window.Identity ? (window.Identity.get(s.agentId) || {}).name : "";
    $("code-about").textContent = [baseName(s.path), h ? h.name : "", who, s.model].filter(Boolean).join(" · ");
    $("code-about").title = s.path;
    $("code-dot").className = "code-dot " + s.state;
    const now = T(STATE[s.state] || STATE.idle);
    if ($("code-now").textContent !== now) $("code-now").textContent = now;
    // "open": no way to know whether it works, so the button stays
    $("code-interrupt").hidden = !s.live || !["running", "open"].includes(s.state);
    $("code-stop").disabled = !s.live;
  }
  // The harness starts again if it was stopped: it resumes the session by its own id.
  async function openSession(id) {
    detach();
    chosen = id;
    if (term) term.reset();
    ended("");
    $("code-more").open = false;
    render();
    if (!state.terminal) { noTerminal(); return; }
    try { await ready(); } catch (_) { flash("code-state", T("Impossible d'afficher le terminal : recharge la page.")); return; }
    if (chosen !== id) return;
    measure();
    if (!sessionOf(id).live) {
      const d = await api("POST", "/api/code/terminal/open", { id, ...size });
      if (chosen !== id) return;
      if (d.failed) { ended("stopped"); flash("code-state", d.failed); return; }
      state = d;
      render();
    }
    watch();
    attach(id);
    term.focus();
  }
  function noTerminal() {
    ended("stopped");
    $("code-resume").hidden = true;
    flash("code-state", T("Pas de terminal intégré sur cet ordinateur : ouvre la session dans une fenêtre à part."));
  }
  function openStart() {
    detach();
    chosen = "";
    render();
    $("code-start-input").focus();
  }
  async function stop() {
    $("code-more").open = false;
    const d = await api("POST", "/api/code/sessions/stop", { id: chosen });
    if (d.failed) flash("code-state", d.failed);
  }
  async function forget() {
    const s = sessionOf(chosen);
    $("code-more").open = false;
    if (!s) return;
    if (s.live && !window.confirm(T("L'outil de code de cette session est ouvert : l'arrêter et retirer la session ?"))) return;
    const d = await api("POST", "/api/code/sessions/remove", { id: s.id });
    if (d.failed) { flash("code-state", d.failed); return; }
    state = d;
    if (chosen === s.id) openStart();
  }
  // the same session, in the computer's own terminal: it stops here first
  async function openTerminal() {
    const id = chosen;
    $("code-more").open = false;
    detach();
    const d = await api("POST", "/api/code/open", { id });
    await refresh();
    if (chosen !== id) return;
    ended("stopped");
    if (!state.terminal) $("code-resume").hidden = true;
    flash("code-state", d.failed || T("Terminal lancé : la suite se passe dans ta fenêtre de terminal."));
  }
  const type = (text) => { if (term && stream) { term.paste(text); term.focus(); } };
  async function attachFile() {
    const id = chosen, d = await api("POST", "/api/code/pick-file", { id });
    if (d.failed) { flash("code-state", d.failed); return; }
    const file = d.unsupported ? (window.prompt(T("Chemin du fichier sur cet ordinateur :")) || "").trim() : d.dir;
    if (file && chosen === id) type((/\s/.test(file) ? `"${file}"` : file) + " ");
  }
  // the dictation of Jarvis (app.js), written in the terminal: the button follows it, also when it ends by itself
  let dictating = 0;
  function dictate() {
    if (!window.toggleDictation || !term) return;
    const on = !window.isDictating();
    window.toggleDictation(term.textarea);
    clearInterval(dictating);
    dictating = 0;
    const show = (v) => { $("code-dictate").setAttribute("aria-pressed", String(v)); $("code-dictate").textContent = T(v ? "Arrêter la dictée" : "Dicter"); };
    show(on);
    if (!on) return;
    flash("code-state", T("Parle : le texte s'écrit dans le terminal quand tu arrêtes la dictée."));
    const past = Date.now();
    dictating = setInterval(() => {
      if (window.isDictating()) return;
      clearInterval(dictating);
      dictating = 0;
      show(false);
      if (stream) flash("code-state", Date.now() - past < 1500 ? T("La dictée n'a pas démarré : vérifie le micro.") : "");
    }, 250);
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
      err.append(el("span", "", "Impossible de lire les outils de code enregistrés : l'enregistrement est bloqué pour ne pas les effacer."), " ", el("span", "", d.failed));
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
      const optF = field("Options", (h.args || []).join(" "), "--profile travail");
      const name = nameF.input, command = commandF.input, opt = optF.input;
      const del = el("button", "icon-btn", "✕");
      del.type = "button";
      del.title = T("Retirer cet outil de code");
      del.setAttribute("aria-label", T("Retirer cet outil de code"));
      name.addEventListener("input", () => { edit[i].name = name.value; });
      command.addEventListener("input", () => { edit[i].command = command.value; });
      opt.addEventListener("input", () => { edit[i].args = opt.value.trim().split(/\s+/).filter(Boolean); });
      del.addEventListener("click", () => { edit.splice(i, 1); renderSettings(); });
      row.append(nameF.wrap, commandF.wrap, optF.wrap, del);
      list.append(row);
    });
    const presets = $("code-presets");
    presets.innerHTML = "";
    if (!editLoaded) return;
    for (const p of state.presets) {
      if (edit.some((h) => h.command.toLowerCase() === p.command.toLowerCase())) continue;
      const b = el("button", "pill-btn code-preset", "+ " + p.name);
      b.type = "button";
      b.addEventListener("click", () => { edit.push({ ...p, args: (p.args || []).slice() }); renderSettings(); });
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
  $("code-menu").addEventListener("click", () => setPanel(!$("code-panel").classList.contains("open")));
  $("code-panel-close").addEventListener("click", () => setPanel(false));
  $("code-scrim").addEventListener("click", () => { setGithubPanel(false); setPanel(false); });
  $("code-panel").addEventListener("keydown", (e) => { if (e.key === "Escape") setPanel(false); });
  $("code-github-btn").addEventListener("click", () => setGithubPanel(!gh.open));
  $("code-gh-close").addEventListener("click", () => { setGithubPanel(false); $("code-github-btn").focus(); });
  $("code-gh-panel").addEventListener("keydown", (e) => { if (e.key === "Escape") { setGithubPanel(false); $("code-github-btn").focus(); } });
  $("code-gh-refresh").addEventListener("click", () => loadGithub(true));
  $("code-gh-issues").addEventListener("click", () => { gh.kind = "issues"; loadGithub(false); });
  $("code-gh-pulls").addEventListener("click", () => { gh.kind = "pulls"; loadGithub(false); });
  $("code-panel-new").addEventListener("click", () => { setPanel(false); openStart(); });
  $("code-search").addEventListener("input", renderSessions);
  $("code-new").addEventListener("click", openStart);
  $("code-folder").addEventListener("change", chooseFolder);
  $("code-harness").addEventListener("change", chooseHarness);
  $("code-model").addEventListener("change", chooseModel);
  $("code-start-send").addEventListener("click", startSession);
  $("code-start-input").addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); startSession(); } });
  $("code-stop").addEventListener("click", stop);
  $("code-forget").addEventListener("click", forget);
  $("code-open").addEventListener("click", openTerminal);
  $("code-resume").addEventListener("click", () => openSession(chosen));
  $("code-dictate").addEventListener("click", dictate);
  $("code-attach").addEventListener("click", attachFile);
  // Escape is how the known harnesses stop their turn; any other program gets Ctrl + C
  $("code-interrupt").addEventListener("click", () => { const s = sessionOf(chosen), h = s && harnessOf(s.harnessId); send(h && h.follows ? "\x1b" : "\x03"); term.focus(); });
  document.addEventListener("click", (e) => { if (!$("code-more").contains(e.target)) $("code-more").open = false; });
  $("code-more").addEventListener("keydown", (e) => { if (e.key === "Escape") { $("code-more").open = false; $("code-more").firstElementChild.focus(); } });
  // another view: the harnesses go on, the display is read again on the way back
  new MutationObserver(() => { if ($("code").hidden) { detach(); setPanel(false); setGithubPanel(false); gh.session = ""; gh.checked = false; } }).observe($("code"), { attributes: true, attributeFilter: ["hidden"] });
  $("code-settings-x").addEventListener("click", () => { $("code-settings").hidden = true; });
  $("code-settings").addEventListener("click", (e) => { if (e.target === $("code-settings")) $("code-settings").hidden = true; });
  $("code-harness-add").addEventListener("click", () => { edit.push({ name: "", command: "", args: [] }); renderSettings(); });
  $("code-settings-save").addEventListener("click", saveSettings);
  // the harnesses' common folder lives in the Settings (#372): one click there instead of a reference to an issue (#435)
  $("code-settings-harnais").addEventListener("click", () => { $("code-settings").hidden = true; if (window.openSetup) window.openSetup("", "harnais"); });

  window.openCodeSettings = openSettings;
  // coming back to the view shows the same session again; a stopped one is not started by that
  window.CodeView = { type, refresh: async () => { await refresh(); if (chosen && term && !stream && !$("code").hidden) { measure(); attach(chosen); term.focus(); } } };

  // the harnesses' "installé" state can change while Jarvis runs: a fresh read each time the view shows
  refresh();
})();
