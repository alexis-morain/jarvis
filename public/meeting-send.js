// Settings of the Réunions app (#545): where Notion files the meetings and the tasks, and the message sent with the
// notes by e-mail or to a channel. The services themselves are connected in Settings > Services (connectors.js).
(() => {
  const root = document.getElementById("meeting-send");
  const t = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
  const own = (e) => { e.setAttribute("data-noi18n", ""); return e; };
  const btn = (cls, text, onClick) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", onClick); return b; };
  const field = (label, input) => { const l = el("label", "mcp-l"); l.append(el("span", "", label), input); return l; };
  const api = (...a) => window.McpUi.api(...a);
  const CHIPS = ["titre", "date", "participants", "compte rendu"];
  // where a template starts from: about what Jarvis writes by itself (mail-ui.js, server.js)
  const MAIL = { subject: "Compte rendu : {titre}", body: "Bonjour,\n\nVoici le compte rendu de notre réunion du {date}.\n\n{compte rendu}\n\nBonne journée," };
  const CHANNEL = { subject: "", body: "{titre} — {date}\n\n{compte rendu}" };
  const isMail = (c) => c.type === "email";
  let mount = 0;

  function block(c, sub) {
    const d = el("details", "svc-more ms-item"), s = el("summary"), img = el("img");
    img.src = window.SERVICE_LOGOS[isMail(c) && /gmail/.test(c.host || "") ? "gmail" : c.type]; img.alt = "";
    s.append(img, own(el("strong", "", c.name)), el("span", "muted small ms-sub", sub));
    d.append(s);
    return d;
  }

  function template(c) {
    const d = block(c, c.template ? "Ton modèle" : "Modèle de Jarvis"), base = isMail(c) ? MAIL : CHANNEL;
    const start = c.template || { subject: t(base.subject), body: t(base.body) };
    const subject = own(el("input")), body = own(el("textarea"));
    subject.type = "text"; subject.value = start.subject; subject.maxLength = 300;
    body.rows = 8; body.value = start.body; body.maxLength = 5000;
    let last = body;
    for (const i of [subject, body]) i.addEventListener("focus", () => { last = i; });
    const chips = el("div", "ms-chips");
    chips.append(el("span", "muted small", "Insérer dans le texte :"));
    for (const k of CHIPS) chips.append(btn("chip", k, () => { last.setRangeText("{" + k + "}", last.selectionStart, last.selectionEnd, "end"); last.focus(); }));
    const msg = el("span", "ok-msg"); msg.setAttribute("role", "status");
    const save = async (value) => {
      const r = await api("PUT", "/api/connectors/" + c.id, { template: value });
      msg.className = r.error ? "warn" : "ok-msg"; msg.textContent = r.error || "✓ Enregistré";
      if (!r.error) d.querySelector(".ms-sub").textContent = value ? "Ton modèle" : "Modèle de Jarvis";
      return !r.error;
    };
    const row = el("div", "svc-foot");
    row.append(btn("pill-btn primary", "Enregistrer", () => save({ subject: subject.value, body: body.value })),
      btn("link-btn", "Revenir au modèle de Jarvis", async () => { if (await save(null)) { subject.value = t(base.subject); body.value = t(base.body); } }), msg);
    if (isMail(c)) d.append(field("Objet", subject));
    d.append(field("Message", body), chips, row);
    return d;
  }

  function bases(c) {
    const sub = () => (c.meetingsDb ? "Base des réunions choisie" : "Base des réunions à choisir");
    const d = block(c, sub());
    d.open = !c.meetingsDb;
    const meet = own(el("select")), task = own(el("select")), search = el("input"), msg = el("p", "ok-msg"), fields = el("div");
    search.type = "search"; search.placeholder = t("Chercher une autre base par son nom…"); search.setAttribute("aria-label", search.placeholder);
    msg.setAttribute("role", "status");
    const say = (text, warn) => { msg.className = warn ? "warn" : "ok-msg"; msg.textContent = text || ""; };
    const drawFields = (st) => {
      fields.innerHTML = "";
      if (!st.meetingsDb || !(st.fields || []).length) return;
      fields.append(el("p", "muted small", "Lus dans ta base de réunions. Décoche ceux que tu ne veux pas voir. Le titre, la date et le compte rendu sont toujours remplis."));
      const ul = own(el("ul", "check-list"));
      for (const f of st.fields) {
        const li = el("li"), lab = el("label"), cb = el("input");
        cb.type = "checkbox"; cb.checked = f.shown; cb.disabled = !f.shared; cb.dataset.name = f.name;
        cb.addEventListener("change", async () => {
          const r = await api("PUT", "/api/connectors/" + c.id, { hidden: [...ul.querySelectorAll("input")].filter((x) => !x.checked && !x.disabled).map((x) => x.dataset.name) });
          say(r.error || "✓ Enregistré", !!r.error);
        });
        lab.append(cb, el("span", "", f.name + (f.type === "relation" ? " → " + f.targetName : " " + t("(liste de choix)"))));
        li.append(lab); ul.append(li);
      }
      fields.append(ul);
    };
    // a base already chosen shows as such while the list loads
    const known = new Map([c.meetingsDb, c.tasksDb].filter(Boolean).map((id) => [id, "…"]));
    const fill = () => {
      for (const [sel, key, empty] of [[meet, "meetingsDb", "— Choisis ta base de réunions —"], [task, "tasksDb", "— Aucune —"]]) {
        sel.innerHTML = "";
        sel.add(new Option(t(empty), ""));
        for (const [id, name] of known) sel.add(new Option(name, id));
        sel.value = known.has(c[key]) ? c[key] : "";
        if (window.richSelect) window.richSelect(sel);
      }
    };
    const list = async (q) => {
      const r = await api("GET", "/api/connectors/" + c.id + "/databases" + (q ? "?q=" + encodeURIComponent(q) : ""));
      if (r.error) { say(r.error, true); return false; }
      for (const b of r.databases) known.set(b.id, b.name);
      fill();
      if (q) say(r.databases.length ? "✓ Ajouté aux deux listes ci-dessus." : "Aucune base à ce nom.", !r.databases.length);
      return true;
    };
    for (const [sel, key] of [[meet, "meetingsDb"], [task, "tasksDb"]]) sel.addEventListener("change", async () => {
      say("Lecture de la base…");
      const r = await api("PUT", "/api/connectors/" + c.id, { [key]: sel.value });
      if (r.error) return say(r.error, true);
      c = r.connector;
      const st = r.notion || {};
      d.querySelector(".ms-sub").textContent = sub();
      drawFields(st);
      say(st.error || st.tasksError || "✓ Enregistré", !!(st.error || st.tasksError));
    });
    search.addEventListener("change", () => { const q = search.value.trim(); if (q) { say("Recherche…"); list(q); } });
    d.append(field("Base des réunions", meet), field("Base des tâches", task), search, msg, fields);
    fill();
    let asked = false;
    const read = async () => {
      if (asked || !d.open) return;
      asked = true;
      say("Lecture de tes listes Notion…");
      const [ok, r] = await Promise.all([list(""), c.meetingsDb ? api("GET", "/api/connectors/" + c.id) : {}]);
      const error = r.error || (r.notion && r.notion.error);
      if (error) return say(error, true);
      if (ok) say("");
      if (r.notion) drawFields(r.notion);
    };
    d.addEventListener("toggle", read);
    read();
    return d;
  }

  async function show(on) {
    const now = ++mount;
    root.hidden = !on;
    root.innerHTML = "";
    if (!on) return;
    root.append(el("h3", "", "Envoi des comptes rendus"), el("p", "muted small", "Où ranger tes réunions, et le message qui les accompagne. Au moment d'envoyer, tu peux encore choisir."));
    const r = await api("GET", "/api/connectors");
    if (mount !== now) return;
    const list = (r.connectors || []).filter((c) => (c.type === "notion" ? c.connected : c.ready && c.type !== "webhook"));
    if (!list.length) root.append(el("p", "muted", "Aucun service connecté pour l'instant."));
    for (const c of list) root.append(c.type === "notion" ? bases(c) : template(c));
    root.append(btn("pill-btn", "Ajouter un service", () => { document.getElementById("app-settings").hidden = true; window.openSetup("", "connecteurs"); window.loadConnectors(); }));
  }
  window.MeetingSend = { show };
})();
