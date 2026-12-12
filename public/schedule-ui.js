// Reminders, scheduled tasks and phone notifications (#217, #222): Settings > Rappels et notifications,
// the events of planner.js (server) in the Dialogue, and the [[RAPPEL]] / [[PLANIFIER]] / [[CONSIGNE]] tags.
// The server keeps and fires everything; this page only shows it. A consigne proposed in a chat is planned
// only once the user clicks "Planifier"; the actions a task proposes become the usual confirmation cards.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const memo = (t) => (typeof addMsg === "function" ? addMsg("memo", t) : null);
  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
  }
  const when = (iso) => {
    if (!iso) return "";
    const d = new Date(iso), now = new Date();
    const time = d.toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
    return d.toDateString() === now.toDateString() ? time : d.toLocaleDateString(LOCALE, { weekday: "short", day: "numeric", month: "short" }) + " " + time;
  };
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // the user's own words

  let data = { jobs: [], inbox: [], settings: {}, ntfy: {} };
  let first = true;

  async function load() {
    const d = await api("GET", "/api/schedule");
    if (d.error) return;
    apply(d);
  }
  function apply(d) {
    if (!d || !d.jobs) return;
    data = d;
    renderInbox(); renderNtfy();
    if (window.renderTimers) window.renderTimers();
    window.dispatchEvent(new CustomEvent("jarvis:schedule", { detail: data }));
    if (first) { first = false; setTimeout(showMissed, 1500); }   // after the session is drawn
  }
  let reloadTimer = null;
  const reload = () => { clearTimeout(reloadTimer); reloadTimer = setTimeout(load, 300); };
  window.ScheduleStore = { get: () => data, reload, apply, api, when };

  // ---- Dialogue ----
  window.scheduledChips = () => data.jobs
    .filter((j) => j.kind === "rappel" && j.type === "once" && j.enabled && j.nextAt && Date.parse(j.nextAt) - Date.now() < 24 * 3600000)
    .map((j) => ({ id: j.id, at: Date.parse(j.nextAt), text: j.text }));
  window.cancelScheduled = async (id) => { apply(await api("DELETE", "/api/schedule/" + id)); };
  window.planSchedule = async (body) => {
    const r = await api("POST", "/api/schedule", { ...body, source: "dialogue" });
    if (!r.error) apply(r);
    return r;
  };

  // [[PLANIFIER]] is planned at once; [[CONSIGNE]] waits for a click, since Jarvis will run it alone
  window.proposeSchedule = async (a) => {
    if (a.kind === "rappel") {
      const r = await window.planSchedule({ kind: "rappel", when: a.when, text: a.text });
      if (r.error) memo("Rappel non planifié : " + r.error);
      else memo("Rappel planifié " + when(r.job.nextAt) + " : " + a.text);
      return;
    }
    const card = el("div", "msg tool-card");
    const head = el("div", "tool-head", "Tâche planifiée proposée");
    const dl = document.createElement("dl");
    dl.append(el("dt", "", "Quand"), own("dd", "", a.when), el("dt", "", "Consigne"), own("dd", "", a.text));
    const note = el("p", "muted small", "Jarvis la fera seul, sans agir sur l'ordinateur ; le résultat te sera notifié.");
    const actions = el("div", "tool-actions");
    const status = el("span", "tool-status");
    const no = el("button", "link-btn", "Annuler"); no.type = "button";
    const ok = el("button", "pill-btn primary", "Planifier"); ok.type = "button";
    actions.append(status, no, ok);
    card.append(head, dl, note, actions);
    $("log").append(card);
    $("log").scrollTop = $("log").scrollHeight;
    const finish = () => { ok.remove(); no.remove(); if (window.pendingToolConfirm === confirm) window.pendingToolConfirm = null; };
    const confirm = async () => {
      ok.disabled = true;
      const r = await window.planSchedule({ kind: "consigne", when: a.when, text: a.text });
      if (r.error) { status.textContent = r.error; ok.disabled = false; return; }
      finish();
      card.classList.add("done");
      status.textContent = "✓ Planifiée · prochaine fois " + when(r.job.nextAt);
    };
    ok.addEventListener("click", confirm);
    no.addEventListener("click", () => { finish(); card.classList.add("cancelled"); status.textContent = "Annulé."; });
    window.pendingToolConfirm = confirm;
  };

  async function showProposals(id, btn) {
    if (btn) btn.disabled = true;
    const r = await api("POST", "/api/schedule/inbox/" + id + "/propose");
    if (r.error) { if (btn) btn.disabled = false; memo(r.error); return; }
    $("setup").hidden = true;
    if ($("planification")) $("planification").hidden = true;
    if (window.showView) window.showView("dialog");
    for (const p of r.proposals || []) if (window.showToolProposal) window.showToolProposal(p);
    reload();
  }

  // a task result in the Dialogue: its text, and its waiting actions behind a button
  function resultCard(it) {
    const card = el("div", "msg tool-card");
    const head = el("div", "tool-head");
    head.append(el("span", "", it.kind === "alerte" ? "⚠ " : it.kind === "agent" ? "Agent · " : "Tâche planifiée · "), it.kind === "alerte" ? el("span", "", it.title) : own("span", "", it.title));
    const body = it.kind === "alerte" ? el("p", "", it.text) : own("p", "", it.text);
    body.style.whiteSpace = "pre-wrap";
    body.style.margin = "0 0 var(--espace-8)";
    card.append(head, body);
    if (it.pending) {
      const actions = el("div", "tool-actions");
      const b = el("button", "pill-btn primary", it.pending > 1 ? "Voir les " + it.pending + " actions proposées" : "Voir l'action proposée"); b.type = "button";
      b.addEventListener("click", () => showProposals(it.id, b));
      actions.append(b);
      card.append(actions);
    }
    $("log").append(card);
    $("log").scrollTop = $("log").scrollHeight;
  }

  window.onScheduleEvent = (msg) => {
    if (msg.event === "change") return reload();
    if (msg.event !== "due" || !msg.item) return;
    const it = msg.item;
    if (it.kind === "rappel") { if (window.jarvisAnnounce) window.jarvisAnnounce((it.late ? "Rappel manqué : " : "Rappel : ") + it.text); }
    else resultCard(it);
    reload();
  };

  // what arrived while the window was closed: shown once, at load
  function showMissed() {
    const missed = data.inbox.filter((x) => !x.read).slice(0, 5);
    if (!missed.length) return;
    for (const it of missed) {
      if (it.kind === "rappel") memo((it.late ? "Rappel manqué : " : "Rappel : ") + it.text);
      else resultCard(it);
    }
    for (const it of missed) if (!it.pending) api("POST", "/api/schedule/inbox/read", { id: it.id });
  }

  // ---- Settings: link to Planification app + inbox ----
  if ($("planif-open-btn")) $("planif-open-btn").addEventListener("click", () => {
    $("setup").hidden = true;
    if (window.openPlanification) window.openPlanification();
  });

  function renderInbox() {
    const ul = $("plan-inbox");
    if (!ul) return;
    ul.innerHTML = "";
    if (!data.inbox.length) { ul.append(el("li", "muted small", "Rien pour l'instant.")); return; }
    for (const it of data.inbox.slice(0, 20)) {
      const li = el("li", "tool-item");
      const info = el("div");
      info.style.minWidth = "0";
      const head = el("div");
      const title = it.kind === "consigne" || it.kind === "agent" ? own("strong", "", it.title) : el("strong", "", it.title);
      if (!it.read) title.append(" •");
      head.append(title, " ", own("span", "muted small", when(it.at)));
      const text = it.kind === "alerte" ? el("div", "small", it.text) : own("div", "small", it.text);
      text.style.whiteSpace = "pre-wrap";
      info.append(head, text);
      const btns = el("div", "row");
      btns.style.flexWrap = "nowrap";
      if (it.pending) {
        const b = el("button", "pill-btn primary", "Voir les actions"); b.type = "button";
        b.addEventListener("click", () => showProposals(it.id, b));
        btns.append(b);
      }
      const del = el("button", "link-btn", "×"); del.type = "button"; del.title = "Supprimer"; del.setAttribute("aria-label", "Supprimer");
      del.addEventListener("click", async () => apply(await api("DELETE", "/api/schedule/inbox/" + it.id)));
      btns.append(del);
      li.append(info, btns);
      ul.append(li);
    }
  }

  // ---- Settings: inbox actions ----
  $("plan-inbox-read").addEventListener("click", async () => apply(await api("POST", "/api/schedule/inbox/read", {})));
  $("plan-inbox-clear").addEventListener("click", async () => apply(await api("DELETE", "/api/schedule/inbox")));

  // ---- Settings: ntfy ----
  function renderNtfy() {
    const n = data.ntfy || {};
    $("ntfy-state").textContent = n.configured ? "Réglé : topic " + n.topicHint + " sur " + n.server + (n.hasToken ? ", avec jeton" : "") : "Pas encore réglé.";
    if (document.activeElement !== $("ntfy-server")) $("ntfy-server").value = n.server || "https://ntfy.sh";
    $("ntfy-topic").placeholder = n.configured ? T("Laisser vide pour garder le topic actuel") : "jarvis-…";
    $("ntfy-token").placeholder = n.hasToken ? T("Laisser vide pour garder le jeton, « - » pour le retirer") : "tk_…";
    $("ntfy-test").hidden = $("ntfy-remove").hidden = !n.configured;
    $("ntfy-reminders").checked = data.settings.phoneReminders !== false;
    $("ntfy-tasks").checked = data.settings.phoneTasks !== false;
  }
  $("ntfy-gen").addEventListener("click", async () => {
    const r = await api("GET", "/api/notify/ntfy/topic");
    if (r.topic) { $("ntfy-topic").type = "text"; $("ntfy-topic").value = r.topic; $("ntfy-msg").textContent = T("Abonne-toi à ce topic dans l'appli ntfy, puis Enregistrer."); }
  });
  $("ntfy-save").addEventListener("click", async () => {
    const msg = $("ntfy-msg");
    msg.className = "ok-msg"; msg.textContent = "";
    const r = await api("PUT", "/api/notify/ntfy", { server: $("ntfy-server").value, topic: $("ntfy-topic").value, token: $("ntfy-token").value });
    if (r.error) { msg.className = "warn"; msg.textContent = r.error; return; }
    $("ntfy-topic").value = ""; $("ntfy-topic").type = "password"; $("ntfy-token").value = "";
    msg.textContent = "✓ Enregistré";
    apply(r);
  });
  $("ntfy-test").addEventListener("click", async () => {
    const msg = $("ntfy-msg");
    msg.className = "ok-msg"; msg.textContent = T("Envoi…");
    const r = await api("POST", "/api/notify/ntfy/test");
    if (r.error) { msg.className = "warn"; msg.textContent = r.error; } else msg.textContent = T("✓ Envoyé : regarde ton téléphone.");
  });
  $("ntfy-remove").addEventListener("click", async () => { apply(await api("DELETE", "/api/notify/ntfy")); $("ntfy-msg").textContent = ""; });
  for (const id of ["ntfy-reminders", "ntfy-tasks"]) {
    $(id).addEventListener("change", async () => apply(await api("PUT", "/api/notify/settings", { phoneReminders: $("ntfy-reminders").checked, phoneTasks: $("ntfy-tasks").checked })));
  }

  load();
})();
