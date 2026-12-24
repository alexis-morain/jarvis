// The harnesses' common folder (#372, study #389): settings > "Dossier des harnais".
// Shows where each harness (Claude Code, OpenCode, Vibe, Antigravity) keeps its skills, agents and memory,
// the common folder to migrate them into, and one "Pointer" control per harness. Pointing a harness copies,
// verifies, archives and links — the server does the work, this page only asks and shows.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const post = (url, body) => fetch(url, { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify(body || {}) }).then((r) => r.json()).catch(() => ({}));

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
    tag.textContent = h.redirected ? T("partagé avec Nemos") : h.detected ? T("trouvé sur cet ordinateur") : T("introuvable sur cet ordinateur");
    head.append(tag);
    div.append(head);
    const where = document.createElement("p");
    where.className = "muted small harnais-path";
    where.textContent = h.redirected ? h.source + " → " + h.target : h.source;
    div.append(where);
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "pill-btn";
    btn.textContent = fmt("Partager {h} avec Nemos", { h: h.label });
    btn.disabled = h.redirected;
    btn.addEventListener("click", async () => {
      btn.disabled = true;
      msg(fmt("{h} : copie, vérification et lien en cours…", { h: h.label }));
      const r = await post("/api/harnais/redirect", { id: h.id });
      if (r.error) msg(fmt("Erreur : {e}", { e: r.error }));
      else msg(fmt("{h} est partagé avec Nemos. Ancien contenu archivé, rien n'a été supprimé.", { h: h.label }));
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
        if (r.ok) msg(fmt("{h} est revenu à son emplacement d'origine. Le dossier Nemos est archivé, rien n'a été supprimé.", { h: h.label }));
        else msg(fmt("Erreur : {e}", { e: T(r.error || "Impossible de joindre le moteur de Nemos.") }));
        await load();
      });
      div.append(back);
    }
    return div;
  }

  function msg(t) { $("harnais-msg").textContent = t || ""; }

  // what happened to each tool, in one line
  function summary(r) {
    const done = Object.entries(r.results || {}).map(([id, x]) => {
      const h = labelOf(id);
      if (x.error) return fmt("{h} : erreur ({e})", { h, e: T(x.error) });
      if (x.already || x.absent) return fmt("{h} : rien à faire", { h });
      if (x.archive !== undefined && x.files === undefined) return fmt("{h} : utilise maintenant ce dossier", { h });
      return fmt("{h} : migré ({n} fichiers)", { h, n: x.files !== undefined ? x.files : 0 });
    });
    return done.length ? done.join(" · ") : T("Dossier enregistré.");
  }
  async function pick(input) {
    const r = await post("/api/notes-folder/pick", { title: T("Dossier commun des outils d'IA"), start: input.value.trim() });
    if (r.dir) input.value = r.dir;
  }
  // both change the settings of the tools: asked first, with the names
  const sure = () => window.confirm(T("Ce choix modifie les réglages de tes outils (Claude Code, OpenCode, Vibe, Antigravity). Leur dossier actuel est archivé, jamais supprimé. Ferme-les avant de continuer."));

  function render() {
    const list = $("harnais-list");
    list.innerHTML = "";
    for (const id of ["harnais-migrate", "harnais-adopt", "harnais-read"]) $(id).disabled = !state;
    if (!state) return;
    if (!$("harnais-dir").value) $("harnais-dir").value = state.dir || state.effectiveDir || "";
    $("harnais-read").checked = !!state.readSkills;
    for (const h of state.harnesses) list.append(row(h));
  }

  // the server refuses a read without X-Nemos (#440): a refusal is said, never shown as an empty state
  async function load() {
    let d;
    try {
      const r = await fetch("/api/harnais", { headers: { "X-Nemos": "1" } });
      d = await r.json();
    } catch (_) { d = { error: T("Impossible de joindre le moteur de Nemos.") }; }
    if (!d || d.error || !Array.isArray(d.harnesses)) {
      state = null;
      render();
      msg(fmt("Impossible de lire le dossier des outils de code : {e}", { e: T((d && d.error) || "réponse inattendue") }));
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
    msg(T("Migration : copie, vérification puis bascule de chaque outil trouvé…"));
    const r = await post("/api/harnais/migrate", { dir });
    btn.disabled = false;
    if (r.error) return msg(fmt("Erreur : {e}", { e: r.error }));
    msg(summary(r));
    await load();
  });
  $("harnais-pick").addEventListener("click", () => pick($("harnais-dir")));
  $("harnais-adopt").addEventListener("click", async () => {
    if (!sure()) return;
    const btn = $("harnais-adopt");
    btn.disabled = true;
    const r = await post("/api/harnais/adopt", { dir: $("harnais-dir").value.trim() });
    btn.disabled = false;
    if (r.error || !r.ok) return msg(fmt("Erreur : {e}", { e: T(r.error || "Impossible de joindre le moteur de Nemos.") }));
    msg(summary(r));
    await load();
  });
  $("harnais-read").addEventListener("change", async () => {
    const r = await post("/api/harnais/read", { on: $("harnais-read").checked });
    if (!r.ok) msg(T("Impossible de joindre le moteur de Nemos."));
    await load();
  });

  // ---- first launch (welcome.js, #731): every AI tool of this computer, then one of three choices ----
  const CHOICES = [
    ["read", "Lire leurs skills, sans rien modifier", "Nemos s'en sert là où ils sont. Rien n'est copié, et les réglages de ces outils ne changent pas."],
    ["gather", "Tout réunir dans un dossier", "Nemos copie le dossier de Claude Code, OpenCode, Vibe et Antigravity dans un dossier commun, vérifie la copie, puis règle chaque outil pour qu'il l'utilise."],
    ["adopt", "J'ai déjà un dossier commun", "Montre-le à Nemos : il lit ses skills, et les outils trouvés dedans sont réglés pour l'utiliser. Rien n'est copié."],
  ];
  window.HarnaisStep = (box, onChange) => {
    const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
    const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
    const tools = el("ul", "tools-list wel-tools");
    const group = el("div", "pc-modes");
    group.setAttribute("role", "radiogroup");
    group.setAttribute("aria-label", T("Que faire de leurs skills ?"));
    const radios = {};
    for (const [id, name, about] of CHOICES) {
      const label = el("label", "check-row");
      const r = radios[id] = el("input");
      r.type = "radio"; r.name = "wel-harnais"; r.value = id;
      const info = el("div");
      info.append(el("strong", "", name), el("div", "muted small", about));
      label.append(r, info);
      group.append(label);
      r.addEventListener("change", () => choose(id));
    }
    const folder = el("div", "wel-folder");
    const line = el("div", "row field-row");
    const input = el("input");
    input.type = "text"; input.spellcheck = false;
    input.setAttribute("aria-label", T("Dossier commun des outils d'IA"));
    const browse = el("button", "pill-btn", "Choisir…"), go = el("button", "pill-btn primary");
    browse.type = go.type = "button";
    line.append(input, browse);
    folder.append(line, go);
    const said = own("p", "small");
    said.setAttribute("role", "status");
    box.replaceChildren(tools, group, folder, said);
    const say = (text, bad) => { said.className = (bad ? "warn" : "ok-msg") + " small"; said.textContent = text || ""; };

    let chosen = "";
    const isReady = () => !!state && (chosen === "read" ? state.readSkills : state.harnesses.some((h) => h.redirected) || (chosen === "adopt" && !!state.dir));
    function draw() {
      tools.replaceChildren();
      for (const h of (state && state.tools) || []) {
        const li = el("li", "tool-item"), info = el("div", "hi-info");
        info.append(own("strong", "", h.label), own("div", "muted small", h.dir));
        info.lastChild.title = h.dir;
        li.append(info, own("span", "tag-chip small", fmt("Skills : {n}", { n: h.skills })));
        tools.append(li);
      }
      // the four tools Nemos can point at a folder; with none of them there is nothing to gather
      radios.gather.closest("label").hidden = !state || !state.harnesses.some((h) => h.detected);
      if (chosen) radios[chosen].checked = true;
      folder.hidden = chosen !== "gather" && chosen !== "adopt";
      go.textContent = T(chosen === "adopt" ? "Utiliser ce dossier" : "Réunir dans ce dossier");
      onChange(isReady());
    }
    async function reading() {
      const r = await post("/api/harnais/read", { on: true });
      if (!r.ok) say(T("Impossible de joindre le moteur de Nemos."), true);
      await load();
      return !!r.ok;
    }
    async function choose(id) {
      chosen = id;
      say("");
      if (id === "gather" && !input.value) input.value = (state && (state.dir || state.effectiveDir)) || "";
      if (id === "adopt" && state && input.value === state.effectiveDir && !state.dir) input.value = "";
      draw();
      if (id === "read" && await reading()) say(T("✓ Nemos lit leurs skills. Rien n'a été modifié."));
      draw();
    }
    browse.addEventListener("click", () => pick(input));
    go.addEventListener("click", async () => {
      const dir = input.value.trim();
      if (!dir) { say(T("Choisis un dossier."), true); return; }
      if (!sure()) return;
      go.disabled = true;
      say(T("Copie, vérification et réglage des outils en cours…"));
      const r = await post(chosen === "adopt" ? "/api/harnais/adopt" : "/api/harnais/migrate", { dir });
      if (r.ok) await reading(); else await load();
      go.disabled = false;
      if (r.ok) say(summary(r), Object.values(r.results || {}).some((x) => x.error));
      else say(T(r.error || "Impossible de joindre le moteur de Nemos."), true);
      draw();
    });
    load().then(() => {
      if (state) chosen = state.harnesses.some((h) => h.redirected) ? "gather" : state.readSkills ? "read" : "";
      if (chosen === "gather") input.value = state.dir || state.effectiveDir;
      draw();
    });
    return { refresh: draw };
  };

  window.loadHarnais = load;   // read again when the Code app's settings open (app-settings.js)
  load();
})();
