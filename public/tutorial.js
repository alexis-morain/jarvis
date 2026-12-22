// Mini-tutorial: 5 short cards on the main features, shown once right after the guided first launch
// (welcome.js) closes; it can be replayed from Settings > General.
// Texts are written in French like the rest of the page: i18n.js translates them.
(function () {
  const OS = /Win/i.test(navigator.platform) ? "win" : /Mac/i.test(navigator.platform) ? "mac" : "linux";
  const KEY = "jarvis.tutorial";
  const ROOT = document.documentElement;
  const svg = (paths) => '<svg viewBox="0 0 48 48" width="64" height="64" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + paths + "</svg>";
  const CARDS = [
    { // 1. talk to Jarvis
      icon: svg('<rect x="17" y="6" width="14" height="24" rx="7"/><path d="M10 22v2a14 14 0 0 0 28 0v-2"/><path d="M24 38v6"/><path d="M17 44h14"/>'),
      title: "Parle à Jarvis",
      text: () => OS === "win" || window.JARVIS_KEYS
        ? "Maintiens Ctrl + Espace, parle, puis relâche : Jarvis t'écoute et te répond, depuis n'importe quelle fenêtre."
        : "Clique sur la sphère, puis parle : Jarvis t'écoute et te répond à voix haute. Tu peux aussi lui écrire.",
    },
    { // 2. dictation everywhere (Wayland keeps the keys of the other apps to itself)
      icon: svg('<rect x="5" y="12" width="38" height="24" rx="4"/><path d="M12 20h2"/><path d="M19 20h2"/><path d="M26 20h2"/><path d="M33 20h3"/><path d="M14 28h20"/>'),
      title: "Dicte partout",
      text: () => OS === "win" || window.JARVIS_KEYS
        ? "Clique dans un champ, d'une autre application ou de Jarvis, maintiens Ctrl + Windows et parle : le texte s'écrit là où est ton curseur."
        : "Sous Wayland, la dictée dans les autres applications demande une session X11. Ici, clique sur la sphère et parle.",
    },
    { // 3. meeting notes
      icon: svg('<path d="M12 5h17l9 9v29H12z"/><path d="M29 5v9h9"/><path d="M18 24h14"/><path d="M18 30h14"/><path d="M18 36h8"/>'),
      title: "Des notes de réunion toutes seules",
      text: () => "L'onglet Réunions s'ouvre au lancement : Jarvis transcrit ta réunion en direct, en écrit un résumé et en tire les tâches à faire.",
    },
    { // 4. calendar / focus
      icon: svg('<rect x="6" y="9" width="36" height="33" rx="4"/><path d="M6 19h36"/><path d="M15 5v8"/><path d="M33 5v8"/><circle cx="24" cy="30" r="6"/><circle cx="24" cy="30" r="1.5"/>'),
      title: "Agenda et mode focus",
      text: () => "Relié dans les réglages, ton agenda place tes prochains rendez-vous dans Réunion, prêts pour tes notes. L'onglet Focus découpe une tâche en étapes pour rester concentré.",
    },
    { // 5. connectors
      icon: svg('<path d="M20 28 28 20"/><path d="M26 14l3-3a8 8 0 0 1 11 11l-3 3"/><path d="M22 34l-3 3A8 8 0 0 1 8 26l3-3"/>'),
      title: "Branche tes outils",
      text: () => "Envoie un compte rendu sur Slack ou Teams, par e-mail, dans Notion… Branche tes outils dans les réglages : rien ne part avant ton clic.",
    },
  ];

  let box = null, idx = 0, opener = null;
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt) e.textContent = txt; return e; };

  function build() {
    box = el("div", "modal");
    box.id = "tutorial";
    box.hidden = true;
    const card = el("div", "modal-box tuto-box");
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-modal", "true");
    card.setAttribute("aria-labelledby", "tuto-title");
    card.setAttribute("aria-describedby", "tuto-text");
    const dots = el("ol", "wel-dots tuto-dots");
    dots.setAttribute("aria-hidden", "true");
    for (let i = 0; i < CARDS.length; i++) dots.appendChild(el("li"));
    const count = el("p", "tuto-count muted small");
    count.id = "tuto-count";
    count.setAttribute("data-noi18n", "");
    const art = el("div", "tuto-art");
    art.id = "tuto-art";
    const title = el("h2"); title.id = "tuto-title";
    const text = el("p", "tuto-text"); text.id = "tuto-text";
    const foot = el("div", "modal-foot wel-foot tuto-foot");
    const skip = el("button", "link-btn", "Passer"); skip.type = "button"; skip.id = "tuto-skip";
    const back = el("button", "link-btn", "Précédent"); back.type = "button"; back.id = "tuto-back";
    const next = el("button", "pill-btn primary", "Suivant"); next.type = "button"; next.id = "tuto-next";
    foot.append(skip, back, next);
    card.append(dots, count, art, title, text, foot);
    box.appendChild(card);
    document.body.appendChild(box);
    skip.addEventListener("click", close);
    back.addEventListener("click", () => go(idx - 1));
    next.addEventListener("click", () => (idx === CARDS.length - 1 ? close() : go(idx + 1)));
  }

  function go(i) {
    if (i < 0 || i >= CARDS.length) return;
    idx = i;
    const c = CARDS[i];
    box.querySelector("#tuto-art").innerHTML = c.icon;
    box.querySelector("#tuto-title").textContent = c.title;
    box.querySelector("#tuto-text").textContent = c.text();
    box.querySelector("#tuto-count").textContent = (i + 1) + " / " + CARDS.length;
    box.querySelectorAll(".tuto-dots li").forEach((li, n) => li.classList.toggle("on", n <= i));
    const last = i === CARDS.length - 1;
    box.querySelector("#tuto-next").textContent = last ? "C'est parti !" : "Suivant";
    box.querySelector("#tuto-skip").hidden = last;
    box.querySelector("#tuto-back").hidden = i === 0;
    box.querySelector("#tuto-next").focus();
  }

  function onKey(e) {
    if (!box || box.hidden) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
    else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
      const fwd = (e.key === "ArrowRight") !== (ROOT.dir === "rtl");
      e.preventDefault();
      if (fwd) { if (idx === CARDS.length - 1) close(); else go(idx + 1); } else go(idx - 1);
    } else if (e.key === "Tab") {   // keep the focus inside the card
      const f = Array.from(box.querySelectorAll("button")).filter((b) => !b.hidden);
      if (!f.length) return;
      const first = f[0], last = f[f.length - 1];
      if (!box.contains(document.activeElement)) { e.preventDefault(); first.focus(); }
      else if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    }
  }

  function show() {
    if (!box) build();
    if (!box.hidden) return;
    opener = document.activeElement;
    localStorage.setItem(KEY, "done");   // seen once, whether finished or skipped
    ROOT.classList.add("tutoring");      // the update card and tips wait until the tutorial is closed
    box.hidden = false;
    document.addEventListener("keydown", onKey, true);
    go(0);
  }
  function close() {
    if (!box || box.hidden) return;
    box.hidden = true;
    ROOT.classList.remove("tutoring");
    document.removeEventListener("keydown", onKey, true);
    if (opener && opener.focus && document.contains(opener)) opener.focus();
    opener = null;
  }

  window.openTutorial = show;
  // right after the first-launch guide closes, once
  document.addEventListener("jarvis:welcome-closed", () => { if (localStorage.getItem(KEY) !== "done") show(); });
  const again = document.getElementById("tutorial-again");
  if (again) again.addEventListener("click", () => { const s = document.getElementById("setup"); if (s) s.hidden = true; show(); });
})();
