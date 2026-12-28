// The confirmation card for an action Nemos proposes, shared by the Dialogue (tools-ui.js) and the
// Assistant (assistant-ui.js, #340) instead of duplicated: a tool to run (/api/tools/run) or a local
// action already prepared by the server (/api/actions). Same look, same expiry, same flow.
(function () {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const H = { "Content-Type": "application/json", "X-Nemos": "1" };
  const post = (url, body, signal) => fetch(url, { method: "POST", headers: H, body: JSON.stringify(body || {}), signal }).then((r) => r.json()).catch(() => ({}));

  // A refusal that points at Réglages > Créateurs et plugins > Contrôle de l'ordinateur gets a warning line above the buttons.
  function warnLine(source) {
    const w = document.createElement("p");
    w.className = "pc-warn";
    const a = document.createElement("span");
    a.textContent = "⚠ ";
    const b = document.createElement("span");
    b.textContent = T("Proposé après la lecture d'un contenu non fiable : vérifie bien avant de confirmer.");
    w.append(a, b);
    if (source) { const c = document.createElement("span"); c.textContent = " (" + source + ")"; c.dataset.noi18n = ""; w.append(c); }
    return w;
  }

  // p: { tool, args, name, kind, local, summary, untrusted, source, error, autoResult, expiresIn }
  // opts: { log, followUp, labels, sessionId, onDocuments }
  window.showProposal = (p, opts = {}) => {
    p = p || {};
    const log = opts.log || document.getElementById("log");
    const labels = opts.labels || {};
    const card = document.createElement("div");
    card.className = "msg tool-card";
    const head = document.createElement("div");
    head.className = "tool-head";
    const status = document.createElement("span");
    status.className = "tool-status";
    const actions = document.createElement("div");
    actions.className = "tool-actions";
    actions.append(status);
    if (p.local) {
      head.textContent = T(p.kind === "main" ? "À toi de jouer" : p.kind === "guide" ? "Nemos te montre où cliquer" : p.studio ? "Désactivé dans tes réglages" : p.kind === "acces" ? "Nemos demande un accès" : "Nemos veut agir sur l'ordinateur");
      card.append(head);
      if (p.summary) for (const line of String(p.summary).split(/\r?\n/)) { const d = document.createElement("div"); d.className = "pc-summary"; d.textContent = line; if (p.kind === "commande") d.dataset.noi18n = ""; card.append(d); }
      // a command classified risky (#478): why it asks even in the smart mode
      if (p.kind === "commande" && p.cls === "risky" && p.why) { const w = document.createElement("div"); w.className = "pc-summary warn small"; w.textContent = T("À vérifier") + " : " + T(p.why); card.append(w); }
    } else {
      head.textContent = T("Action proposée : " + (p.name || p.tool || ""));
      card.append(head);
      const dl = document.createElement("dl");
      for (const [k, v] of Object.entries(p.args || {})) {
        const dt = document.createElement("dt"); dt.textContent = labels[k] || k;
        const dd = document.createElement("dd"); dd.textContent = typeof v === "string" ? v : JSON.stringify(v); dd.dataset.noi18n = "";
        dl.append(dt, dd);
      }
      card.append(dl);
      if (p.kind === "image") card.append(Object.assign(document.createElement("p"), { className: "muted small", textContent: T("Ta demande est envoyée à ce service, qui compte l'image sur ta clé.") }));
    }
    if (p.untrusted) card.append(warnLine(p.source));
    if (p.cls === "danger") card.append(Object.assign(document.createElement("p"), { className: "warn small", textContent: T("Commande destructrice : vérifie bien avant de confirmer.") }));
    // a read-only tool: this "yes" is kept, and the card says so
    if (p.remember && !p.error) card.append(Object.assign(document.createElement("p"), { className: "muted small", textContent: T("Lecture seule : après ce « oui », Nemos ne te le redemandera plus pour cet outil (Réglages > Connecteurs pour revenir en arrière).") }));
    card.append(actions);
    log.append(card);
    window.TurnUI.follow(log);

    if (p.error) { card.classList.add("failed"); status.textContent = "✗ " + T(p.error); return; }
    if (p.autoResult) {
      card.classList.add(p.autoResult.error ? "failed" : "done");
      status.textContent = (p.autoResult.error ? "✗ " : "✓ ") + T(p.autoResult.error || p.autoResult.message || "C'est fait.");
      return;
    }

    const no = document.createElement("button");
    no.type = "button"; no.className = "link-btn"; no.textContent = T(p.kind === "main" ? "Abandonner" : "Annuler");
    const ok = document.createElement("button");
    ok.type = "button"; ok.className = "pill-btn primary"; ok.textContent = T(p.kind === "main" ? "C'est fait, continue" : p.kind === "guide" ? "Commencer" : p.studio ? "Activer" : p.kind === "acces" ? "Autoriser" : "Confirmer");
    actions.append(no, ok);
    if (p.kind === "main") card.insertBefore(Object.assign(document.createElement("p"), { className: "muted small", textContent: T("Nemos est en pause : il ne lit rien dans le navigateur piloté tant que tu n'as pas fini.") }), actions);
    // A card left alone expires (#224): the Assistant can ask for a shorter life (p.expiresIn).
    const finish = () => { clearTimeout(expiry); if (typeof opts.onFinish === "function") opts.onFinish(); };
    const expiry = setTimeout(() => { if (!ok.isConnected) return; finish(); card.classList.add("cancelled"); status.textContent = T("Proposition expirée : redemande à Nemos."); }, p.expiresIn || 5 * 60000);
    // a picture takes up to three minutes (images.rs): it can be cancelled meanwhile
    const image = p.kind === "image", abort = new AbortController();
    // by: "voix" when confirmed aloud (voice.js); a click passes its event
    const run = (by) => (p.local ? post("/api/actions/confirm", { id: p.id, by: by === "voix" ? "voix" : "clic" }) : post("/api/tools/run", { tool: p.tool, args: p.args, agent: p.agent, ...(image ? { sessionId: opts.sessionId, untrusted: !!p.untrusted } : {}) }, abort.signal));
    const stop = () => { abort.abort(); if (p.local) post("/api/actions/cancel", { id: p.id }); };
    // the caller may keep the confirmation for a later "oui" said by voice (app.js, pendingToolConfirm)
    const confirm = async (by) => {
      if (ok.disabled) return;   // a second "oui" while it runs
      clearTimeout(expiry);
      ok.disabled = true; no.disabled = !image;
      status.textContent = T(p.kind === "guide" ? "Suis le cercle violet à l'écran : c'est toi qui cliques." : "En cours…");
      let r = await run(by);
      if (abort.signal.aborted) return;
      if (image && !r.error && !r.documents) r = { error: "Nemos ne répond pas. Réessaie." };
      no.disabled = true;
      finish();
      if (p.studio && window.Studios) window.Studios.load();
      card.classList.add(r.error ? "failed" : "done");
      status.textContent = (r.error ? "✗ " : "✓ ") + T(r.error || r.message || "C'est fait.");
      if (r.documents && typeof opts.onDocuments === "function") opts.onDocuments(r.documents);
      // an MCP tool returns data: Nemos answers with it right away (the caller sends the follow-up question)
      // a command's output too (#478): Nemos checks it and goes on, even when it failed
      if (((p.kind === "mcp" && !r.error) || p.kind === "commande" || (p.kind === "main" && !r.error) || r.again) && typeof opts.followUp === "function") opts.followUp(p);
    };
    ok.addEventListener("click", confirm);
    no.addEventListener("click", () => { const drawing = image && ok.disabled; finish(); stop(); card.classList.add("cancelled"); status.textContent = T(drawing ? "Annulé. Si le dessin avait commencé, le service peut le facturer." : "Annulé."); });
    if (p.autoStart) confirm();   // a guide only shows (#526)
    return { confirm };
  };
})();
