// Planification app (#312): lists reminders, scheduled tasks and automatic-trigger agents
// (schedule, meeting.end, meeting.start, note.saved) with next run and last result (agents.log),
// allows creating/pausing/deleting/running, and links to the inbox in Settings > Rappels.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const btn = (cls, text, title) => { const b = el("button", cls, text); b.type = "button"; if (title) b.title = title; return b; };

  async function api(method, url, body) {
    if (window.ScheduleStore && window.ScheduleStore.api) return window.ScheduleStore.api(method, url, body);
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
  }
  const when = (iso) => {
    if (window.ScheduleStore && window.ScheduleStore.when) return window.ScheduleStore.when(iso);
    if (!iso) return "";
    const d = new Date(iso), now = new Date();
    const time = d.toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
    return d.toDateString() === now.toDateString() ? time : d.toLocaleDateString(LOCALE, { weekday: "short", day: "numeric", month: "short" }) + " " + time;
  };

  const JOB_STATUS = {
    ok: "faite",
    silence: "rien à signaler",
    failed: "échec",
    limit: "limite du jour atteinte",
    missed: "manquée (Jarvis arrêté)",
  };
  const AGENT_EVENT = {
    done: "fait",
    silence: "rien à signaler",
    failed: "échec",
    error: "échec",
    limit: "limite du jour atteinte",
    missed: "manquée (Jarvis arrêté)",
    ok: "fait",
  };
  const TRIG_LABEL = {
    schedule: "à heure fixe",
    "meeting.end": "fin de réunion",
    "meeting.start": "rendez-vous",
    "note.saved": "note enregistrée",
    manual: "à la demande",
  };
  const PH = {
    rappel: "Ce qu'il faut te rappeler",
    consigne: "La consigne : résume mon agenda du jour et mes tâches",
  };

  const modal = document.createElement("div");
  modal.id = "planification";
  modal.className = "modal";
  modal.hidden = true;
  modal.innerHTML = `
    <div class="modal-box planif-box" role="dialog" aria-modal="true" aria-labelledby="planif-title">
      <button type="button" id="planif-x" class="icon-btn modal-x" title="Fermer" aria-label="Fermer"><svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg></button>
      <div class="planif-head">
        <div>
          <h2 id="planif-title">Planification</h2>
          <p class="muted">Rappels, tâches planifiées et agents qui tournent seuls, même fenêtre fermée.</p>
        </div>
        <button type="button" id="planif-inbox-link" class="pill-btn">Boîte de réception</button>
      </div>
      <div class="sub-block planif-add">
        <div class="row field-row">
          <select id="planif-kind" aria-label="Type">
            <option value="rappel">Rappel</option>
            <option value="consigne">Tâche planifiée</option>
          </select>
          <input id="planif-when" type="text" maxlength="120" placeholder="Quand : demain à 9:00, tous les lundis à 9:00…" />
        </div>
        <div class="row field-row">
          <input id="planif-text" type="text" maxlength="1000" placeholder="Ce qu'il faut te rappeler" />
          <button type="button" id="planif-add" class="pill-btn primary">Ajouter</button>
        </div>
        <p id="planif-msg" class="warn" role="status"></p>
      </div>
      <div class="planif-sec">
        <h3>Rappels et tâches planifiées</h3>
        <ul id="planif-jobs" class="tools-list" aria-label="Rappels et tâches planifiées"></ul>
      </div>
      <div class="planif-sec">
        <div class="planif-sec-head">
          <h3>Agents à déclencheur automatique</h3>
          <button type="button" id="planif-agent-new" class="link-btn">+ Nouvel agent</button>
        </div>
        <p class="muted small">Heure fixe, fin de réunion, rendez-vous ou note : sans agir sur l'ordinateur, les propositions arrivent dans la boîte de réception.</p>
        <ul id="planif-agents" class="tools-list" aria-label="Agents à déclencheur automatique"></ul>
      </div>
    </div>
  `;
  document.body.appendChild(modal);

  const $ = (id) => document.getElementById(id);
  const msgEl = modal.querySelector("#planif-msg");
  const jobsUl = modal.querySelector("#planif-jobs");
  const agentsUl = modal.querySelector("#planif-agents");
  const inboxBtn = modal.querySelector("#planif-inbox-link");
  const kindSel = modal.querySelector("#planif-kind");
  const whenInput = modal.querySelector("#planif-when");
  const textInput = modal.querySelector("#planif-text");

  let schedData = { jobs: [], unread: 0 };
  let autoAgents = [];

  function applySchedule(d) {
    if (!d || !d.jobs) return;
    if (window.ScheduleStore && window.ScheduleStore.apply) window.ScheduleStore.apply(d);
    else { schedData = d; renderJobs(); renderInboxLink(); }
  }

  function renderInboxLink() {
    inboxBtn.textContent = T("Boîte de réception");
    if (schedData.unread > 0) {
      const badge = el("span", "planif-badge", String(schedData.unread));
      badge.dataset.noi18n = "";
      inboxBtn.append(badge);
    }
  }

  function renderJobs() {
    jobsUl.innerHTML = "";
    const jobs = schedData.jobs || [];
    if (!jobs.length) {
      jobsUl.append(el("li", "muted small", "Aucun rappel ni tâche planifiée. Dis par exemple « rappelle-moi demain à 9 h d'appeler Paul »."));
      return;
    }
    for (const j of jobs) {
      const li = el("li", "tool-item");
      const info = el("div");
      info.style.minWidth = "0";
      const head = el("div", "planif-item-head");
      head.append(own("strong", "", j.name), el("span", "planif-tag", j.kind === "consigne" ? "Tâche planifiée" : "Rappel"));
      if (!j.enabled) head.append(el("span", "planif-tag paused", "en pause"));
      info.append(head);

      const meta = el("div", "muted small");
      meta.append(own("span", "", j.when));
      if (j.enabled && j.nextAt) meta.append(" · ", el("span", "", "prochaine exécution"), " : ", own("span", "", when(j.nextAt)));
      info.append(meta);

      if (j.kind === "consigne") {
        if (j.text && j.text !== j.name) info.append(own("div", "muted small", j.text));
        const st = el("div", "muted small");
        st.append(el("span", "", "Aujourd'hui"), " ", own("span", "", j.runsToday + "/" + j.maxPerDay));
        if (j.running) st.append(" · ", el("span", "", "en cours…"));
        else if (j.lastStatus && JOB_STATUS[j.lastStatus]) {
          st.append(" · ", el("span", "", "dernier résultat : " + JOB_STATUS[j.lastStatus]));
          if (j.lastAt) st.append(" (", own("span", "", when(j.lastAt)), ")");
        } else {
          st.append(" · ", el("span", "", "pas encore exécutée"));
        }
        if (j.lastStatus === "failed" && j.lastError) st.append(" · ", own("span", "warn", j.lastError));
        info.append(st);
      } else if (j.lastAt) {
        const st = el("div", "muted small");
        st.append(el("span", "", "dernière fois"), " : ", own("span", "", when(j.lastAt)));
        info.append(st);
      }

      const btns = el("div", "planif-btns");
      if (j.kind === "consigne") {
        const run = btn("link-btn", "Lancer", T("Faire la tâche maintenant"));
        run.addEventListener("click", async () => {
          run.disabled = true;
          msgEl.textContent = "";
          const r = await api("POST", "/api/schedule/" + j.id + "/run");
          if (r.error) { msgEl.textContent = r.error; run.disabled = false; }
          else applySchedule(r);
        });
        btns.append(run);
      }
      const pause = btn("link-btn", j.enabled ? "Pause" : "Reprendre");
      pause.addEventListener("click", async () => {
        msgEl.textContent = "";
        const r = await api("PUT", "/api/schedule/" + j.id, { enabled: !j.enabled });
        if (r.error) msgEl.textContent = r.error;
        else applySchedule(r);
      });
      const del = btn("link-btn danger-link", "Supprimer");
      del.addEventListener("click", async () => {
        msgEl.textContent = "";
        const r = await api("DELETE", "/api/schedule/" + j.id);
        if (r.error) msgEl.textContent = r.error;
        else applySchedule(r);
      });
      btns.append(pause, del);
      li.append(info, btns);
      jobsUl.append(li);
    }
  }

  function triggerSummary(list) {
    const span = el("span");
    list.forEach((t, i) => {
      if (i) span.append(", ");
      span.append(el("span", "", TRIG_LABEL[t.type] || t.type));
      if (t.when) span.append(" (", own("span", "", t.when), ")");
    });
    return span;
  }

  function renderAgents() {
    agentsUl.innerHTML = "";
    if (!autoAgents.length) {
      agentsUl.append(el("li", "muted small", "Aucun agent à déclencheur automatique."));
      return;
    }
    for (const a of autoAgents) {
      const li = el("li", "tool-item");
      const info = el("div");
      info.style.minWidth = "0";
      const head = el("div", "planif-item-head");
      const face = window.Identity ? window.Identity.avatarEl(a, 24) : own("span", "", a.icon || "");
      head.append(face, own("strong", "", a.name));
      if (!a.enabled) head.append(el("span", "planif-tag paused", "en pause"));
      info.append(head);

      const meta = el("div", "muted small");
      meta.append(triggerSummary(a.triggers || []));
      if (a.enabled && a.nextAt) meta.append(" · ", el("span", "", "prochaine exécution"), " : ", own("span", "", when(a.nextAt)));
      else if (a.enabled) meta.append(" · ", el("span", "", "sur événement"));
      info.append(meta);

      const st = el("div", "muted small");
      const maxCalls = (a.limits && a.limits.callsPerDay) || 20;
      st.append(el("span", "", "Aujourd'hui"), " ", own("span", "", (a.runsToday || 0) + "/" + maxCalls));
      if (a.running) {
        st.append(" · ", el("span", "", "en cours…"));
      } else if (a.lastLog) {
        const evText = AGENT_EVENT[a.lastLog.event] || a.lastLog.event;
        const trigText = TRIG_LABEL[a.lastLog.trigger] || a.lastLog.trigger;
        st.append(" · ", el("span", "", "dernier résultat : " + evText));
        if (trigText) st.append(" (", el("span", "", trigText), ", ", own("span", "", when(a.lastLog.at)), ")");
        if (a.lastLog.detail) {
          const isErr = a.lastLog.event === "failed" || a.lastLog.event === "error";
          st.append(" · ", own("span", isErr ? "warn" : "", a.lastLog.detail));
        }
      } else if (a.lastStatus && AGENT_EVENT[a.lastStatus]) {
        st.append(" · ", el("span", "", "dernier résultat : " + AGENT_EVENT[a.lastStatus]));
        if (a.lastAt) st.append(" (", own("span", "", when(a.lastAt)), ")");
        if (a.lastStatus === "failed" && a.lastError) st.append(" · ", own("span", "warn", a.lastError));
      } else {
        st.append(" · ", el("span", "", "pas encore exécuté"));
      }
      info.append(st);

      const btns = el("div", "planif-btns");
      const run = btn("link-btn", "Lancer", T("Le faire tourner maintenant, sans action : le résultat arrive dans la boîte de réception"));
      run.addEventListener("click", async () => {
        run.disabled = true;
        msgEl.textContent = "";
        const r = await api("POST", "/api/agents/" + a.id + "/run");
        if (r.error) msgEl.textContent = r.error;
        await loadAgents();
      });
      const mod = btn("link-btn", "Modifier");
      mod.addEventListener("click", () => {
        modal.hidden = true;
        if (window.openAgentForm) window.openAgentForm(a.id);
      });
      const pause = btn("link-btn", a.enabled ? "Pause" : "Reprendre");
      pause.addEventListener("click", async () => {
        msgEl.textContent = "";
        const r = await api("PUT", "/api/agents/" + a.id, { enabled: !a.enabled });
        if (r.error) { msgEl.textContent = r.error; return; }
        if (window.Identity && r.agents) window.Identity.set(r);
        await loadAgents();
      });
      const del = btn("link-btn danger-link", "Supprimer");
      del.addEventListener("click", async () => {
        if (!confirm(T("Supprimer cet agent ?"))) return;
        msgEl.textContent = "";
        const r = await api("DELETE", "/api/agents/" + a.id);
        if (r.error) { msgEl.textContent = r.error; return; }
        if (window.Identity && r.agents) window.Identity.set(r);
        await loadAgents();
      });
      btns.append(run, mod, pause, del);
      li.append(info, btns);
      agentsUl.append(li);
    }
  }

  async function loadSchedule() {
    const d = await api("GET", "/api/schedule");
    if (!d.error) applySchedule(d);
  }
  async function loadAgents() {
    const r = await api("GET", "/api/agents/runs");
    if (!r.error && Array.isArray(r.agents)) {
      autoAgents = r.agents;
      renderAgents();
    }
  }
  async function refresh() {
    await Promise.all([loadSchedule(), loadAgents()]);
  }

  async function addJob() {
    msgEl.textContent = "";
    const r = await api("POST", "/api/schedule", { kind: kindSel.value, when: whenInput.value, text: textInput.value });
    if (r.error) { msgEl.textContent = r.error; return; }
    whenInput.value = "";
    textInput.value = "";
    applySchedule(r);
  }

  kindSel.addEventListener("change", () => { textInput.placeholder = T(PH[kindSel.value]); });
  modal.querySelector("#planif-add").addEventListener("click", addJob);
  for (const inp of [whenInput, textInput]) {
    inp.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); addJob(); } });
  }
  modal.querySelector("#planif-x").addEventListener("click", () => { modal.hidden = true; });
  modal.addEventListener("click", (e) => { if (e.target === modal) modal.hidden = true; });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !modal.hidden) modal.hidden = true; });
  modal.querySelector("#planif-agent-new").addEventListener("click", () => {
    modal.hidden = true;
    if (window.openAgentExamples) window.openAgentExamples();
    else if (window.openAgentForm) window.openAgentForm(null);
  });
  inboxBtn.addEventListener("click", () => {
    modal.hidden = true;
    if (window.openSetup) window.openSetup("", "planif");
    setTimeout(() => {
      const target = document.getElementById("plan-inbox-head") || document.getElementById("plan-inbox");
      if (target) target.scrollIntoView({ behavior: "smooth", block: "start" });
    }, 50);
  });

  window.addEventListener("jarvis:schedule", (e) => {
    schedData = e.detail || { jobs: [], unread: 0 };
    if (!modal.hidden) {
      renderJobs();
      renderInboxLink();
      loadAgents();
    }
  });
  if (window.Identity) {
    window.Identity.onChange(() => { if (!modal.hidden) loadAgents(); });
  }

  window.openPlanification = () => {
    modal.hidden = false;
    msgEl.textContent = "";
    if (window.ScheduleStore) schedData = window.ScheduleStore.get() || schedData;
    renderJobs();
    renderInboxLink();
    refresh();
  };
})();
