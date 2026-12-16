(() => {
  const $ = (id) => document.getElementById(id);
  let state = { active: false };
  let tick = null;
  let dismissed = localStorage.getItem("jarvis.focusDismissed") || "";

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
      $("focus-summary").textContent = s.summaryPending ? "Jarvis prépare ton bilan…" : s.summary;
      $("focus-summary").classList.toggle("pending", !!s.summaryPending);
    }
  }

  function renderHistory(list) {
    const ul = $("focus-history");
    ul.innerHTML = "";
    $("focus-hist-title").hidden = !list.length;
    for (const h of list) {
      const li = document.createElement("li");
      const top = document.createElement("div");
      top.className = "fh-top";
      const t = document.createElement("b"); t.textContent = h.task;
      const when = document.createElement("span");
      when.textContent = new Date(h.startedAt).toLocaleDateString(LOCALE, { weekday: "short", day: "numeric", month: "short" }) + " · " + dur(h.realMinutes);
      top.append(t, when);
      const meta = document.createElement("div");
      meta.className = "fh-meta";
      const n = (h.steps || []).filter((x) => x.done).length;
      meta.textContent = `${n}/${(h.steps || []).length} étapes · ${plural(h.distractions, "décrochage")}`;
      li.append(top, meta);
      if (h.summary) {
        const det = document.createElement("details");
        const sm = document.createElement("summary"); sm.textContent = "Bilan";
        const p = document.createElement("p"); p.textContent = h.summary;
        const del = document.createElement("button");
        del.type = "button"; del.className = "fh-del"; del.textContent = "Supprimer cette session";
        del.addEventListener("click", async () => { await fetch("/api/focus/history/" + encodeURIComponent(h.id), { method: "DELETE" }).catch(() => {}); load(); });
        det.append(sm, p, del);
        li.append(det);
      }
      ul.append(li);
    }
  }

  async function post(url, body) {
    try {
      const r = await (await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body || {}) })).json();
      if (r.state) { state = r.state; render(); }
      return r;
    } catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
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
      renderHistory(d.history || []);
      render();
    } catch (_) {}
  }

  window.openFocus = () => { $("focus").hidden = false; $("focus-msg").textContent = ""; load(); if (!state.active) setTimeout(() => $("focus-task").focus(), 50); };
  // "Jarvis, 25 minutes sur le rapport" (#247): fills the form; starts when a task was said and no focus runs.
  window.prefillFocus = ({ minutes = 0, task = "" } = {}) => {
    if (state.active) return;
    if (minutes) {
      $("focus-min").value = minutes; touchedMin = true;
      for (const x of $("focus-durations").querySelectorAll("[data-min]")) x.classList.toggle("on", x.dataset.min === String(minutes));
    }
    if (task) { $("focus-task").value = task; $("focus-setup").requestSubmit(); }
  };
  $("focus-btn").addEventListener("click", window.openFocus);
  $("focus-x").addEventListener("click", () => { $("focus").hidden = true; });
  $("focus").addEventListener("click", (e) => { if (e.target.id === "focus") $("focus").hidden = true; });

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
  const DRAFT = "jarvis.focusDraft";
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
  $("focus-again").addEventListener("click", () => { dismissed = state.id || ""; localStorage.setItem("jarvis.focusDismissed", dismissed); render(); $("focus-task").focus(); });

  window.onFocusState = (st) => {
    const wasActive = state.active;
    state = st || { active: false };
    render();
    if (wasActive && !state.active && state.endedAt) $("focus").hidden = false;
    if (!state.active && state.endedAt && !state.summaryPending) load();
  };

  load().then(() => {
    if (!state.active && state.endedAt && Date.now() - state.endedAt < 10 * 60000 && state.id !== dismissed) $("focus").hidden = false;
  });
})();
