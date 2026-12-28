// Settings > Profil et mémoire: what Nemos remembers (memory.js, #216), by category, with what is archived and why,
// and the actions on each memory: category, agent, pin, archive, put back, delete (#495, #499).
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);   // #memory-list is skipped by i18n.js: interface words are translated here
  const BLOCKED = {
    injection: "Ignoré : ressemble à une consigne pour l'IA",
    link: "Ignoré : adresse web suspecte",
    invisible: "Ignoré : caractères invisibles",
  };
  const WHY = { forgotten: "Oublié à ta demande", replaced: "Remplacé par un souvenir plus récent", full: "Archivé pour faire de la place", ended: "Date de fin passée",
    cleanup: "Archivé pendant le ménage", agent: "Son agent a été supprimé", hand: "Archivé par toi" };
  const date = (iso) => new Date(iso + "T12:00:00").toLocaleDateString(window.LOCALE || "fr-FR", { dateStyle: "medium" });
  const request = async (method, url, body) => {
    try { return await (await fetch(url, { method, headers: { "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined })).json(); } catch (_) { return null; }
  };
  let agents = [], only = "*";   // only: the agent shown ("*" = everything, "" = common memories)

  function gauge(info) {
    if (!info) return;
    const g = $("memory-gauge");
    g.textContent = `Mémoire remplie à ${info.percent} % (${info.used} sur ${info.budget} caractères)`;
    g.classList.toggle("full", info.percent >= 90);
    $("memory-budget").value = String(info.budget);
  }
  const ERRORS = {
    full: "Mémoire pleine : oublie un souvenir avant d'en remettre un.",
    agent: "L'agent de ce souvenir n'existe plus : choisis-en un autre, puis remets-le.",
    disk: "Impossible d'enregistrer.",
  };
  async function act(method, id, body, tail = "") {
    const v = await request(method, "/api/memories/" + encodeURIComponent(id) + tail, body);
    if (!v || !v.items) return reload();
    render(v);
    if (ERRORS[v.error]) { $("memory-msg").textContent = ERRORS[v.error]; $("memory-msg").hidden = false; }
  }
  function option(text, value) { return new Option(text, value); }
  function btn(text, title, onClick, cls = "memory-restore") {
    const b = document.createElement("button");
    b.type = "button"; b.className = cls; b.textContent = text; b.title = title; b.setAttribute("aria-label", title);
    b.addEventListener("click", onClick);
    return b;
  }

  function row(m) {
    const li = document.createElement("li");
    if (m.blocked) li.className = "blocked"; else if (m.archived) li.className = "archived";
    const span = document.createElement("span");
    span.textContent = (m.pin ? "📌 " : "") + m.text;
    const notes = [m.blocked ? BLOCKED[m.blocked] || BLOCKED.injection : m.archived ? WHY[m.why] || "Archivé" : ""].filter(Boolean).map(T);
    if (m.until && !m.archived) notes.push(T("Jusqu'au") + " " + date(m.until));
    if (notes.length) {
      const t = document.createElement("small");
      t.className = "memory-tag";
      t.textContent = notes.join(" · ");
      span.append(t);
    }
    const tools = document.createElement("div");
    tools.className = "memory-tools";
    const cat = document.createElement("select");
    cat.title = T("Catégorie"); cat.setAttribute("aria-label", T("Catégorie"));
    for (const [k, name] of Object.entries(window.MEMORY_CATS)) cat.add(option(T(name), k));
    cat.value = m.cat;
    cat.addEventListener("change", () => act("PUT", m.id, { cat: cat.value }));
    tools.append(cat);
    if (agents.length > 1 || m.agent) {
      const who = document.createElement("select");
      who.title = T("Agent qui s'en sert"); who.setAttribute("aria-label", T("Agent qui s'en sert"));
      who.add(option(T("Tous les agents"), ""));
      for (const a of agents) who.add(option(a.name, a.id));
      if (m.agent && !agents.some((a) => a.id === m.agent)) { const gone = option(T("Agent supprimé"), m.agent); gone.disabled = true; who.add(gone); }
      who.value = m.agent;
      who.addEventListener("change", () => act("PUT", m.id, { agent: who.value }));
      tools.append(who);
    }
    if (!m.blocked) {
      if (m.archived) tools.append(btn(T("Remettre"), T("Remettre ce souvenir dans ce que Nemos utilise"), () => act("POST", m.id, null, "/restore")));
      else {
        const pin = btn(T(m.pin ? "Détacher" : "Épingler"), T("Un souvenir épinglé n'est jamais archivé pour faire de la place"), () => act("PUT", m.id, { pin: !m.pin }));
        pin.setAttribute("aria-pressed", String(m.pin));
        tools.append(pin, btn(T("Archiver"), T("Garder ce souvenir ici sans que Nemos s'en serve"), () => act("PUT", m.id, { archived: true })));
      }
    }
    tools.append(btn("✕", T("Supprimer définitivement ce souvenir"), () => act("DELETE", m.id), "memory-del"));
    li.append(span, tools);
    return li;
  }

  function filter(list) {
    const box = $("memory-agent");
    const used = list.some((m) => m.agent);
    $("memory-agent-row").hidden = !used;
    if (!used) only = "*";
    box.innerHTML = "";
    box.add(option(T("Tous les souvenirs"), "*"));
    box.add(option(T("Souvenirs communs"), ""));
    for (const a of agents) if (list.some((m) => m.agent === a.id)) box.add(option(a.name, a.id));
    box.value = only;
    if (box.selectedIndex < 0) { only = "*"; box.value = "*"; }
  }

  function render(v) {
    const list = v.items || [];
    agents = v.agents || [];
    gauge(v.info);
    filter(list);
    $("memory-msg").hidden = true;
    $("memory-clear").hidden = !list.length;
    const ul = $("memory-list"), top = ul.scrollTop;
    ul.innerHTML = "";
    if (!list.length) {
      const li = document.createElement("li");
      li.className = "empty";
      li.textContent = T("Rien pour l'instant.");
      ul.append(li);
      return;
    }
    const shown = list.filter((m) => only === "*" || m.agent === only).reverse();   // most recent first
    const group = (name, items) => {
      if (!items.length) return;
      const h = document.createElement("li");
      h.className = "memory-cat";
      h.textContent = T(name) + " (" + items.length + ")";
      ul.append(h, ...items.map(row));
    };
    for (const [k, name] of Object.entries(window.MEMORY_CATS)) {
      const items = shown.filter((m) => !m.archived && m.cat === k);
      group(name, [...items.filter((m) => m.pin), ...items.filter((m) => !m.pin)]);
    }
    group("Archives", shown.filter((m) => m.archived));
    ul.scrollTop = top;
  }
  async function reload() {
    const v = await request("GET", "/api/memories");
    if (v && v.items) render(v);
  }
  window.reloadMemories = reload;

  $("memory-agent").addEventListener("change", () => { only = $("memory-agent").value; reload(); });
  $("memory-budget").addEventListener("change", async () => {
    await request("PUT", "/api/settings", { memoryBudget: Number($("memory-budget").value) });
    reload();
  });
  $("memory-clear").addEventListener("click", async () => {
    if (!confirm(T("Effacer tout ce que Nemos a retenu ?"))) return;
    await request("DELETE", "/api/memories");
    reload();
  });
})();
