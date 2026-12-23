// "Inspiration", under the skills: skills of popular GitHub repositories. Asked only on a click. A skill
// is someone else's text that will instruct the AI: it is shown whole before it can be installed.
(() => {
  const host = document.getElementById("set-skills") || document.querySelector('[data-sec="skills"].set-sec');
  if (!host) return;
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const btn = (cls, text) => { const b = el("button", cls, text); b.type = "button"; return b; };
  async function api(path, body) {
    try {
      const r = await fetch("/api/inspiration" + path, { method: body ? "POST" : "GET", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }

  const block = el("div", "hi-block");
  const show = btn("pill-btn", "Voir les skills du moment");
  const msg = el("p", "warn small");
  msg.setAttribute("role", "status");
  const ul = el("ul", "tools-list");
  block.append(el("h3", "", "Inspiration"),
    el("p", "muted small", "Jusqu'à 50 skills tirés des dépôts GitHub les plus étoilés (les étoiles sont celles du dépôt). Nemos ne les a pas vérifiés : lis chacun avant de l'installer. Seul son texte est gardé, aucun script n'est téléchargé ni exécuté."),
    show, msg, ul);
  host.append(block);

  function row(item) {
    const li = el("li", "hi-skill");
    const head = el("div", "tool-item");
    const info = el("div", "hi-info");
    info.append(own("strong", "", item.name));
    if (item.about) info.append(own("div", "muted small", item.about));
    const meta = el("div", "muted small");
    const link = own("a", "", item.repo);
    link.href = item.url;
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    meta.append(link, own("span", "", " · ★ " + item.stars));
    info.append(meta);
    const install = btn("pill-btn", item.installed ? "Installé" : "Installer");
    install.disabled = item.installed;
    head.append(info, install);
    li.append(head);
    install.addEventListener("click", async () => {
      install.disabled = true;
      const p = await api("/preview", { id: item.id });
      if (p.error) { install.disabled = false; li.querySelector(".hi-preview")?.remove(); const w = el("div", "hi-preview"); w.append(el("p", "warn small", p.error)); li.append(w); return; }
      li.querySelector(".hi-preview")?.remove();
      const box = el("div", "hi-preview");
      const text = own("pre", "hi-text", p.text);
      text.tabIndex = 0;
      const status = el("p", "warn small");
      status.setAttribute("role", "status");
      const ok = btn("pill-btn primary", "Installer ce skill");
      const no = btn("btn-ghost", "Annuler");
      const actions = el("div", "row");
      actions.append(no, ok);
      box.append(el("p", "small", "Voici le texte que l'IA suivra quand elle prendra ce skill. Il vient d'un tiers, Nemos ne l'a pas vérifié."), text, status, actions);
      li.append(box);
      no.addEventListener("click", () => { box.remove(); install.disabled = false; install.focus(); });
      ok.addEventListener("click", async () => {
        ok.disabled = true;
        const r = await api("/install", { id: item.id, sha: p.sha });
        if (r.error) { ok.disabled = false; status.textContent = T(r.error); return; }
        item.installed = true;
        install.textContent = T("Installé");
        box.remove();
        if (r.truncated) msg.textContent = T("consigne coupée à 12 000 caractères");
        if (window.refreshCasquettes) window.refreshCasquettes();
      });
    });
    return li;
  }

  show.addEventListener("click", async () => {
    show.disabled = true;
    msg.textContent = T("Recherche sur GitHub… (jusqu'à une minute)");
    const r = await api("");
    show.disabled = false;
    if (r.error) { msg.textContent = T(r.error); return; }
    msg.textContent = r.message ? T(r.message) : "";
    ul.replaceChildren(...r.items.map(row));
    show.hidden = r.items.length > 0;
  });

  // the skill form and the Claude Code scan take the whole section
  const view = document.getElementById("casq-view");
  if (view) new MutationObserver(() => { block.hidden = view.hidden; }).observe(view, { attributes: true, attributeFilter: ["hidden"] });
})();
