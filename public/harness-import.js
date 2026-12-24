// "Importer depuis Hermes, OpenClaw…": offers what the other assistants of this computer hold, in the
// settings next to the code tools' folder, and on the first launch when something is found. The server
// masks the keys; nothing is imported until an item is ticked and the button clicked.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const btn = (cls, text) => { const b = el("button", cls, text); b.type = "button"; return b; };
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
    cb.disabled = item.already || !!item.unsupported;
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
    if (item.already) {
      const ok = el("span", "hi-check", "✓");
      ok.setAttribute("aria-hidden", "true");
      label.append(ok, info);
      label.classList.add("hi-in");
    } else label.append(cb, info);
    li.append(label);
    return li;
  }

  function list(box, harnesses, onDone) {
    box.innerHTML = "";
    box.append(el("p", "muted small", "Coche ce que tu veux copier dans Nemos. Les fichiers des autres applis ne sont pas modifiés, rien n'est remplacé, et les connexions par abonnement ne sont pas reprises."));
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
    const foot = el("div", "row save-row");
    const msg = el("span", "ok-msg");
    msg.setAttribute("role", "status");
    const go = btn("pill-btn primary", "Importer la sélection");
    go.disabled = !box.querySelector("input:enabled");   // everything is already in Nemos
    foot.append(msg, go);
    box.append(foot);
    go.addEventListener("click", async () => {
      const ids = [...box.querySelectorAll("input:checked")].map((c) => c.value);
      if (!ids.length) { msg.textContent = T("Coche au moins un élément."); return; }
      go.disabled = true;
      msg.textContent = T("Import en cours…");
      const r = await api("POST", { ids });
      if (r.error) { go.disabled = false; msg.textContent = T(r.error); return; }
      const again = await api("GET");
      if (!again.error) list(box, again.harnesses, onDone);
      const done = el("p", "ok-msg");
      done.append(el("span", "", "Import terminé."), " ", own("span", "", String(r.added)));
      box.append(done);
      for (const e of r.errors) box.append(own("p", "warn small", e));
      onDone();
    });
  }

  const refresh = () => { if (window.refreshCasquettes) window.refreshCasquettes(); };

  // ---- settings ----
  const section = document.getElementById("app-harnais");
  if (section) {
    const block = el("div", "hi-block");
    block.append(el("h3", "", "Importer depuis un autre assistant"),
      el("p", "muted small", "Hermes Agent, OpenClaw, OpenCode, Goose, Cline : Nemos peut reprendre leurs connexions d'IA, agents, skills et connecteurs."));
    const search = btn("pill-btn", "Chercher sur cet ordinateur");
    const out = el("div");
    block.append(search, out);
    section.append(block);
    search.addEventListener("click", async () => {
      search.disabled = true;
      out.replaceChildren(el("p", "muted small", "Recherche sur cet ordinateur…"));
      const r = await api("GET");
      search.disabled = false;
      if (r.error) out.replaceChildren(el("p", "warn small", r.error));
      else if (!r.harnesses.length) out.replaceChildren(el("p", "muted small", "Rien à importer sur cet ordinateur."));
      else list(out, r.harnesses, refresh);
    });
  }

  // ---- first launch: a card on the step of the other tools, only when there is something ----
  const welcome = $("welcome");
  const step = $("wel-import");
  let offered = false;
  async function offer() {
    if (offered || !step || welcome.hidden) return;
    offered = true;
    const r = await api("GET");
    if (r.error || !r.harnesses.some((h) => h.items.some((i) => !i.already && !i.unsupported))) return;
    const card = el("div", "hi-block");
    const found = el("p", "small");
    found.append(el("span", "", "À importer dans Nemos (connexions d'IA, agents, connecteurs) :"), " ", own("strong", "", r.harnesses.map((h) => h.label).join(", ")));
    const see = btn("pill-btn", "Voir ce que je peux importer");
    const out = el("div", "hi-scroll");
    see.addEventListener("click", () => { see.hidden = true; list(out, r.harnesses, refresh); });
    card.append(found, see, out);
    step.append(card);
  }
  if (welcome) new MutationObserver(offer).observe(welcome, { attributes: true, attributeFilter: ["hidden"] });
  offer();
})();
