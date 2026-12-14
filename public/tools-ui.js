(() => {
  const $ = (id) => document.getElementById(id);

  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
  }

  // The catalogue shown when adding a tool: what each one does and how to set it up.
  // needs: url (an address to paste), smtp / notion (set up above in this page), brevo (account block below).
  const GROUPS = [
    ["Messages d'équipe", ["slack", "teams", "discord", "gchat"]],
    ["E-mail et tâches", ["smtp-email", "notion-task"]],
    ["Automatisation", ["webhook"]],
    ["Brevo (marketing)", ["brevo-email", "brevo-contact"]],
  ];
  const CATALOG = {
    slack: {
      title: "Slack", desc: "Publier un message dans un canal Slack.", name: "Message Slack", needs: "url",
      urlLabel: "Adresse du webhook Slack", placeholder: "https://hooks.slack.com/services/…", link: "https://api.slack.com/apps",
      steps: [
        "Sur api.slack.com/apps, clique « Create New App » > « From scratch » et choisis ton espace de travail.",
        "Dans « Incoming Webhooks », active l'option, puis « Add New Webhook to Workspace » et choisis le canal.",
        "Copie l'adresse (https://hooks.slack.com/services/…) et colle-la ci-dessous.",
      ],
    },
    teams: {
      title: "Microsoft Teams", desc: "Publier un message dans un canal Teams.", name: "Message Teams", needs: "url",
      urlLabel: "Adresse du workflow Teams", placeholder: "https://…logic.azure.com/workflows/…",
      steps: [
        "Dans Teams, clique sur « ⋯ » à côté du canal > « Workflows ».",
        "Choisis le modèle « Publier dans un canal lorsqu'une requête webhook est reçue » et suis les étapes.",
        "Copie l'adresse donnée à la fin et colle-la ci-dessous.",
      ],
    },
    discord: {
      title: "Discord", desc: "Publier un message dans un salon Discord.", name: "Message Discord", needs: "url",
      urlLabel: "Adresse du webhook Discord", placeholder: "https://discord.com/api/webhooks/…",
      steps: [
        "Dans Discord, ouvre les paramètres du salon (roue dentée) > « Intégrations » > « Webhooks ».",
        "Clique « Nouveau webhook », puis « Copier l'URL du webhook ».",
        "Colle l'adresse (https://discord.com/api/webhooks/…) ci-dessous.",
      ],
    },
    gchat: {
      title: "Google Chat", desc: "Publier un message dans un espace Google Chat (comptes Google Workspace).", name: "Message Google Chat", needs: "url",
      urlLabel: "Adresse du webhook Google Chat", placeholder: "https://chat.googleapis.com/v1/spaces/…",
      steps: [
        "Dans Google Chat, ouvre l'espace, clique sur son nom > « Applications et intégrations ».",
        "Clique « Ajouter des webhooks », donne-lui un nom puis « Enregistrer ».",
        "Copie l'adresse (https://chat.googleapis.com/v1/spaces/…) et colle-la ci-dessous.",
      ],
    },
    "smtp-email": {
      title: "E-mail (ta messagerie)", desc: "Envoyer un e-mail depuis ta propre boîte (Gmail, Outlook, OVH…), sans service en plus.", name: "Envoyer un e-mail", needs: "smtp",
      steps: [
        "Configure ta messagerie dans la partie « E-mail » plus haut (pour Gmail ou Outlook : un mot de passe d'application).",
        "Clique « Envoyer un test » pour vérifier que tout fonctionne, puis ajoute l'outil.",
      ],
    },
    "notion-task": {
      title: "Notion : créer une tâche", desc: "Ajouter une tâche (titre, échéance, détail) dans ta base de tâches Notion.", name: "Créer une tâche Notion", needs: "notion",
      steps: [
        "Branche Notion dans la partie « Notion » plus haut.",
        "Choisis ta « Base des tâches » : Jarvis y remplit le titre, l'échéance et le détail.",
      ],
    },
    webhook: {
      title: "Webhook (n8n, Make, Zapier…)", desc: "Lancer n'importe quel scénario d'automatisation : Jarvis envoie les informations en JSON à l'adresse que tu donnes.", name: "", needs: "url",
      urlLabel: "Adresse du webhook", placeholder: "https://…/webhook/…",
      steps: [
        "n8n : ajoute un nœud « Webhook » (méthode POST), copie la « Production URL » et active le workflow.",
        "Make : module « Webhooks » > « Custom webhook », puis copie l'adresse.",
        "Zapier : déclencheur « Webhooks by Zapier » > « Catch Hook », puis copie l'adresse.",
        "Décris ci-dessous quand t'en servir et quels champs envoyer : Jarvis les remplira.",
      ],
    },
    "brevo-email": {
      title: "Brevo : envoyer un e-mail", desc: "Envoyer un e-mail avec ton compte Brevo (l'expéditeur doit être validé dans Brevo).", name: "Envoyer un e-mail", needs: "brevo",
      steps: ["Renseigne ta clé API Brevo et ton adresse d'expéditeur ci-dessous."], link: "https://app.brevo.com/settings/keys/api",
    },
    "brevo-contact": {
      title: "Brevo : ajouter un contact", desc: "Ajouter ou mettre à jour un contact dans tes listes Brevo.", name: "Ajouter un contact Brevo", needs: "brevo",
      steps: ["Renseigne ta clé API Brevo ci-dessous.", "Pour ranger le contact dans une liste, dis à Jarvis son numéro (visible dans Brevo > Contacts > Listes)."], link: "https://app.brevo.com/settings/keys/api",
    },
  };
  const MISSING = {
    url: "adresse manquante", brevo: "clé Brevo manquante", smtp: "messagerie pas configurée", notion: "base de tâches Notion manquante", kind: "type inconnu",
  };

  const T = (s) => (window.tr ? window.tr(s) : s);
  let lastData = null, kind = "";

  function render(d) {
    if (!d || !d.tools) return;
    lastData = d;
    const ul = $("tools-list");
    ul.innerHTML = "";
    if (!d.tools.length) {
      const li = document.createElement("li");
      li.className = "muted small";
      li.textContent = "Aucun outil branché pour l'instant.";
      ul.append(li);
    }
    for (const t of d.tools) {
      const li = document.createElement("li");
      li.className = "tool-item";
      const info = document.createElement("div");
      const name = document.createElement("strong");
      name.textContent = t.name;
      // the list holds the user's own names, which the page translator skips: interface labels go through tr() here
      const meta = document.createElement("span");
      meta.className = "muted small";
      const c = CATALOG[t.kind];
      const kindName = document.createElement("span");
      kindName.textContent = c ? T(c.title) : t.kind;
      meta.append(" · ", kindName);
      info.append(name, meta);
      if (!t.ready) {
        const warn = document.createElement("span");
        warn.className = "warn small";
        const why = document.createElement("span");
        why.textContent = T(MISSING[t.missing] || MISSING.url);
        warn.append(" · ⚠ ", why);
        info.append(warn);
      }
      if (t.description) {
        const desc = document.createElement("div");
        desc.className = "muted small";
        desc.textContent = t.description;
        info.append(desc);
      } else if (c) {
        const desc = document.createElement("p");
        desc.className = "muted small tool-default-desc";
        desc.textContent = T(c.desc);
        info.append(desc);
      }
      const del = document.createElement("button");
      del.type = "button";
      del.className = "link-btn danger-link";
      del.textContent = "Retirer";
      del.addEventListener("click", async () => {
        if (del.dataset.armed !== "1") { del.dataset.armed = "1"; del.textContent = "Confirmer"; return; }
        render(await api("DELETE", "/api/tools/" + encodeURIComponent(t.id)));
      });
      li.append(info, del);
      ul.append(li);
    }
    if (!$("tool-kinds").children.length) buildKinds();
    $("brevo-state").textContent = d.brevo.hasKey ? "✓ Clé Brevo enregistrée (cachée)." : "Pas encore de clé Brevo.";
    if (document.activeElement !== $("brevo-sender")) $("brevo-sender").value = d.brevo.senderEmail || "";
    if (document.activeElement !== $("brevo-sender-name")) $("brevo-sender-name").value = d.brevo.senderName || "";
    placeBrevo();
    if (kind) showReady();
  }

  function buildKinds() {
    const box = $("tool-kinds");
    for (const [label, ids] of GROUPS) {
      const h = document.createElement("div");
      h.className = "kind-group-title";
      h.textContent = label;
      const grid = document.createElement("div");
      grid.className = "kind-grid";
      for (const id of ids) {
        const c = CATALOG[id];
        const b = document.createElement("button");
        b.type = "button";
        b.className = "kind-card";
        const s1 = document.createElement("strong"); s1.textContent = c.title;
        const s2 = document.createElement("span"); s2.textContent = c.desc;
        b.append(s1, s2);
        b.addEventListener("click", () => pickKind(id));
        grid.append(b);
      }
      box.append(h, grid);
    }
  }

  function pickKind(id) {
    kind = id;
    const c = CATALOG[id];
    $("tool-pick").hidden = !!id;
    $("tool-form").hidden = !id;
    $("tool-msg").textContent = "";
    if (!id) { placeBrevo(); return; }
    $("tool-kind-title").textContent = c.title;
    $("tool-kind-desc").textContent = c.desc;
    const ol = $("tool-steps");
    ol.innerHTML = "";
    for (const s of c.steps) { const li = document.createElement("li"); li.textContent = s; ol.append(li); }
    $("tool-link-row").hidden = !c.link;
    if (c.link) $("tool-link").href = c.link;
    const hook = c.needs === "url";
    $("tool-hook-fields").hidden = !hook;
    $("tool-method-field").hidden = id !== "webhook";
    if (hook) { $("tool-url-label").textContent = c.urlLabel; $("tool-url").placeholder = c.placeholder; }
    const free = id === "webhook";
    $("tool-desc-label").textContent = free ? "Quand Jarvis doit-il s'en servir ?" : "Précision pour Jarvis";
    $("tool-desc-hint").textContent = free ? "(et quelles informations envoyer)" : "(facultatif)";
    $("tool-desc").placeholder = free
      ? "Exemple : quand je demande d'ajouter une tâche. Champs : titre, échéance (AAAA-MM-JJ), projet."
      : "Exemple : seulement quand je parle de l'équipe commerciale.";
    $("tool-name").value = T(c.name);
    $("tool-name").placeholder = free ? "Exemple : Ajouter une tâche" : c.name;
    showReady();
    placeBrevo();
    setTimeout(() => (hook ? $("tool-url") : $("tool-name")).focus(), 0);
  }

  // smtp / notion tools rely on what is set up higher in this page
  function showReady() {
    const c = CATALOG[kind], el = $("tool-ready");
    const s = (lastData && lastData.setup) || {};
    if (!c || (c.needs !== "smtp" && c.needs !== "notion")) { el.hidden = true; return; }
    el.hidden = false;
    const ok = !!s[c.needs];
    el.className = "small " + (ok ? "ok-msg" : "warn");
    el.textContent = c.needs === "smtp"
      ? (ok ? "✓ Ta messagerie est configurée." : "⚠ Ta messagerie n'est pas encore configurée : remplis la partie « E-mail » plus haut.")
      : (ok ? "✓ Notion est branché, avec une base de tâches." : "⚠ Branche Notion et choisis ta base des tâches plus haut.");
  }

  // the Brevo account block sits in the form while adding a Brevo tool, and under the list once one exists
  function placeBrevo() {
    const adding = !$("tool-add").hidden && kind;
    const hasBrevoTool = !!(lastData && lastData.tools.some((x) => x.kind.startsWith("brevo")));
    const block = $("brevo-block");
    if (adding && kind.startsWith("brevo")) { $("tool-form").append(block); block.hidden = false; }
    else if (hasBrevoTool) { $("tool-add").parentNode.insertBefore(block, $("tool-add")); block.hidden = false; }
    else block.hidden = true;
  }

  function closeAdd() {
    $("tool-add").hidden = true;
    $("tool-add-open").hidden = false;
    $("tool-name").value = $("tool-desc").value = $("tool-url").value = "";
    pickKind("");
  }

  window.loadTools = async () => render(await api("GET", "/api/tools"));
  $("tool-add-open").addEventListener("click", async () => {
    $("tool-add").hidden = false; $("tool-add-open").hidden = true; pickKind("");
    render(await api("GET", "/api/tools"));   // e-mail or Notion may have just been set up above
  });
  $("tool-kind-change").addEventListener("click", () => pickKind(""));
  $("tool-cancel").addEventListener("click", () => { closeAdd(); $("tool-msg").textContent = ""; });
  $("tool-save").addEventListener("click", async () => {
    if (!kind) { $("tool-msg").textContent = "Choisis d'abord ce que Jarvis doit pouvoir faire."; return; }
    let r = await api("PUT", "/api/tools", { kind, name: $("tool-name").value, description: $("tool-desc").value, url: $("tool-url").value, method: $("tool-method").value });
    if (r.error) { $("tool-msg").textContent = r.error; return; }
    $("tool-msg").textContent = "";
    if (kind.startsWith("brevo") && ($("brevo-key").value || $("brevo-sender").value)) {
      const b = await api("PUT", "/api/tools/brevo", { key: $("brevo-key").value, senderEmail: $("brevo-sender").value, senderName: $("brevo-sender-name").value });
      if (b.error) {   // the tool exists now: keep the form open so the Brevo account can be fixed
        render(r);
        $("tool-msg").textContent = "Outil ajouté, mais " + b.error.charAt(0).toLowerCase() + b.error.slice(1);
        return;
      }
      $("brevo-key").value = ""; r = b;
    }
    closeAdd();
    render(r);
  });
  $("brevo-save").addEventListener("click", async () => {
    const r = await api("PUT", "/api/tools/brevo", { key: $("brevo-key").value, senderEmail: $("brevo-sender").value, senderName: $("brevo-sender-name").value });
    $("brevo-msg").className = r.error ? "warn" : "ok-msg";
    $("brevo-msg").textContent = r.error || "✓ Enregistré";
    if (!r.error) { $("brevo-key").value = ""; render(r); }
  });
  window.loadTools();

  const LABELS = { to: "À", cc: "Cc", subject: "Objet", text: "Message", email: "E-mail", firstName: "Prénom", lastName: "Nom", listId: "Liste", title: "Tâche", due: "Échéance", description: "Détail" };
  window.pendingToolConfirm = null;

  window.showToolProposal = (p) => {
    const log = $("log");
    const card = document.createElement("div");
    card.className = "msg tool-card";
    const head = document.createElement("div");
    head.className = "tool-head";
    head.textContent = "Action proposée : " + p.name;
    const dl = document.createElement("dl");
    for (const [k, v] of Object.entries(p.args || {})) {
      const dt = document.createElement("dt");
      dt.textContent = LABELS[k] || k;
      const dd = document.createElement("dd");
      dd.textContent = typeof v === "string" ? v : JSON.stringify(v);
      dl.append(dt, dd);
    }
    const actions = document.createElement("div");
    actions.className = "tool-actions";
    const no = document.createElement("button");
    no.type = "button"; no.className = "link-btn"; no.textContent = "Annuler";
    const ok = document.createElement("button");
    ok.type = "button"; ok.className = "pill-btn primary"; ok.textContent = "Confirmer";
    const status = document.createElement("span");
    status.className = "tool-status";
    actions.append(status, no, ok);
    card.append(head, dl, actions);
    log.append(card);
    log.scrollTop = log.scrollHeight;

    // A card left alone for 5 minutes expires (#224).
    const expiry = setTimeout(() => { if (!ok.isConnected) return; finish(); card.classList.add("cancelled"); status.textContent = window.tr ? window.tr("Proposition expirée : redemande à Jarvis.") : "Proposition expirée : redemande à Jarvis."; }, 5 * 60000);
    const finish = () => { clearTimeout(expiry); ok.remove(); no.remove(); if (window.pendingToolConfirm === confirm) window.pendingToolConfirm = null; };
    const confirm = async () => {
      ok.disabled = no.disabled = true;
      status.textContent = "En cours…";
      const r = await api("POST", "/api/tools/run", { tool: p.tool, args: p.args });
      finish();
      card.classList.add(r.error ? "failed" : "done");
      status.textContent = r.error ? "✗ " + r.error : "✓ " + (r.message || "C'est fait.");
      // an MCP tool returns data: Jarvis answers with it right away (mcp.js gives it to the model as untrusted data)
      if (p.kind === "mcp" && !r.error && typeof handleUserText === "function") {
        const ask = (n) => {
          if (typeof busy !== "undefined" && busy && n < 50) return setTimeout(() => ask(n + 1), 200);
          handleUserText(window.tr ? window.tr("Réponds-moi avec le résultat de l'outil.") : "Réponds-moi avec le résultat de l'outil.");
        };
        ask(0);
      }
    };
    ok.addEventListener("click", confirm);
    no.addEventListener("click", () => { finish(); card.classList.add("cancelled"); status.textContent = "Annulé."; });
    window.pendingToolConfirm = confirm;
  };
})();


(() => {
  const $ = (id) => document.getElementById(id);
  const KEY = "jarvis.timers";
  let items = [];
  try { items = JSON.parse(localStorage.getItem(KEY) || "[]"); } catch (_) { items = []; }
  const save = () => localStorage.setItem(KEY, JSON.stringify(items));
  const uid = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
  const memo = (t) => (typeof addMsg === "function" ? addMsg("memo", t) : null);
  const mmss = (ms) => { const s = Math.max(0, Math.round(ms / 1000)); const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60; return (h ? h + ":" + String(m).padStart(2, "0") : m) + ":" + String(x).padStart(2, "0"); };
  const hhmm = (t) => new Date(t).toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });

  function chime() {
    try {
      const ctx = new (window.AudioContext || window.webkitAudioContext)();
      [0, 0.35].forEach((d) => {
        const o = ctx.createOscillator(), g = ctx.createGain();
        o.frequency.value = 880; o.type = "sine";
        g.gain.setValueAtTime(0.0001, ctx.currentTime + d);
        g.gain.exponentialRampToValueAtTime(0.25, ctx.currentTime + d + 0.03);
        g.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + d + 0.3);
        o.connect(g); g.connect(ctx.destination); o.start(ctx.currentTime + d); o.stop(ctx.currentTime + d + 0.32);
      });
      setTimeout(() => ctx.close(), 1200);
    } catch (_) {}
  }
  // Wait for Jarvis to finish its sentence instead of cutting it off.
  function announce(text) {
    memo(text);
    chime();
    let tries = 0;
    const go = () => {
      if ((typeof speakingNow !== "undefined" && speakingNow) || (typeof busy !== "undefined" && busy)) { if (++tries < 40) return setTimeout(go, 1500); }
      if (typeof speak === "function") speak(text);
    };
    setTimeout(go, 600);
  }

  function render() {
    const box = $("timers");
    box.innerHTML = "";
    const now = Date.now();
    for (const it of items) {
      const chip = document.createElement("div");
      chip.className = "timer-chip " + it.type;
      const label = document.createElement("span");
      if (it.type === "reminder") label.textContent = "Rappel " + hhmm(it.at) + " · " + it.text;
      else if (it.type === "timer") label.textContent = it.label + " · " + mmss(it.at - now);
      else label.textContent = "Pomodoro " + (it.phase === "work" ? "travail" : "pause") + " " + it.cycle + "/" + it.cycles + " · " + mmss(it.at - now);
      label.title = label.textContent;
      const x = document.createElement("button");
      x.type = "button"; x.className = "timer-x"; x.textContent = "×"; x.title = "Annuler"; x.setAttribute("aria-label", "Annuler");
      x.addEventListener("click", () => { items = items.filter((i) => i.id !== it.id); save(); render(); });
      chip.append(label, x);
      box.append(chip);
    }
    // reminders kept by the server (#217, schedule-ui.js): they ring even with the window closed
    const planned = window.scheduledChips ? window.scheduledChips() : [];
    for (const r of planned) {
      const chip = document.createElement("div");
      chip.className = "timer-chip reminder";
      const label = document.createElement("span");
      label.textContent = "Rappel " + hhmm(r.at) + " · " + r.text;
      label.title = label.textContent;
      const x = document.createElement("button");
      x.type = "button"; x.className = "timer-x"; x.textContent = "×"; x.title = "Annuler"; x.setAttribute("aria-label", "Annuler");
      x.addEventListener("click", () => window.cancelScheduled && window.cancelScheduled(r.id));
      chip.append(label, x);
      box.append(chip);
    }
    box.hidden = !items.length && !planned.length;
  }
  window.renderTimers = render;
  window.jarvisAnnounce = announce;

  function tick() {
    const now = Date.now();
    let changed = false;
    for (const it of [...items]) {
      if (it.at > now) continue;
      changed = true;
      const late = now - it.at > 120000;
      if (it.type === "reminder") { items = items.filter((i) => i !== it); announce((late ? "Rappel manqué : " : "Rappel : ") + it.text); }
      else if (it.type === "timer") { items = items.filter((i) => i !== it); announce(late ? "Le minuteur « " + it.label + " » s'est terminé pendant que la fenêtre était fermée." : "C'est l'heure ! Le minuteur « " + it.label + " » est terminé."); }
      else if (it.type === "pomodoro") {
        if (late) { items = items.filter((i) => i !== it); memo("Pomodoro interrompu (fenêtre fermée)."); continue; }
        if (it.phase === "work" && it.cycle >= it.cycles) { items = items.filter((i) => i !== it); announce("Pomodoro terminé : " + it.cycles + " cycles, bravo ! Fais une vraie pause."); }
        else if (it.phase === "work") { it.phase = "rest"; it.at = now + it.rest * 60000; announce("Pause de " + it.rest + " minutes. Lève-toi, respire."); }
        else { it.phase = "work"; it.cycle++; it.at = now + it.work * 60000; announce("On reprend : cycle " + it.cycle + " sur " + it.cycles + ", " + it.work + " minutes de travail."); }
      }
    }
    if (changed) save();
    render();
  }
  setInterval(tick, 1000);
  tick();

  window.handleJarvisAction = async (a) => {
    if (!a || !a.type) return;
    const now = Date.now();
    if (a.type === "reminder") {
      // kept by the server (#217); only if it cannot be reached, the page keeps it (window open)
      const r = window.planSchedule ? await window.planSchedule({ kind: "rappel", when: { inMinutes: a.minutes }, text: a.text }) : { error: "x" };
      if (r.error) { items.push({ id: uid(), type: "reminder", at: now + a.minutes * 60000, text: a.text }); memo("Rappel prévu à " + hhmm(now + a.minutes * 60000) + " : " + a.text + " (fenêtre de Jarvis ouverte)"); }
      else memo("Rappel prévu à " + hhmm(now + a.minutes * 60000) + " : " + a.text);
    }
    else if (a.type === "schedule") { if (window.proposeSchedule) window.proposeSchedule(a); }
    else if (a.type === "casquette") { if (window.proposeCasquette) window.proposeCasquette(a); }   // a new skill to confirm (#330)
    else if (a.type === "timer") { items.push({ id: uid(), type: "timer", at: now + a.minutes * 60000, label: a.label }); memo("Minuteur lancé : " + a.label + ", " + a.minutes + " min"); }
    else if (a.type === "pomodoro") { items.push({ id: uid(), type: "pomodoro", at: now + a.work * 60000, phase: "work", cycle: 1, cycles: a.cycles, work: a.work, rest: a.rest }); memo("Pomodoro lancé : " + a.cycles + " × " + a.work + " min de travail, " + a.rest + " min de pause"); }
    else if (a.type === "note") {
      const inOpen = window.appendToOpenNote && window.appendToOpenNote(a.text);
      if (inOpen) memo("Noté dans « " + inOpen + " » : " + a.text);
      else {
        try {
          const r = await (await fetch("/api/quicknote", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: a.text }) })).json();
          memo(r.error ? "Note non enregistrée : " + r.error : "Noté dans « " + r.title + " » : " + a.text);
          if (!r.error && window.refreshNotesList) window.refreshNotesList();
        } catch (_) { memo("Note non enregistrée (moteur injoignable)."); }
      }
    }
    else if (a.type === "perso-note") {
      // Notes tab (#152): new personal note, then listening starts
      if (window.newPersoNote && await window.newPersoNote({ listen: true, text: a.text })) memo("Nouvelle note perso ouverte : je t'écoute.");
    }
    else if (a.type === "tasks") {
      const card = document.createElement("div");
      card.className = "msg tool-card";
      const head = document.createElement("div");
      head.className = "tool-head";
      head.textContent = "Tâches Notion : " + a.title;
      card.append(head, window.buildTaskPicker(a.noteId, a.title, true));
      $("log").append(card);
      $("log").scrollTop = $("log").scrollHeight;
    }
    save(); render();
  };

  window.buildTaskPicker = (noteId, title, voiceConfirm, connector) => {
    const box = document.createElement("div");
    box.className = "task-picker";
    const status = document.createElement("p");
    status.className = "np-msg";
    status.textContent = "Jarvis relit la réunion…";
    box.append(status);
    (async () => {
      let r;
      try { r = await (await fetch("/api/meeting/" + encodeURIComponent(noteId) + "/tasks/extract", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" })).json(); }
      catch (_) { r = { error: "Impossible de joindre le moteur de Jarvis." }; }
      if (r.error) { status.className = "np-msg warn"; status.textContent = r.error; return; }
      if (!r.tasks.length) { status.textContent = "Je ne vois aucune action à faire dans cette réunion."; return; }
      status.textContent = "Décoche ce que tu ne veux pas, corrige si besoin :";
      const rows = r.tasks.map((t) => {
        const row = document.createElement("label");
        row.className = "task-row";
        const cb = document.createElement("input"); cb.type = "checkbox"; cb.checked = true;
        const inp = document.createElement("input"); inp.type = "text"; inp.value = t.title; inp.className = "task-title";
        const due = document.createElement("input"); due.type = "date"; due.value = t.due || ""; due.className = "task-due"; due.title = "Échéance";
        row.append(cb, inp, due);
        box.append(row);
        return { cb, inp, due, t };
      });
      const actions = document.createElement("div");
      actions.className = "tool-actions";
      const res = document.createElement("span"); res.className = "tool-status";
      const ok = document.createElement("button"); ok.type = "button"; ok.className = "pill-btn primary"; ok.textContent = "Créer les tâches";
      actions.append(res, ok);
      box.append(actions);
      const confirm = async () => {
        const tasks = rows.filter((x) => x.cb.checked && x.inp.value.trim()).map((x) => ({ title: x.inp.value.trim(), due: x.due.value, description: x.t.description }));
        if (!tasks.length) { res.textContent = "Aucune tâche cochée."; return; }
        ok.disabled = true; res.textContent = "Création dans Notion…";
        let c;
        try { c = await (await fetch("/api/meeting/" + encodeURIComponent(noteId) + "/tasks", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ tasks, connector }) })).json(); }
        catch (_) { c = { error: "Impossible de joindre le moteur de Jarvis." }; }
        if (window.pendingToolConfirm === confirm) window.pendingToolConfirm = null;
        if (c.error) { res.textContent = "✗ " + c.error; ok.disabled = false; return; }
        ok.remove();
        res.textContent = "✓ " + c.created + " tâche" + (c.created > 1 ? "s" : "") + " créée" + (c.created > 1 ? "s" : "") + " dans Notion" + (c.failed ? " (" + c.failed + " en échec)" : "") + (r.linked ? ", liées aux mêmes pages que la réunion." : ".");
      };
      ok.addEventListener("click", confirm);
      if (voiceConfirm) window.pendingToolConfirm = confirm;
    })();
    return box;
  };
})();
