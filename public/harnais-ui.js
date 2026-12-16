// The harnesses' common folder (#372, study #389): settings > "Dossier des harnais".
// Shows where each harness (Claude Code, OpenCode, Vibe, Antigravity) keeps its skills, agents and memory,
// the common folder to migrate them into, and one "Pointer" control per harness. Pointing a harness copies,
// verifies, archives and links — the server does the work, this page only asks and shows.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const post = (url, body) => fetch(url, { method: "POST", headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: JSON.stringify(body || {}) }).then((r) => r.json()).catch(() => ({}));

  let state = null;
  let loadFailed = false;

  // the label of one harness is inserted into a translated template ({h} keeps its place)
  const fmt = (s, vars) => T(s).replace(/\{(\w+)\}/g, (_, k) => (vars && vars[k] !== undefined ? vars[k] : "{" + k + "}"));
  const labelOf = (id) => { const h = state && state.harnesses.find((y) => y.id === id); return h ? h.label : id; };

  function row(h) {
    const div = document.createElement("div");
    div.className = "harnais-row";
    const head = document.createElement("div");
    head.className = "harnais-head";
    const name = document.createElement("strong");
    name.textContent = h.label;
    head.append(name);
    const tag = document.createElement("span");
    tag.className = "muted small";
    tag.textContent = h.redirected ? T("pointé vers le dossier Jarvis") : h.detected ? T("trouvé sur cet ordinateur") : T("introuvable sur cet ordinateur");
    head.append(tag);
    div.append(head);
    const where = document.createElement("p");
    where.className = "muted small harnais-path";
    where.textContent = h.redirected ? h.source + " → " + h.target : h.source;
    div.append(where);
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "pill-btn";
    btn.textContent = fmt("Pointer {h} vers le dossier Jarvis", { h: h.label });
    btn.disabled = h.redirected;
    btn.addEventListener("click", async () => {
      btn.disabled = true;
      msg(fmt("Harnais {h} : copie, vérification et lien en cours…", { h: h.label }));
      const r = await post("/api/harnais/redirect", { id: h.id });
      if (r.error) msg(fmt("Erreur : {e}", { e: r.error }));
      else msg(fmt("{h} pointé vers le dossier Jarvis. Ancien contenu archivé, rien n'a été supprimé.", { h: h.label }));
      await load();
    });
    div.append(btn);
    if (h.redirected) {
      btn.hidden = true;
      const back = document.createElement("button");
      back.type = "button";
      back.className = "pill-btn";
      back.textContent = T("Revenir en arrière");
      back.setAttribute("aria-label", T("Revenir en arrière") + " : " + h.label);
      back.addEventListener("click", async () => {
        if (!window.confirm(fmt("Remettre {h} à son emplacement d'origine ? Ce qui a été ajouté depuis est gardé. Ferme {h} avant de continuer.", { h: h.label }))) return;
        back.disabled = true;
        msg(fmt("{h} : copie et vérification en cours…", { h: h.label }));
        const r = await post("/api/harnais/restore", { id: h.id });
        if (r.ok) msg(fmt("{h} est revenu à son emplacement d'origine. Le dossier Jarvis est archivé, rien n'a été supprimé.", { h: h.label }));
        else msg(fmt("Erreur : {e}", { e: T(r.error || "Impossible de joindre le moteur de Jarvis.") }));
        await load();
      });
      div.append(back);
    }
    return div;
  }

  function msg(t) { $("harnais-msg").textContent = t || ""; }

  function render() {
    const list = $("harnais-list");
    list.innerHTML = "";
    $("harnais-migrate").disabled = !state;
    if (!state) return;
    if (!$("harnais-dir").value) $("harnais-dir").value = state.dir || state.effectiveDir || "";
    for (const h of state.harnesses) list.append(row(h));
  }

  // the server refuses a read without X-Jarvis (#440): a refusal is said, never shown as an empty state
  async function load() {
    let d;
    try {
      const r = await fetch("/api/harnais", { headers: { "X-Jarvis": "1" } });
      d = await r.json();
    } catch (_) { d = { error: T("Impossible de joindre le moteur de Jarvis.") }; }
    if (!d || d.error || !Array.isArray(d.harnesses)) {
      state = null;
      render();
      msg(fmt("Impossible de lire le dossier des harnais : {e}", { e: T((d && d.error) || "réponse inattendue") }));
      loadFailed = true;
      return;
    }
    state = d;
    render();
    if (loadFailed) msg("");   // clear only the read error, not a migration result
    loadFailed = false;
  }

  $("harnais-migrate").addEventListener("click", async () => {
    const dir = $("harnais-dir").value.trim();
    const btn = $("harnais-migrate");
    btn.disabled = true;
    msg(T("Migration : copie, vérification puis bascule de chaque harnais trouvé…"));
    const r = await post("/api/harnais/migrate", { dir });
    btn.disabled = false;
    if (r.error) return msg(fmt("Erreur : {e}", { e: r.error }));
    const done = Object.entries(r.results || {}).map(([id, x]) => {
      const h = labelOf(id);
      if (x.error) return fmt("{h} : erreur ({e})", { h, e: x.error });
      if (x.already || x.absent) return fmt("{h} : rien à faire", { h });
      return fmt("{h} : migré ({n} fichiers)", { h, n: x.files !== undefined ? x.files : 0 });
    });
    msg(done.length ? done.join(" · ") : T("Dossier enregistré."));
    await load();
  });

  // refresh when the settings open on this section
  const nav = document.querySelector('#set-nav button[data-sec="harnais"]');
  if (nav) nav.addEventListener("click", load);
  load();
})();
