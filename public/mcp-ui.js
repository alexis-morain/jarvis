// Settings > Connectors and tools > MCP servers ("plugins", #174): add one by hand (a command on this computer,
// or a web address), turn it on or off, see its tools, test it, or bring the ones already set up in
// Claude Desktop, Claude Code, ChatGPT (Codex) or Mistral Vibe. Server side: mcp.js, mcp-import.js, mcp-client.js.
// Env values and header values are never sent back by the server: the page only knows whether one is saved.
(function () {
  const $ = (id) => document.getElementById(id);
  const t = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
  const data = (e) => { e.setAttribute("data-noi18n", ""); return e; }; // the user's own names, never translated

  // One argument as mcp.js's splitArgs reads it back: only \" is an escape there, so a folder ending with "\" or a text
  // with both kinds of characters goes between simple quotes.
  const quoteArg = (a) => {
    if (a && !/[\s"']/.test(a)) return a;
    return /\\("|$)/.test(a) && !a.includes("'") ? "'" + a + "'" : '"' + a.replace(/"/g, '\\"') + '"';
  };

  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
  }

  const css = document.createElement("style");
  css.textContent = `
.mcp-block { margin-top: var(--espace-16, 16px); }
.mcp-bar { display: flex; flex-wrap: wrap; gap: 8px; margin: 0 0 12px; }
.mcp-form, .mcp-import { border: 1px solid var(--line); border-radius: var(--arrondi-12, 12px); padding: 12px; margin: 0 0 12px; background: var(--fond-surface); }
.mcp-form label.mcp-l { display: flex; flex-direction: column; gap: 4px; font-size: .88rem; margin: 0 0 10px; }
.mcp-form input[type=text], .mcp-form input[type=password], .mcp-form select { font: inherit; }
.mcp-kv { display: flex; gap: 6px; margin: 0 0 6px; }
.mcp-kv input { flex: 1; min-width: 0; }
.mcp-kv button { flex: none; }
.mcp-tools { list-style: none; padding: 0; margin: 6px 0 10px; display: flex; flex-direction: column; gap: 4px; font-size: .86rem; }
.mcp-tools code { font-weight: 600; }
.mcp-free { display: flex; align-items: center; gap: 6px; margin: 2px 0 4px; }
.mcp-src { margin: 0 0 12px; }
.mcp-src h5 { margin: 0 0 4px; font-size: .92rem; }
.mcp-src li { list-style: none; margin: 4px 0; font-size: .88rem; }
.mcp-src ul { padding: 0; margin: 4px 0; }
.mcp-src .mcp-cmd { opacity: .75; word-break: break-all; }
.mcp-on { display: flex; gap: 6px; align-items: center; font-size: .9rem; margin: 8px 0; }
`;
  document.head.append(css);

  let servers = [];
  let open = null;          // id of the server shown
  let block = null;

  const msg = (id, text, warn) => { const m = $(id); if (m) { m.className = warn ? "warn" : "ok-msg"; m.textContent = text || ""; } };
  const kindText = (s) => {
    const parts = [s.transport === "http" ? "Adresse web" : "Commande"];
    if (!s.enabled) parts.push("désactivé");
    else if (s.error) parts.push("en erreur");
    else if (!s.toolsAt) parts.push("à tester");
    return parts;
  };

  // ---- the block under the connector cards ----
  function build() {
    const conn = $("conn-cards") && $("conn-cards").closest(".conn");
    if (!conn || block) return;
    block = el("div", "mcp-block");
    block.id = "mcp-block";
    block.append(el("h4", "conn-sub", "Serveurs MCP (plugins)"));
    block.append(el("p", "muted small", "Un serveur MCP apporte de nouveaux outils à Jarvis (fichiers, GitHub, agenda, base de données…). Jarvis consulte seul ceux qui ne font que lire ; pour tous les autres, rien ne part avant ton « Confirmer ». Ce qu'un outil renvoie est traité comme une donnée non fiable."));
    block.append(el("p", "warn small", "Un serveur lancé par une commande tourne sur ton ordinateur avec tes droits : n'ajoute que des serveurs de confiance."));
    const ul = el("ul", "conn-rows");
    ul.id = "mcp-list";
    ul.setAttribute("aria-label", t("Serveurs MCP"));
    block.append(ul);
    const bar = el("div", "mcp-bar");
    const add = el("button", "pill-btn", "+ Ajouter un serveur MCP"); add.type = "button"; add.id = "mcp-add";
    const imp = el("button", "pill-btn", "Récupérer depuis…"); imp.type = "button"; imp.id = "mcp-import-open";
    add.addEventListener("click", () => showForm(null));
    imp.addEventListener("click", showImport);
    bar.append(add, imp);
    block.append(bar);
    const slot = el("div"); slot.id = "mcp-slot";
    block.append(slot);
    conn.after(block);
  }

  // the connector card that replaces "MCP — Bientôt" (connectors.js calls this)
  window.mcpCard = (grid) => {
    const card = el("div", "kind-card conn-card");
    card.append(el("strong", "", "MCP (plugins)"), el("span", "", "De nouveaux outils pour Jarvis, ou ceux de Claude, ChatGPT ou Vibe."));
    const b = el("button", "pill-btn primary", "Connecter"); b.type = "button";
    b.setAttribute("aria-label", t("Connecter") + " MCP");
    b.addEventListener("click", () => { build(); showForm(null); });
    card.append(b);
    grid.append(card);
  };

  // a tool its server declares read-only: Jarvis may call it without a card, unless unticked (#501)
  function freeTool(s, x) {
    const lab = el("label", "mcp-free muted small"), cb = el("input");
    cb.type = "checkbox"; cb.checked = !x.ask;
    cb.setAttribute("aria-label", t("Lecture seule : sans me demander") + " — " + x.name);
    cb.addEventListener("change", async () => {
      const r = await api("PUT", "/api/mcp/" + s.id, { toolAsk: { [x.name]: !cb.checked } });
      if (r.error) { cb.checked = !cb.checked; return msg("mcp-msg", r.error, true); }
      servers = r.servers; x.ask = !cb.checked;
    });
    lab.append(cb, el("span", "", t("Lecture seule : sans me demander")));
    return lab;
  }

  function renderList() {
    const ul = $("mcp-list");
    if (!ul) return;
    ul.innerHTML = "";
    if (!servers.length) { ul.append(el("li", "conn-empty muted", "Aucun serveur MCP")); return; }
    for (const s of servers) {
      const isOpen = s.id === open;
      const li = el("li", "conn-row" + (isOpen ? " open" : ""));
      li.dataset.id = s.id;
      const head = el("div", "conn-head");
      const main = el("button", "conn-main"); main.type = "button";
      main.setAttribute("aria-expanded", isOpen ? "true" : "false");
      main.append(data(el("strong", "conn-name", s.name)));
      const kind = el("span", "conn-kind");
      kindText(s).forEach((p, i) => { if (i) kind.append(el("span", "", " · ")); kind.append(el("span", "", p)); });
      if (s.enabled && s.toolsAt) { kind.append(el("span", "", " · ")); kind.append(el("span", "", s.tools.length + " outil(s)")); }
      main.append(kind);
      main.addEventListener("click", () => { open = isOpen ? null : s.id; $("mcp-slot").innerHTML = ""; renderList(); });
      head.append(main);
      li.append(head);
      if (isOpen) { const p = el("div", "conn-panel"); li.append(p); panel(p, s); }
      ul.append(li);
    }
  }

  // key/value rows (env variables or headers); the values are password fields, empty = keep the saved one
  function kvRows(box, rows, { namePh, addLabel }) {
    const list = el("div");
    const addRow = (r = {}) => {
      const row = el("div", "mcp-kv");
      const n = el("input"); n.type = "text"; n.placeholder = namePh; n.value = r.name || ""; n.className = "mcp-k"; n.setAttribute("autocomplete", "off"); data(n);
      const v = el("input"); v.type = "password"; v.className = "mcp-v"; v.setAttribute("autocomplete", "new-password");
      v.placeholder = t(r.saved ? "Valeur enregistrée (cachée)" : "Valeur");
      const x = el("button", "link-btn", "✕"); x.type = "button"; x.title = t("Retirer");
      x.setAttribute("aria-label", t("Retirer"));
      x.addEventListener("click", () => row.remove());
      row.append(n, v, x);
      list.append(row);
    };
    rows.forEach(addRow);
    const b = el("button", "link-btn", addLabel); b.type = "button";
    b.addEventListener("click", () => addRow());
    box.append(list, b);
    return () => [...list.querySelectorAll(".mcp-kv")].map((r) => ({ name: r.querySelector(".mcp-k").value.trim(), value: r.querySelector(".mcp-v").value })).filter((r) => r.name);
  }

  // the add / edit form; s = null to add
  function form(box, s, onSaved) {
    const f = el("div", s ? "" : "mcp-form");
    const lab = (text, input) => { const l = el("label", "mcp-l"); l.append(el("span", "", text), input); return l; };
    const name = el("input"); name.type = "text"; name.maxLength = 60; name.placeholder = t("Exemple : Fichiers"); name.value = s ? s.name : ""; data(name);
    if (!s) f.append(lab("Nom", name));
    const type = el("select");
    type.append(new Option(t("Commande sur cet ordinateur (stdio)"), "stdio"), new Option(t("Adresse web (HTTP)"), "http"));
    type.value = s ? s.transport : "stdio";
    f.append(lab("Type", type));
    const stdio = el("div"), web = el("div");
    const cmd = el("input"); cmd.type = "text"; cmd.placeholder = "npx"; cmd.value = s ? s.command : ""; data(cmd);
    const args = el("input"); args.type = "text"; args.placeholder = "-y @modelcontextprotocol/server-filesystem C:\\Users\\moi\\Documents"; data(args);
    args.value = s ? s.args.map((a) => quoteArg(a)).join(" ") : "";
    stdio.append(lab("Commande", cmd), lab("Arguments", args));
    stdio.append(el("span", "field-label", "Variables d'environnement (gardées dans MES_CLES.txt)"));
    const envBox = el("div"); stdio.append(envBox);
    const getEnv = kvRows(envBox, s ? s.env : [], { namePh: "API_KEY", addLabel: "+ Ajouter une variable" });
    const url = el("input"); url.type = "text"; url.placeholder = "https://exemple.com/mcp"; url.value = s ? s.url : ""; data(url);
    web.append(lab("Adresse du serveur", url));
    web.append(el("span", "field-label", "En-têtes d'authentification (gardés dans MES_CLES.txt)"));
    const hBox = el("div"); web.append(hBox);
    const getHeaders = kvRows(hBox, s ? s.headers : [{ name: "Authorization" }], { namePh: "Authorization", addLabel: "+ Ajouter un en-tête" });
    f.append(stdio, web);
    const sync = () => { stdio.hidden = type.value !== "stdio"; web.hidden = type.value !== "http"; };
    type.addEventListener("change", sync);
    sync();
    if (window.richSelect) window.richSelect(type);
    const row = el("div", "row save-row");
    const m = el("span", "ok-msg"); m.id = s ? "mcp-msg" : "mcp-form-msg";
    if (!s) { const c = el("button", "link-btn", "Annuler"); c.type = "button"; c.addEventListener("click", () => { box.innerHTML = ""; }); row.append(m, c); }
    else row.append(m);
    const save = el("button", "pill-btn primary", s ? "Enregistrer" : "Ajouter et tester"); save.type = "button";
    row.append(save);
    f.append(row);
    box.append(f);
    save.addEventListener("click", async () => {
      const body = { transport: type.value, command: cmd.value, args: args.value, url: url.value, env: getEnv(), headers: getHeaders() };
      if (!s) body.name = name.value;
      save.disabled = true;
      msg(m.id, "Enregistrement…");
      const r = s ? await api("PUT", "/api/mcp/" + s.id, body) : await api("POST", "/api/mcp", body);
      save.disabled = false;
      if (r.error) return msg(m.id, r.error, true);
      servers = r.servers;
      onSaved(r.server);
    });
    if (!s) name.focus();
  }

  function showForm() {
    build();
    const slot = $("mcp-slot");
    slot.innerHTML = "";
    open = null;
    renderList();
    form(slot, null, async (srv) => {
      slot.innerHTML = "";
      open = srv.id;
      renderList();
      await runTest(srv.id);
    });
    if (slot.scrollIntoView) slot.scrollIntoView({ block: "nearest", behavior: window.scrollMotion() });
  }

  async function runTest(id) {
    msg("mcp-msg", "Démarrage du serveur…");
    const b = $("mcp-test");
    if (b) b.disabled = true;
    const r = await api("POST", "/api/mcp/" + id + "/test");
    if (r.servers) servers = r.servers;
    renderList();
    msg("mcp-msg", r.error || "✓ " + r.message, !!r.error);
  }

  // the settings of one server, opened below its row
  function panel(p, s) {
    const on = el("label", "mcp-on");
    const cb = el("input"); cb.type = "checkbox"; cb.checked = s.enabled;
    on.append(cb, el("span", "", "Activé : Jarvis peut proposer ses outils"));
    cb.addEventListener("change", async () => {
      const r = await api("PUT", "/api/mcp/" + s.id, { enabled: cb.checked });
      if (r.error) return msg("mcp-msg", r.error, true);
      servers = r.servers; renderList();
    });
    p.append(on);
    if (s.source) { const src = el("p", "muted small"); src.append(el("span", "", "Récupéré depuis :"), el("span", "", " "), el("span", "", SOURCE_LABEL[s.source] || s.source)); p.append(src); }
    p.append(el("h5", "", "Outils"));
    if (s.error) p.append(el("p", "warn small", s.error));
    if (!s.toolsAt) p.append(el("p", "muted small", "Clique sur « Tester » pour lancer le serveur et lister ses outils."));
    else if (!s.tools.length) p.append(el("p", "muted small", "Ce serveur ne propose aucun outil."));
    else {
      const ul = data(el("ul", "mcp-tools"));
      for (const x of s.tools) { const li = el("li"); li.append(el("code", "", x.name)); if (x.description) li.append(document.createTextNode(" — " + x.description)); if (x.readOnly) li.append(freeTool(s, x)); ul.append(li); }
      p.append(ul);
      if (s.tools.some((x) => x.readOnly)) p.append(el("p", "muted small", "« Lecture seule » est déclaré par le serveur. Jarvis demande quand même ton accord après avoir lu une page web, un fichier ou un autre contenu extérieur."));
    }
    p.append(el("h5", "", "Réglages"));
    form(p, s, () => { renderList(); msg("mcp-msg", "✓ Enregistré. Clique sur « Tester » pour vérifier."); });
    const row = p.querySelector(".save-row");
    const test = el("button", "pill-btn", "Tester"); test.type = "button"; test.id = "mcp-test";
    test.addEventListener("click", () => runTest(s.id));
    row.insertBefore(test, row.lastChild);
    const rm = el("button", "link-btn danger-link", "Débrancher"); rm.type = "button";
    rm.addEventListener("click", async () => {
      if (rm.dataset.armed !== "1") { rm.dataset.armed = "1"; rm.textContent = t("Confirmer : débrancher"); return; }
      const r = await api("DELETE", "/api/mcp/" + s.id);
      if (r.error) return msg("mcp-msg", r.error, true);
      servers = r.servers; open = null; renderList();
    });
    row.insertBefore(rm, row.firstChild);
  }

  // ---- "Récupérer depuis…" ----
  const SOURCE_LABEL = { "claude-desktop": "Claude Desktop", "claude-code": "Claude Code", chatgpt: "ChatGPT (Codex)", vibe: "Mistral Vibe" };
  const SOURCE_NOTE = {
    chatgpt: "ChatGPT desktop partage la configuration MCP de Codex (fichier config.toml du dossier .codex).",
    "claude-desktop": "Seuls les serveurs du fichier claude_desktop_config.json sont lus (pas les extensions installées depuis l'appli).",
  };
  async function showImport() {
    build();
    open = null;
    renderList();
    const slot = $("mcp-slot");
    slot.innerHTML = "";
    const box = el("div", "mcp-import");
    box.append(el("h5", "", "Récupérer des serveurs MCP"));
    const wait = el("p", "muted small", "Recherche des fichiers de configuration…");
    box.append(wait);
    slot.append(box);
    const r = await api("GET", "/api/mcp/import");
    wait.remove();
    if (r.error) { box.append(el("p", "warn", r.error)); return; }
    box.append(el("p", "muted small", "Coche ceux à importer. Leurs variables d'environnement et en-têtes vont dans MES_CLES.txt ; les fichiers des autres applis ne sont pas modifiés."));
    let any = false;
    for (const src of r.sources) {
      const sec = el("div", "mcp-src");
      sec.append(el("h5", "", SOURCE_LABEL[src.id] || src.label));
      if (SOURCE_NOTE[src.id]) sec.append(el("p", "muted small", SOURCE_NOTE[src.id]));
      if (!src.files.length) sec.append(el("p", "muted small", "Aucun fichier de configuration trouvé sur cet ordinateur."));
      if (src.error) sec.append(el("p", "warn small", src.error));
      if (src.files.length && !src.servers.length && !src.error) sec.append(el("p", "muted small", "Aucun serveur MCP dans ce fichier."));
      const ul = el("ul");
      for (const s of src.servers) {
        const li = el("li");
        const l = el("label");
        const cb = el("input"); cb.type = "checkbox"; cb.value = s.key; cb.className = "mcp-pick";
        cb.disabled = !!s.unsupported || s.already;
        l.append(cb, document.createTextNode(" "), data(el("strong", "", s.name)), document.createTextNode(" "));
        const what = data(el("span", "mcp-cmd", s.transport === "http" ? s.url : [s.command, ...s.args].join(" ")));
        l.append(what);
        li.append(l);
        const notes = [];
        if (s.unsupported) notes.push(s.unsupported === "oauth" ? "Connexion OAuth : pas encore prise en charge par Jarvis." : "Type de serveur pas pris en charge (seuls stdio et HTTP le sont).");
        if (s.already) notes.push("Déjà dans Jarvis.");
        if (s.disabled) notes.push("Désactivé dans l'autre appli.");
        if (s.env.length || s.headers.length) { const n = el("div", "muted small"); n.append(el("span", "", "Secrets copiés dans MES_CLES.txt :"), el("span", "", " "), data(el("span", "", [...s.env, ...s.headers].join(", ")))); li.append(n); }
        for (const n of notes) li.append(el("div", "muted small", n));
        ul.append(li);
        any = true;
      }
      sec.append(ul);
      box.append(sec);
    }
    const row = el("div", "row save-row");
    const m = el("span", "ok-msg"); m.id = "mcp-import-msg";
    const c = el("button", "link-btn", "Fermer"); c.type = "button"; c.addEventListener("click", () => { slot.innerHTML = ""; });
    const go = el("button", "pill-btn primary", "Importer la sélection"); go.type = "button"; go.disabled = !any;
    row.append(m, c, go);
    box.append(row);
    go.addEventListener("click", async () => {
      const keys = [...box.querySelectorAll(".mcp-pick:checked")].map((x) => x.value);
      if (!keys.length) return msg("mcp-import-msg", "Coche au moins un serveur.", true);
      go.disabled = true;
      const x = await api("POST", "/api/mcp/import", { keys });
      go.disabled = false;
      if (x.error) return msg("mcp-import-msg", x.error, true);
      servers = x.servers;
      slot.innerHTML = "";
      renderList();
      const done = el("p", x.errors.length ? "warn" : "ok-msg");
      done.append(el("span", "", "✓ " + x.added.length + " serveur(s) importé(s). Ouvre chacun et clique sur « Tester »."));
      for (const e of x.errors) done.append(el("br"), data(el("span", "", e)));
      slot.append(done);
    });
  }

  async function load() {
    build();
    const r = await api("GET", "/api/mcp");
    if (r.error) return;
    servers = r.servers || [];
    renderList();
  }
  // called by connectors.js each time the connectors section is shown
  window.loadMcpServers = load;
})();
