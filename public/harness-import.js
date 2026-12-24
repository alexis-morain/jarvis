// "Importer depuis Hermes, OpenClaw…": offers what the other assistants of this computer hold, in the
// settings next to the code tools' folder, and on the first launch when something is found. The server
// masks the keys. Ticking an item imports it at once, unticking takes it back.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  async function api(method, body) {
    try {
      const r = await fetch("/api/harness-import", { method, headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }

  const KINDS = [["ai", "Connexions d'IA"], ["agent", "Agents"], ["skill", "Skills"], ["mcp", "Connecteurs (MCP)"]];

  const DONE = { ai: "Connexion importée", agent: "Agent importé", skill: "Skill importé", mcp: "Connecteur importé" };

  function row(item) {
    const li = el("li", "tool-item");
    const label = el("label", "check-row");
    const cb = el("input");
    cb.type = "checkbox";
    cb.value = item.id;
    cb.checked = item.already;
    // what was in Nemos before the import, or was changed since, is removed from its own page only
    cb.disabled = !!item.unsupported || (item.already && !item.removable);
    const info = el("div", "hi-info");
    const head = el("div", "hi-name");
    head.append(own("strong", "", item.name));
    if (item.already) head.append(el("span", "tag-chip small hi-done", DONE[item.kind]));
    info.append(head);
    const detail = [item.key, item.url, item.model, item.about].filter(Boolean).join(" · ");
    if (detail) info.append(own("div", "muted small", detail));
    if (item.secrets && item.secrets.length) {
      const d = el("div", "muted small");
      d.append(el("span", "", "Secrets copiés dans MES_CLES.txt :"), " ", own("span", "", item.secrets.join(", ")));
      info.append(d);
    }
    const note = item.unsupported === "oauth" ? "Connecte-le plutôt depuis Réglages > Connecteurs." : item.unsupported ? "Type de serveur pas pris en charge (seuls stdio et HTTP le sont)." : "";
    if (note) info.append(el("div", "muted small", note));
    if (item.disabled) info.append(el("div", "muted small", "Désactivé dans l'autre appli."));
    if (item.cut) info.append(el("div", "muted small", "Consigne coupée à 2 000 caractères."));
    if (item.already) label.classList.add("hi-in");
    label.append(cb, info);
    li.append(label);
    return li;
  }

  function list(box, harnesses, onDone) {
    box.innerHTML = "";
    box.append(el("p", "muted small", "Coche pour copier dans Nemos, décoche pour retirer. Les fichiers des autres applis ne sont pas modifiés, rien n'est remplacé, et les connexions par abonnement ne sont pas reprises."));
    for (const h of harnesses) {
      box.append(own("h4", "", h.label));
      for (const [kind, title] of KINDS) {
        const items = h.items.filter((i) => i.kind === kind);
        if (!items.length) continue;
        box.append(el("p", "muted small", title));
        const ul = el("ul", "tools-list");
        for (const i of items) ul.append(row(i));
        box.append(ul);
      }
    }
    const msg = el("p", "ok-msg");
    msg.setAttribute("role", "status");
    box.append(msg);
    box.onchange = async (e) => {
      const cb = e.target, id = cb.value, on = cb.checked;
      for (const c of box.querySelectorAll("input")) c.disabled = true;   // one at a time
      msg.textContent = T(on ? "Import en cours…" : "Retrait en cours…");
      const r = await api("POST", on ? { ids: [id] } : { remove: [id] });
      const again = await api("GET"), top = box.scrollTop;
      if (!again.error) list(box, again.harnesses, onDone);
      box.scrollTop = top;
      const same = [...box.querySelectorAll("input")].find((c) => c.value === id);
      if (same) { if (again.error) { same.checked = !on; } same.focus({ preventScroll: true }); }
      if (window.LeftPanel) window.LeftPanel.refresh();   // an agent may have come or gone
      const errors = [r.error, again.error, ...(r.errors || [])].filter(Boolean);
      for (const x of new Set(errors)) box.append(el("p", "warn small", x));
      if (!errors.length) box.querySelector(".ok-msg").textContent = T(on ? "✓ Importé." : "✓ Retiré.");
      onDone();
    };
  }

  const refresh = () => { if (window.refreshCasquettes) window.refreshCasquettes(); };

  // ---- settings ----
  const section = document.getElementById("app-harnais");
  if (section) {
    const block = el("div", "hi-block");
    block.append(el("h3", "", "Importer depuis un autre assistant"),
      el("p", "muted small", "Hermes Agent, OpenClaw, OpenCode, Goose, Cline : Nemos peut reprendre leurs connexions d'IA, agents, skills et connecteurs."));
    const out = el("div");
    block.append(out);
    section.append(block);
    // read again each time the page shows: the other tools change on their own
    new IntersectionObserver(async (seen) => {
      if (!seen.some((x) => x.isIntersecting)) return;
      if (!out.childElementCount) out.append(el("p", "muted small", "Recherche sur cet ordinateur…"));
      const r = await api("GET");
      if (r.error) out.replaceChildren(el("p", "warn small", r.error));
      else if (!r.harnesses.length) out.replaceChildren(el("p", "muted small", "Rien à importer sur cet ordinateur."));
      else list(out, r.harnesses, refresh);
    }).observe(block);
  }

  // ---- first launch: a card on the step of the other tools, only when there is something ----
  const welcome = $("welcome");
  const step = $("wel-import");
  let offered = false;
  async function offer() {
    if (offered || !step || welcome.hidden) return;
    offered = true;
    const r = await api("GET");
    if (r.error || !r.harnesses.some((h) => h.items.some((i) => !i.unsupported))) return;
    const card = el("div", "hi-block");
    const found = el("p", "small");
    found.append(el("span", "", "À importer dans Nemos (connexions d'IA, agents, connecteurs) :"), " ", own("strong", "", r.harnesses.map((h) => h.label).join(", ")));
    const out = el("div", "hi-scroll");
    list(out, r.harnesses, refresh);
    card.append(found, out);
    step.append(card);
  }
  if (welcome) new MutationObserver(offer).observe(welcome, { attributes: true, attributeFilter: ["hidden"] });
  offer();
})();
