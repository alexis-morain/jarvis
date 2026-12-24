// Settings > Connectors (#545): the services connected to Nemos, then the ones to connect (services-catalog.js).
// A service is connected once, for every app. Behind a card there is an MCP server (one click, or added by hand: mcp-ui.js)
// or a connector (a mailbox, a channel's address: connectors-store.js). Secrets are never sent back by the server.
(() => {
  const root = document.getElementById("services");
  const $ = (id) => document.getElementById(id);
  const t = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
  const own = (e) => { e.setAttribute("data-noi18n", ""); return e; };   // names: the user's own, or the service's
  const btn = (cls, text, onClick) => { const b = el("button", cls, text); b.type = "button"; if (onClick) b.addEventListener("click", onClick); return b; };
  const api = (...a) => window.McpUi.api(...a);
  const { groups, custom, keys } = window.SERVICE_CATALOG;
  const CATALOG = {};
  for (const [id, name, desc, how] of [...groups.flatMap(([, l]) => l), ...custom]) CATALOG[id] = { id, name, desc, how };

  let servers = [], connectors = [], brevo = {};
  let view = 0;          // changes with each screen: an answer that comes back too late draws nothing
  let tab = "std", query = "";

  // ---- what is connected ----
  function mine() {
    const out = servers.map((s) => ({
      key: "m" + s.id, type: CATALOG[s.service] ? s.service : "mcp", name: s.name, server: s,
      bad: s.expired ? "À reconnecter" : !s.enabled ? "Désactivé" : s.error || !s.toolsAt ? "À vérifier" : "",
      sub: s.oauth ? "Connecté à ton compte" : s.transport === "http" ? "Adresse web" : "Commande sur cet ordinateur",
    }));
    for (const c of connectors) {
      // a Notion connected in one click is already there as a server
      if (c.type === "notion") { if (c.hasToken && !c.mcp) out.push({ key: "c" + c.id, type: "notion", name: c.name, connector: c, sub: "Par clé : pour les réunions seulement" }); continue; }
      if (!CATALOG[c.type]) continue;   // Things, away from a Mac
      const mail = c.type === "email";
      const sub = c.type === "todoist" ? "Par jeton : pour les tâches des réunions" : CATALOG[c.type].desc;
      out.push({ key: "c" + c.id, type: mail && /gmail/.test(c.host || "") ? "gmail" : c.type, name: c.name, connector: c, bad: c.ready ? "" : "À terminer", sub: (mail && c.fromEmail) || sub, raw: mail && !!c.fromEmail });
    }
    if (brevo.hasKey) out.push({ key: "brevo", type: "brevo", name: "Brevo", sub: CATALOG.brevo.desc });
    return out;
  }
  async function load() {
    const [a, b, c] = await Promise.all([api("GET", "/api/mcp"), api("GET", "/api/connectors"), api("GET", "/api/tools")]);
    servers = a.servers || []; connectors = b.connectors || []; brevo = c.brevo || {};
  }

  const tile = (type) => {
    const s = el("span", "svc-tile"), i = el("img");
    s.setAttribute("aria-hidden", "true");
    i.src = window.SERVICE_LOGOS[type] || window.SERVICE_LOGOS.mcp; i.alt = "";
    s.append(i);
    return s;
  };
  const words = (name, sub, raw) => { const g = el("span", "svc-grow"), d = el("span", "muted small", sub); g.append(own(el("strong", "", name)), raw ? own(d) : d); return g; };

  function screen() {
    view++;
    root.innerHTML = "";
    const body = root.closest(".set-body");
    if (body) body.scrollTop = 0;
    return view;
  }
  // the top of every screen but the first: the way back, the logo and the title
  function head(type, title, isName) {
    const now = screen();
    const h = el("h3", "", title), line = el("div", "svc-title"), status = el("p", "ok-msg svc-status");
    if (isName) own(h);
    line.append(tile(type), h);
    status.id = "svc-msg"; status.setAttribute("role", "status");
    root.append(btn("link-btn", "‹ Services", home), line, status);
    h.tabIndex = -1; h.focus();
    return now;
  }
  const say = (text, warn) => { const m = $("svc-msg"); if (m) { m.className = (warn ? "warn" : "ok-msg") + " svc-status"; m.textContent = text || ""; } };

  // ---- the page ----
  function home() {
    screen();
    const top = el("div", "svc-head"), left = el("div"), q = el("input", "svc-search"), a = el("div"), b = el("div");
    left.append(el("h3", "", "Services"), el("p", "muted", "Connecte un service une fois : toutes les apps de Nemos peuvent s'en servir."));
    q.type = "search"; q.placeholder = t("Rechercher…"); q.value = query; q.setAttribute("aria-label", t("Rechercher un service"));
    top.append(left, q);
    root.append(top, a, b);
    const draw = () => { drawMine(a); drawNew(b); };
    q.addEventListener("input", () => { query = q.value; draw(); });
    draw();
  }
  const norm = (x) => x.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");
  const hit = (x) => norm(x).includes(norm(query.trim()));

  function drawMine(box) {
    box.innerHTML = "";
    box.append(el("h4", "svc-part", "Mes services connectés"));
    const all = mine(), list = all.filter((s) => hit(s.name + " " + CATALOG[s.type].name + " " + t(s.sub)));
    if (!list.length) { box.append(el("p", "muted", all.length ? "Aucun de tes services ne correspond." : "Rien n'est encore connecté. Choisis un premier service ci-dessous.")); return; }
    const ul = el("ul", "svc-cards");
    for (const s of list) {
      const li = el("li"), b = btn("svc-card", undefined, () => service(s.key));
      b.append(tile(s.type), words(s.name, s.sub, s.raw), el("span", "svc-state" + (s.bad ? " bad" : ""), s.bad || "✓ Connecté"));
      li.append(b); ul.append(li);
    }
    box.append(ul);
  }

  function cards(list) {
    const ul = el("ul", "svc-cards");
    for (const [id, name, desc, how] of list) {
      const li = el("li", "svc-card"), g = words(name, desc);
      if (how === "mcp" || how === "import" || id === "email") g.firstChild.removeAttribute("data-noi18n");
      li.append(tile(id), g);
      if (how === "soon") li.append(el("span", "muted small", "Bientôt"));
      else {
        const b = btn("pill-btn", how === "import" ? "Choisir" : how === "zapier" ? "Par Zapier" : "Connecter", () => connect(id));
        b.setAttribute("aria-label", t(b.textContent) + " : " + t(name));
        li.append(b);
      }
      ul.append(li);
    }
    return ul;
  }

  function drawNew(box) {
    box.innerHTML = "";
    const q = query.trim(), have = new Set(mine().map((s) => s.type));
    const bar = el("div", "svc-new");
    bar.append(el("h4", "svc-part", "Connecter un nouveau service"));
    if (!q) {   // a search looks in both
      const seg = el("div", "svc-seg");
      for (const [id, label] of [["std", "Standards"], ["own", "Personnalisés"]]) {
        const b = btn("", label, () => { tab = id; drawNew(box); box.querySelector('[aria-pressed="true"]').focus(); });
        b.setAttribute("aria-pressed", tab === id ? "true" : "false");
        seg.append(b);
      }
      bar.append(seg);
    }
    box.append(bar);
    // a service already connected is only shown above: its page offers another account
    const free = (l) => l.filter(([id, name, desc]) => hit(name + " " + t(name) + " " + t(desc)) && (l === custom || !have.has(id)));
    let shown = 0;
    if (q || tab === "std") for (const [name, l] of groups) { const f = free(l); if (f.length) { shown += f.length; box.append(el("h5", "svc-group", name), cards(f)); } }
    if (q || tab === "own") {
      const f = free(custom);
      if (!q) box.append(el("p", "muted small", "Ton service n'est pas dans la liste ? Connecte-le avec son adresse."));
      if (f.length) { shown += f.length; box.append(cards(f)); }
    }
    if (!shown) box.append(el("p", "muted", "Aucun autre service à ce nom. Tu peux le connecter comme outil externe (serveur MCP) ou par un webhook."), cards(custom.slice(0, 2)));
  }

  // ---- connecting ----
  function connect(id, serverId) {
    const c = CATALOG[id];
    if (!c) return home();
    if (serverId || c.how === "login") return login(c, serverId);
    if (c.how === "zapier") { login(CATALOG.zapier); return say("Ce service passe par Zapier : connecte Zapier, puis choisis-y ce que Nemos peut utiliser."); }
    head(id, c.name, !["mcp", "import", "email"].includes(id));
    const box = el("div", "svc-panel");
    root.append(box);
    if (c.how === "import") return window.McpUi.showImport(box, load);
    if (c.how === "mcp" || c.how === "key") return window.McpUi.form(box, null, async (s) => { await load(); service("m" + s.id); testServer(s.id); }, c.how === "key" ? { name: c.name, url: keys[id] } : {});
    if (c.how === "brevo") return brevoPanel(box);
    if (c.how === "email") return emailPanel(box, { type: "email", name: id === "gmail" ? "Gmail" : t("E-mail"), host: id === "gmail" ? "smtp.gmail.com" : "", port: 587, security: "starttls" });
    if (c.how === "things") return thingsPanel(box, { type: "things", name: c.name });
    hookPanel(box, { type: id, name: c.name });
  }

  // One click: the service's page opens in the browser, the user agrees there, the server tells when it is done.
  function login(c, serverId) {
    const now = head(c.id, c.name, true), box = el("div", "svc-panel");
    const go = btn("pill-btn primary", "Connecter", async () => {
      go.disabled = true;
      say("Ouverture de la page…");
      const r = await api("POST", "/api/mcp/connect", serverId ? { id: serverId } : { service: c.id });
      if (view !== now) return;
      if (r.error) { go.disabled = false; return say(r.error, true); }
      window.openExternal(r.url);
      say("En attente de ton accord dans le navigateur…");
      const again = btn("link-btn", "Rouvrir la page", () => window.openExternal(r.url));
      go.after(again);
      while (view === now) {
        await new Promise((ok) => setTimeout(ok, 1500));
        const s = await api("GET", "/api/mcp/connect/" + r.state);
        if (view !== now) return;
        if (s.status === "waiting" || !s.status) continue;
        if (s.status === "error") { go.disabled = false; again.remove(); return say(s.error, true); }
        await load();
        if (view !== now) return;
        service("m" + s.id);
        return say("✓ C'est connecté. Toutes les apps de Nemos peuvent s'en servir.");
      }
    });
    box.append(el("p", "muted", "Une page de ce service s'ouvre dans ton navigateur. Tu acceptes, et c'est fini."), go);
    root.append(box);
    if (c.id === "todoist" && !serverId) todoistPanel(box, { type: "todoist", name: c.name }, true);
  }

  // ---- one service ----
  const perm = (label, right) => { const d = el(right.tagName === "INPUT" ? "label" : "div", "svc-perm"); d.append(el("span", "", label), right); return d; };
  const check = (checked, onChange) => { const i = el("input"); i.type = "checkbox"; i.checked = checked; i.addEventListener("change", () => onChange(i)); return i; };
  async function testServer(id) {
    const now = view;
    say("Vérification…");
    const r = await api("POST", "/api/mcp/" + id + "/test");
    await load();
    if (view !== now) return;
    service("m" + id);
    say(r.error || "✓ La connexion fonctionne.", !!r.error);
  }
  async function changeServer(key, id, body, box) {
    const r = await api("PUT", "/api/mcp/" + id, body);
    if (r.error) { box.checked = !box.checked; return say(r.error, true); }
    await load(); service(key); say("✓ Enregistré");
  }

  function service(key) {
    const s = mine().find((x) => x.key === key);
    if (!s) return home();
    head(s.type, s.name, true);
    const box = el("div", "svc-panel");
    root.append(box);
    if (s.server) return serverPage(s, box);
    if (s.type === "brevo") return brevoPanel(box, true);
    const c = s.connector;
    if (c.type === "notion") {
      box.append(el("p", "", "Cette clé sert seulement à ranger tes réunions et à créer des tâches. En un clic, Nemos pourra aussi chercher, lire et compléter tes pages."));
      box.append(btn("pill-btn primary", "Passer à la connexion en un clic", () => connect("notion")));
      toMeetings(box);
    } else if (c.type === "email") emailPanel(box, c);
    else if (c.type === "todoist") todoistPanel(box, c);
    else if (c.type === "things") thingsPanel(box, c);
    else hookPanel(box, c);
    foot(box, { test: c.ready ? () => runTest(c.id) : null, another: ["notion", "things"].includes(c.type) ? "" : s.type, rename: c, remove: "/api/connectors/" + c.id });
  }

  async function runTest(id) {
    say("Envoi du test…");
    const now = view, r = await api("POST", "/api/connectors/" + id + "/test");
    if (view === now) say(r.error || "✓ " + r.message, !!r.error);
  }
  function toMeetings(box) {
    const p = el("p", "muted small svc-note");
    p.append(el("span", "", "Le rangement des réunions et les modèles de message se règlent dans l'app Réunions."), document.createTextNode(" "), btn("link-btn", "Ouvrir ce réglage", () => { $("setup").hidden = true; window.openAppSettings("reunion"); }));
    box.append(p);
  }

  function serverPage(s, box) {
    const srv = s.server;
    if (srv.expired) {
      const a = el("div", "svc-alert");
      a.append(el("span", "", "La connexion a expiré."), btn("pill-btn primary", "Reconnecter", () => connect(s.type, srv.id)));
      box.append(a);
    } else if (srv.error) box.append(el("p", "warn small", srv.error));
    if (!srv.oauth) {
      box.append(perm("Activé", check(srv.enabled, (i) => changeServer(s.key, srv.id, { enabled: i.checked }, i))));
      if (s.type === "notion") box.append(btn("pill-btn primary", "Passer à la connexion en un clic", () => connect("notion")));
    }
    if (srv.tools.length) {
      const reads = srv.tools.filter((x) => x.readOnly);
      if (reads.length) box.append(perm("Chercher et lire sans me demander", check(reads.every((x) => !x.ask), (i) => changeServer(s.key, srv.id, { toolAsk: Object.fromEntries(reads.map((x) => [x.name, !i.checked])) }, i))));
      if (srv.tools.length > reads.length) box.append(perm("Ajouter, modifier ou supprimer", el("span", "muted small", "Toujours avec ton accord")));
      const d = el("details", "svc-more"); d.append(el("summary", "", "Voir le détail des outils"));
      window.McpUi.tools(d, srv);
      box.append(d);
    }
    if (!srv.oauth) {
      const d = el("details", "svc-more"); d.append(el("summary", "", "Réglages du serveur"));
      window.McpUi.form(d, srv, async () => { await load(); service(s.key); testServer(srv.id); });
      box.append(d);
    }
    if (s.type === "notion" && srv.oauth) toMeetings(box);
    foot(box, { test: () => testServer(srv.id), another: srv.oauth ? s.type : "", remove: "/api/mcp/" + srv.id });
  }

  function foot(box, o) {
    const row = el("div", "svc-foot");
    if (o.test) row.append(btn("pill-btn", "Tester", o.test));
    if (o.another) row.append(btn("pill-btn", "Ajouter un autre compte", () => connect(o.another)));
    if (o.rename) row.append(btn("pill-btn", "Renommer", async () => {
      const n = window.prompt(t("Nom de ce service"), o.rename.name);
      if (!n || !n.trim()) return;
      const r = await api("PUT", "/api/connectors/" + o.rename.id, { name: n.trim() });
      if (r.error) return say(r.error, true);
      await load(); service("c" + o.rename.id);
    }));
    const rm = btn("link-btn danger-link svc-push", "Débrancher", async () => {
      if (rm.dataset.armed !== "1") { rm.dataset.armed = "1"; rm.textContent = "Confirmer : débrancher"; return; }
      const r = await api("DELETE", o.remove);
      if (r.error) return say(r.error, true);
      await load(); home();
    });
    row.append(rm);
    box.append(row);
  }

  // ---- the forms ----
  // c without id: not created yet. It only exists once its settings are accepted, so a form left halfway leaves nothing.
  async function save(c, body) {
    say("Enregistrement…");
    let id = c.id;
    if (!id) {
      const n = connectors.filter((x) => x.name.replace(/ \d+$/, "") === c.name).length;
      const r = await api("POST", "/api/connectors", { type: c.type, name: c.name + (n ? " " + (n + 1) : "") });
      if (r.error) return say(r.error, true);
      id = r.connector.id;
    }
    const r = await api("PUT", "/api/connectors/" + id, body);
    if (r.error) { if (!c.id) await api("DELETE", "/api/connectors/" + id); return say(r.error, true); }
    await load();
    service("c" + id);
    // a test e-mail or a read of Todoist only reaches the user; a channel or a scenario may concern other people
    if (c.type === "email" || c.type === "todoist") runTest(id);
    else say("✓ Enregistré. Clique sur « Tester » pour vérifier.");
  }
  const field = (label, input) => { const l = el("label", "mcp-l"); l.append(el("span", "", label), input); return l; };
  const input = (type, value, ph) => { const i = own(el("input")); i.type = type; i.value = value || ""; if (ph) i.placeholder = t(ph); i.setAttribute("autocomplete", type === "password" ? "new-password" : "off"); return i; };

  const MAIL_HINTS = {
    "smtp.gmail.com": "Gmail : crée un « mot de passe d'application » sur myaccount.google.com/apppasswords (la validation en deux étapes doit être active) et colle-le comme mot de passe.",
    "smtp.office365.com": "Microsoft 365 : ton administrateur doit autoriser l'envoi SMTP ; avec la validation en deux étapes, utilise un mot de passe d'application.",
    "smtp-mail.outlook.com": "Outlook.com : avec la validation en deux étapes, crée un mot de passe d'application sur account.live.com/proofs/AppPassword.",
    "smtp-relay.brevo.com": "Brevo : identifiant et clé SMTP dans Brevo > SMTP et API > SMTP. L'expéditeur doit être validé dans Brevo.",
  };
  const PRESETS = [["smtp.gmail.com|587|starttls", "Gmail"], ["smtp.office365.com|587|starttls", "Outlook / Microsoft 365"], ["smtp-mail.outlook.com|587|starttls", "Outlook.com / Hotmail"], ["ssl0.ovh.net|587|starttls", "OVH"],
    ["smtp.ionos.fr|587|starttls", "IONOS"], ["smtp.orange.fr|465|ssl", "Orange"], ["smtp-relay.brevo.com|587|starttls", "Brevo (SMTP)"], ["other", "Autre"]];

  function emailPanel(box, c) {
    const preset = el("select"), hint = el("p", "muted small"), sec = el("select"), more = el("details", "svc-more");
    preset.append(new Option(t("— Choisis pour pré-remplir —"), ""), ...PRESETS.map(([v, l]) => new Option(t(l), v)));
    sec.append(new Option("SSL/TLS", "ssl"), new Option("STARTTLS", "starttls"), new Option(t("Aucune"), "none"));
    sec.value = c.security || "starttls";
    const from = input("email", c.fromEmail, "toi@exemple.fr"), pass = input("password", "", c.hasPassword ? "Mot de passe enregistré (caché)" : "Mot de passe"), fromName = input("text", c.fromName);
    const host = input("text", c.host, "smtp.exemple.fr"), port = input("number", c.host ? c.port : ""), user = input("text", c.user);
    more.append(el("summary", "", "Serveur, port et sécurité"), field("Serveur d'envoi", host), field("Port", port), field("Sécurité", sec), field("Identifiant", user));
    const known = PRESETS.find(([v]) => v.split("|")[0] === c.host);
    preset.value = known ? known[0] : c.host ? "other" : "";
    const showHint = () => { hint.textContent = MAIL_HINTS[host.value.trim()] || ""; };
    preset.addEventListener("change", () => {
      const [h, p, s] = preset.value.split("|");
      if (s) { host.value = h; port.value = p; sec.value = s; } else more.open = preset.value === "other";
      showHint();
    });
    showHint();
    box.append(field("Ta messagerie", preset), hint, field("Adresse d'expéditeur", from), field("Mot de passe", pass), field("Nom affiché", fromName), more);
    if (window.richSelect) window.richSelect(preset);
    box.append(btn("pill-btn primary svc-save", c.id ? "Enregistrer" : "Connecter et tester", () => save(c, {
      host: host.value, port: Number(port.value) || (sec.value === "starttls" ? 587 : 465), security: sec.value,
      user: user.value.trim() || from.value.trim(), password: pass.value, fromEmail: from.value, fromName: fromName.value,
    })));
    if (c.id) toMeetings(box);
  }

  const STEPS = {
    slack: ["Sur api.slack.com/apps, clique « Create New App » > « From scratch » et choisis ton espace de travail.", "Dans « Incoming Webhooks », active l'option, puis « Add New Webhook to Workspace » et choisis le canal.", "Copie l'adresse (https://hooks.slack.com/services/…) et colle-la ci-dessous."],
    discord: ["Dans Discord : réglages du salon > Intégrations > Webhooks > Nouveau webhook, puis copie son adresse."],
    teams: ["Dans Teams : ⋯ du canal > Workflows > le modèle qui publie dans un canal à la réception d'un webhook, puis copie l'adresse."],
    gchat: ["Dans Google Chat : nom de l'espace > Applications et intégrations > Webhooks, puis copie l'adresse."],
    webhook: ["n8n : ajoute un nœud « Webhook » (méthode POST), copie la « Production URL » et active le workflow.", "Make : module « Webhooks » > « Custom webhook », puis copie l'adresse.", "Zapier : déclencheur « Webhooks by Zapier » > « Catch Hook », puis copie l'adresse."],
  };
  function hookPanel(box, c) {
    const hook = c.type === "webhook", ol = el(STEPS[c.type].length > 1 && !hook ? "ol" : "ul", "steps");
    for (const s of STEPS[c.type]) ol.append(el("li", "", s));
    const url = input("password", "", c.hasUrl ? "Adresse enregistrée (cachée)" : "https://…");
    const desc = own(el("textarea")); desc.rows = 3; desc.value = c.description || "";
    if (hook) desc.placeholder = t("Exemple : quand je demande d'ajouter une tâche. Champs : titre, échéance (AAAA-MM-JJ), projet.");
    const method = el("select"); method.append(new Option(t("POST (les informations dans le corps, en JSON)"), "POST"), new Option(t("GET (les informations dans l'adresse)"), "GET")); method.value = c.method || "POST";
    box.append(ol, field("Adresse du webhook", url), field("Quand Nemos doit-il s'en servir ?", desc));
    if (hook) { box.append(field("Méthode", method)); if (window.richSelect) window.richSelect(method); }
    box.append(btn("pill-btn primary svc-save", c.id ? "Enregistrer" : "Connecter", () => {
      if (!url.value.trim() && !c.hasUrl) return say("Colle d'abord l'adresse.", true);
      save(c, { url: url.value, description: desc.value, ...(hook ? { method: method.value } : {}) });
    }));
    if (c.id && !hook) toMeetings(box);
  }

  // alt: under the one-click connection, which does not create a meeting's tasks
  function todoistPanel(box, c, alt) {
    const token = input("password", "", c.hasToken ? "Jeton enregistré (caché)" : "Jeton d'API"), project = input("text", c.project, "Boîte de réception");
    if (alt) box.append(el("h4", "svc-part", "Ou avec ton jeton personnel"));
    box.append(el("p", "muted small", "Pour créer les tâches de tes réunions dans Todoist. Ton jeton est dans Todoist > Paramètres > Intégrations > Développeur."),
      field("Jeton d'API", token), field("Projet (facultatif : son lien ou son identifiant)", project));
    box.append(btn("pill-btn primary svc-save", c.id ? "Enregistrer" : "Connecter et tester", () => {
      if (!token.value.trim() && !c.hasToken) return say("Colle d'abord ton jeton Todoist.", true);
      save(c, { token: token.value.trim(), project: project.value.trim() });
    }));
  }

  function thingsPanel(box, c) {
    box.append(el("p", "", "Nemos ajoute les tâches de tes réunions dans la boîte de réception de Things, sur ce Mac. Aucun compte à relier : la première fois, Things te demande d'autoriser ses liens."));
    if (!c.id) box.append(btn("pill-btn primary svc-save", "Connecter", () => save(c, {})));
  }

  function brevoPanel(box, on) {
    const key = input("password", "", on ? "Valeur enregistrée (cachée)" : "xkeysib-…"), from = input("email", brevo.senderEmail, "toi@exemple.fr"), name = input("text", brevo.senderName);
    box.append(el("p", "muted small", "Clé API : Brevo > SMTP & API > Clés API. L'adresse d'expéditeur doit être validée dans Brevo."), field("Clé API", key), field("Adresse d'expéditeur", from), field("Nom affiché", name));
    box.append(btn("pill-btn primary svc-save", on ? "Enregistrer" : "Connecter", async () => {
      if (!on && !key.value.trim()) return say("Colle d'abord la clé.", true);
      const r = await api("PUT", "/api/tools/brevo", { key: key.value, senderEmail: from.value, senderName: name.value });
      if (r.error) return say(r.error, true);
      await load(); service("brevo"); say("✓ Enregistré");
    }));
    if (on) foot(box, { remove: "/api/tools/brevo" });
  }

  // id: open the page that connects this service (the "Un service manque" card)
  async function show(id) {
    query = ""; tab = "std";
    const now = screen();
    await load();
    if (view !== now) return;
    if (id && CATALOG[id]) connect(id); else home();
  }
  $("set-nav").addEventListener("click", (e) => { if (e.target.closest('[data-sec="connecteurs"]')) show(); });
  window.loadConnectors = (id) => show(typeof id === "string" ? id : "");
})();
