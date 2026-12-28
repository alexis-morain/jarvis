// Left panel: one button at the top left opens it. Two tabs: the agents (an agent runs a project), and the sessions
// of the app being shown only (Réunions, Dialogues, Code or Focus), grouped by agent, the latest first.
// It keeps nothing itself: every list is read again from the server, and each app opens its own sessions.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // the user's own words
  const icon = (paths, size = 16) => { const s = el("span", "lp-ic"); s.innerHTML = `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`; return s; };
  const PLUS = '<path d="M5 12h14"/><path d="M12 5v14"/>', PEN = '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>', CHEVRON = '<path d="m9 18 6-6-6-6"/>';
  const panel = $("left-panel"), body = $("lp-body");
  const FEW = 8;   // sessions shown per agent before "Tout afficher"
  const NARROW = matchMedia("(max-width: 860px)");   // the panel floats over the page: style.css has the same limit

  // ---- the four apps: where their sessions come from, and how one opens or starts ----
  const list = async (url) => { try { const d = await (await fetch(url, { headers: { "X-Nemos": "1" }, signal: AbortSignal.timeout(15000) })).json(); return d; } catch (_) { return null; } };
  const minutes = (n) => (window.fmtMinutes ? window.fmtMinutes(Math.max(1, Math.round(n))) : Math.max(1, Math.round(n)) + " min");
  function day(t) {
    const d = new Date(t), days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 86400000);
    if (!days) return d.toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
    if (days === 1) return T("Hier");
    const s = d.toLocaleDateString(LOCALE, days > 0 && days < 7 ? { weekday: "long" } : { day: "numeric", month: "short", year: d.getFullYear() === new Date().getFullYear() ? undefined : "numeric" });
    return s.charAt(0).toUpperCase() + s.slice(1);
  }
  const APPS = {
    notes: {
      tab: "view-notes", label: "Réunions", add: "Nouvelle réunion", none: "Aucune réunion pour cet agent.",
      read: async () => ((await list("/api/meetings")) || []).map((m) => {
        const length = Date.parse(m.endedAt) - Date.parse(m.startedAt), live = window.recordingId && window.recordingId() === m.id;
        return { id: m.id, title: m.title || T("Sans titre"), agent: m.agentId, at: Date.parse(m.eventStart || m.createdAt), live, meta: live ? T("Enregistrement") : length > 0 ? minutes(length / 60000) : "", preview: m.preview, badge: window.aiBadge && window.aiBadge(m) };
      }),
      current: () => window.openNoteId && window.openNoteId(),
      open: (id) => { window.showView("notes"); window.openNoteById(id); },
      start: (agent) => { window.showView("notes"); window.newMeeting(agent); },
    },
    dialog: {
      tab: "view-dialog", label: "Dialogues", add: "Nouveau dialogue", none: "Aucun dialogue pour cet agent.",
      read: async () => ((await list("/api/sessions")) || []).map((s) => ({ id: s.id, title: s.title, agent: (s.agents || []).find((a) => a !== "nemos"), at: Date.parse(s.updatedAt), meta: "" })),
      current: () => window.DialogView && window.DialogView.current(),
      open: (id) => { window.showView("dialog"); window.DialogView.open(id); },
      start: (agent) => { window.showView("dialog"); window.DialogView.start(agent); },
    },
    code: {
      tab: "view-code", label: "Code", add: "Nouvelle session de code", none: "Aucune session de code pour cet agent.",
      read: async () => {
        const d = (await list("/api/code")) || {}, names = new Map((d.harnesses || []).map((h) => [h.id, h.name]));
        return (d.sessions || []).map((s) => ({ id: s.id, title: s.title || T("Nouvelle session"), agent: s.agentId, folder: s.path || "", at: s.updatedAt, state: s.state, meta: names.get(s.harnessId) || "" }));
      },
      current: () => window.CodeView && window.CodeView.current(),
      open: (id) => { window.showView("code"); window.CodeView.open(id); },
      start: (agent, dir) => { window.showView("code"); window.CodeView.start(agent, dir || (agentOf(agent) || {}).folder); },
    },
    focus: {
      tab: "focus-btn", label: "Focus", add: "Nouveau focus", none: "Aucun focus pour cet agent.",
      read: async () => (((await list("/api/focus")) || {}).history || []).map((f) => ({ id: f.id, title: f.task, agent: f.agentId, at: f.startedAt, meta: minutes(f.realMinutes) })),
      current: () => window.FocusView && window.FocusView.current(),
      open: (id) => { window.showView("focus"); window.FocusView.open(id); },
      start: (agent) => { window.showView("focus"); window.FocusView.start(agent); },
    },
  };
  const NEW = [["dialog", "Dialogue"], ["notes", "Réunion"], ["code", "Code"]];

  const agents = () => { const I = window.Identity; return I ? [I.get("nemos"), ...I.list().agents].filter(Boolean) : []; };
  const agentOf = (id) => agents().find((a) => a.id === id);
  const appId = () => { const v = document.documentElement.dataset.view; return APPS[v] ? v : ""; };
  // the icon of an app is the one of its tab
  function appIcon(id, size) { const s = el("span", "lp-ic"), svg = $(APPS[id].tab).querySelector("svg").cloneNode(true); svg.setAttribute("width", size); svg.setAttribute("height", size); s.append(svg); return s; }
  window.startSession = (app, agent, dir) => { closeIfOver(); APPS[app].start(agent, dir); };
  // The latest sessions of an agent, every app together (the agent's page)
  window.agentSessions = async (id, count) => {
    const all = await Promise.all(["notes", "dialog", "code"].map(async (app) => (await APPS[app].read()).map((s) => ({ ...s, app }))));
    return all.flat().filter((s) => (agentOf(s.agent) ? s.agent : "nemos") === id).sort((a, b) => b.at - a.at).slice(0, count)
      .map((s) => ({ ...s, when: day(s.at), icon: appIcon(s.app, 16), open: () => APPS[s.app].open(s.id) }));
  };

  // ---- the two tabs ----
  let tab = "sessions", shut = {}, all = {}, query = "", only = "", seq = 0, menuOf = "";
  const shownTab = () => (appId() ? tab : "agents");

  function actions(a, buttons) {
    const box = el("span", "lp-acts");
    for (const [cls, paths, label, fn] of buttons) {
      const b = el("button", cls); b.type = "button"; b.title = label; b.setAttribute("aria-label", label + " : " + a.name);
      b.append(icon(paths, 16)); b.addEventListener("click", (e) => { e.stopPropagation(); fn(b); });
      box.append(b);
    }
    return box;
  }
  function menu(a) {
    const m = el("div", "lp-menu");
    for (const [app, label] of NEW) {
      const b = el("button"); b.type = "button";
      b.append(appIcon(app, 17), el("span", "", label));
      b.addEventListener("click", () => { menuOf = ""; window.startSession(app, a.id); render(); });
      m.append(b);
    }
    return m;
  }
  function about(a) {
    if (a.folder) return own("span", "lp-sub", a.folder.replace(/[\\/]+$/, "").split(/[\\/]/).pop());
    const short = a.id === "nemos" && "Assistant personnel";
    return short ? el("span", "lp-sub", short) : own("span", "lp-sub", String(a.persona || "").split(/(?<=[.!?])\s/)[0]);
  }
  function renderAgents() {
    body.append(el("p", "lp-lead", "Chaque agent dirige un projet."));
    for (const a of agents()) {
      const row = el("div", "lp-agent" + (menuOf === a.id ? " open" : ""));
      const b = el("button", "lp-main"); b.type = "button";
      const who = el("span", "lp-who"), name = el("span", "lp-name");
      name.append(own("span", "", a.name));
      if (a.enabled === false) name.append(" ", el("span", "lp-off", "en pause"));
      who.append(name, about(a));
      b.append(window.Identity.avatarEl(a, 32), who);
      b.title = T(appId() ? "Voir ses sessions" : "Ouvrir cet agent");
      b.addEventListener("click", () => { if (!appId()) { closeIfOver(); return window.openAgentForm(a.id); } only = a.id; shut = {}; setTab("sessions"); });
      row.append(b, actions(a, [
        ["lp-plus", PLUS, T("Nouvelle session"), () => { menuOf = menuOf === a.id ? "" : a.id; render(); const m = body.querySelector(".lp-menu button"); if (m) m.focus(); }],
        ["lp-pen", PEN, T("Modifier l'agent"), () => { closeIfOver(); window.openAgentForm(a.id); }],
      ]));
      if (menuOf === a.id) { row.querySelector(".lp-plus").setAttribute("aria-expanded", "true"); row.append(menu(a)); }
      body.append(row);
    }
    const add = el("button", "btn-ghost lp-add"); add.type = "button";
    add.append(icon(PLUS), el("span", "", "Ajouter un agent-projet"));
    add.addEventListener("click", () => { closeIfOver(); window.openAgentExamples(); });
    body.append(add);
    if (window.Artefacts) body.append(window.Artefacts.section(closeIfOver));
    const foot = el("div", "lp-foot");
    // what serves every agent and every app
    for (const [label, paths, go] of [
      ["Mémoire", '<path d="M19 21l-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z"/>', () => { window.openSetup("", "profil"); $("memory-budget").scrollIntoView({ block: "center" }); }],
      ["Connecteurs", '<path d="M12 22v-5"/><path d="M9 8V2"/><path d="M15 8V2"/><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"/>', () => window.openSetup("", "connecteurs")],
      ["Skills", '<path d="m12 3 2.6 6.1 6.4.6-4.9 4.3 1.5 6.4L12 17l-5.6 3.4 1.5-6.4L3 9.7l6.4-.6z"/>', () => window.openSetup("", "skills")],
      ["Design", '<circle cx="13.5" cy="6.5" r=".5"/><circle cx="17.5" cy="10.5" r=".5"/><circle cx="8.5" cy="7.5" r=".5"/><circle cx="6.5" cy="12.5" r=".5"/><path d="M12 2a10 10 0 1 0 0 20c.9 0 1.6-.7 1.6-1.7 0-.4-.2-.8-.4-1.1-.3-.3-.4-.7-.4-1.1a1.6 1.6 0 0 1 1.7-1.7h2A5.6 5.6 0 0 0 22 10.9C22 6 17.5 2 12 2Z"/>', () => window.openDesign()],
    ]) {
      if (label === "Design" && window.Studios && !window.Studios.files()) continue;   // nothing left to draw with it
      const b = el("button", "side-settings"); b.type = "button";
      b.append(icon(paths, 17), el("span", "", label));
      b.addEventListener("click", () => { closeIfOver(); go(); });
      foot.append(b);
    }
    body.append(foot);
  }

  function sessionRow(app, s) {
    const b = el("button", "lp-session" + (APPS[app].current() === s.id ? " on" : "")); b.type = "button";
    b.dataset.id = s.id;
    if (APPS[app].current() === s.id) b.setAttribute("aria-current", "true");
    const who = el("span", "lp-who"), sub = own("span", "lp-sub", [day(s.at), s.meta].filter(Boolean).join(", "));
    if (s.live) sub.classList.add("lp-live");
    who.append(own("span", "lp-title", s.title), sub);
    // a meeting: the start of its note, and which AI transcribed it
    if (s.preview) who.append(own("span", "lp-sub", s.preview));
    if (s.badge) who.append(s.badge);
    b.append(appIcon(app, 16), who);
    if (s.state && s.state !== "idle" && s.state !== "done") b.append(el("span", "code-dot " + s.state));
    b.title = s.title;
    b.addEventListener("click", () => { closeIfOver(); APPS[app].open(s.id); });
    return b;
  }
  function folderHead(key, a, dir, name, open) {
    const head = el("div", "lp-folder"), t = el("button", "lp-main"); t.type = "button";
    t.title = dir; t.setAttribute("aria-expanded", String(open));
    t.append(icon('<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9L9.6 3.9A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>', 14), own("span", "lp-name", name));
    t.addEventListener("click", () => { shut[key] = open; render(); });
    head.append(t, actions({ name }, [["lp-plus", PLUS, T(APPS.code.add), () => window.startSession("code", a.id, dir)]]));
    return head;
  }
  function renderSessions() {
    const app = appId(), mine = all[app] || [], q = query.trim().toLowerCase();
    const groups = new Map();
    for (const s of [...mine].sort((a, b) => b.at - a.at)) {
      if (q && !s.title.toLowerCase().includes(q)) continue;
      const id = agentOf(s.agent) ? s.agent : "nemos";   // a removed agent: its sessions stay, with Nemos
      if (!groups.has(id)) groups.set(id, []);
      groups.get(id).push(s);
    }
    // the agent just clicked comes first, even without a session; Nemos always has its "+"
    if (!q) { if (!groups.has("nemos")) groups.set("nemos", []); if (only && agentOf(only) && !groups.has(only)) groups.set(only, []); }
    const order = [...groups.keys()];
    if (only && groups.has(only)) order.sort((a, b) => (b === only) - (a === only));
    if (q && !groups.size) body.append(el("p", "lp-empty", "Rien ne correspond."));
    for (const id of order) {
      const a = agentOf(id) || { id, name: "Nemos" }, found = groups.get(id);
      const open = q ? true : only ? (shut[id] === undefined ? id === only : !shut[id]) : !shut[id];
      const g = el("section", "lp-group"), head = el("div", "lp-group-head"), t = el("button", "lp-main"); t.type = "button";
      t.setAttribute("aria-expanded", String(open));
      const c = icon(CHEVRON); c.classList.add("lp-chevron");
      t.append(c, own("span", "lp-name", a.name));
      t.addEventListener("click", () => { shut[id] = open; render(); });
      head.append(t, own("span", "lp-count", String(found.length)), actions(a, [["lp-plus", PLUS, T(APPS[app].add), () => window.startSession(app, id)]]));
      g.append(head);
      if (open) {
        const rows = (key, list) => {
          const many = !q && !shut["+" + key] && list.length > FEW;
          for (const s of many ? list.slice(0, FEW) : list) g.append(sessionRow(app, s));
          if (many) { const m = el("button", "link-btn lp-more", `Tout afficher (${list.length})`); m.type = "button"; m.addEventListener("click", () => { shut["+" + key] = true; render(); }); g.append(m); }
        };
        if (app === "code") {   // a project often has several folders: one block each, the latest first
          const folders = new Map();
          for (const s of found) { if (!folders.has(s.folder)) folders.set(s.folder, []); folders.get(s.folder).push(s); }
          for (const [dir, list] of folders) {
            const key = id + "|" + dir, name = dir.replace(/[\\/]+$/, "").split(/[\\/]/).pop();
            if (dir) g.append(folderHead(key, a, dir, name, q ? true : !shut[key]));
            if (q || !dir || !shut[key]) rows(key, list);
          }
        } else rows(id, found);
        if (!found.length) g.append(el("p", "lp-empty", APPS[app].none));
      }
      body.append(g);
    }
  }

  function render() {
    if (panel.hidden) return;
    const app = appId(), now = shownTab(), active = document.activeElement;
    const back = active && body.contains(active) ? active.dataset.id : "";
    $("lp-tab-sessions").hidden = !app;
    if (app) $("lp-tab-sessions").replaceChildren(appIcon(app, 16), el("span", "", APPS[app].label));
    for (const t of ["agents", "sessions"]) $("lp-tab-" + t).setAttribute("aria-pressed", String(now === t));
    $("lp-search-box").hidden = now !== "sessions" || ((all[app] || []).length < 6 && !query);
    // no conversation yet: the same button leads to the import of those of ChatGPT and Claude
    $("lp-tags").hidden = now !== "sessions" || app !== "dialog" || !all.dialog;
    const label = (all.dialog || []).length ? "Chercher dans le texte, trier par tag" : "Importer de ChatGPT ou de Claude";
    if ($("lp-tags").dataset.label !== label) { $("lp-tags").dataset.label = label; $("lp-tags").textContent = T(label); }
    const top = body.scrollTop;
    body.replaceChildren();
    if (now === "agents") renderAgents(); else renderSessions();
    body.scrollTop = top;
    if (back) { const b = body.querySelector(`[data-id="${CSS.escape(back)}"]`); if (b) b.focus(); }
  }
  function setTab(t) { tab = t; menuOf = ""; if (t === "sessions") refresh(); render(); }

  let timer = 0;
  async function load() {
    const app = appId();
    if (panel.hidden || !app) return render();
    const mine = ++seq, got = await APPS[app].read();
    if (mine !== seq) return;
    all[app] = got;
    // never under an open menu, nor while the search is being typed
    if (!menuOf) render();
  }
  // several events often come together (a note saved, its state, its title): one reading
  function refresh() { clearTimeout(timer); timer = setTimeout(load, 120); }

  // ---- open, close ----
  function set(open, { focus = false, keep = true } = {}) {
    panel.hidden = !open;
    $("left-open").hidden = open;
    $("left-open").setAttribute("aria-expanded", String(open));
    document.documentElement.classList.toggle("left-closed", !open);
    if (keep && !NARROW.matches) localStorage.setItem("nemos.leftPanel", open ? "1" : "0");
    if (open) { render(); refresh(); if (focus) $("lp-tab-" + shownTab()).focus(); } else if (focus) $("left-open").focus();
  }
  // over the page (narrow window), a choice closes the panel; beside it, the panel stays
  function closeIfOver() { if (NARROW.matches) set(false, { keep: false }); }
  $("left-open").addEventListener("click", () => set(true, { focus: true }));
  $("left-close").addEventListener("click", () => set(false, { focus: true }));
  $("lp-tab-agents").addEventListener("click", () => setTab("agents"));
  $("lp-tab-sessions").addEventListener("click", () => { only = ""; shut = {}; setTab("sessions"); });
  $("lp-search").addEventListener("input", (e) => { query = e.target.value; render(); });
  $("lp-tags").addEventListener("click", () => { closeIfOver(); window.DialogView.history(); });
  panel.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    if (menuOf) { const id = menuOf; menuOf = ""; render(); const i = agents().findIndex((a) => a.id === id), b = body.querySelectorAll(".lp-plus")[i]; if (b) b.focus(); } else if (NARROW.matches) set(false, { focus: true, keep: false });
  });
  document.addEventListener("click", (e) => { if (menuOf && !e.target.closest(".lp-agent")) { menuOf = ""; render(); } });
  for (const b of document.querySelectorAll("[data-open-left]")) b.addEventListener("click", () => { tab = "sessions"; set(true, { focus: true }); });
  NARROW.addEventListener("change", () => set(!NARROW.matches && localStorage.getItem("nemos.leftPanel") !== "0", { keep: false }));

  let view = "";
  new MutationObserver(() => {
    const v = document.documentElement.dataset.view;
    if (v === view) return;
    view = v; query = ""; $("lp-search").value = ""; only = ""; shut = {}; menuOf = "";
    render(); refresh();
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-view"] });
  if (window.Identity) window.Identity.onChange(() => render());
  view = document.documentElement.dataset.view;
  set(!NARROW.matches && localStorage.getItem("nemos.leftPanel") !== "0", { keep: false });

  window.LeftPanel = { refresh, open: (t) => { if (t) tab = t; set(true, { keep: false }); }, close: () => set(false, { keep: false }) };
})();
