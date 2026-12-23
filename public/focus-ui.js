(() => {
  const $ = (id) => document.getElementById(id);
  let state = { active: false };
  let tick = null;
  let dismissed = localStorage.getItem("nemos.focusDismissed") || "";

  const fmt = (ms) => {
    const s = Math.max(0, Math.round(ms / 1000));
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
    return (h ? h + ":" + String(m).padStart(2, "0") : m) + ":" + String(sec).padStart(2, "0");
  };
  const plural = (n, w) => `${n} ${w}${n > 1 ? "s" : ""}`;
  const dur = (min) => (min >= 60 ? Math.floor(min / 60) + " h" + (min % 60 ? " " + String(min % 60).padStart(2, "0") : "") : min + " min");

  function render() {
    const s = state;
    const live = s.active, done = !s.active && s.endedAt && s.id !== dismissed;
    $("focus-setup").hidden = live || done;
    $("focus-live").hidden = !live;
    $("focus-done").hidden = !done;
    if (past) renderPast();
    document.body.classList.toggle("focus-on", !!live);
    clearInterval(tick);
    if (live) {
      $("focus-live-task").textContent = s.task;
      const steps = $("focus-steps");
      steps.innerHTML = "";
      s.steps.forEach((st, i) => {
        const li = document.createElement("li");
        li.className = (st.done ? "done" : "") + (i === s.current ? " cur" : "");
        const lab = document.createElement("label");
        const cb = document.createElement("input");
        cb.type = "checkbox";
        cb.checked = st.done;
        cb.addEventListener("change", () => post("/api/focus/step", { index: i, done: cb.checked }));
        const span = document.createElement("span");
        span.textContent = st.text;
        lab.append(cb, span);
        li.append(lab);
        steps.append(li);
      });
      $("focus-distract").textContent = s.distractions ? `Décroché ${s.distractions} fois` : "Aucun décrochage pour l'instant";
      const upd = () => {
        const left = s.endsAt - Date.now();
        $("focus-clock").textContent = fmt(left);
        $("focus-progress").style.width = Math.min(100, Math.max(0, 100 * (1 - left / (s.minutes * 60000)))) + "%";
      };
      upd();
      tick = setInterval(upd, 1000);
    }
    if (done) {
      $("focus-done-task").textContent = s.task;
      const n = s.steps.filter((x) => x.done).length;
      const real = Math.max(1, Math.round((s.endedAt - s.startedAt) / 60000));
      $("focus-stats").innerHTML = "";
      for (const [big, small] of [[`${n}/${s.steps.length}`, "étapes faites"], [dur(real), "de travail"], [String(s.distractions), s.distractions > 1 ? "décrochages" : "décrochage"]]) {
        const d = document.createElement("div");
        const b = document.createElement("b"); b.textContent = big;
        const sp = document.createElement("span"); sp.textContent = small;
        d.append(b, sp);
        $("focus-stats").append(d);
      }
      $("focus-summary").textContent = s.summaryPending ? "Nemos prépare ton bilan…" : s.summary;
      $("focus-summary").classList.toggle("pending", !!s.summaryPending);
    }
  }

  // ---- a past focus, opened from the left panel ----
  let past = "", known = [];
  function renderPast() {
    const h = known.find((x) => x.id === past), box = $("focus-past");
    box.hidden = !h;
    if (!h) { past = ""; return; }
    for (const id of ["focus-setup", "focus-live", "focus-done"]) $(id).hidden = true;
    const n = (h.steps || []).filter((x) => x.done).length;
    const title = document.createElement("h2"), meta = document.createElement("p"), steps = document.createElement("ul"), text = document.createElement("p"), acts = document.createElement("div");
    title.textContent = h.task; title.dataset.noi18n = "";
    meta.className = "muted";
    const count = document.createElement("span");   // a sentence of its own, for the translation
    count.textContent = `${n}/${(h.steps || []).length} étapes · ${plural(h.distractions, "décrochage")}`;
    meta.append(new Date(h.startedAt).toLocaleDateString(LOCALE, { weekday: "long", day: "numeric", month: "long" }) + " · " + dur(h.realMinutes) + " · ", count);
    steps.className = "f-past-steps";
    for (const s of h.steps || []) { const li = document.createElement("li"); li.className = s.done ? "done" : ""; li.textContent = s.text; li.dataset.noi18n = ""; steps.append(li); }
    text.className = "f-summary"; text.textContent = h.summary || ""; text.hidden = !h.summary; text.dataset.noi18n = "";
    acts.className = "f-actions";
    const del = document.createElement("button"), again = document.createElement("button");
    del.type = again.type = "button";
    del.className = "link-btn danger-link"; del.textContent = "Supprimer ce focus";
    del.addEventListener("click", async () => { if (!confirm("Supprimer ce focus ?")) return; await fetch("/api/focus/history/" + encodeURIComponent(h.id), { method: "DELETE" }).catch(() => {}); past = ""; load(); });
    again.className = "btn-primary"; again.textContent = "Nouveau focus";
    again.addEventListener("click", () => start());
    acts.append(del, again);
    box.replaceChildren(title, meta, steps, text, acts);
  }
  const panelChanged = () => { if (window.LeftPanel) window.LeftPanel.refresh(); };
  function start(agentId) {
    past = "";
    if (!state.active && state.endedAt) { dismissed = state.id || ""; localStorage.setItem("nemos.focusDismissed", dismissed); }
    if (agentId && agentPicker) agentPicker.set(agentId);
    $("focus-past").hidden = true;
    render(); panelChanged();
    if (!state.active) $("focus-task").focus();
  }

  async function post(url, body) {
    try {
      const r = await (await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body || {}) })).json();
      if (r.state) { state = r.state; render(); }
      return r;
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }

  let touchedMin = false, defaultsDirty = false;
  window.reloadFocusDefaults = () => { defaultsDirty = true; };
  async function load() {
    try {
      const d = await (await fetch("/api/focus")).json();
      state = d.state;
      if (!$("focus-distractions").value || defaultsDirty) $("focus-distractions").value = d.distractions;
      if (Array.isArray(d.durations)) {
        const box = $("focus-durations"), end = $("focus-dur-end");
        box.querySelectorAll("button[data-min]").forEach((b) => b.remove());
        for (const m of d.durations) {
          const b = document.createElement("button");
          b.type = "button"; b.dataset.min = String(m); b.textContent = window.fmtMinutes ? window.fmtMinutes(m) : m + " min";
          box.insertBefore(b, end);
        }
        for (const x of box.querySelectorAll("[data-min]")) x.classList.toggle("on", x.dataset.min === String($("focus-min").value));
      }
      if (!state.active && (!touchedMin || defaultsDirty)) {
        $("focus-min").value = d.defaultMinutes || 45;
        for (const x of $("focus-durations").querySelectorAll("[data-min]")) x.classList.toggle("on", x.dataset.min === String($("focus-min").value));
      }
      defaultsDirty = false;
      known = d.history || [];
      render();
      panelChanged();
    } catch (_) {}
  }

  window.openFocus = () => window.showView("focus");
  window.FocusView = {
    current: () => past,
    refresh: () => { $("focus-msg").textContent = ""; load(); },
    open: async (id) => { past = id; await load(); renderPast(); panelChanged(); },
    start,
  };
  // "Nemos, 25 minutes sur le rapport" (#247): fills the form; starts when a task was said and no focus runs.
  window.prefillFocus = ({ minutes = 0, task = "" } = {}) => {
    if (state.active) return;
    start();
    if (minutes) {
      $("focus-min").value = minutes; touchedMin = true;
      for (const x of $("focus-durations").querySelectorAll("[data-min]")) x.classList.toggle("on", x.dataset.min === String(minutes));
    }
    if (task) { $("focus-task").value = task; $("focus-setup").requestSubmit(); }
  };
  // the tab of the page you are on brings back its first screen
  $("focus-btn").addEventListener("click", () => { past = ""; window.openFocus(); render(); panelChanged(); });

  $("focus-durations").addEventListener("click", (e) => {
    const b = e.target.closest("[data-min]");
    if (!b) return;
    $("focus-min").value = b.dataset.min; touchedMin = true;
    for (const x of $("focus-durations").querySelectorAll("[data-min]")) x.classList.toggle("on", x === b);
  });
  $("focus-min").addEventListener("input", () => {
    touchedMin = true;
    for (const x of $("focus-durations").querySelectorAll("[data-min]")) x.classList.toggle("on", x.dataset.min === $("focus-min").value);
  });
  // #410: Enter goes to the next line (the field holds several); Ctrl + Enter (Cmd + Enter on a Mac) starts the focus
  $("focus-task").addEventListener("keydown", (e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); $("focus-setup").requestSubmit(); } });
  // the field grows with the text, up to about ten lines, then scrolls
  const fitTask = () => { const ta = $("focus-task"); ta.style.height = "auto"; ta.style.height = Math.min(ta.scrollHeight + 2, 240) + "px"; };
  $("focus-task").addEventListener("input", fitTask);
  // the task being written survives a reload (#554), until its focus starts
  const DRAFT = "nemos.focusDraft";
  $("focus-task").value = localStorage.getItem(DRAFT) || "";
  $("focus-task").addEventListener("input", () => { const v = $("focus-task").value; if (v.trim()) localStorage.setItem(DRAFT, v); else localStorage.removeItem(DRAFT); });

  // The focus agent (#311): who cuts up the task and writes the wrap-up, remembered between sessions
  const agentPicker = window.AgentPicker && $("focus-agent") ? window.AgentPicker({ app: "focus" }) : null;
  if (agentPicker) $("focus-agent").append(agentPicker.el);

  $("focus-setup").addEventListener("submit", async (e) => {
    e.preventDefault();
    const btn = $("focus-start");
    btn.disabled = true;
    btn.textContent = "Je découpe ta tâche…";
    $("focus-msg").textContent = "";
    const r = await post("/api/focus/start", { task: $("focus-task").value, minutes: Number($("focus-min").value), distractions: $("focus-distractions").value, agentId: agentPicker ? agentPicker.value : "" });
    btn.disabled = false;
    btn.textContent = "Démarrer le focus";
    if (r.error) { $("focus-msg").textContent = r.error; return; }
    $("focus-task").value = "";
    localStorage.removeItem(DRAFT);
    fitTask();
  });
  $("focus-stop").addEventListener("click", () => post("/api/focus/stop"));
  $("focus-again").addEventListener("click", () => start());

  window.onFocusState = (st) => {
    const wasActive = state.active;
    state = st || { active: false };
    if (state.active) past = "";
    render();
    // the wrap-up comes to the front, unless a meeting is being recorded
    if (wasActive && !state.active && state.endedAt && !(window.isMeetingRecording && window.isMeetingRecording())) window.showView("focus");
    if (!state.active && state.endedAt && !state.summaryPending) load();
  };

  load();
})();
