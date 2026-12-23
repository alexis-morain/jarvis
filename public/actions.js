// Nemos acting on the computer (#162): settings section, confirmation cards for local actions, the
// "Nemos is acting" banner with its stop button, and the "stop Nemos" voice command.
// The server side lives in local-tools.js; nothing runs before the user confirms (click or voice),
// unless they chose "always allow" for that kind of action and target.
(function () {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
  const inRow = (child) => { const r = el("div", "row"); r.append(child); return r; };
  const norm = (t) => String(t || "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9 ]+/g, " ").replace(/\s+/g, " ").trim();

  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }

  // ---- styles (kept here so style.css stays untouched) ----
  const css = document.createElement("style");
  css.textContent = `
/* In the page flow under the top bar, so it never covers the tabs (#188). z-index stays below the top bar (2): even if it overlaps, the round buttons win (#206). */
.pc-banner { position: relative; z-index: 1; flex: 0 0 auto; align-self: center; margin: 0 auto 8px; display: flex; align-items: center; gap: 10px; max-width: min(640px, 92vw);
  background: var(--couleur-orange-50); color: var(--etat-reflexion); border: 1px solid currentColor; border-radius: 999px; padding: 6px 8px 6px 14px; font-size: var(--taille-14); box-shadow: 0 4px 16px rgba(0,0,0,.12); }
.pc-banner span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pc-banner button { flex: none; }
/* display: flex above would otherwise beat the hidden attribute and keep the banner on screen (#188). */
.pc-banner[hidden] { display: none; }
.tool-card .pc-summary { white-space: pre-wrap; word-break: break-word; margin: 0 0 8px; }
.tool-card .pc-warn { color: var(--etat-reflexion); font-size: var(--taille-14); margin: 0 0 8px; }
.tool-card .pc-always { display: flex; gap: 6px; align-items: center; font-size: var(--taille-14); margin: 0 0 8px; }
.tool-card .pc-hint { font-size: var(--taille-14); color: var(--muted); margin: 0 0 6px; }
.pc-list { list-style: none; padding: 0; margin: 6px 0; display: flex; flex-direction: column; gap: 4px; }
.pc-list li { display: flex; gap: 8px; align-items: center; justify-content: space-between; font-size: var(--taille-14); word-break: break-all; }
.pc-log { max-height: 260px; overflow: auto; font-size: var(--taille-12); white-space: pre-wrap; background: rgba(0,0,0,.04); padding: 8px; border-radius: 8px; }
.pc-fams label.disabled { opacity: 0.55; }
`;
  document.head.append(css);

  // ---- settings section, added to the settings window ----
  const ICON = '<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect width="20" height="14" x="2" y="3" rx="2"/><path d="M8 21h8"/><path d="M12 17v4"/><path d="m9 10 2 2 4-4"/></svg>';
  const FAMS = [
    ["open", "Ouvrir une appli, un dossier, un fichier ou un site"],
    ["web", "Chercher sur le web et lire des pages"],
    ["download", "Télécharger des documents"],
    ["print", "Imprimer un document"],
    ["screen", "Lire la fenêtre active et le presse-papiers"],
    ["input", "Clavier et clics dans les applis autorisées"],
    ["sequence", "Séquences d'actions validées en une fois"],
    ["browser", "Navigateur piloté (profil Chrome séparé)"],
    ["files", "Gérer les fichiers : lister, chercher, renommer, ranger"],
    ["shell", "Lancer des commandes en arrière-plan (convertir, compresser…), sans fenêtre"],
  ];
  // the approval mode (#478): one for Nemos and every agent
  const MODES = [
    ["ask", "Demander à chaque fois", "Chaque action t'est proposée avant de partir (les lectures et recherches exceptées)."],
    ["edits", "Accepter les modifications de fichiers", "Ce qui crée ou modifie des fichiers dans les dossiers autorisés part tout de suite ; le reste est demandé."],
    ["smart", "Intelligent : demander pour les actions risquées", "Tout part tout de suite, sauf ce qui supprime, envoie, paie, publie ou connecte, va sur internet, installe, touche au système ou sort des dossiers autorisés."],
    ["auto", "Autonome : tout autoriser", "Rien n'est demandé, même après avoir lu une page ou une fenêtre. À réserver aux tâches que tu surveilles."],
    ["full", "Accès complet : ne plus rien demander", "Actions, commandes, fichiers et services connectés : tout part tout de suite."],
  ];
  const KNOWN = { downloads: "Téléchargements", desktop: "Bureau", pictures: "Images", screenshots: "Captures d'écran", documents: "Documents" };
  let state = null;
  let sec = null;

  function addSection() {
    const nav = $("set-nav"), body = document.querySelector(".set-body");
    if (!nav || !body || nav.querySelector('[data-sec="pc"]')) return;
    const b = document.createElement("button");
    b.type = "button"; b.dataset.sec = "pc";
    b.innerHTML = ICON + "<span></span>";
    b.querySelector("span").textContent = "Contrôle de l'ordinateur";
    const before = nav.querySelector('[data-sec="syntheses"]');
    nav.insertBefore(b, before || null);
    sec = document.createElement("section");
    sec.className = "set-sec"; sec.dataset.sec = "pc"; sec.hidden = true;
    const general = body.querySelector('.set-sec[data-sec="syntheses"]');
    body.insertBefore(sec, general || null);
    b.addEventListener("click", load);
  }

  async function load() {
    const r = await api("GET", "/api/actions");
    if (r.error) return;
    state = r;
    showFull(state.enabled && state.approval === "full");
    render();
  }
  async function save(patch, msgEl) {
    const r = await api("PUT", "/api/actions", patch);
    if (r.error) { if (msgEl) { msgEl.className = "warn"; msgEl.textContent = r.error; } return; }
    state = r;
    showFull(state.enabled && state.approval === "full");
    render();
    const m = sec && sec.querySelector(".pc-saved");
    if (m) { m.textContent = "✓ Enregistré"; setTimeout(() => { if (m.isConnected) m.textContent = ""; }, 2500); }
  }

  // full access is turned on only after the warning was read
  function askFull(modes) {
    if (modes.parentNode.querySelector(".pc-full-ask")) return;
    const box = el("div", "pc-full-ask");
    box.setAttribute("role", "alert");
    box.append(
      el("p", "warn", "Attention : Nemos et les agents lanceront des commandes, modifieront tes fichiers et enverront des messages avec tes services connectés sans rien te demander. Une page web, un mail ou un document piégé peut alors les faire agir à ta place."),
      el("p", "muted small", "Le terminal et la gestion des fichiers seront activés, et les dossiers demandés ajoutés d'office. Seules les commandes qui détruisent un disque, le système ou ton dossier personnel restent confirmées."),
    );
    const yes = el("button", "pill-btn", "Activer l'accès complet"); yes.type = "button";
    yes.addEventListener("click", () => save({ approval: "full", families: { shell: true, files: true } }));
    const no = el("button", "link-btn", "Annuler"); no.type = "button";
    no.addEventListener("click", () => render());
    const row = el("div", "row"); row.append(no, yes);
    box.append(row);
    modes.after(box);
  }

  let out = null, advOpen = false;   // where render() adds; whether the advanced part is open, kept across the renders
  const moreOf = (text) => { const d = el("details", "more"); d.append(el("summary", "", "En savoir plus"), el("p", "muted small", text)); return d; };
  function render() {
    if (!sec || !state) return;
    sec.innerHTML = "";
    out = sec;
    out.append(el("h3", "", "Contrôle de l'ordinateur"));
    out.append(el("p", "muted", "Nemos peut ouvrir, chercher, télécharger ou ranger à ta place sur cet ordinateur."), moreOf("Nemos peut agir sur ton ordinateur : ouvrir une appli ou un site, chercher sur le web, télécharger et imprimer un document, lire une fenêtre, utiliser le clavier, piloter un navigateur séparé. Chaque action t'est d'abord proposée : rien ne se fait avant ta confirmation, par un clic ou à la voix."));
    out.append(el("p", "warn", "Attention : une page web ou un document peut contenir des consignes piégées. Nemos les traite comme du simple texte et ne les suit jamais. Hors des modes « Autonome » et « Accès complet », il te redemande toujours de confirmer. N'y autorise que les applis et les dossiers dont tu as besoin."));
    const on = el("label", "check-row");
    const onBox = el("input"); onBox.type = "checkbox"; onBox.checked = state.enabled;
    onBox.addEventListener("change", () => save({ enabled: onBox.checked }));
    on.append(onBox, el("span", "", "Activer le contrôle de l'ordinateur"));
    out.append(on, el("span", "ok-msg pc-saved"));
    if (!state.enabled) return;

    out.append(el("h3", "", "Autorisations"));
    out.append(moreOf("Pour Nemos et tous les agents. Hors des modes « Autonome » et « Accès complet », une action proposée après la lecture d'une page web, d'un mail ou d'un fichier est toujours redemandée. Les clics et les touches dans la fenêtre où Nemos agit suivent le mode choisi."));
    const modes = el("div", "pc-modes");
    for (const [id, label, help] of MODES) {
      const row = el("label", "check-row");
      const r = el("input"); r.type = "radio"; r.name = "pc-approval"; r.value = id; r.checked = state.approval === id;
      r.addEventListener("change", () => {
        if (!r.checked) return;
        if (id === "full") askFull(modes); else save({ approval: id });
      });
      const txt = el("span", "");
      txt.append(el("span", "", label), el("br"), el("span", "muted small", help));
      row.append(r, txt);
      modes.append(row);
    }
    out.append(modes);
    if (state.approval === "auto") out.append(el("p", "warn small", "Mode autonome : Nemos et les agents peuvent lancer des commandes et agir sans te demander. Garde la liste « Jamais » à jour."));
    if (state.approval === "full") out.append(el("p", "warn small", "Accès complet activé : plus aucune confirmation, sauf pour une commande destructrice. Le bouton « Arrêter » et le journal d'activité restent là."));

    // emergency stop
    out.append(el("h3", "", "Arrêt d'urgence"));
    out.append(el("p", "muted small", state.hotkey ? "Ctrl + Alt + Échap, le bouton « Arrêter » du bandeau ou « stop Nemos » à la voix arrêtent tout de suite les actions en cours." : "Le bouton « Arrêter » du bandeau ou « stop Nemos » à la voix arrêtent tout de suite les actions en cours."));
    const stopB = el("button", "pill-btn", "Tout arrêter maintenant"); stopB.type = "button";
    stopB.addEventListener("click", () => stopAll("page"));
    out.append(inRow(stopB));

    out.append(el("h3", "", "Ce que Nemos peut faire"));
    const fams = el("div", "pc-fams");
    for (const [id, label] of FAMS) {
      const row = el("label", "check-row");
      const box = el("input"); box.type = "checkbox"; box.checked = !!state.families[id];
      box.addEventListener("change", () => { if (id === "files" && box.checked && !(state.fileFolders || []).length) advOpen = true; save({ families: { [id]: box.checked } }); });
      row.append(box, el("span", "", label));
      fams.append(row);
    }
    out.append(fams);

    // the lists of sites, folders and apps: folded (#554), opened by ticking the files, which need a folder
    const adv = el("details", "more more-block");
    adv.open = advOpen;
    adv.append(el("summary", "", "Avancé : sites, dossiers et applis"));
    adv.firstChild.addEventListener("click", () => { advOpen = !adv.open; });
    sec.append(adv);
    out = adv;

    if (state.families.web) {
      out.append(el("h3", "", "Moteur de recherche"));
      const sel = el("select");
      for (const [v, l] of [["google", "Google (par Gemini)"], ["duckduckgo", "DuckDuckGo"], ["brave", "Brave Search (clé BRAVE_API_KEY)"]]) { const o = el("option", "", l); o.value = v; sel.append(o); }
      sel.value = state.engine;
      sel.addEventListener("change", () => save({ engine: sel.value }));
      out.append(inRow(sel));
      if (state.engine === "brave" && !state.hasBrave) out.append(el("p", "warn small", "Ajoute la ligne BRAVE_API_KEY=… dans MES_CLES.txt pour utiliser Brave Search."));
    }

    // allowed folders
    out.append(el("h3", "", "Dossiers autorisés"));
    out.append(el("p", "muted small", "Nemos n'ouvre et n'imprime que les fichiers de ces dossiers. Les téléchargements vont toujours dans :"));
    const dl = el("p", "small", state.downloadsDir); dl.dataset.noi18n = ""; out.append(dl);
    const fl = el("ul", "pc-list");
    for (const f of state.folders) {
      const li = el("li"); const s = el("span", "", f); s.dataset.noi18n = "";
      const x = el("button", "link-btn", "Retirer"); x.type = "button";
      x.addEventListener("click", () => save({ folders: state.folders.filter((y) => y !== f) }));
      li.append(s, x); fl.append(li);
    }
    out.append(fl);
    const frow = el("div", "row");
    const fin = el("input"); fin.type = "text"; fin.placeholder = state.windows ? "C:\\Users\\…\\Documents\\Factures" : "/home/…/Documents"; fin.style.flex = "1"; fin.dataset.noi18n = "";
    const fadd = el("button", "pill-btn", "Ajouter"); fadd.type = "button";
    const fmsg = el("p", "warn small");
    fadd.addEventListener("click", () => { const v = fin.value.trim(); if (v) save({ folders: [...state.folders, v] }, fmsg); });
    frow.append(fin, fadd);
    if (state.windows) {
      const pick = el("button", "pill-btn", "Parcourir…"); pick.type = "button";
      pick.addEventListener("click", async () => { const r = await api("POST", "/api/actions/pick-folder", {}); if (r.dir) save({ folders: [...state.folders, r.dir] }, fmsg); });
      frow.append(pick);
    }
    out.append(frow, fmsg);

    if (state.families.files) filesBlock();

    // allowed apps
    if (state.families.open || state.families.input) {
      out.append(el("h3", "", "Applis autorisées"));
      out.append(el("p", "muted small", "Le nom que tu diras (« ouvre le tableur ») et le programme à lancer. Nemos ne tape et ne clique que dans ces applis."));
      const al = el("ul", "pc-list");
      for (const a of state.apps) {
        const li = el("li"); const s = el("span", "", a.name + " — " + a.exe); s.dataset.noi18n = "";
        const x = el("button", "link-btn", "Retirer"); x.type = "button";
        x.addEventListener("click", () => save({ apps: state.apps.filter((y) => y.name !== a.name) }));
        li.append(s, x); al.append(li);
      }
      out.append(al);
      const arow = el("div", "row");
      const an = el("input"); an.type = "text"; an.placeholder = "Nom (ex. : Tableur)"; an.style.flex = "1";
      const ae = el("input"); ae.type = "text"; ae.placeholder = state.windows ? "Programme (ex. : excel.exe)" : "Programme (ex. : libreoffice)"; ae.style.flex = "1"; ae.dataset.noi18n = "";
      const aadd = el("button", "pill-btn", "Ajouter"); aadd.type = "button";
      const amsg = el("p", "warn small");
      aadd.addEventListener("click", () => {
        if (!an.value.trim() || !ae.value.trim()) { amsg.textContent = T("Donne un nom et un programme."); return; }
        const before = state.apps.length;
        save({ apps: [...state.apps, { name: an.value.trim(), exe: ae.value.trim() }] }, amsg).then(() => { if (state.apps.length === before) amsg.textContent = T("Ce programme est refusé (shell, script ou installeur)."); });
      });
      arow.append(an, ae, aadd);
      out.append(arow, amsg);
    }

    // allowed sites
    const domains = (key, title) => {
      out.append(el("h3", "", title));
      out.append(el("p", "muted small", "Un site par ligne ou séparés par des virgules (ex. : service-public.fr). Vide : tous les sites publics, toujours avec confirmation."));
      const ta = el("textarea"); ta.rows = 2; ta.value = state[key].join(", "); ta.dataset.noi18n = "";
      ta.addEventListener("change", () => save({ [key]: ta.value }));
      out.append(ta);
    };
    if (state.families.download) domains("downloadDomains", "Sites autorisés pour les téléchargements");
    if (state.families.browser) domains("browserDomains", "Sites autorisés pour le navigateur piloté");

    // "never" list (#224): wins over "always allow"
    out.append(el("h3", "", "Jamais autorisé"));
    out.append(el("p", "muted small", "Sites, applis ou dossiers que Nemos ne touchera jamais, même avec « Toujours autoriser ». Un par ligne ou séparés par des virgules (ex. : banque.fr, Spotify, un chemin de dossier)."));
    const nta = el("textarea"); nta.rows = 2; nta.value = (state.never || []).join(", "); nta.dataset.noi18n = "";
    nta.addEventListener("change", () => save({ never: nta.value }));
    out.append(nta);

    // always allowed
    out.append(el("h3", "", "Toujours autorisé"));
    // kinds of action confirmed by hand again and again, counted from actions.log by the server
    if ((state.suggestions || []).length) {
      const sl = el("ul", "pc-list");
      for (const x of state.suggestions) {
        const li = el("li"); const t = el("span");
        const lab = el("span", "", x.label); lab.dataset.noi18n = "";
        const cnt = el("span", "", " (" + x.count + "×)"); cnt.dataset.noi18n = "";
        t.append(el("span", "", "Tu as souvent confirmé :"), el("span", "", " "), lab, cnt);
        const yes = el("button", "pill-btn", "Toujours autoriser"); yes.type = "button";
        yes.addEventListener("click", () => save({ alwaysAdd: x.key }));
        const no = el("button", "link-btn", "Pas maintenant"); no.type = "button";
        no.addEventListener("click", () => save({ dismissSuggestion: x.key }));
        li.append(t, yes, no); sl.append(li);
      }
      adv.before(sl);   // an offer to answer stays in sight
    }
    if (!state.always.length) out.append(el("p", "muted small", "Rien pour l'instant. Coche « Toujours autoriser » sur une proposition pour ne plus avoir à la confirmer (jamais pour le clavier, l'impression, les séquences ou ce qui vient d'une page web)."));
    else {
      const ul = el("ul", "pc-list");
      for (const a of state.always) {
        const li = el("li"); const s = el("span", "", a.label || a.key);
        const x = el("button", "link-btn", "Retirer"); x.type = "button";
        x.addEventListener("click", async () => { const r = await api("DELETE", "/api/actions/always", { key: a.key }); if (!r.error) { state = r; render(); } });
        li.append(s, x); ul.append(li);
      }
      out.append(ul);
      const all = el("button", "link-btn", "Tout retirer"); all.type = "button";
      all.addEventListener("click", async () => { const r = await api("DELETE", "/api/actions/always", { key: "*" }); if (!r.error) { state = r; render(); } });
      out.append(all);
    }

    out.append(el("h3", "", "Journal des actions"));
    out.append(el("p", "muted small", "Chaque action (proposée, confirmée, refusée ou arrêtée) est notée dans le fichier actions.log du dossier de données de Nemos."));
    const logB = el("button", "pill-btn", "Afficher le journal"); logB.type = "button";
    const pre = el("pre", "pc-log"); pre.hidden = true; pre.dataset.noi18n = "";
    logB.addEventListener("click", async () => {
      if (!pre.hidden) { pre.hidden = true; return; }
      const r = await api("GET", "/api/actions/log");
      pre.textContent = (r.lines || []).join("\n") || T("Journal vide.");
      pre.hidden = false;
    });
    out.append(inRow(logB));
    out.append(pre);
  }

  // Folders of the file tools: the known ones of this system offered unticked, plus any other one.
  function filesBlock() {
    out.append(el("h3", "", "Dossiers où Nemos gère les fichiers"));
    out.append(moreOf("Nemos peut y lister, chercher, lire un petit fichier texte, renommer et déplacer. Il ne supprime jamais rien (« à supprimer » va dans un dossier « _A trier ») et n'écrase jamais un fichier. Les fichiers cachés, les dossiers du système et ses propres données restent hors de portée."));
    const chosen = state.fileFolders || [];
    const same = (a, b) => (state.windows || state.platform === "darwin" ? a.toLowerCase() === b.toLowerCase() : a === b);
    const setList = async (list) => {
      const r = await api("PUT", "/api/actions", { fileFolders: list });
      if (r.families) { state = r; render(); }
      const m = sec && sec.querySelector(".pc-files-msg");
      if (m) m.textContent = r.error || "";
    };
    const box = el("div", "pc-fams");
    for (const k of state.fileSuggest || []) {
      const row = el("label", "check-row");
      const c = el("input"); c.type = "checkbox"; c.checked = chosen.some((f) => same(f, k.path));
      c.addEventListener("change", () => setList(c.checked ? [...chosen, k.path] : chosen.filter((f) => !same(f, k.path))));
      const p = el("span", "muted small", " · " + k.path); p.dataset.noi18n = "";
      row.append(c, el("span", "", KNOWN[k.id] || k.id), p);
      box.append(row);
    }
    out.append(box);
    const others = chosen.filter((f) => !(state.fileSuggest || []).some((k) => same(f, k.path)));
    if (others.length) {
      const ul = el("ul", "pc-list");
      for (const f of others) {
        const li = el("li"); const t = el("span", "", f); t.dataset.noi18n = "";
        const x = el("button", "link-btn", "Retirer"); x.type = "button";
        x.addEventListener("click", () => setList(chosen.filter((y) => y !== f)));
        li.append(t, x); ul.append(li);
      }
      out.append(ul);
    }
    const row = el("div", "row");
    const inp = el("input"); inp.type = "text"; inp.placeholder = state.windows ? "C:\\Users\\…\\Documents\\Factures" : "/home/…/Documents/Factures"; inp.style.flex = "1"; inp.dataset.noi18n = "";
    const add = el("button", "pill-btn", "Ajouter"); add.type = "button";
    add.addEventListener("click", () => { const v = inp.value.trim(); if (v) setList([...chosen, v]); });
    row.append(inp, add);
    if (state.windows) {
      const pick = el("button", "pill-btn", "Parcourir…"); pick.type = "button";
      pick.addEventListener("click", async () => { const r = await api("POST", "/api/actions/pick-folder", { kind: "files" }); if (r.dir) setList([...chosen, r.dir]); });
      row.append(pick);
    }
    out.append(row, el("p", "warn small pc-files-msg"));
    if (state.filesUndo) {
      const u = el("div", "row");
      const b = el("button", "pill-btn", "Annuler le dernier rangement"); b.type = "button";
      const m = el("span", "muted small");
      b.addEventListener("click", async () => { b.disabled = true; const r = await undoFiles(); m.textContent = T(r.error || r.message || "C'est fait."); if (!r.error) load(); else b.disabled = false; });
      u.append(b, m);
      out.append(u);
    }
  }
  const undoFiles = () => api("POST", "/api/actions/files-undo", {});
  // "Annuler ce rangement" under a file plan that ran: one click puts everything back.
  function undoLink(card) {
    const b = el("button", "link-btn", "Annuler ce rangement"); b.type = "button";
    const m = el("span", "tool-status");
    b.addEventListener("click", async () => { b.disabled = true; const r = await undoFiles(); b.remove(); setStatus(m, r.error ? "✗" : "↩", r.error || r.message || "C'est fait."); });
    const row = el("div", "tool-actions"); row.append(m, b);
    card.append(row);
  }

  // ---- confirmation cards ----
  // The mark and each sentence in their own element: the server's French sentences are translated as they appear.
  function warnLine(source) {
    const w = el("p", "pc-warn");
    w.append(el("span", "", "⚠ "), el("span", "", "Proposé après la lecture d'un contenu non fiable : vérifie bien avant de confirmer."));
    if (source) { const s = el("span", "", " (" + source + ")"); s.dataset.noi18n = ""; w.append(s); }
    return w;
  }
  function setStatus(box, mark, msg, prefix) {
    box.textContent = "";
    box.append(el("span", "", mark + " "));
    if (prefix) box.append(el("span", "", prefix), el("span", "", " · "));
    // "Étape 3 : <reason>": the step and the reason are translated apart
    const m = String(msg || "").match(/^(Étape \d+) : ([\s\S]+)$/);
    if (m) box.append(el("span", "", m[1]), el("span", "", " : "), el("span", "", m[2]));
    else box.append(el("span", "", msg));
  }
  const baseProposal = window.showToolProposal;
  window.showToolProposal = (p) => {
    if (!p || !p.local) {
      if (baseProposal) baseProposal(p);
      // a user tool (Slack, e-mail…) proposed after reading a web page: say so on its card
      if (p && p.untrusted && baseProposal) { const cards = document.querySelectorAll(".tool-card"); const c = cards[cards.length - 1]; if (c) c.insertBefore(warnLine(p.source), c.children[1] || null); }
      return;
    }
    const log = $("log");
    const card = el("div", "msg tool-card");
    const mine = p.kind === "main";   // the piloted browser is the user's for a moment (#508)
    const access = p.kind === "acces";
    card.append(el("div", "tool-head", mine ? "À toi de jouer" : p.kind === "guide" ? "Nemos te montre où cliquer" : access ? "Nemos demande un accès" : "Nemos veut agir sur l'ordinateur"));
    // one line per element, so each sentence is translated on its own (i18n.js rules)
    if (p.summary) {
      const s = el("div", "pc-summary");
      for (const line of String(p.summary).split("\n")) {
        const m = line.match(/^(\d+)\. (.*)$/);
        const d = el("div");
        if (m) d.append(el("span", "", m[1] + ". "), el("span", "", m[2])); else d.textContent = line;
        s.append(d);
      }
      card.append(s);
    }
    if (p.untrusted) card.append(warnLine(p.source));
    if (p.cls === "danger") card.append(el("p", "warn small", "Commande destructrice : vérifie bien avant de confirmer."));
    const actions = el("div", "tool-actions");
    const status = el("span", "tool-status");
    actions.append(status);
    card.append(actions);
    log.append(card);
    window.TurnUI.follow(log);
    if (p.error) { card.classList.add("failed"); setStatus(status, "✗", p.error); return; }
    if (p.autoResult) {
      card.classList.add(p.autoResult.error ? "failed" : "done");
      if (p.autoResult.error) setStatus(status, "✗", p.autoResult.error);
      else setStatus(status, "✓", p.autoResult.message || "C'est fait.", "Toujours autorisé");
      if (p.autoResult.undo) undoLink(card);
      return;
    }
    let alwaysBox = null;
    if (p.alwaysKey) {
      const row = el("label", "pc-always");
      alwaysBox = el("input"); alwaysBox.type = "checkbox";
      row.append(alwaysBox, el("span", "", "Toujours autoriser :"), el("span", "", p.alwaysLabel || p.name));
      card.insertBefore(row, actions);
    }
    if (p.sensitive) card.insertBefore(el("p", "pc-hint", "Action sensible : pour confirmer à la voix, dis « je confirme »."), actions);
    if (mine) card.insertBefore(el("p", "muted small", "Nemos est en pause : il ne lit rien dans le navigateur piloté tant que tu n'as pas fini."), actions);
    const no = el("button", "link-btn", mine ? "Abandonner" : "Annuler"); no.type = "button";
    const ok = el("button", "pill-btn primary", mine ? "C'est fait, continue" : p.kind === "guide" ? "Commencer" : access ? "Autoriser" : "Confirmer"); ok.type = "button";
    actions.append(no, ok);

    // A card left alone expires (the server refuses it too): a confirmation long after the request is not a confirmation (#224).
    const expiry = setTimeout(() => { if (!ok.isConnected) return; finish(); card.classList.add("cancelled"); status.textContent = T("Proposition expirée : redemande à Nemos."); }, p.expiresIn || 300000);
    const finish = () => { clearTimeout(expiry); ok.remove(); no.remove(); if (alwaysBox) alwaysBox.disabled = true; if (window.pendingToolConfirm === voice) window.pendingToolConfirm = null; };
    const run = async (by) => {
      ok.disabled = no.disabled = true;
      status.textContent = T(p.kind === "guide" ? "Suis le cercle violet à l'écran : c'est toi qui cliques." : "En cours…");
      const r = await api("POST", "/api/actions/confirm", { id: p.id, by, always: !!(alwaysBox && alwaysBox.checked) });
      finish();
      card.classList.add(r.error ? "failed" : "done");
      setStatus(status, r.error ? "✗" : "✓", r.error || r.message || "C'est fait.");
      if (r.undo) undoLink(card);
      // a command's output goes back to Nemos, even a failed one (#478); so does the page the user was busy with
      if ((p.kind === "commande" || (mine && !r.error) || r.again) && window.followToolResult) window.followToolResult(p);
    };
    // Voice: "oui" is enough for simple actions; sensitive ones (keyboard, browser forms, after a web page) need "je confirme".
    const voice = async (text) => {
      if (p.sensitive && !/\bconfirme\b/.test(norm(text))) {
        const m = "Action sensible : dis « je confirme » ou clique sur Confirmer.";
        if (typeof addMsg === "function") addMsg("system", m);
        if (typeof speak === "function") await speak(m);
        return;
      }
      await run("voix");
    };
    voice.handover = mine;   // "c'est fait" said aloud answers this card only (app.js)
    ok.addEventListener("click", () => run("clic"));
    no.addEventListener("click", () => { finish(); api("POST", "/api/actions/cancel", { id: p.id }); card.classList.add("cancelled"); status.textContent = T("Annulé."); });
    window.pendingToolConfirm = voice;
    if (p.autoStart) run("mode");   // a guide only shows (#526)
  };

  // ---- banner and emergency stop ----
  const banner = el("div", "pc-banner");
  banner.hidden = true;
  banner.setAttribute("role", "status");
  const bannerText = el("span");
  const bannerLabel = el("span");
  bannerText.append(el("span", "", "Nemos agit sur l'ordinateur :"), el("span", "", " "), bannerLabel);
  const bannerStop = el("button", "pill-btn primary", "Arrêter"); bannerStop.type = "button";
  bannerStop.addEventListener("click", () => stopAll("page"));
  banner.append(bannerText, bannerStop);
  const topbar = document.querySelector(".topbar");
  if (topbar) topbar.after(banner); else document.body.prepend(banner);

  // the reminder that stays in the Dialogue while full access is on
  const full = el("div", "pc-banner pc-full");
  full.hidden = true;
  full.setAttribute("role", "status");
  const fullOff = el("button", "pill-btn", "Désactiver"); fullOff.type = "button";
  fullOff.addEventListener("click", () => save({ approval: "ask" }));
  full.append(el("span", "", "Accès complet : Nemos agit sans rien demander."), fullOff);
  banner.after(full);
  function showFull(on) { full.hidden = !on; }

  async function stopAll(source) {
    banner.hidden = true;   // at once, even if the server is slow to answer
    await api("POST", "/api/actions/stop", { source });
    if (window.pendingToolConfirm) window.pendingToolConfirm = null;
    for (const c of document.querySelectorAll(".tool-card")) {
      const ok = c.querySelector(".pill-btn.primary"), no = c.querySelector(".link-btn");
      if (ok && no && c.querySelector(".pc-summary")) { ok.remove(); no.remove(); c.classList.add("cancelled"); const s = c.querySelector(".tool-status"); if (s) s.textContent = T("Annulé."); }
    }
  }
  window.onActionsState = (s) => {
    if (!s) return;
    if (s.full !== undefined) { showFull(s.full); return; }
    if (s.busy) { bannerLabel.textContent = s.label || ""; banner.hidden = false; }
    else banner.hidden = true;
    if (s.stopped && typeof addMsg === "function") addMsg("system", "Arrêt d'urgence : les actions sur l'ordinateur sont annulées.");
  };
  // "stop Nemos" / "arrête tout" said out loud
  window.actionsVoiceStop = (text) => {
    const n = norm(text);
    if (!/^(stop|stoppe|arrete|arretes|arrete tout|stop tout|halte)( tout)?( nemos?)?$/.test(n) || n === "stop" && banner.hidden) return false;
    stopAll("voix");
    return true;
  };

  addSection();
  load();
})();
