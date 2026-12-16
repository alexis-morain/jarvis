// Settings > Connectors and tools: the named connectors (E-mail, Notion, Slack, Webhook) a note can be sent to.
// The MCP card and the list of MCP servers come from mcp-ui.js.
// A list of the connected ones (click a row to open all its settings, pencil to rename), then the available ones as cards with a "Connecter" button.
// Secrets are never sent back by the server: the page only knows whether one is saved.
(() => {
  const $ = (id) => document.getElementById(id);
  const t = (s) => (window.tr ? window.tr(s) : s);
  const esc = (s) => String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

  async function api(method, url, body) {
    try { return await (await fetch(url, { method, headers: { "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined })).json(); }
    catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
  }

  const TYPES = {
    email: { label: "E-mail", desc: "Envoyer tes notes depuis ta propre boîte mail (Gmail, Outlook, OVH…).", example: "Exemple : E-mail · Pro" },
    notion: { label: "Notion", desc: "Ranger tes réunions et créer tes tâches dans tes bases Notion.", example: "Exemple : Notion · Asso A" },
    slack: { label: "Slack", desc: "Publier tes notes dans un canal Slack.", example: "Exemple : Slack · #direction" },
    webhook: { label: "Webhook", desc: "Envoyer tes notes à un scénario n8n, Make ou Zapier.", example: "Exemple : Webhook · n8n" },
  };
  const ORDER = ["email", "notion", "slack", "webhook"];
  let list = [];
  let current = null;   // id of the connector shown

  const msg = (text, warn) => { const m = $("cx-msg"); if (m) { m.className = warn ? "warn" : "ok-msg"; m.textContent = text || ""; } };
  const kindText = (c) => t(TYPES[c.type].label) + (c.ready ? "" : " · " + t("à terminer"));

  // One row per connector: name (renamed with the pencil), type, and its settings opened below when chosen.
  function renderList() {
    const ul = $("conn-list");
    ul.innerHTML = "";
    if (!list.length) {
      const li = document.createElement("li");
      li.className = "conn-empty muted";
      li.textContent = t("Aucun connecteur");
      ul.append(li);
    }
    for (const c of list) {
      const open = c.id === current;
      const li = document.createElement("li");
      li.className = "conn-row" + (open ? " open" : "");
      li.dataset.id = c.id;
      const head = document.createElement("div");
      head.className = "conn-head";
      const main = document.createElement("button");
      main.type = "button";
      main.className = "conn-main";
      main.setAttribute("aria-expanded", open ? "true" : "false");
      const name = document.createElement("strong");
      name.className = "conn-name";
      name.setAttribute("data-noi18n", "");
      name.textContent = c.name;
      const kind = document.createElement("span");
      kind.className = "conn-kind";
      kind.textContent = kindText(c);
      main.append(name, kind);
      main.addEventListener("click", () => { current = open ? null : c.id; render(); });
      const pencil = document.createElement("button");
      pencil.type = "button";
      pencil.className = "conn-pencil";
      pencil.title = t("Renommer ce connecteur");
      pencil.setAttribute("aria-label", t("Renommer ce connecteur"));
      pencil.textContent = "✎";
      pencil.addEventListener("click", () => rename(c, name, pencil));
      head.append(main, pencil);
      li.append(head);
      if (open) {
        const slot = document.createElement("div");
        slot.id = "conn-panel";
        slot.className = "conn-panel";
        li.append(slot);
      }
      ul.append(li);
    }
  }

  // updates the names and states already on screen without rebuilding the open settings
  function refreshHeads() {
    for (const li of $("conn-list").querySelectorAll(".conn-row")) {
      const c = list.find((x) => x.id === li.dataset.id);
      if (!c) continue;
      li.querySelector(".conn-name").textContent = c.name;
      li.querySelector(".conn-kind").textContent = kindText(c);
    }
  }

  // the name becomes a field in place; Enter or leaving saves, Escape cancels
  function rename(c, nameEl, pencil) {
    const input = document.createElement("input");
    input.type = "text";
    input.maxLength = 60;
    input.className = "conn-rename";
    input.value = c.name;
    input.setAttribute("aria-label", t("Renommer ce connecteur"));
    let done = false;
    const finish = async (save) => {
      if (done) return;
      done = true;
      const v = input.value.trim();
      input.replaceWith(nameEl);
      pencil.hidden = false;
      if (!save || !v || v === c.name) return;
      const r = await api("PUT", "/api/connectors/" + c.id, { name: v });
      if (r.error) return window.alert(t(r.error));
      list = r.connectors;
      refreshHeads();
      msg("✓ Enregistré");
    };
    input.addEventListener("keydown", (e) => { if (e.key === "Enter") finish(true); else if (e.key === "Escape") finish(false); });
    input.addEventListener("blur", () => finish(true));
    nameEl.replaceWith(input);
    pencil.hidden = true;
    input.focus();
    input.select();
  }

  // available connectors as cards: one click on "Connecter" creates it and opens all its settings
  function renderCards() {
    const grid = $("conn-cards");
    grid.innerHTML = "";
    for (const type of ORDER) {
      const card = document.createElement("div");
      card.className = "kind-card conn-card";
      const strong = document.createElement("strong");
      strong.textContent = t(TYPES[type].label);
      const desc = document.createElement("span");
      desc.textContent = t(TYPES[type].desc);
      const b = document.createElement("button");
      b.type = "button";
      b.className = "pill-btn primary";
      b.textContent = t("Connecter");
      b.setAttribute("aria-label", t("Connecter") + " " + t(TYPES[type].label));
      b.addEventListener("click", () => connect(type, b));
      card.append(strong, desc, b);
      grid.append(card);
    }
    // MCP servers have their own list and settings (mcp-ui.js)
    if (window.mcpCard) window.mcpCard(grid);
  }

  async function connect(type, button) {
    // the first one of a type takes its plain name, the next ones a number the user can change with the pencil
    const n = list.filter((c) => c.type === type).length;
    const name = t(TYPES[type].label) + (n ? " " + (n + 1) : "");
    button.disabled = true;
    const r = await api("POST", "/api/connectors", { type, name });
    button.disabled = false;
    if (r.error) return window.alert(t(r.error));
    list = r.connectors;
    current = r.connector.id;
    render();
    const row = $("conn-list").querySelector(`[data-id="${current}"]`);
    if (row && row.scrollIntoView) row.scrollIntoView({ block: "nearest", behavior: window.scrollMotion() });
  }

  function render() {
    if (current && !list.some((c) => c.id === current)) current = null;
    renderList();
    const c = list.find((x) => x.id === current);
    if (c) renderPanel($("conn-panel"), c);
  }

  const commonFoot = (buttons) => `<div class="row save-row"><button type="button" id="cx-remove" class="link-btn danger-link">Débrancher</button><span id="cx-msg" class="ok-msg"></span>${buttons || ""}</div>`;

  function wireCommon(c) {
    $("cx-remove").addEventListener("click", async (e) => {
      const b = e.currentTarget;
      if (b.dataset.armed !== "1") { b.dataset.armed = "1"; b.textContent = "Confirmer : débrancher"; return; }
      const r = await api("DELETE", "/api/connectors/" + c.id);
      if (r.error) return msg(r.error, true);
      list = r.connectors;
      current = null;
      render();
    });
    const test = $("cx-test");
    if (test) test.addEventListener("click", async () => {
      msg("Envoi du test…");
      test.disabled = true;
      const r = await api("POST", "/api/connectors/" + c.id + "/test");
      test.disabled = false;
      msg(r.error || "✓ " + r.message, !!r.error);
    });
  }

  // reloads the list after a change, keeping the panel open (secrets stay hidden: only has* flags come back)
  function updated(r) {
    list = r.connectors;
    refreshHeads();
    return list.find((x) => x.id === current);
  }

  function renderPanel(panel, c) {
    if (c.type === "email") return emailPanel(panel, c);
    if (c.type === "notion") return notionPanel(panel, c);
    return hookPanel(panel, c);
  }

  const MAIL_HINTS = {
    "smtp.gmail.com": "Gmail : crée un « mot de passe d'application » sur myaccount.google.com/apppasswords (la validation en deux étapes doit être active) et colle-le comme mot de passe.",
    "smtp.office365.com": "Microsoft 365 : ton administrateur doit autoriser l'envoi SMTP ; avec la validation en deux étapes, utilise un mot de passe d'application.",
    "smtp-mail.outlook.com": "Outlook.com : avec la validation en deux étapes, crée un mot de passe d'application sur account.live.com/proofs/AppPassword.",
    "smtp-relay.brevo.com": "Brevo : identifiant et clé SMTP dans Brevo > SMTP et API > SMTP. L'expéditeur doit être validé dans Brevo.",
  };
  const PRESETS = [
    ["smtp.gmail.com|587|starttls", "Gmail"], ["smtp.office365.com|587|starttls", "Outlook / Microsoft 365"], ["smtp-mail.outlook.com|587|starttls", "Outlook.com / Hotmail"],
    ["ssl0.ovh.net|587|starttls", "OVH"], ["smtp.ionos.fr|587|starttls", "IONOS"], ["smtp.orange.fr|465|ssl", "Orange"], ["smtp-relay.brevo.com|587|starttls", "Brevo (SMTP)"], ["other", "Autre"],
  ];

  function emailPanel(panel, c) {
    panel.innerHTML = `
      <p class="muted">Pour envoyer tes notes améliorées par e-mail depuis une note (« Envoyer vers »), Jarvis passe par ta propre boîte mail. Indique ici son serveur d'envoi.</p>
      <div class="field">
        <span class="field-label">Ta messagerie</span>
        <select id="cx-preset"><option value="">— Choisis pour pré-remplir —</option>${PRESETS.map(([v, l]) => `<option value="${v}">${esc(l)}</option>`).join("")}</select>
        <p id="cx-hint" class="muted small"></p>
      </div>
      <div class="mail-grid">
        <label class="mg-wide">Serveur d'envoi<input id="cx-host" type="text" placeholder="smtp.exemple.fr" autocomplete="off" /></label>
        <label>Port<input id="cx-port" type="number" min="1" max="65535" placeholder="587" /></label>
        <label>Sécurité<select id="cx-security"><option value="ssl">SSL/TLS</option><option value="starttls">STARTTLS</option><option value="none">Aucune</option></select></label>
        <label class="mg-half">Identifiant<input id="cx-user" type="text" placeholder="souvent ton adresse e-mail" autocomplete="off" /></label>
        <label class="mg-half">Mot de passe<input id="cx-pass" type="password" placeholder="Mot de passe" autocomplete="new-password" /></label>
        <label class="mg-half">Adresse d'expéditeur<input id="cx-from" type="email" placeholder="toi@exemple.fr" autocomplete="off" /></label>
        <label class="mg-half">Nom affiché<input id="cx-fromname" type="text" placeholder="ex. Vianney" autocomplete="off" /></label>
      </div>` + commonFoot('<button type="button" id="cx-test" class="pill-btn" hidden>Envoyer un test</button><button type="button" id="cx-save" class="pill-btn primary">Enregistrer</button>');
    wireCommon(c);
    for (const s of panel.querySelectorAll("select")) if (window.richSelect) window.richSelect(s);
    const fill = (s) => {
      $("cx-host").value = s.host || "";
      $("cx-port").value = s.host ? s.port : "";
      $("cx-security").value = s.security || "ssl";
      $("cx-user").value = s.user || "";
      $("cx-from").value = s.fromEmail || "";
      $("cx-fromname").value = s.fromName || "";
      $("cx-pass").value = "";
      $("cx-pass").placeholder = t(s.hasPassword ? "Mot de passe enregistré (caché)" : "Mot de passe");
      $("cx-test").hidden = !s.host;
      $("cx-hint").textContent = t(MAIL_HINTS[s.host] || "");
      const opt = PRESETS.find(([v]) => v.split("|")[0] === s.host);
      $("cx-preset").value = opt ? opt[0] : (s.host ? "other" : "");
      msg(s.ready ? "✓ Prêt à envoyer" : "");
    };
    fill(c);
    $("cx-preset").addEventListener("change", () => {
      const v = $("cx-preset").value;
      if (!v || v === "other") { $("cx-hint").textContent = ""; return; }
      const [host, port, sec] = v.split("|");
      $("cx-host").value = host; $("cx-port").value = port; $("cx-security").value = sec;
      $("cx-hint").textContent = t(MAIL_HINTS[host] || "");
      if (!$("cx-user").value && $("cx-from").value) $("cx-user").value = $("cx-from").value;
    });
    $("cx-from").addEventListener("change", () => { if (!$("cx-user").value) $("cx-user").value = $("cx-from").value; });
    $("cx-security").addEventListener("change", () => { const p = { ssl: 465, starttls: 587, none: 25 }[$("cx-security").value]; if (!$("cx-port").value || [25, 465, 587].includes(Number($("cx-port").value))) $("cx-port").value = p; });
    $("cx-save").addEventListener("click", async () => {
      msg("Enregistrement…");
      const r = await api("PUT", "/api/connectors/" + c.id, {
        host: $("cx-host").value, port: Number($("cx-port").value) || ($("cx-security").value === "starttls" ? 587 : 465), security: $("cx-security").value,
        user: $("cx-user").value, password: $("cx-pass").value, fromEmail: $("cx-from").value, fromName: $("cx-fromname").value,
      });
      if (r.error) return msg(r.error, true);
      fill(updated(r));
      msg("✓ Enregistré. Clique sur « Envoyer un test » pour vérifier.");
    });
  }

  function notionPanel(panel, c) {
    panel.innerHTML = `
      <p class="muted">Jarvis range tes réunions et crée tes tâches directement dans Notion, avec ta propre clé. Tu choisis ici tes bases : rien n'est figé.</p>
      <div id="cx-step1" hidden>
        <ol class="steps">
          <li>Ouvre <a href="https://www.notion.so/profile/integrations" target="_blank" rel="noopener">notion.so/profile/integrations</a>, clique sur <strong>Nouvelle intégration</strong> (type « Interne »), appelle-la « Jarvis » et choisis ton espace.</li>
          <li>Copie le <strong>Secret</strong> (il commence par <code>ntn_</code>) et colle-le ci-dessous.</li>
          <li>Dans Notion, ouvre la page qui contient tes bases (réunions, tâches, contacts, projets…), clique sur <strong>⋯</strong> &gt; <strong>Connexions</strong> et ajoute « Jarvis ». Toutes les bases rangées dessous deviennent visibles.</li>
        </ol>
        <p class="muted small">Une clé par connecteur : deux associations peuvent avoir chacune leur espace Notion.</p>
        <div class="row">
          <input id="cx-token" type="password" placeholder="ntn_…" autocomplete="off" />
          <button type="button" id="cx-connect" class="pill-btn primary">Brancher</button>
        </div>
      </div>
      <div id="cx-step2" hidden>
        <p id="cx-state" class="ok-msg"></p>
        <div class="field">
          <span class="field-label">Base des réunions</span>
          <select id="cx-meetings" data-noi18n></select>
        </div>
        <div class="field">
          <span class="field-label">Base des tâches <span class="muted small">(facultatif : pour « Créer les tâches »)</span></span>
          <select id="cx-tasks" data-noi18n></select>
        </div>
        <p class="muted small">Tu ne vois pas une base ? Dans Notion, ouvre-la (ou la page au-dessus), ⋯ &gt; Connexions &gt; ajoute « Jarvis », puis <button type="button" id="cx-refresh" class="link-btn">actualise la liste</button>.</p>
        <div id="cx-fields-box" class="sub-block" hidden>
          <h4>Champs proposés quand tu envoies une réunion</h4>
          <p class="muted small">Lus dans ta base de réunions. Décoche ceux que tu ne veux pas voir. Le titre, la date et le compte rendu sont toujours remplis.</p>
          <ul id="cx-fields" class="check-list" data-noi18n></ul>
        </div>
        <p class="small"><button type="button" id="cx-rekey" class="link-btn">Changer la clé</button></p>
      </div>` + commonFoot();
    wireCommon(c);
    const step = (connected) => { $("cx-step1").hidden = connected; $("cx-step2").hidden = !connected; };
    const state = (st) => {
      $("cx-state").className = st.ready ? "ok-msg" : "muted small";
      $("cx-state").textContent = t(st.ready ? "✓ Notion est branché." : "Notion est branché : choisis maintenant ta base de réunions.");
    };
    const saveHidden = async () => {
      const hidden = [...$("cx-fields").querySelectorAll("input[type=checkbox]")].filter((x) => !x.checked && !x.disabled).map((x) => x.dataset.name);
      const r = await api("PUT", "/api/connectors/" + c.id, { hidden });
      if (!r.error) updated(r);
      msg(r.error || "✓ Enregistré", !!r.error);
    };
    const fields = (st) => {
      const ul = $("cx-fields");
      ul.innerHTML = "";
      const fs = st.fields || [];
      $("cx-fields-box").hidden = !st.meetingsDb || !fs.length;
      for (const f of fs) {
        const li = document.createElement("li");
        const lab = document.createElement("label");
        const cb = document.createElement("input");
        cb.type = "checkbox"; cb.checked = f.shown; cb.dataset.name = f.name; cb.disabled = !f.shared;
        cb.addEventListener("change", saveHidden);
        const txt = document.createElement("span");
        txt.textContent = f.name + (f.type === "relation" ? " → " + f.targetName : " " + t("(liste de choix)"));
        lab.append(cb, txt);
        if (!f.shared) {
          const w = document.createElement("span");
          w.className = "warn small";
          w.textContent = t(" : ajoute « Jarvis » aux connexions de cette base dans Notion");
          lab.append(w);
        }
        li.append(lab);
        ul.append(li);
      }
    };
    const dbs = async (st) => {
      const r = await api("GET", "/api/connectors/" + c.id + "/databases");
      if (r.error) return msg(r.error, true);
      for (const [id, cur, empty] of [["cx-meetings", st.meetingsDb, "— Choisis ta base de réunions —"], ["cx-tasks", st.tasksDb, "— Aucune —"]]) {
        const sel = $(id);
        sel.innerHTML = "";
        sel.add(new Option(t(empty), ""));
        for (const d of r.databases) sel.add(new Option(d.name, d.id));
        sel.value = r.databases.some((d) => d.id === cur) ? cur : "";
        if (window.richSelect) window.richSelect(sel);
      }
      if (!r.databases.length) msg("Aucune base visible : ajoute « Jarvis » aux connexions de ta page dans Notion, puis actualise.", true);
    };
    const load = async () => {
      step(!!c.hasToken);
      if (!c.hasToken) return;
      msg("Lecture de tes listes Notion…");
      const r = await api("GET", "/api/connectors/" + c.id);
      if (!$("cx-state") || current !== c.id) return;   // another panel was opened meanwhile
      if (r.error) return msg(r.error, true);
      const st = r.notion || {};
      msg(st.error || "", !!st.error);
      state(st);
      fields(st);
      await dbs(st);
    };
    $("cx-connect").addEventListener("click", async () => {
      const token = $("cx-token").value.trim();
      if (!token) return msg("Colle d'abord le secret de ton intégration.", true);
      $("cx-connect").disabled = true;
      msg("Vérification…");
      const r = await api("PUT", "/api/connectors/" + c.id, { token });
      if ($("cx-connect")) $("cx-connect").disabled = false;
      if (r.error) return msg(r.error, true);
      c = updated(r);
      $("cx-token").value = "";
      load();
    });
    for (const [id, key] of [["cx-meetings", "meetingsDb"], ["cx-tasks", "tasksDb"]]) {
      $(id).addEventListener("change", async () => {
        msg("Lecture de la base…");
        const r = await api("PUT", "/api/connectors/" + c.id, { [key]: $(id).value });
        if (r.error) return msg(r.error, true);
        c = updated(r);
        const st = r.notion || {};
        state(st);
        fields(st);
        msg(st.error || st.tasksError || "✓ Enregistré", !!(st.error || st.tasksError));
      });
    }
    $("cx-refresh").addEventListener("click", () => { msg("Actualisation…"); load(); });
    $("cx-rekey").addEventListener("click", () => { $("cx-step1").hidden = false; $("cx-token").focus(); });
    load();
  }

  const SLACK_STEPS = [
    "Sur api.slack.com/apps, clique « Create New App » > « From scratch » et choisis ton espace de travail.",
    "Dans « Incoming Webhooks », active l'option, puis « Add New Webhook to Workspace » et choisis le canal.",
    "Copie l'adresse (https://hooks.slack.com/services/…) et colle-la ci-dessous.",
  ];
  const WEBHOOK_STEPS = [
    "n8n : ajoute un nœud « Webhook » (méthode POST), copie la « Production URL » et active le workflow.",
    "Make : module « Webhooks » > « Custom webhook », puis copie l'adresse.",
    "Zapier : déclencheur « Webhooks by Zapier » > « Catch Hook », puis copie l'adresse.",
  ];

  function hookPanel(panel, c) {
    const slack = c.type === "slack";
    panel.innerHTML = `
      <p class="muted">${slack ? "Jarvis publie le titre, la date et les notes améliorées d'une réunion dans ce canal." : "Jarvis envoie à ce webhook le titre, la date, les participants, les notes améliorées, tes notes et la transcription."}</p>
      <ol class="steps">${(slack ? SLACK_STEPS : WEBHOOK_STEPS).map((s) => "<li>" + esc(s) + "</li>").join("")}</ol>
      <div class="field"><span class="field-label">${slack ? "Adresse du webhook Slack" : "Adresse du webhook"} <span class="muted small">(gardée dans MES_CLES.txt)</span></span>
        <div class="row"><input id="cx-url" type="password" autocomplete="off" placeholder="${slack ? "https://hooks.slack.com/services/…" : "https://…/webhook/…"}" /></div></div>
      ${slack ? "" : '<div class="field"><span class="field-label">Méthode</span><div class="row"><select id="cx-method"><option value="POST">POST (les informations dans le corps, en JSON)</option><option value="GET">GET (les informations dans l\'adresse)</option></select></div></div>'}
    ` + commonFoot('<button type="button" id="cx-test" class="pill-btn">Envoyer un test</button><button type="button" id="cx-save" class="pill-btn primary">Enregistrer</button>');
    wireCommon(c);
    const fill = (x) => {
      $("cx-url").value = "";
      if (x.hasUrl) $("cx-url").placeholder = t("Adresse enregistrée (cachée)");
      $("cx-test").hidden = !x.hasUrl;
      if (!slack) $("cx-method").value = x.method || "POST";
      msg(x.ready ? "✓ Prêt à envoyer" : "");
    };
    if (!slack && window.richSelect) window.richSelect($("cx-method"));
    fill(c);
    $("cx-save").addEventListener("click", async () => {
      msg("Enregistrement…");
      const body = { url: $("cx-url").value };
      if (!slack) body.method = $("cx-method").value;
      const r = await api("PUT", "/api/connectors/" + c.id, body);
      if (r.error) return msg(r.error, true);
      fill(updated(r));
      msg("✓ Enregistré. Clique sur « Envoyer un test » pour vérifier.");
    });
  }

  async function loadConnectors() {
    const r = await api("GET", "/api/connectors");
    if (r.error) return;
    list = r.connectors || [];
    renderCards();
    render();
    if (window.loadMcpServers) window.loadMcpServers();
  }

  renderCards();
  $("set-nav").addEventListener("click", (e) => { if (e.target.closest('[data-sec="connecteurs"]')) loadConnectors(); });

  window.loadConnectors = loadConnectors;
})();
