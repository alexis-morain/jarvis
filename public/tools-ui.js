(() => {
  const $ = (id) => document.getElementById(id);

  const LABELS = { to: "À", cc: "Cc", subject: "Objet", text: "Message", email: "E-mail", firstName: "Prénom", lastName: "Nom", listId: "Liste", title: "Tâche", due: "Échéance", description: "Détail", prompt: "Demande", format: "Format" };
  window.pendingToolConfirm = null;

  // the card itself lives in proposal-card.js, shared with the Assistant (#340)
  // an MCP tool or a command returns data: Nemos answers with it right away (given to the model as untrusted data);
  // the piloted browser given back (#508): it reads the page and goes on
  window.followToolResult = (p) => {
    const text = p.kind === "main" ? "C'est fait, continue." : p.kind === "guide" ? "C'est cliqué, montre-moi la suite." : p.kind === "acces" ? "C'est autorisé, continue." : "Réponds-moi avec le résultat de l'outil.";
    const ask = (n) => {
      if (typeof busy !== "undefined" && busy && n < 50) return setTimeout(() => ask(n + 1), 200);
      handleUserText(window.tr ? window.tr(text) : text);
    };
    ask(0);
  };
  // answer: { id, at }, the conversation and the answer that proposed it (app.js, keepDocs)
  window.showToolProposal = (p, answer) => {
    const { confirm } = window.showProposal(p, {
      log: $("log"),
      labels: LABELS,
      onFinish: () => { if (window.pendingToolConfirm === confirm) window.pendingToolConfirm = null; },
      followUp: window.followToolResult,
      sessionId: answer && answer.id,
      onDocuments: (names) => window.keepDocs(answer, names),
    });
    window.pendingToolConfirm = confirm;
  };
})();


(() => {
  const $ = (id) => document.getElementById(id);
  const KEY = "nemos.timers";
  let items = [];
  try { items = JSON.parse(localStorage.getItem(KEY) || "[]"); } catch (_) { items = []; }
  // reminders are gone (#341): one kept by an older version is dropped
  items = Array.isArray(items) ? items.filter((i) => i && (i.type === "timer" || i.type === "pomodoro")) : [];
  const save = () => localStorage.setItem(KEY, JSON.stringify(items));
  const uid = () => Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
  const memo = (t) => (typeof addMsg === "function" ? addMsg("memo", t) : null);
  const mmss = (ms) => { const s = Math.max(0, Math.round(ms / 1000)); const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60; return (h ? h + ":" + String(m).padStart(2, "0") : m) + ":" + String(x).padStart(2, "0"); };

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
  // Wait for Nemos to finish its sentence instead of cutting it off.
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
      if (it.type === "timer") label.textContent = it.label + " · " + mmss(it.at - now);
      else label.textContent = "Pomodoro " + (it.phase === "work" ? "travail" : "pause") + " " + it.cycle + "/" + it.cycles + " · " + mmss(it.at - now);
      label.title = label.textContent;
      const x = document.createElement("button");
      x.type = "button"; x.className = "timer-x"; x.textContent = "×"; x.title = "Annuler"; x.setAttribute("aria-label", "Annuler");
      x.addEventListener("click", () => { items = items.filter((i) => i.id !== it.id); save(); render(); });
      chip.append(label, x);
      box.append(chip);
    }
    box.hidden = !items.length;
  }
  window.renderTimers = render;
  window.nemosAnnounce = announce;

  function tick() {
    const now = Date.now();
    let changed = false;
    for (const it of [...items]) {
      if (it.at > now) continue;
      changed = true;
      const late = now - it.at > 120000;
      if (it.type === "timer") { items = items.filter((i) => i !== it); announce(late ? "Le minuteur « " + it.label + " » s'est terminé pendant que la fenêtre était fermée." : "C'est l'heure ! Le minuteur « " + it.label + " » est terminé."); }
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

  window.handleNemosAction = async (a) => {
    if (!a || !a.type) return;
    const now = Date.now();
    if (a.type === "casquette") { if (window.proposeCasquette) window.proposeCasquette(a); }   // a new skill to confirm (#330)
    else if (a.type === "timer") { items.push({ id: uid(), type: "timer", at: now + a.minutes * 60000, label: a.label }); memo("Minuteur lancé : " + a.label + ", " + a.minutes + " min"); }
    else if (a.type === "pomodoro") { items.push({ id: uid(), type: "pomodoro", at: now + a.work * 60000, phase: "work", cycle: 1, cycles: a.cycles, work: a.work, rest: a.rest }); memo("Pomodoro lancé : " + a.cycles + " × " + a.work + " min de travail, " + a.rest + " min de pause"); }
    else if (a.type === "tasks") {
      const card = document.createElement("div");
      card.className = "msg tool-card";
      const head = document.createElement("div");
      head.className = "tool-head";
      head.textContent = "Tâches de la réunion : " + a.title;
      card.append(head, window.buildTaskPicker(a.noteId, a.title, true));
      $("log").append(card);
      window.TurnUI.follow($("log"));
    }
    save(); render();
  };

  const UNKNOWN = "Sans réponse du service : vérifie-y avant de la renvoyer.";
  window.mcpTaskDestinations = (noteId) => fetch("/api/meeting/" + encodeURIComponent(noteId) + "/tasks/destinations", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" })
    .then((r) => r.json()).then((r) => r.mcp || []).catch(() => []);
  // dest: the name of a to-do app other than Notion; without a connector, the user picks among the ones ready
  window.buildTaskPicker = (noteId, title, voiceConfirm, connector, dest) => {
    const box = document.createElement("div");
    box.className = "task-picker";
    const status = document.createElement("p");
    status.className = "np-msg";
    status.textContent = "Nemos relit la réunion…";
    box.append(status);
    (async () => {
      let r;
      try { r = await (await fetch("/api/meeting/" + encodeURIComponent(noteId) + "/tasks/extract", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" })).json(); }
      catch (_) { r = { error: "Impossible de joindre le moteur de Nemos." }; }
      if (r.error) { status.className = "np-msg warn"; status.textContent = r.error; return; }
      if (!r.tasks.length) { status.textContent = "Je ne vois aucune action à faire dans cette réunion."; return; }
      // "mcp:<id>": a connected MCP server that can create a task (#650), listed by the server for this meeting
      const mcpOnly = String(connector || "").startsWith("mcp:");
      const apps = connector ? [] : ((await fetch("/api/connectors").then((x) => x.json()).catch(() => ({}))).connectors || []).filter((c) => c.tasks);
      if (!connector || mcpOnly) {
        for (const d of await window.mcpTaskDestinations(noteId)) {
          if (!connector || connector === "mcp:" + d.id) apps.push({ id: "mcp:" + d.id, name: d.name, type: "mcp", mcp: d });
        }
      }
      // never fall back to Notion when the server chosen is gone
      if (mcpOnly && !apps.length) { status.className = "np-msg warn"; status.textContent = "Ce service ne sait plus créer de tâche : reconnecte-le dans Réglages > Connecteurs."; return; }
      const pick = document.createElement("select");
      pick.className = "task-dest"; pick.setAttribute("data-noi18n", ""); pick.hidden = apps.length < 2;
      pick.setAttribute("aria-label", window.tr ? window.tr("Où créer les tâches ?") : "Où créer les tâches ?");
      for (const c of apps) pick.add(new Option(c.name, c.id));
      status.textContent = "Décoche ce que tu ne veux pas, corrige si besoin :";
      const rows = r.tasks.map((t) => {
        const row = document.createElement("label");
        row.className = "task-row";
        const cb = document.createElement("input"); cb.type = "checkbox"; cb.checked = true;
        const inp = document.createElement("input"); inp.type = "text"; inp.value = t.title; inp.className = "task-title";
        const due = document.createElement("input"); due.type = "date"; due.value = t.due || ""; due.className = "task-due"; due.title = "Échéance";
        row.append(cb, inp, due);
        box.append(row);
        const note = document.createElement("p");
        note.className = "muted small task-note"; note.setAttribute("data-noi18n", ""); note.textContent = t.description || "";
        const state = document.createElement("p");
        state.className = "small task-state";
        box.append(note, state);
        return { cb, inp, due, t, row, note, state };
      });
      const actions = document.createElement("div");
      actions.className = "tool-actions";
      const res = document.createElement("span"); res.className = "tool-status";
      const ok = document.createElement("button"); ok.type = "button"; ok.className = "pill-btn primary"; ok.textContent = "Créer les tâches";
      actions.append(res, pick, ok);
      // where an MCP server's tasks go, and what it asks that only the user knows
      const mcpBox = document.createElement("div");
      box.append(mcpBox, actions);
      let inputs = [];
      const chosen = () => apps.find((x) => x.id === pick.value);
      const showDest = () => {
        const d = chosen() && chosen().mcp;
        mcpBox.innerHTML = ""; inputs = [];
        for (const x of rows) {
          x.note.hidden = !d || !x.t.description;
          x.state.textContent = "";
          const before = d && (d.sent || []).find((s) => s.title.trim().toLowerCase() === x.inp.value.trim().toLowerCase());
          x.cb.disabled = !!(before && before.sure);
          x.cb.checked = !before;
          if (before) x.state.textContent = before.sure ? "✓ Déjà créée" : UNKNOWN;
        }
        if (!d) return;
        const line = (cls, text, own) => { const e = document.createElement("p"); e.className = cls; e.textContent = text; if (own) e.setAttribute("data-noi18n", ""); mcpBox.append(e); };
        line("small", "Destination :");
        line("small task-target", d.name + " · " + d.tool, true);
        line("muted small", "Chaque tâche part avec sa description, son échéance et le nom de la réunion. Rien ne part avant que tu cliques « Créer les tâches ».");
        if (d.fields.length) line("small", "À préciser pour ce service :");
        for (const f of d.fields) {
          const label = document.createElement("label"); label.className = "mcp-l";
          const name = document.createElement("span"); name.setAttribute("data-noi18n", ""); name.textContent = f.name;
          const choice = f.type === "enum" || f.type === "boolean";
          const inp = document.createElement(choice ? "select" : "input");
          inp.setAttribute("data-noi18n", "");
          if (choice) {
            inp.add(new Option("—", ""));
            for (const o of f.type === "enum" ? f.options : ["true", "false"]) inp.add(new Option(o, o));
          } else inp.type = f.type === "string" ? "text" : "number";
          inp.value = f.value;
          label.append(name);
          if (!f.required) { const opt = document.createElement("span"); opt.className = "muted small"; opt.textContent = "(facultatif)"; label.append(opt); }
          label.append(inp);
          if (f.description) { const help = document.createElement("span"); help.className = "muted small"; help.setAttribute("data-noi18n", ""); help.textContent = f.description; label.append(help); }
          mcpBox.append(label);
          inputs.push({ name: f.name, required: f.required, inp });
        }
      };
      pick.addEventListener("change", showDest);
      showDest();
      // one request creates them one by one; each row then says what became of its task
      const sendMcp = async (d) => {
        const sent = rows.filter((x) => x.cb.checked && !x.cb.disabled && x.inp.value.trim());
        if (!sent.length) { res.textContent = "Aucune tâche cochée."; return; }
        const fields = Object.fromEntries(inputs.map((f) => [f.name, f.inp.value.trim()]));
        if (inputs.some((f) => f.required && !fields[f.name])) { res.textContent = "Remplis d'abord les champs demandés par le service."; return; }
        ok.disabled = pick.disabled = true; res.textContent = "Envoi en cours…";
        let c;
        try {
          c = await (await fetch("/api/meeting/" + encodeURIComponent(noteId) + "/tasks", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ mcp: d.id, tool: d.tool, fields, tasks: sent.map((x) => ({ title: x.inp.value.trim(), due: x.due.value, description: x.t.description })) }) })).json();
        } catch (_) { c = { error: "Impossible de joindre le moteur de Nemos." }; }
        ok.disabled = false;
        if (c.error) { res.textContent = "✗ " + c.error; return; }
        c.results.forEach((r, i) => {
          const x = sent[i];
          if (r.state === "created" || r.state === "already") {
            x.cb.checked = false; x.cb.disabled = true;
            x.state.textContent = r.state === "created" ? "✓ Créée" : "✓ Déjà créée";
          } else if (r.state === "unknown") {
            x.cb.checked = false;
            x.state.textContent = UNKNOWN;
          } else {
            x.state.textContent = r.state === "skipped" ? "Non envoyée." : "✗ Non créée";
          }
          // the server's own words: shown as text, never translated nor read as markup
          if (r.state === "failed" && r.error) { const why = document.createElement("span"); why.setAttribute("data-noi18n", ""); why.textContent = " : " + r.error; x.state.append(why); }
        });
        const all = c.results.every((r) => r.state === "created" || r.state === "already");
        res.textContent = all ? "✓ Toutes les tâches cochées sont créées." : "Certaines tâches ne sont pas créées : le détail est sous chacune.";
        if (all) ok.remove();
      };
      const confirm = async (click) => {
        const app = chosen();
        if (app && app.mcp) {
          // a spoken "oui" is not enough for an outside server: the screen must be checked and clicked
          // (app.js passes the spoken words where the button passes a click event)
          if (!(click instanceof Event)) { res.textContent = "Clique sur « Créer les tâches » pour les envoyer à ce service."; return; }
          if (window.pendingToolConfirm === confirm) window.pendingToolConfirm = null;
          return sendMcp(app.mcp);
        }
        const tasks = rows.filter((x) => x.cb.checked && x.inp.value.trim()).map((x) => ({ title: x.inp.value.trim(), due: x.due.value, description: x.t.description }));
        if (!tasks.length) { res.textContent = "Aucune tâche cochée."; return; }
        const to = app ? app.id : connector, name = app ? (app.type === "notion" ? "" : app.name) : dest;
        ok.disabled = true; res.textContent = name ? "Envoi en cours…" : "Création dans Notion…";
        let c;
        try { c = await (await fetch("/api/meeting/" + encodeURIComponent(noteId) + "/tasks", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ tasks, connector: to }) })).json(); }
        catch (_) { c = { error: "Impossible de joindre le moteur de Nemos." }; }
        if (window.pendingToolConfirm === confirm) window.pendingToolConfirm = null;
        if (c.error) { res.textContent = "✗ " + c.error; ok.disabled = false; return; }
        ok.remove(); pick.remove();
        if (name) { res.textContent = "✓ Tâches envoyées à " + name + " : " + c.created + (c.failed ? ", " + c.failed + " en échec." : "."); return; }
        res.textContent = "✓ " + c.created + " tâche" + (c.created > 1 ? "s" : "") + " créée" + (c.created > 1 ? "s" : "") + " dans Notion" + (c.failed ? " (" + c.failed + " en échec)" : "") + (r.linked ? ", liées aux mêmes pages que la réunion." : ".");
      };
      ok.addEventListener("click", confirm);
      if (voiceConfirm) window.pendingToolConfirm = confirm;
    })();
    return box;
  };
})();
