// App Code, the right bar of a session (#567): the instructions the harness follows, its memory, its connectors and
// the files made since the session started. code.js says which session is shown; the server computes every list, and
// only ids go back to it. Instructions and memory can be edited: the server refuses a file changed since its read. Read again when the bar opens, when a turn ends and on the button: nothing is watched.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // names and file contents stay as they are

  const side = { session: "", state: "", open: false, seq: 0, urls: [], back: null };
  // what is typed and not saved outlives the bar, another session or a turn that ends: reopening the item brings it back
  const drafts = new Map();
  const ACTIONS = ["open", "edit", "save", "cancel", "delete"];
  const SCOPE = { user: "utilisateur", project: "projet", local: "local" };
  // a preview runs no script and loads nothing: the sandbox stops the scripts, this stops the requests
  const LOCKED = "<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:\">";

  const call = (url, body) => fetch(url, body
    ? { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify(body) }
    : { headers: { "X-Nemos": "1" } });
  async function read(url, body) {
    try {
      const r = await call(url, body), d = await r.json();
      return r.ok ? d : { failed: T(d.error || "Impossible de joindre le moteur de Nemos.") };
    } catch (_) { return { failed: T("Impossible de joindre le moteur de Nemos.") }; }
  }
  const at = (path, more) => path + "?session=" + encodeURIComponent(side.session) + (more || "");
  function say(text, error) {
    const p = $("code-side-state");
    p.hidden = !text; p.textContent = text || "";
    p.classList.toggle("code-load-error", !!error);
  }
  function forget() {
    for (const u of side.urls) URL.revokeObjectURL(u);
    side.urls = [];
  }
  async function blobUrl(id) {
    const r = await call(at("/api/code/side/file", "&id=" + id));
    if (!r.ok) throw new Error("preview");
    const url = URL.createObjectURL(await r.blob());
    side.urls.push(url);
    return url;
  }

  // ---- the list ----
  function section(name, data, empty, draw) {
    const box = $("code-side-" + name);
    box.innerHTML = "";
    if (!data.available) { box.append(el("p", "muted small", T("Non disponible pour cet outil de code"))); return; }
    if (data.note) box.append(el("p", "muted small", T(data.note)));
    else if (!data.items.length) box.append(el("p", "muted small", T(empty)));
    for (const it of data.items) box.append(draw(it));
  }
  function row(title, sub, time, onClick) {
    const b = el(onClick ? "button" : "div", "code-gh-item code-side-item");
    if (onClick) { b.type = "button"; b.addEventListener("click", () => onClick(b)); }
    const top = el("span", "code-gh-top");
    top.append(own("strong", "", title));
    if (time) top.append(own("time", "", new Date(time).toLocaleString(document.documentElement.lang || undefined, { dateStyle: "short", timeStyle: "short" })));
    b.append(top);
    if (sub) b.append(sub);
    return b;
  }
  const doc = (kind) => (it) => row(it.title, it.excerpt ? own("span", "code-gh-sub", it.excerpt) : null, it.at, (b) => showText(kind, it, b));
  function connector(it) {
    const sub = el("span", "code-gh-sub");
    sub.append(own("span", "", it.type + " · "), el("span", "", SCOPE[it.scope] || it.scope), own("span", "", " · "), el("span", "", it.disabled ? "désactivé" : "configuré"));
    return row(it.name, sub);
  }
  function file(it) {
    const sub = el("span", "code-gh-sub", it.size < 1024 ? it.size + " o" : Math.round(it.size / 1024) + " Ko");
    const act = (b) => {
      if (it.kind !== "file") return showPreview(it, b);
      openFile(it);
    };
    const b = row(it.title, sub, it.at, act);
    if (!it.openable) b.append(el("span", "code-gh-sub", "Montrer dans le dossier"));
    if (it.kind === "image") {
      const img = el("img", "code-side-thumb");
      img.alt = "";
      b.prepend(img);
      blobUrl(it.id).then((u) => { img.src = u; }).catch(() => img.remove());
    }
    return b;
  }

  async function load() {
    if (!side.open || !side.session) return;
    const seq = ++side.seq;
    say(T("Chargement…"));
    const d = await read(at("/api/code/side"));
    if (seq !== side.seq) return;
    if (d.failed || !d.files) { say(d.failed || T("Impossible de joindre le moteur de Nemos."), true); return; }
    say("");
    forget();
    section("instructions", d.instructions, "Aucun fichier d'instructions.", doc("instructions"));
    section("memory", d.memory, "Aucune mémoire pour ce projet.", doc("memory"));
    section("connectors", d.connectors, "Aucun connecteur configuré.", connector);
    if (d.connectors.available) {
      for (const f of d.connectors.unreadable || []) $("code-side-connectors").append(el("p", "small code-load-error", "Fichier illisible : " + f));
      $("code-side-connectors").append(el("p", "muted small", "Lus dans les fichiers de configuration : Nemos ne sait pas s'ils sont connectés. Ceux des extensions et de ton compte ne sont pas listés."));
    }
    section("files", d.files, "Aucun fichier créé depuis le début de la session.", file);
    if (d.files.truncated) $("code-side-files").append(el("p", "muted small", "Liste incomplète : trop de fichiers."));
  }

  // ---- one item ----
  function detail(title, from) {
    side.back = from;
    $("code-side-list").hidden = true;
    $("code-side-detail").hidden = false;
    $("code-side-name").textContent = title;
    $("code-side-body").innerHTML = "";
    actions();
    say("");
    $("code-side-back").focus();
  }
  function list(focus) {
    $("code-side-detail").hidden = true;
    $("code-side-list").hidden = false;
    $("code-side-body").innerHTML = "";
    if (focus) (side.back && side.back.isConnected ? side.back : $("code-side-close")).focus();
    side.back = null;
  }
  // the buttons of the item shown, each with what it does
  function actions(shown) {
    for (const name of ACTIONS) {
      const b = $("code-side-" + name), act = shown && shown[name];
      b.hidden = !act;
      b.disabled = false;
      b.onclick = act || null;
    }
  }
  async function showText(kind, it, from) {
    detail(it.title, from);
    const session = side.session, key = session + "/" + kind + "/" + it.id;
    const d = await read(at("/api/code/side/text", "&kind=" + kind + "&id=" + it.id));
    if (side.session !== session || $("code-side-detail").hidden || $("code-side-name").textContent !== it.title) return;
    const body = $("code-side-body");
    body.innerHTML = "";
    if (d.failed) { body.append(el("p", "small code-load-error", d.failed)); return; }
    const view = () => {
      body.innerHTML = "";
      body.append(own("pre", "code-side-text", d.text));
      actions({ edit: d.editable && (() => write({ text: d.text, version: d.version })), delete: d.deletable && remove });
    };
    // the version stays the one the draft was started from: a file changed since is refused
    function write(draft) {
      drafts.set(key, draft);
      body.innerHTML = "";
      const area = el("textarea", "code-side-edit");
      area.value = draft.text;
      area.setAttribute("aria-label", it.title);
      area.spellcheck = false;
      area.addEventListener("input", () => { draft.text = area.value; });
      body.append(area);
      actions({ save: () => save(draft), cancel: () => { drafts.delete(key); say(""); view(); $("code-side-back").focus(); } });
      area.focus();
    }
    async function save(draft) {
      $("code-side-save").disabled = true;
      const r = await read("/api/code/side/save", { id: session, kind, item: it.id, text: draft.text, version: draft.version });
      if (r.failed) { $("code-side-save").disabled = false; say(r.failed, true); return; }
      drafts.delete(key);
      if (side.session !== session) return;
      await load();
      // the list was drawn again: the focus goes back to the close button, not to a row that is gone
      showText(kind, it, null);
    }
    async function remove() {
      if (!window.confirm(T("Supprimer cette entrée de la mémoire ? Une copie reste dans les données de Nemos."))) return;
      const r = await read("/api/code/side/delete", { id: session, item: it.id, version: d.version });
      if (r.failed) { say(r.failed, true); return; }
      drafts.delete(key);
      if (side.session !== session) return;
      list(false);
      $("code-side-close").focus();   // its row is about to go
      load();
    }
    if (drafts.has(key)) write(drafts.get(key));
    else view();
  }
  async function showPreview(it, from) {
    detail(it.title, from);
    actions({ open: () => openFile(it) });
    $("code-side-open").textContent = T(it.kind === "html" ? "Ouvrir dans le navigateur" : "Ouvrir");
    const body = $("code-side-body");
    try {
      if (it.kind === "image") {
        const img = el("img", "code-side-image");
        img.alt = it.title;
        img.src = await blobUrl(it.id);
        body.append(img);
      } else {
        const r = await call(at("/api/code/side/file", "&id=" + it.id));
        if (!r.ok) throw new Error("preview");
        const frame = el("iframe", "code-side-frame");
        frame.setAttribute("sandbox", "");   // before the content: nothing runs, not even for a moment
        frame.title = it.title;
        frame.srcdoc = LOCKED + (await r.text());
        body.append(el("p", "muted small", "Aperçu sans script ni contenu extérieur."), frame);
      }
    } catch (_) { body.append(el("p", "small code-load-error", "Impossible d'afficher cet aperçu (fichier trop gros ?).")); }
  }
  async function openFile(it) {
    say("");
    const d = await read("/api/code/side/open", { id: side.session, item: it.id });
    if (d.failed) say(d.failed, true);
  }

  // ---- the bar ----
  function set(open) {
    const p = $("code-side");
    side.open = !!open && !!side.session;
    p.classList.toggle("open", side.open);
    p.inert = !side.open;
    p.setAttribute("aria-hidden", String(!side.open));
    $("code-side-scrim").hidden = !side.open;
    $("code-side-btn").setAttribute("aria-expanded", String(side.open));
    if (!side.open) return;
    list(false);
    $("code-side-close").focus();
    load();
  }
  const shut = () => { set(false); $("code-side-btn").focus(); };

  window.CodeSide = {
    // the session shown and its state, or nothing: called each time code.js draws it
    update(s) {
      const id = s ? s.id : "", state = s ? s.state : "";
      const changed = id !== side.session, ended = !changed && side.state === "running" && state !== "running";
      side.session = id; side.state = state;
      if (!id) { if (side.open) set(false); return; }
      if (changed) { side.seq++; for (const n of ["instructions", "memory", "connectors", "files"]) $("code-side-" + n).innerHTML = ""; list(false); }
      if (changed || ended) load();
    },
    close: () => set(false),
  };

  $("code-side-btn").addEventListener("click", () => set(!side.open));
  $("code-side-close").addEventListener("click", shut);
  $("code-side-scrim").addEventListener("click", shut);
  $("code-side-refresh").addEventListener("click", () => { list(false); load(); });
  $("code-side-back").addEventListener("click", () => list(true));
  $("code-side").addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    if ($("code-side-detail").hidden) shut(); else list(true);
  });
})();
