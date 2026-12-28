// Floating window to send a note by e-mail (through one E-mail connector set in the settings).
// Recipients prefilled from the meeting participants, light editing toolbar, nothing leaves before "Envoyer".
(() => {
  const $ = (id) => document.getElementById(id);
  const EMAIL_RE = /^[^\s@<>",;:]+@[^\s@<>",;:]+\.[^\s@<>",;:]+$/;
  const ICON = (d) => `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;

  const box = document.createElement("div");
  box.id = "mailer";
  box.className = "mailer";
  box.hidden = true;
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", "Envoyer par e-mail");
  box.innerHTML = `
    <div class="mailer-head" id="mailer-head">
      <span class="mailer-title">Envoyer par e-mail</span>
      <button type="button" class="mailer-x" id="mailer-close" title="Fermer (le brouillon est gardé)" aria-label="Fermer">×</button>
    </div>
    <div id="mailer-setup" class="mailer-setup" hidden>
      <p>Pour envoyer des e-mails, indique d'abord le serveur d'envoi de ta messagerie (Gmail, Outlook, OVH…).</p>
      <button type="button" id="mailer-config" class="pill-btn primary">Configurer l'envoi</button>
    </div>
    <div id="mailer-form">
      <div class="mailer-row" id="mailer-from-row" hidden><span class="mailer-lab">De</span><select id="mailer-from" class="mailer-from" aria-label="Envoyer depuis" data-noi18n data-native></select></div>
      <div class="mailer-row"><span class="mailer-lab">À</span><div class="rcpt" id="mailer-to"><input type="text" aria-label="Destinataires" placeholder="adresse@exemple.fr" /></div><button type="button" class="mailer-cc-btn" id="mailer-cc-btn">Cc</button></div>
      <div class="mailer-row" id="mailer-cc-row" hidden><span class="mailer-lab">Cc</span><div class="rcpt" id="mailer-cc"><input type="text" aria-label="Copie à" /></div></div>
      <div class="mailer-row"><span class="mailer-lab" id="mailer-subject-h">Objet</span><input type="text" id="mailer-subject" aria-labelledby="mailer-subject-h" class="mailer-subject" maxlength="250" /></div>
      <div class="mailer-tools" role="toolbar" aria-label="Mise en forme">
        <button type="button" data-cmd="bold" title="Gras (Ctrl+B)"><b>${LANG === "fr" ? "G" : "B"}</b></button>
        <button type="button" data-cmd="italic" title="Italique (Ctrl+I)"><i>I</i></button>
        <button type="button" data-cmd="underline" title="Souligné (Ctrl+U)"><u>${LANG === "fr" ? "S" : "U"}</u></button>
        <span class="mailer-sep"></span>
        <button type="button" data-cmd="formatBlock" data-arg="h3" title="Titre">T</button>
        <button type="button" data-cmd="insertUnorderedList" title="Liste à puces">${ICON('<line x1="9" x2="20" y1="6" y2="6"/><line x1="9" x2="20" y1="12" y2="12"/><line x1="9" x2="20" y1="18" y2="18"/><circle cx="4.5" cy="6" r="1"/><circle cx="4.5" cy="12" r="1"/><circle cx="4.5" cy="18" r="1"/>')}</button>
        <button type="button" data-cmd="insertOrderedList" title="Liste numérotée">${ICON('<line x1="10" x2="21" y1="6" y2="6"/><line x1="10" x2="21" y1="12" y2="12"/><line x1="10" x2="21" y1="18" y2="18"/><path d="M4 6h1v4"/><path d="M4 10h2"/><path d="M6 18H4c0-1 2-2 2-3s-1-1.5-2-1"/>')}</button>
        <button type="button" data-cmd="link" title="Lien">${ICON('<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>')}</button>
        <button type="button" data-cmd="removeFormat" title="Effacer la mise en forme">${ICON('<path d="M4 7V4h16v3"/><path d="M5 20h6"/><path d="M13 4 8 20"/><path d="m15 15 5 5"/><path d="m20 15-5 5"/>')}</button>
        <select id="mailer-src" title="Contenu de l'e-mail" aria-label="Contenu de l'e-mail">
          <option value="enh">Notes améliorées</option>
          <option value="mine">Mes notes</option>
          <option value="both">Les deux</option>
        </select>
      </div>
      <div class="mailer-body md-editor" id="mailer-body" contenteditable="true" spellcheck="true"></div>
      <div class="mailer-foot">
        <span class="mailer-status" id="mailer-status"></span>
        <button type="button" class="link-btn" id="mailer-cancel">Annuler</button>
        <button type="button" class="pill-btn primary" id="mailer-send">Envoyer</button>
      </div>
    </div>`;
  document.body.append(box);

  let note = null, conf = null, mailConnectors = [];
  const drafts = new Map();   // note id → draft kept when the window is closed without sending

  function chips(area) {
    const input = area.querySelector("input");
    const add = (raw) => {
      for (const v of String(raw).split(/[,;\s]+/).map((x) => x.trim().replace(/^<|>$/g, "")).filter(Boolean)) {
        if ([...area.querySelectorAll(".chip-mail")].some((c) => c.dataset.v.toLowerCase() === v.toLowerCase())) continue;
        const c = document.createElement("span");
        c.className = "chip-mail" + (EMAIL_RE.test(v) ? "" : " bad");
        c.dataset.v = v;
        c.title = EMAIL_RE.test(v) ? v : "Adresse invalide";
        c.textContent = v;
        const x = document.createElement("button");
        x.type = "button"; x.textContent = "×"; x.setAttribute("aria-label", "Retirer " + v);
        x.addEventListener("click", () => c.remove());
        c.append(x);
        area.insertBefore(c, input);
      }
    };
    input.addEventListener("keydown", (e) => {
      if ((e.key === "Enter" || e.key === "," || e.key === ";" || e.key === " " || e.key === "Tab") && input.value.trim()) { e.preventDefault(); add(input.value); input.value = ""; }
      else if (e.key === "Backspace" && !input.value) { const last = area.querySelectorAll(".chip-mail"); if (last.length) last[last.length - 1].remove(); }
    });
    input.addEventListener("blur", () => { if (input.value.trim()) { add(input.value); input.value = ""; } });
    input.addEventListener("paste", (e) => { const t = (e.clipboardData || window.clipboardData).getData("text"); if (/[,;\s]/.test(t.trim())) { e.preventDefault(); add(t); } });
    area.addEventListener("click", (e) => { if (e.target === area) input.focus(); });
    return {
      add,
      clear: () => area.querySelectorAll(".chip-mail").forEach((c) => c.remove()),
      list: () => { if (input.value.trim()) { add(input.value); input.value = ""; } return [...area.querySelectorAll(".chip-mail")].map((c) => c.dataset.v); },
    };
  }
  const to = chips($("mailer-to")), cc = chips($("mailer-cc"));
  $("mailer-cc-btn").addEventListener("click", () => { $("mailer-cc-row").hidden = false; $("mailer-cc-btn").hidden = true; $("mailer-cc").querySelector("input").focus(); });

  const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const toHtml = (md) => (typeof mdToHtml === "function" ? mdToHtml(md) : "<p>" + esc(md).replace(/\n/g, "<br>") + "</p>");
  function bodyFor(n, src) {
    const enh = String(n.summary || "").replace(/◆\s?/g, "").trim();
    const mine = String(n.notes || "").trim();
    if (src === "enh" && !enh) src = "mine";
    const when = n.eventStart || n.startedAt || n.createdAt;
    const date = when ? new Date(when).toLocaleDateString(LOCALE, { weekday: "long", day: "numeric", month: "long" }) : "";
    // the message is written in French, then put in the chosen language like the rest of the interface
    const t = tr;
    const title = n.title || t("Réunion");
    if (conf && conf.template) {
      const notes = src === "enh" ? toHtml(enh) : src === "mine" ? toHtml(mine) : toHtml(enh) + toHtml(mine);
      // the notes are blocks of their own: the text around them is cut in paragraphs
      return conf.template.body.split("{compte rendu}").map((part) => fill(part, n, date).split(/\n{2,}/).filter((p) => p.trim()).map((p) => "<p>" + esc(p.trim()).replace(/\n/g, "<br>") + "</p>").join("")).join(notes);
    }
    let html = "<p>" + esc(t("Bonjour,")) + "</p><p>" +
      esc(t(date ? "Voici le compte rendu de notre réunion « " + title + " » du " + date + "." : "Voici le compte rendu de notre réunion « " + title + " ».")) + "</p>";
    if (src === "enh") html += toHtml(enh);
    else if (src === "mine") html += mine ? toHtml(mine) : "<p><em>" + esc(t("(pas encore de notes)")) + "</em></p>";
    else html += (enh ? "<h3>" + esc(t("Compte rendu")) + "</h3>" + toHtml(enh) : "") + (mine ? "<h3>" + esc(t("Mes notes")) + "</h3>" + toHtml(mine) : "");
    html += "<p>" + esc(t("Bonne journée,")) + "<br>" + esc((conf && conf.fromName) || "") + "</p>";
    return html;
  }
  // {titre} {date} {participants}; a line about participants goes away when there are none (same rule as connectors-store.js)
  function fill(text, n, date) {
    const who = (n.attendees || []).map((a) => a.name || a.email).filter(Boolean).join(", ");
    return text.split("\n").filter((l) => who || !l.includes("{participants}")).join("\n").replace(/\{(titre|date|participants)\}/g, (_, k) => ({ titre: n.title || tr("Réunion"), date, participants: who })[k]);
  }
  const dayOf = (n) => { const when = n.eventStart || n.startedAt || n.createdAt; return when ? new Date(when).toLocaleDateString(LOCALE, { weekday: "long", day: "numeric", month: "long" }) : ""; };
  $("mailer-from").addEventListener("change", () => { conf = mailConnectors.find((c) => c.id === $("mailer-from").value) || conf; });
  $("mailer-src").addEventListener("change", () => { if (note) $("mailer-body").innerHTML = bodyFor(note, $("mailer-src").value); });

  box.querySelectorAll(".mailer-tools button").forEach((b) => {
    b.addEventListener("mousedown", (e) => e.preventDefault());   // keeps the text selection
    b.addEventListener("click", () => {
      $("mailer-body").focus();
      const cmd = b.dataset.cmd;
      if (cmd === "link") {
        const url = window.prompt("Adresse du lien :", "https://");
        if (url && /^(https?:\/\/|mailto:)/i.test(url.trim())) document.execCommand("createLink", false, url.trim());
        return;
      }
      if (cmd === "formatBlock") {
        const cur = (document.queryCommandValue("formatBlock") || "").toLowerCase();
        document.execCommand("formatBlock", false, cur === "h3" ? "p" : "h3");
        return;
      }
      document.execCommand(cmd, false, b.dataset.arg || null);
    });
  });

  {
    let drag = null;
    $("mailer-head").addEventListener("mousedown", (e) => {
      if (e.target.closest("button")) return;
      const r = box.getBoundingClientRect();
      drag = { dx: e.clientX - r.left, dy: e.clientY - r.top };
      box.style.right = "auto"; box.style.bottom = "auto";
      box.style.left = r.left + "px"; box.style.top = r.top + "px";
      e.preventDefault();
    });
    window.addEventListener("mousemove", (e) => {
      if (!drag) return;
      const x = Math.min(Math.max(0, e.clientX - drag.dx), window.innerWidth - 120);
      const y = Math.min(Math.max(0, e.clientY - drag.dy), window.innerHeight - 60);
      box.style.left = x + "px"; box.style.top = y + "px";
    });
    window.addEventListener("mouseup", () => { drag = null; });
  }

  function keepDraft() {
    if (!note) return;
    drafts.set(note.id, { to: to.list(), cc: cc.list(), subject: $("mailer-subject").value, html: $("mailer-body").innerHTML, src: $("mailer-src").value });
  }
  function closeMailer() { keepDraft(); box.hidden = true; }
  $("mailer-close").addEventListener("click", closeMailer);
  $("mailer-cancel").addEventListener("click", () => { if (note) drafts.delete(note.id); box.hidden = true; });
  box.addEventListener("keydown", (e) => { if (e.key === "Escape") closeMailer(); });
  $("mailer-config").addEventListener("click", () => {
    box.hidden = true;
    if (window.loadConnectors) window.loadConnectors();
    if (window.openSetup) window.openSetup("", "connecteurs");
  });

  // connectorId: the E-mail connector picked in the Send menu (else the first one ready)
  window.openMailComposer = async (n, connectorId) => {
    if (!n) return;
    note = n;
    box.hidden = false;
    $("mailer-status").textContent = "";
    $("mailer-status").className = "mailer-status";
    try {
      mailConnectors = ((await (await fetch("/api/connectors")).json()).connectors || []).filter((c) => c.type === "email" && c.ready);
      conf = mailConnectors.find((c) => c.id === connectorId) || mailConnectors[0] || null;
    } catch (_) { conf = null; mailConnectors = []; }
    const from = $("mailer-from");
    from.innerHTML = "";
    for (const c of mailConnectors) from.add(new Option(c.name + " <" + c.fromEmail + ">", c.id));
    if (conf) from.value = conf.id;
    $("mailer-from-row").hidden = mailConnectors.length < 2;
    const ready = !!(conf && conf.ready);
    $("mailer-setup").hidden = ready;
    $("mailer-form").hidden = !ready;
    if (!ready) return;
    to.clear(); cc.clear();
    const d = drafts.get(n.id);
    if (d) {
      to.add(d.to.join(",")); cc.add(d.cc.join(","));
      $("mailer-subject").value = d.subject; $("mailer-body").innerHTML = d.html; $("mailer-src").value = d.src;
    } else {
      const me = String(conf.fromEmail || "").toLowerCase();
      to.add((n.attendees || []).map((a) => a.email).filter((e) => e && e.toLowerCase() !== me).join(","));
      $("mailer-subject").value = conf.template && conf.template.subject ? fill(conf.template.subject, n, dayOf(n)) : tr("Compte rendu : " + (n.title || tr("Réunion")));
      $("mailer-src").value = String(n.summary || "").trim() ? "enh" : "mine";
      $("mailer-body").innerHTML = bodyFor(n, $("mailer-src").value);
    }
    $("mailer-cc-row").hidden = !cc.list().length;
    $("mailer-cc-btn").hidden = !$("mailer-cc-row").hidden;
    setTimeout(() => (to.list().length ? $("mailer-body") : $("mailer-to").querySelector("input")).focus(), 50);
  };

  $("mailer-send").addEventListener("click", async () => {
    if (!note) return;
    const list = to.list(), ccl = cc.list();
    const st = $("mailer-status");
    const bad = [...list, ...ccl].find((x) => !EMAIL_RE.test(x));
    if (bad) { st.className = "mailer-status warn"; st.textContent = "Adresse invalide : " + bad; return; }
    if (!list.length) { st.className = "mailer-status warn"; st.textContent = "Ajoute au moins un destinataire."; return; }
    const btn = $("mailer-send");
    btn.disabled = true;
    st.className = "mailer-status"; st.textContent = "Envoi…";
    let r;
    try {
      r = await (await fetch("/api/meeting/" + encodeURIComponent(note.id) + "/email", {
        method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ connector: conf && conf.id, to: list, cc: ccl, subject: $("mailer-subject").value, html: $("mailer-body").innerHTML }),
      })).json();
    } catch (_) { r = { error: "Impossible de joindre le moteur de Nemos." }; }
    btn.disabled = false;
    if (r.error) { st.className = "mailer-status warn"; st.textContent = r.error; return; }
    st.className = "mailer-status ok"; st.textContent = "✓ " + r.message;
    drafts.delete(note.id);
    setTimeout(() => { if (st.textContent.startsWith("✓")) box.hidden = true; }, 1800);
  });
})();
