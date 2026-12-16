// Activity window (#507): a click on "Activité", at the bottom of the home page, shows what Jarvis and the agents did,
// over the home page. Server side: activity.js (GET /api/activity), which never keeps the content of a message nor a key.
(() => {
  const home = document.getElementById("home");
  if (!home) return;
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const TYPES = { ordinateur: "Ordinateur", fichiers: "Fichiers", commande: "Commandes", web: "Web et navigateur", mcp: "Outils externes", envoi: "Envois", agent: "Agents" };
  const STATUS = { ok: "Fait", error: "Échec", refused: "Refusé", cancelled: "Annulé" };
  const SHOWN = 300;
  let items = [];

  const open = el("button", "pill-btn", "Activité");
  open.type = "button";
  open.id = "activity-open";
  const foot = el("div", "home-foot");
  foot.append(open);
  home.append(foot);

  const modal = el("div", "modal");
  modal.id = "activity";
  modal.hidden = true;
  const box = el("div", "modal-box act-box");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  box.setAttribute("aria-labelledby", "activity-title");
  const x = el("button", "icon-btn modal-x", "×");
  x.type = "button";
  x.setAttribute("aria-label", "Fermer");
  const title = el("h2", "", "Activité");
  title.id = "activity-title";
  const pick = (label) => { const s = el("select"); s.setAttribute("aria-label", label); s.addEventListener("change", render); return s; };
  const byAgent = pick("Agent"), byType = pick("Type d'action"), byHow = pick("Validation");
  for (const [v, l] of [["", "Validées ou non"], ["auto", "Sans me demander"], ["moi", "Validées par moi"]]) byHow.add(new Option(l, v));
  byType.add(new Option("Toutes les actions", ""));
  for (const [v, l] of Object.entries(TYPES)) byType.add(new Option(l, v));
  const filters = el("div", "row act-filters"), list = el("div", "act-list");
  filters.append(byHow, byAgent, byType);
  box.append(x, title, el("p", "muted small", "Ce que Jarvis et les agents ont fait ces 90 derniers jours. Le contenu des messages et les clés n'y sont jamais notés."), filters, list);
  modal.append(box);
  document.body.append(modal);

  const close = () => { modal.hidden = true; open.focus(); };
  x.addEventListener("click", close);
  modal.addEventListener("click", (e) => { if (e.target === modal) close(); });
  modal.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } });

  function render() {
    list.replaceChildren();
    const found = items.filter((i) => (!byAgent.value || i.agent === byAgent.value) && (!byType.value || i.type === byType.value) && (!byHow.value || i.auto === (byHow.value === "auto")));
    if (!found.length) { list.append(el("p", "muted", items.length ? "Aucune action avec ces filtres." : "Rien pour l'instant : les prochaines actions s'afficheront ici.")); return; }
    const today = new Date().toDateString();
    let day = "", ul = null;
    for (const i of found.slice(0, SHOWN)) {
      const at = new Date(i.at);
      if (at.toDateString() !== day) {
        day = at.toDateString();
        list.append(day === today ? el("h3", "", "Aujourd'hui") : own("h3", "", at.toLocaleDateString(window.LOCALE || "fr-FR", { weekday: "long", day: "numeric", month: "long" })));
        ul = el("ul", "act-day");
        list.append(ul);
      }
      const li = el("li", "act-item act-" + i.status);
      const what = el("div", "act-what");
      const name = el("div");
      // a name given by the user or by a service is not translated; one of Jarvis's own actions is
      name.append(i.type === "mcp" || i.type === "envoi" ? own("strong", "", i.what) : el("strong", "", i.what));
      if (i.target) name.append(own("span", "muted", " · " + i.target));
      const meta = el("div", "muted small");
      meta.append(own("span", "", i.agent + " · "), el("span", "", TYPES[i.type] || i.type), " · ", el("span", "", i.auto ? "sans te demander" : "validé par toi"));
      what.append(name, meta);
      li.append(own("time", "muted small", at.toLocaleTimeString(window.LOCALE || "fr-FR", { hour: "2-digit", minute: "2-digit" })), what, el("span", "act-status small", STATUS[i.status] || STATUS.ok));
      ul.append(li);
    }
    if (found.length > SHOWN) list.append(own("p", "muted small", T("Les 300 plus récentes sont affichées.")));
  }

  open.addEventListener("click", async () => {
    modal.hidden = false;
    x.focus();
    list.replaceChildren(el("p", "muted", "Chargement…"));
    try {
      const r = await (await fetch("/api/activity", { headers: { "X-Jarvis": "1" } })).json();
      items = r.items || [];
    } catch (_) { list.replaceChildren(el("p", "warn", "Impossible de joindre le moteur de Jarvis.")); return; }
    const was = byAgent.value;
    byAgent.replaceChildren(new Option("Tous les agents", ""));
    for (const a of [...new Set(items.map((i) => i.agent))].sort()) { const o = new Option(a, a); o.dataset.noi18n = ""; byAgent.add(o); }
    byAgent.value = [...byAgent.options].some((o) => o.value === was) ? was : "";
    render();
  });
})();
