// Home page (#236): the small house button of the top bar opens one card per agent. The four built-in ones open
// their tab; the added ones (agents.json) open the Dialogue with that agent. Each card shows the agent's identity
// (identity.js: name, avatar) and a pencil to change it; "+ Ajouter un agent" starts from an example.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const CARDS = [
    { id: "dialogue", tab: "view-dialog", name: "Dialogue", text: "Parle à Jarvis ou écris-lui : il répond, rappelle et agit pour toi." },
    { id: "reunion", tab: "view-notes", name: "Réunion", text: "Enregistre tes réunions et retrouve la transcription et des notes claires." },
    { id: "focus", tab: "focus-btn", name: "Focus", text: "Découpe une tâche en étapes et reste concentré, minuteur compris." },
    { id: "assistant", tab: "home-btn", name: "Assistant", text: "Montre-lui ta fenêtre pour rédiger un brouillon." },
    { id: "planification", tab: "home-btn", name: "Planification", text: "Retrouve tes rappels et tâches planifiées." },
  ];
  const PENCIL = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/></svg>';
  const sec = document.createElement("section");
  sec.id = "home";
  sec.className = "home";
  sec.hidden = document.documentElement.dataset.view !== "home";
  sec.innerHTML = '<h2>Accueil</h2><h3>Apps</h3><div class="home-grid" id="home-apps"></div><h3>Agents</h3><div class="home-grid" id="home-agents"></div><h3>Skills</h3><div id="home-skills"></div>';
  const grid = sec.querySelector("#home-apps"), agentsGrid = sec.querySelector("#home-agents");

  const span = (cls, text, mine) => { const s = document.createElement("span"); s.className = cls; s.textContent = text; if (mine) s.dataset.noi18n = ""; return s; };
  // A card is a div: it holds the pencil button, and a button may not hold another one.
  function card({ face, name, role, text, mine, open, edit, editLabel }) {
    const c = document.createElement("div");
    c.className = "home-card";
    c.tabIndex = 0;
    c.setAttribute("role", "button");
    const head = document.createElement("div");
    head.className = "home-card-head";
    head.append(face);
    const who = document.createElement("span");
    who.className = "home-card-who";
    const b = document.createElement("b");
    b.dataset.noi18n = "";
    b.textContent = name;
    who.append(b);
    if (role) who.append(span("home-card-role", role));
    head.append(who);
    c.append(head, span("home-card-text", text, mine));
    if (edit) {
      const pen = document.createElement("button");
      pen.type = "button";
      pen.className = "icon-btn home-card-edit";
      pen.title = editLabel;
      pen.setAttribute("aria-label", editLabel);
      pen.innerHTML = PENCIL;
      pen.addEventListener("click", (e) => { e.stopPropagation(); edit(); });
      c.append(pen);
    }
    c.addEventListener("click", open);
    c.addEventListener("keydown", (e) => { if (e.target === c && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); open(); } });
    return c;
  }
  const tabIcon = (tab) => {
    const ic = document.createElement("span");
    ic.className = "home-card-ic";
    const svg = document.getElementById(tab) && document.getElementById(tab).querySelector("svg");
    if (svg) { const k = svg.cloneNode(true); k.setAttribute("width", 24); k.setAttribute("height", 24); ic.appendChild(k); }
    return ic;
  };
  const appIcon = (id, tab) => {
    if (id !== "assistant" && id !== "planification") return tabIcon(tab);
    const ic = document.createElement("span"); ic.className = "home-card-ic";
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24"); svg.setAttribute("width", "24"); svg.setAttribute("height", "24");
    svg.setAttribute("fill", "none"); svg.setAttribute("stroke", "currentColor"); svg.setAttribute("stroke-width", "1.8"); svg.setAttribute("stroke-linecap", "round"); svg.setAttribute("stroke-linejoin", "round"); svg.setAttribute("aria-hidden", "true");
    svg.innerHTML = id === "assistant" ? '<rect x="4" y="7" width="16" height="12" rx="3"/><path d="M9 7V5h6v2M9 12h.01M15 12h.01M9 16h6"/>' : '<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M16 3v4M8 3v4M3 10h18M8 14l2 2 5-4"/>';
    ic.append(svg); return ic;
  };

  function render() {
    grid.innerHTML = ""; agentsGrid.innerHTML = "";
    const I = window.Identity;
    for (const c of CARDS) {
      grid.appendChild(card({
        face: appIcon(c.id, c.tab), name: c.name, role: "", text: c.text,
        open: () => c.id === "planification" ? (window.openPlanification ? window.openPlanification() : window.openSetup && window.openSetup("", "planif")) : c.id === "assistant" ? window.openAssistant() : c.id === "focus" ? window.openFocus && window.openFocus() : window.showView(c.id === "reunion" ? "notes" : "dialog"),
        edit: () => window.openAppSettings && window.openAppSettings(c.id), editLabel: T("Réglages de l'app"),
      }));
    }
    if (I) {
      const jarvis = I.get("jarvis");
      agentsGrid.appendChild(card({ face: I.avatarEl(jarvis, 48), name: jarvis.name, text: jarvis.personality || "Assistant personnel", mine: true,
        open: () => window.showView("dialog"), edit: () => I.edit("jarvis"), editLabel: T("Modifier l'agent") }));
    }
    for (const a of (I ? I.list().agents : [])) {
      const attended = a.triggers.some((t) => t.type === "manual" || t.type === "shortcut");
      agentsGrid.appendChild(card({
        face: I.avatarEl(a, 48), name: a.name, role: a.enabled ? "" : T("en pause"), text: a.persona.split(/(?<=[.!?])\s/)[0], mine: true,
        open: () => { if (attended && a.enabled) { window.showView("dialog"); if (window.activateAgent) window.activateAgent(a.id); } else if (window.openAgentForm) window.openAgentForm(a.id); },
        edit: () => window.openAgentForm && window.openAgentForm(a.id), editLabel: T("Modifier l'agent"),
      }));
    }
    const add = document.createElement("button");
    add.type = "button";
    add.className = "home-card home-card-add";
    add.append(span("home-card-ic", "+"), span("home-card-add-name", "Ajouter un agent"), span("home-card-text", "Pars d'un exemple pensé pour ton ordinateur, ou d'une page blanche."));
    add.addEventListener("click", () => window.openAgentExamples && window.openAgentExamples());
    agentsGrid.appendChild(add);
    renderSkills();
  }
  function renderSkills() { if (window.refreshCasquettes) window.refreshCasquettes(); }
  // The Assistant (#251): on Windows, Jarvis.exe captures the window used before Jarvis and opens the Assistant's window;
  // elsewhere a popup, where the user captures the screen. question: words said after its name (#247).
  window.openAssistant = async (question) => {
    const pop = window.JARVIS_OS !== "win" ? window.open("/assistant.html", "jarvis-assistant", "popup,width=440,height=640") : null;
    const r = await fetch("/api/assistant/open", { method: "POST", headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: JSON.stringify({ question: question || "" }) }).then((x) => x.json()).catch(() => ({}));
    if (r.error) alert(r.error);
    else if (pop) pop.focus();
  };
  render();
  if (window.Identity) window.Identity.onChange(render);
  $("notes").parentNode.insertBefore(sec, $("notes"));
  const skills = $("home-skills");
  if ($("casq-block")) skills.appendChild($("casq-block"));
  if ($("casq-form")) skills.appendChild($("casq-form"));
  $("home-btn").addEventListener("click", () => { window.showView("home"); renderSkills(); });
  window.openAppSettings = async (id) => {
    const modal = $("app-settings"); modal.hidden = false;
    const names = { dialogue: "Dialogue", reunion: "Réunion", focus: "Focus", assistant: "Assistant", planification: "Planification" };
    $("app-settings-title").textContent = "Réglages de " + names[id];
    await window.ChainUi.mountAppModels($("app-model-editor"), id);
  };
  $("app-settings-x").addEventListener("click", () => { $("app-settings").hidden = true; });
  $("app-settings").addEventListener("click", e => { if (e.target === $("app-settings")) $("app-settings").hidden = true; });
})();
