// What Jarvis learns (#219, #221) in the main window: the end-of-session review, the monthly clean-up of the memory (#498), and Settings > Profil et mémoire
// (the learning boxes and the savoir-faire list). The cards and notices: learn-card.js. Server side: learning.js and skills-store.js.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const api = async (method, url, body) => {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Jarvis ne répond pas. Réessaie dans un instant." }; }
  };
  const post = (url, body) => api("POST", url, body);

  // Opens Settings > Profil et mémoire on the memory, or on one savoir-faire.
  window.showLearned = function show(skillId) {
    if (window.openSetup) window.openSetup("", "profil");
    setTimeout(() => {
      if (skillId) { const s = skills.find((x) => x.id === skillId); if (s) edit(s); else $("skill-list").scrollIntoView({ block: "center" }); }
      else $("memory-list").scrollIntoView({ block: "center" });
    }, 150);
  };

  // ---- end of session: a new session, or 30 minutes without an exchange ----
  const IDLE_MS = 30 * 60000;
  let idleTimer = null, idleSession = "";
  async function review(sessionId) {
    if (!sessionId) return;
    const r = await post("/api/learning/review", { sessionId });
    window.showLearning(r);
    // once a month, the server decides (#498): nothing is changed without a click on a card
    window.showLearning(await post("/api/learning/cleanup", {}));
  }
  // the page saves the session 300 ms after a change: wait a little before the server reads it
  window.reviewSession = (sessionId) => { clearTimeout(idleTimer); setTimeout(() => review(sessionId), 1500); };
  window.onLearning = (reply, sessionId) => {
    window.showLearning(reply);
    if (sessionId) {
      idleSession = sessionId;
      clearTimeout(idleTimer);
      idleTimer = setTimeout(() => review(idleSession), IDLE_MS);
    }
  };

  // ---- Settings: the boxes ----
  window.loadLearning = (s) => {
    $("learn-ask").checked = s.learnAsk !== false;
    $("learn-review").checked = s.learnReview === true;
    $("learn-cleanup").checked = s.learnCleanup !== false;
    loadSkills();
  };
  for (const id of ["learn-ask", "learn-review", "learn-cleanup"]) {
    $(id).addEventListener("change", () => api("PUT", "/api/settings", { learnAsk: $("learn-ask").checked, learnReview: $("learn-review").checked, learnCleanup: $("learn-cleanup").checked }));
  }

  // ---- Settings: the savoir-faire list ----
  let skills = [], editing = null;   // editing: id being edited, "" for a new one
  async function loadSkills() {
    const r = await api("GET", "/api/skills");
    skills = r.items || [];
    render();
  }
  function reloadAll() {
    loadSkills();
    if (!$("setup").hidden && window.reloadMemories) window.reloadMemories();
  }
  window.onLearnChange = reloadAll;
  function render() {
    const ul = $("skill-list");
    ul.innerHTML = "";
    if (!skills.length) {
      const li = document.createElement("li");
      li.className = "empty";
      li.textContent = T("Aucun savoir-faire pour l'instant.");
      ul.appendChild(li);
      return;
    }
    for (const s of skills) {
      const li = document.createElement("li");
      if (s.blocked) li.className = "blocked";
      const span = document.createElement("span");
      const name = document.createElement("strong");
      name.textContent = s.name;
      span.appendChild(name);
      if (s.description) span.append(" : " + s.description);
      if (s.blocked) {
        const t = document.createElement("small");
        t.className = "memory-tag";
        t.textContent = T("Ignoré : ressemble à une consigne pour l'IA");   // #skill-list is the user's content: translated here
        span.appendChild(t);
      }
      const ed = document.createElement("button");
      ed.className = "memory-restore";
      ed.textContent = T("Modifier");
      ed.addEventListener("click", async () => { const full = await api("GET", "/api/skills/" + encodeURIComponent(s.id)); if (!full.error) edit(full); });
      const del = document.createElement("button");
      del.textContent = "✕";
      del.title = T("Supprimer ce savoir-faire");
      del.setAttribute("aria-label", T("Supprimer ce savoir-faire"));
      del.addEventListener("click", async () => {
        if (!confirm(T("Supprimer ce savoir-faire ?"))) return;
        const r = await api("DELETE", "/api/skills/" + encodeURIComponent(s.id));
        skills = r.items || [];
        if (editing === s.id) closeForm();
        render();
      });
      li.append(span, ed);
      if (s.previous) {
        // the steps before their last change, whoever made it (#513); the current ones are kept, so this goes back and forth
        const back = document.createElement("button");
        back.className = "memory-restore";
        back.textContent = T("Version précédente");
        back.addEventListener("click", async () => {
          if (!confirm(T("Revenir à la version précédente ? La version actuelle est gardée : tu pourras y revenir de la même façon."))) return;
          const r = await api("POST", "/api/skills/" + encodeURIComponent(s.id) + "/restore", {});
          if (r.items) { skills = r.items; if (editing === s.id) closeForm(); render(); }
        });
        li.append(back);
      }
      li.append(del);
      ul.appendChild(li);
    }
  }
  async function edit(s) {
    if (s && s.id && s.body === undefined) { const full = await api("GET", "/api/skills/" + encodeURIComponent(s.id)); if (!full.error) s = full; }
    editing = s ? s.id : "";
    $("skill-name").value = s ? s.name : "";
    $("skill-desc").value = s ? s.description || "" : "";
    $("skill-body").value = s ? s.body || "" : "";
    $("skill-msg").textContent = "";
    $("skill-form").hidden = false;
    $("skill-add").hidden = true;
    $("skill-form").scrollIntoView({ block: "center" });
    $("skill-name").focus();
  }
  function closeForm() {
    editing = null;
    $("skill-form").hidden = true;
    $("skill-add").hidden = false;
  }
  $("skill-add").addEventListener("click", () => edit(null));
  $("skill-cancel").addEventListener("click", closeForm);
  $("skill-save").addEventListener("click", async () => {
    const body = { name: $("skill-name").value, description: $("skill-desc").value, body: $("skill-body").value };
    const r = editing ? await api("PUT", "/api/skills/" + encodeURIComponent(editing), body) : await api("POST", "/api/skills", body);
    if (r.error) { $("skill-msg").className = "small memory-msg"; $("skill-msg").textContent = T(r.error); return; }
    skills = r.items || [];
    closeForm();
    render();
  });
})();
