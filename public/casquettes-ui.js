// Casquettes (#302): the list and the form in the Agents window. A casquette is an expertise (SEO, marketing lead…)
// that Jarvis, the Assistant or an added agent wears when a request calls for it; the server keeps them (casquettes.js).
(() => {
  const $ = (id) => document.getElementById(id);
  if (!$("casq-block")) return;
  const T = (s) => (window.tr ? window.tr(s) : s);
  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
  }
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const btn = (cls, text) => { const b = el("button", cls, text); b.type = "button"; return b; };

  let items = [];
  let agents = { builtin: [], agents: [], models: [] };
  const FEW = 3;          // shown before "Voir tout" (#554)
  let showAll = false;
  let editing = null;   // the casquette being edited, or {} for a new one

  // the agents that talk with someone: Jarvis, the Assistant and the added ones
  const wearers = () => [
    ...agents.builtin.map((b) => ({ id: b.id, name: b.name })),
    ...agents.agents.map((a) => ({ id: a.id, name: a.name })),
  ];
  const nameOf = (id) => (wearers().find((w) => w.id === id) || {}).name || id;

  async function load() {
    const [c, a] = await Promise.all([api("GET", "/api/casquettes"), api("GET", "/api/agents")]);
    if (!c.error) items = c.items || [];
    if (!a.error) agents = a;
    render();
  }
  window.refreshCasquettes = load;

  function render() {
    const ul = $("casq-list");
    ul.innerHTML = "";
    if (!items.length) { ul.append(el("li", "muted small", "Aucun skill pour l'instant.")); return; }
    for (const c of showAll ? items : items.slice(0, FEW)) {
      const li = el("li", "tool-item");
      const info = el("div");
      info.style.minWidth = "0";
      const name = el("strong");
      if (c.icon) name.append(own("span", "", c.icon + " "));
      name.append(own("span", "", c.name));
      info.append(name);
      // descriptions imported before #554 stop at 120 characters, often inside a word
      if (c.about) info.append(own("div", "muted small", c.about.length === 120 && !/[.!?…]$/.test(c.about) ? window.Frontmatter.oneLine(c.about + "x", 120) : c.about));
      // said only when it is not the rule: worn by every agent, with the usual model
      const meta = el("div", "muted small");
      if (c.agents && c.agents.length) meta.append(el("span", "", "Portée par"), " : ", own("span", "", c.agents.map(nameOf).join(", ")));
      if (c.model) meta.append(meta.childNodes.length ? " · " : "", own("span", "", c.model.model || c.model.provider));
      if (meta.childNodes.length) info.append(meta);
      const menu = el("details", "menu"), list = el("div", "menu-list"), dots = el("summary", "icon-btn", "⋯");
      dots.title = T("Autres actions"); dots.setAttribute("aria-label", T("Autres actions") + " : " + c.name); dots.dataset.noi18n = "";
      const act = (label, fn) => { const b = btn("", label); b.addEventListener("click", () => { menu.open = false; fn(); }); list.append(b); };
      act("Modifier", () => showForm(c));
      // the text before its last change, whoever made it (#513); the current one is kept, so this goes back and forth
      if (c.previous) act("Version précédente", async () => {
        if (!confirm(T("Revenir à la version précédente ? La version actuelle est gardée : tu pourras y revenir de la même façon."))) return;
        const r = await api("POST", "/api/casquettes/" + encodeURIComponent(c.id) + "/restore", {});
        if (r.error) $("casq-msg").textContent = T(r.error); else { items = r.items; render(); }
      });
      act("Supprimer", async () => {
        if (!confirm(T("Supprimer ce skill ?"))) return;
        const r = await api("DELETE", "/api/casquettes/" + encodeURIComponent(c.id));
        if (r.error) $("casq-msg").textContent = T(r.error); else { items = r.items; render(); }
      });
      menu.append(dots, list);
      menu.addEventListener("toggle", () => { if (menu.open) for (const o of ul.querySelectorAll("details.menu[open]")) if (o !== menu) o.open = false; });
      menu.addEventListener("focusout", (e) => { if (e.relatedTarget && !menu.contains(e.relatedTarget)) menu.open = false; });
      menu.addEventListener("keydown", (e) => { if (e.key === "Escape" && menu.open) { e.preventDefault(); e.stopPropagation(); menu.open = false; dots.focus(); } });
      li.append(info, menu);
      ul.append(li);
    }
    if (items.length > FEW) {
      const li = el("li", "casq-all"), b = btn("link-btn", showAll ? "Voir moins" : "Voir tout"), n = own("span", "muted", showAll ? "" : " (" + items.length + ")");
      b.setAttribute("aria-expanded", String(showAll));
      b.addEventListener("click", () => { showAll = !showAll; render(); ul.querySelector(".casq-all button").focus(); });
      li.append(b, n); ul.append(li);
    }
  }
  document.addEventListener("click", (e) => { for (const o of document.querySelectorAll("#casq-list details.menu[open]")) if (!o.contains(e.target)) o.open = false; });

  // Three views inside the block (#330): the list (shown on the home too), the Claude Code scan, the form.
  // In the Agents modal, the agent-only parts above (#agents-own) hide while the scan or the form shows.
  function setView(view) {
    $("casq-view").hidden = view !== "list";
    $("casq-claude").hidden = view !== "claude";
    $("casq-form").hidden = view !== "form";
    const own = $("agents-own");
    if (own) own.hidden = view !== "list";
  }

  function showForm(c) {
    editing = c || {};
    setView("form");
    $("cq-icon").value = editing.icon || "";
    $("cq-name").value = editing.name || "";
    $("cq-about").value = editing.about || "";
    $("cq-consigne").value = editing.consigne || "";
    $("cq-msg").textContent = "";
    const sel = $("cq-model");
    sel.innerHTML = "";
    sel.append(new Option(T("Le modèle de l'agent qui la porte"), ""));
    for (const m of agents.models || []) { const o = new Option(window.AiSetup.optionText(m), m.provider + "|" + m.model); o.dataset.noi18n = ""; sel.append(o); }
    sel.value = editing.model ? editing.model.provider + "|" + (editing.model.model || "") : "";
    const box = $("cq-agents");
    box.innerHTML = "";
    const chosen = editing.agents || [];
    for (const w of wearers()) {
      const row = el("label", "check-row");
      const cb = el("input");
      cb.type = "checkbox";
      cb.value = w.id;
      cb.checked = chosen.includes(w.id);
      row.append(cb, " ", own("span", "", w.name));
      box.append(row);
    }
    $("cq-name").focus();
  }
  function hideForm() { editing = null; setView("list"); }

  $("casq-new").addEventListener("click", () => showForm(null));

  // ---- import of local .md files from Claude (SKILL.md or plain notes): one file, one skill ----
  const importFiles = $("casq-import-files");
  $("casq-import").addEventListener("click", () => { $("casq-msg").textContent = ""; importFiles.click(); });
  // the header read by frontmatter.js, shared with the agent import and the server's scan (#446): name and
  // description (also on several lines, with > or |); the body is the consigne
  const frontmatter = (text) => window.Frontmatter.parse(text);
  // one file = one skill (#447): never cut into "suite n" skills, Jarvis wears one skill per answer. A skill of the
  // same name is updated (its agents, icon and model kept): importing again repairs a description read as ">" (#446).
  const importOne = async (name, about, body) => {
    const r = await api("POST", "/api/casquettes", { name: name.slice(0, 40), about, consigne: body, icon: "", agents: [], model: null, reimport: true });
    if (r.error) throw new Error(T(r.error));
    return r;
  };
  const cutNote = (r, name) => (r && r.truncated ? [name + " : " + T("consigne coupée à 12 000 caractères")] : []);
  importFiles.addEventListener("change", async () => {
    const files = [...importFiles.files || []];
    importFiles.value = "";
    if (!files.length) return;
    $("casq-msg").textContent = T("Import en cours…");
    let imported = 0;
    const failed = [];
    for (const file of files) {
      try {
        const parsed = frontmatter(await file.text());
        const name = (parsed.meta.name || file.name.replace(/\.(md|markdown)$/i, "")).trim();
        const about = window.Frontmatter.oneLine(parsed.meta.description, 120);
        if (!name || !parsed.body) throw new Error(T("Impossible de lire le fichier."));
        failed.push(...cutNote(await importOne(name, about, parsed.body), name));
        imported++;
      } catch (e) { failed.push(file.name + " : " + e.message); }
    }
    $("casq-msg").textContent = [imported ? T("Import terminé.") + " " + imported : "", ...failed].filter(Boolean).join(" · ") || T("Aucun skill importé.");
    load();
  });

  // ---- the skills Claude Code already wrote on this computer (#330): a read-only scan, then a checklist ----
  let claudeItems = [];
  $("casq-scan").addEventListener("click", async () => {
    $("casq-msg").textContent = T("Recherche sur cet ordinateur…");
    const r = await api("GET", "/api/casquettes/claude");
    if (r.error) { $("casq-msg").textContent = T(r.error); return; }
    claudeItems = r.items || [];
    setView("claude");
    $("casq-claude-msg").textContent = "";
    const ul = $("casq-claude-list");
    ul.innerHTML = "";
    if (!claudeItems.length) { ul.append(el("li", "muted small", "Aucun skill trouvé dans ~/.claude.")); return; }
    for (const it of claudeItems) {
      const li = el("li", "tool-item");
      const row = el("label", "check-row");
      const cb = el("input");
      cb.type = "checkbox";
      cb.value = it.file;
      row.append(cb, " ");
      const info = el("div");
      info.append(own("strong", "", it.name));
      if (it.about) info.append(own("div", "muted small", it.about));
      info.append(own("div", "muted small", it.file));
      row.append(info);
      li.append(row);
      ul.append(li);
    }
  });
  $("casq-claude-cancel").addEventListener("click", () => setView("list"));
  $("casq-claude-import").addEventListener("click", async () => {
    const chosen = [...$("casq-claude-list").querySelectorAll("input:checked")].map((cb) => claudeItems.find((it) => it.file === cb.value)).filter(Boolean);
    if (!chosen.length) { $("casq-claude-msg").textContent = T("Coche au moins un skill."); return; }
    $("casq-claude-msg").textContent = T("Import en cours…");
    let imported = 0;
    const failed = [];
    for (const it of chosen) {
      try { failed.push(...cutNote(await importOne(it.name, it.about, it.body), it.name)); imported++; }
      catch (e) { failed.push(it.name + " : " + e.message); }
    }
    $("casq-claude-msg").textContent = [imported ? T("Import terminé.") + " " + imported : "", ...failed].filter(Boolean).join(" · ") || T("Aucun skill importé.");
    load();
  });

  // ---- a skill born from the conversation ([[CREER_SKILL]] in an answer, #330): a card to confirm, never silent ----
  window.proposeCasquette = (a) => {
    if (!a || !a.name || !a.consigne) return;
    const card = el("div", "msg tool-card");
    const head = el("div", "tool-head", "Skill proposé");
    const dl = document.createElement("dl");
    dl.append(el("dt", "", "Nom"), own("dd", "", a.name));
    if (a.about) dl.append(el("dt", "", "Quand le prendre"), own("dd", "", a.about));
    const dd = own("dd", "", a.consigne);
    dd.style.whiteSpace = "pre-wrap";
    dl.append(el("dt", "", "Consigne"), dd);
    const note = el("p", "muted small", "Rien n'est créé avant ta confirmation ; tu pourras le modifier dans les Skills.");
    const actions = el("div", "tool-actions");
    const status = el("span", "tool-status");
    const no = btn("link-btn", "Annuler");
    const ok = btn("pill-btn primary", "Créer le skill");
    actions.append(status, no, ok);
    card.append(head, dl, note, actions);
    const log = $("log");
    if (log) { log.append(card); window.TurnUI.follow(log); } else card.hidden = true;
    const finish = () => { ok.remove(); no.remove(); if (window.pendingToolConfirm === confirm) window.pendingToolConfirm = null; };
    const confirm = async () => {
      ok.disabled = true;
      const r = await api("POST", "/api/casquettes", { name: a.name, about: a.about || "", consigne: a.consigne, icon: "", agents: [], model: null });
      if (r.error) { status.textContent = T(r.error); ok.disabled = false; return; }
      finish();
      card.classList.add("done");
      status.textContent = "✓ Skill créé : " + r.casquette.name;
      load();
    };
    ok.addEventListener("click", confirm);
    no.addEventListener("click", () => { finish(); card.classList.add("cancelled"); status.textContent = "Annulé."; });
    window.pendingToolConfirm = confirm;
  };

  // ---- a skill born from the conversation: "→ Skill" under an answer (app.js) opens the form prefilled ----
  window.openSkillFromConversation = ({ question = "", answer = "" } = {}) => {
    if (window.showView) window.showView("home");
    if (window.refreshCasquettes) window.refreshCasquettes();
    setTimeout(() => showForm({
      name: (question || "Nouveau skill").slice(0, 40),
      consigne: (question ? `Quand il demande « ${question} », réponds dans cet esprit :\n\n` : "") + answer,
    }), 0);
  };

  $("cq-cancel").addEventListener("click", hideForm);
  $("casq-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const [provider, model] = $("cq-model").value ? $("cq-model").value.split("|") : ["", ""];
    const body = {
      icon: $("cq-icon").value, name: $("cq-name").value, about: $("cq-about").value, consigne: $("cq-consigne").value,
      model: provider ? { provider, model } : null,
      agents: [...$("cq-agents").querySelectorAll("input:checked")].map((x) => x.value),
    };
    const r = editing && editing.id ? await api("PUT", "/api/casquettes/" + encodeURIComponent(editing.id), body) : await api("POST", "/api/casquettes", body);
    if (r.error) { $("cq-msg").textContent = T(r.error); return; }
    items = r.items;
    hideForm();
    render();
  });

  // agents-ui.js shows the list view when the window opens: the casquettes are reloaded then, and the form closed
  new MutationObserver(() => {
    if ($("agents-list-view").hidden || $("agents").hidden) return;
    setView("list");
    $("casq-msg").textContent = "";
    load();
  }).observe($("agents-list-view"), { attributes: true, attributeFilter: ["hidden"] });
  new MutationObserver(() => { if (!$("agents").hidden && !$("agents-list-view").hidden) load(); else if ($("agents").hidden) setView("list"); })
    .observe($("agents"), { attributes: true, attributeFilter: ["hidden"] });
  // the block lives on the home since #330: reloaded each time the home shows
  new MutationObserver(() => { if (!$("home").hidden) load(); }).observe($("home"), { attributes: true, attributeFilter: ["hidden"] });
})();
