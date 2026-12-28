// The studios (#751): what Nemos may do, each with a switch in Settings > Créateurs et plugins, all on at first. The server
// (studios.rs) is what holds a studio back; here the page only stops showing what is off.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const LIST = [
    ["web", "Recherche web", "Chercher en ligne et lire des pages", '<circle cx="12" cy="12" r="10"/><path d="M12 2a14.500 14.500 0 0 0 0 20 14.500 14.500 0 0 0 0-20"/><path d="M2 12h20"/>'],
    ["navigateur", "Navigateur", "Un Chrome à part que Nemos pilote, visible à droite du Dialogue", '<rect width="20" height="16" x="2" y="4" rx="2"/><path d="M10 4v4"/><path d="M2 8h20"/><path d="M6 4v4"/>'],
    ["maquettes", "Maquettes", "Pages et écrans à voir et à essayer", '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/><path d="M9 21V9"/>'],
    ["documents", "Documents", "Word et Markdown", '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M16 13H8"/><path d="M16 17H8"/>'],
    ["tableurs", "Tableurs", "Excel, avec des formules", '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/><path d="M3 15h18"/><path d="M12 3v18"/>'],
    ["presentations", "Présentations", "Diapos PowerPoint", '<path d="M2 3h20"/><path d="M21 3v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V3"/><path d="m7 21 5-5 5 5"/>'],
    ["pc", "Contrôle de l'ordinateur", "Applis, fichiers, écran, clavier et terminal", '<rect width="20" height="14" x="2" y="3" rx="2"/><path d="M8 21h8"/><path d="M12 17v4"/>'],
  ];
  const MAKERS = ["maquettes", "documents", "tableurs", "presentations"];
  const ENGINES = [["google", "Google (par Gemini)"], ["duckduckgo", "DuckDuckGo"], ["brave", "Brave Search (clé BRAVE_API_KEY)"]];
  const host = document.getElementById("studios"), msg = document.getElementById("studios-msg");
  let state = {}, webOpen = false;

  async function api(url, body) {
    try {
      const r = await fetch(url, { method: body ? "PUT" : "GET", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(15000) });
      const d = await r.json();
      return r.ok || d.error ? d : { error: "Impossible d'enregistrer." };
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }
  // until the server has answered, nothing is hidden
  const on = (id) => state[id] !== false;

  function adopt(d) {
    const changed = JSON.stringify(d) !== JSON.stringify(state);
    state = d;
    render();
    if (changed) document.dispatchEvent(new CustomEvent("nemos:studios"));
  }
  async function load() {
    const d = await api("/api/studios");
    if (!d.error) adopt(d);
  }
  async function toggle(id, name) {
    const wanted = !on(id), d = await api("/api/studios", { id, on: wanted });
    if (d.error) { msg.className = "warn"; msg.textContent = d.error; return; }
    adopt(d);
    msg.className = "muted small";
    msg.textContent = T(name) + " : " + T(wanted ? "activé." : "désactivé. Tes fichiers et tes réglages sont gardés.");
    host.querySelector(`[role="switch"][data-studio="${id}"]`).focus();
  }

  async function engine(box) {
    const s = await api("/api/actions");
    if (s.error) return;
    const label = el("label", "wel-mode-label", "Moteur de recherche"), sel = el("select");
    sel.id = "studio-engine"; label.htmlFor = sel.id;
    for (const [v, name] of ENGINES) sel.append(new Option(T(name), v));
    sel.value = s.engine;
    const warn = el("p", "warn small", "Ajoute la ligne BRAVE_API_KEY=… dans MES_CLES.txt pour utiliser Brave Search.");
    const check = () => { warn.hidden = sel.value !== "brave" || s.hasBrave; };
    sel.addEventListener("change", async () => { const r = await api("/api/actions", { engine: sel.value }); if (r.error) { sel.value = s.engine; msg.className = "warn"; msg.textContent = r.error; } check(); });
    check();
    box.replaceChildren(label, sel, warn);
  }

  function render() {
    const rows = LIST.map(([id, name, about, paths]) => {
      const row = el("div", "ai-perm"), body = el("div", "ai-perm-body"), act = el("div", "ai-perm-act studio-act");
      row.insertAdjacentHTML("afterbegin", `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`);
      body.append(el("strong", "", name), el("p", "muted small", about));
      if (on(id) && ["web", "pc", "navigateur"].includes(id)) {
        const set = el("button", "btn-ghost small", "Régler"); set.type = "button";
        set.setAttribute("aria-label", T("Régler") + " : " + T(name));
        if (id !== "web") set.addEventListener("click", () => window.openSetup("", "pc"));
        else {
          const box = el("div", "wel-sound"); box.hidden = !webOpen;
          set.setAttribute("aria-expanded", String(webOpen));
          set.addEventListener("click", () => { webOpen = box.hidden; box.hidden = !webOpen; set.setAttribute("aria-expanded", String(webOpen)); });
          engine(box);
          body.append(box);
        }
        act.append(set);
      }
      const sw = el("button", "ai-switch"); sw.type = "button"; sw.dataset.studio = id;
      sw.setAttribute("role", "switch"); sw.setAttribute("aria-checked", String(on(id))); sw.setAttribute("aria-label", T(name));
      sw.addEventListener("click", () => toggle(id, name));
      act.append(sw);
      row.append(body, act);
      return row;
    });
    // the makers of files first, then what reaches out of Nemos (#785)
    const group = (title, makers) => [el("h4", "", title), ...rows.filter((_, i) => MAKERS.includes(LIST[i][0]) === makers)];
    host.replaceChildren(...group("Créateurs", true), ...group("Plugins", false));
  }

  // the one that makes this kind of file (studios.rs `of_kind`)
  const ofKind = (kind) => ({ html: "maquettes", xlsx: "tableurs", pptx: "presentations" })[kind] || "documents";
  window.Studios = { on, ofKind, load, files: () => MAKERS.some(on) };
  render();
  load();
})();
