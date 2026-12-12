// Home page (#236): the small house button of the top bar opens one card per agent. The four built-in ones open
// their tab; the added ones (agents.json) open the Dialogue with that agent. Each card shows the agent's identity
// (identity.js: name, avatar) and a pencil to change it; "+ Ajouter un agent" starts from an example.
(function () {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const CARDS = [
    { id: "reunion", tab: "view-notes", view: "notes", text: "Enregistre tes réunions et retrouve la transcription et des notes claires." },
    { id: "dialogue", tab: "view-dialog", view: "dialog", text: "Parle à Jarvis ou écris-lui : il répond, rappelle et agit pour toi." },
    { id: "notes", tab: "view-perso", view: "perso", text: "Écris ou dicte tes notes personnelles, rangées au même endroit." },
    { id: "focus", tab: "focus-btn", text: "Découpe une tâche en étapes et reste concentré, minuteur compris." },
    { id: "assistant", tab: "home-btn", text: "Ctrl + clic sur la petite sphère : il regarde ta fenêtre et rédige un brouillon pour toi." },
  ];
  const ROLES = { reunion: "Réunions", dialogue: "Dialogue", notes: "Notes", focus: "Focus", assistant: "Assistant" };
  const PENCIL = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/></svg>';
  const sec = document.createElement("section");
  sec.id = "home";
  sec.className = "home";
  sec.hidden = document.documentElement.dataset.view !== "home";
  sec.innerHTML = '<h2>Accueil</h2><p class="home-sub">Choisis un agent pour commencer.</p><div class="home-grid"></div>';
  const grid = sec.querySelector(".home-grid");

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

  function render() {
    grid.innerHTML = "";
    const I = window.Identity;
    for (const c of CARDS) {
      // only Jarvis is an agent since #309: the other cards are apps, until the home page is redone (#310)
      const agent = c.id === "dialogue" && I;
      const it = agent ? I.get("jarvis") : { name: ROLES[c.id] };
      grid.appendChild(card({
        face: agent ? I.avatarEl(it, 48) : tabIcon(c.tab), name: it.name, role: agent ? ROLES[c.id] : "", text: c.text,
        // Focus is a window, not a view: it opens over the home page as it does over any tab
        open: () => (c.view ? window.showView(c.view) : c.id === "assistant" ? window.openAssistant() : window.openFocus && window.openFocus()),
        edit: agent ? () => I.edit("jarvis") : null, editLabel: T("Personnaliser l'agent"),
      }));
    }
    for (const a of (I ? I.list().agents : [])) {
      const attended = a.triggers.some((t) => t.type === "manual" || t.type === "shortcut");
      grid.appendChild(card({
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
    grid.appendChild(add);
  }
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
  $("home-btn").addEventListener("click", () => window.showView("home"));
})();
