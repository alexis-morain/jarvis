// The MCP parts of Settings > Services (connectors.js): the form of a server (a command on this computer, or a web address),
// its tools, its test, and bringing in the servers already set up in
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
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }

  const css = document.createElement("style");
  css.textContent = `
.mcp-kv { display: flex; gap: 6px; margin: 0 0 6px; }
.mcp-kv input { flex: 1; min-width: 0; }
.mcp-kv button { flex: none; }
.mcp-tools { list-style: none; padding: 0; margin: 6px 0 10px; display: flex; flex-direction: column; gap: 4px; font-size: var(--taille-14); }
.mcp-tools code { font-weight: 600; }
.mcp-free { display: flex; align-items: center; gap: 6px; margin: 2px 0 4px; }
.mcp-src { margin: 0 0 12px; }
.mcp-src h5 { margin: 0 0 4px; font-size: var(--taille-14); }
.mcp-src li { list-style: none; margin: 4px 0; font-size: var(--taille-14); }
.mcp-src ul { padding: 0; margin: 4px 0; }
.mcp-src .mcp-cmd { opacity: .75; word-break: break-all; }
`;
  document.head.append(css);

  // what a form says under its button ("Enregistrement…", what the engine refuses)
  const msg = (id, text, warn) => { const m = $(id); if (m) { m.className = warn ? "warn" : "ok-msg"; m.textContent = text || ""; } };

  // ---- what each tool may do (#759): four levels, the same for a group of tools and for one ----
  const LEVELS = [
    ["allow", "Toujours autoriser", '<circle cx="12" cy="12" r="9"/><path d="m8.500 12.200 2.400 2.400 4.600-5"/>'],
    ["approve", "Demander, sauf en accès complet", '<path d="M18 11V6a2 2 0 0 0-4 0v5"/><path d="M14 10V4a2 2 0 0 0-4 0v6"/><path d="M10 10.500V6a2 2 0 0 0-4 0v8"/><path d="M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.800 0-4.500-.860-5.990-2.340l-3.600-3.600a2 2 0 0 1 2.830-2.820L7 15"/>'],
    ["ask", "Toujours demander", '<circle cx="12" cy="12" r="9"/><path d="M9.300 9.300a2.800 2.800 0 0 1 5.400.900c0 1.900-2.700 2.300-2.700 3.800"/><path d="M12 17h.01"/>'],
    ["block", "Bloquer", '<circle cx="12" cy="12" r="9"/><path d="m5.700 5.700 12.600 12.600"/>'],
  ];
  function picker(key, label, now, onPick) {
    const g = el("div", "mcp-levels");
    g.setAttribute("role", "group"); g.setAttribute("aria-label", label);
    for (const [id, name, paths] of LEVELS) {
      const b = el("button", "mcp-level"); b.type = "button";
      b.dataset.key = key + "|" + id;
      b.title = t(name); b.setAttribute("aria-label", t(name)); b.setAttribute("aria-pressed", String(now === id));
      b.innerHTML = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;
      b.addEventListener("click", () => onPick(id));
      g.append(b);
    }
    return g;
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

  // the add / edit form; s = null to add, then `fill` may hold { name, url } of a known service
  function form(box, s, onSaved, fill = {}) {
    const f = el("div");
    const lab = (text, input) => { const l = el("label", "mcp-l"); l.append(el("span", "", text), input); return l; };
    const name = el("input"); name.type = "text"; name.maxLength = 60; name.placeholder = t("Exemple : Fichiers"); name.value = s ? s.name : fill.name || ""; data(name);
    if (!s) f.append(lab("Nom", name));
    const type = el("select");
    type.append(new Option(t("Commande sur cet ordinateur (stdio)"), "stdio"), new Option(t("Adresse web (HTTP)"), "http"));
    type.value = s ? s.transport : "http";
    f.append(lab("Type", type));
    const stdio = el("div"), web = el("div");
    const cmd = el("input"); cmd.type = "text"; cmd.placeholder = "npx"; cmd.value = s ? s.command : ""; data(cmd);
    const args = el("input"); args.type = "text"; args.placeholder = "-y @modelcontextprotocol/server-filesystem " + ({ mac: "/Users/moi/Documents", linux: "/home/moi/Documents" }[window.NEMOS_OS] || "C:\\Users\\moi\\Documents"); data(args);
    args.value = s ? s.args.map((a) => quoteArg(a)).join(" ") : "";
    stdio.append(lab("Commande", cmd), lab("Arguments", args));
    stdio.append(el("span", "field-label", "Variables d'environnement (gardées dans MES_CLES.txt)"));
    const envBox = el("div"); stdio.append(envBox);
    const getEnv = kvRows(envBox, s ? s.env : [], { namePh: "API_KEY", addLabel: "+ Ajouter une variable" });
    const url = el("input"); url.type = "text"; url.placeholder = "https://exemple.com/mcp"; url.value = s ? s.url : fill.url || ""; data(url);
    web.append(lab("Adresse du serveur", url));
    web.append(el("span", "field-label", "En-têtes d'authentification (gardés dans MES_CLES.txt)"));
    const hBox = el("div"); web.append(hBox);
    const getHeaders = kvRows(hBox, s ? s.headers : [{ name: "Authorization" }], { namePh: "Authorization", addLabel: "+ Ajouter un en-tête" });
    f.append(stdio, web);
    stdio.append(el("p", "warn small", "Un serveur lancé par une commande tourne sur ton ordinateur avec tes droits : n'ajoute que des serveurs de confiance."));
    const sync = () => { stdio.hidden = type.value !== "stdio"; web.hidden = type.value !== "http"; };
    type.addEventListener("change", sync);
    sync();
    if (window.richSelect) window.richSelect(type);
    const row = el("div", "row save-row");
    const m = el("span", "ok-msg"); m.id = s ? "mcp-msg" : "mcp-form-msg";
    row.append(m);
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
      onSaved(r.server);
    });
  }

  // the tools of a server, as its own page shows them: a line for each group, then every tool
  function tools(box, s, say) {
    const put = async (key, names, level) => {
      const r = await api("PUT", "/api/mcp/" + s.id, { toolLevels: Object.fromEntries(names.map((n) => [n, level])) });
      if (r.error) return say(r.error, true);
      Object.assign(s, r.server);
      say("✓ Enregistré");
      draw();
      const b = [...box.querySelectorAll(".mcp-level")].find((x) => x.dataset.key === key + "|" + level);
      if (b) b.focus();
    };
    function draw() {
      const old = box.querySelector("details"), open = !!old && old.open;
      box.replaceChildren();
      for (const [key, label, list] of [["read", "Chercher et lire", s.tools.filter((x) => x.readOnly)], ["write", "Ajouter, modifier ou supprimer", s.tools.filter((x) => !x.readOnly)]]) {
        if (!list.length) continue;
        const row = el("div", "svc-perm"), one = list.every((x) => x.level === list[0].level) ? list[0].level : "";
        const name = LEVELS.find((l) => l[0] === one), words = el("span", "mcp-perm-words");
        words.append(el("span", "", label), el("span", "muted small", name ? name[1] : "Personnalisé"));
        row.append(words, picker("group-" + key, t(label), one, (level) => put("group-" + key, list.map((x) => x.name), level)));
        box.append(row);
      }
      if (s.tools.some((x) => !x.readOnly && x.level === "allow")) box.append(el("p", "warn small", "« Toujours autoriser » laisse Nemos et tes agents modifier ou supprimer sans rien demander, même après avoir lu une page ou un e-mail qui contient des instructions piégées. C'est à tes risques."));
      const d = el("details", "svc-more"), ul = data(el("ul", "mcp-tools")); d.open = open;
      d.append(el("summary", "", "Voir le détail des outils"));
      for (const x of s.tools) {
        const li = el("li"), words = el("span", "mcp-tool-words");
        words.append(el("code", "", x.name));
        if (x.description) words.append(document.createTextNode(" — " + x.description));
        li.append(words, picker("tool-" + x.name, x.name, x.level, (level) => put("tool-" + x.name, [x.name], level)));
        ul.append(li);
      }
      d.append(ul);
      if (s.tools.some((x) => x.readOnly)) d.append(el("p", "muted small", "« Chercher et lire » est déclaré par le serveur. Tant que tu n'as rien choisi, Nemos te demande ton accord une fois par outil après avoir lu un contenu extérieur."));
      box.append(d);
    }
    draw();
  }

  // ---- "Récupérer depuis…" ----
  const SOURCE_LABEL = { "claude-desktop": "Claude Desktop", "claude-code": "Claude Code", chatgpt: "ChatGPT (Codex)", vibe: "Mistral Vibe" };
  const SOURCE_NOTE = {
    chatgpt: "ChatGPT desktop partage la configuration MCP de Codex (fichier config.toml du dossier .codex).",
    "claude-desktop": "Seuls les serveurs du fichier claude_desktop_config.json sont lus (pas les extensions installées depuis l'appli).",
  };
  async function showImport(slot, onDone) {
    const box = el("div");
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
        if (s.unsupported) notes.push(s.unsupported === "oauth" ? "Connecte-le plutôt depuis Réglages > Connecteurs." : "Type de serveur pas pris en charge (seuls stdio et HTTP le sont).");
        if (s.already) notes.push("Déjà dans Nemos.");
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
    const go = el("button", "pill-btn primary", "Importer la sélection"); go.type = "button"; go.disabled = !any;
    row.append(m, go);
    box.append(row);
    go.addEventListener("click", async () => {
      const keys = [...box.querySelectorAll(".mcp-pick:checked")].map((x) => x.value);
      if (!keys.length) return msg("mcp-import-msg", "Coche au moins un serveur.", true);
      go.disabled = true;
      const x = await api("POST", "/api/mcp/import", { keys });
      go.disabled = false;
      if (x.error) return msg("mcp-import-msg", x.error, true);
      slot.innerHTML = "";
      onDone();
      const done = el("p", x.errors.length ? "warn" : "ok-msg");
      done.append(el("span", "", "✓ " + x.added.length + " serveur(s) importé(s). Ouvre chacun et clique sur « Tester »."));
      for (const e of x.errors) done.append(el("br"), data(el("span", "", e)));
      slot.append(done);
    });
  }

  window.McpUi = { api, form, tools, showImport };
})();
