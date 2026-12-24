// The "Artefacts" window (left panel, Agents): the installed apps, the pinned artefacts and the design charter. An artefact is untrusted:
// a mock-up is only ever shown in the enclosed page the server builds (artefacts.rs), with scripts once installed.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // names and content
  const btn = (cls, text, act) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", act); return b; };
  const KINDS = { html: "Maquette", md: "Texte", docx: "Document", xlsx: "Tableur", pptx: "Présentation" };
  const url = (id, action) => "/api/artefacts/" + encodeURIComponent(id) + (action ? "/" + action : "");

  async function call(path, body) {
    try {
      const r = await fetch(path, {
        method: body ? "POST" : "GET",
        headers: { "Content-Type": "application/json", "X-Nemos": "1" },
        body: body ? JSON.stringify(body) : undefined,
        signal: AbortSignal.timeout(15000),
      });
      const d = await r.json();
      return r.ok ? d : { error: d.error || "Impossible d'enregistrer." };
    } catch (_) { return { error: "Nemos ne répond pas. Réessaie." }; }
  }

  function windowOf(cls, label) {
    const modal = el("div", "modal"), box = el("div", "modal-box " + cls), head = el("div", "art-head"), body = el("div", "art-body");
    modal.hidden = true;
    box.setAttribute("role", "dialog"); box.setAttribute("aria-modal", "true"); box.setAttribute("aria-label", T(label));
    const title = el("h2");
    const x = btn("icon-btn modal-x", "×", () => { modal.hidden = true; body.replaceChildren(); });   // closing stops a running app
    x.setAttribute("aria-label", T("Fermer"));
    head.append(title, x);
    box.append(head, body); modal.append(box); document.body.appendChild(modal);
    return { modal, title, body, close: () => x.click() };
  }
  // under the two others, which open from it
  const shelf = windowOf("art-shelf", "Artefacts");
  const viewer = windowOf("art-box", "Artefact"), importer = windowOf("art-import", "Importer un artefact");

  // ---- one artefact ----
  async function view(id, running) {
    const a = await call(url(id));
    if (a.error) return load();
    viewer.title.textContent = a.name; viewer.title.dataset.noi18n = "";
    const tools = el("div", "art-tools"), msg = el("p", "dp-msg"), box = el("div", "dp-body");
    msg.setAttribute("role", "status");
    const act = async (action, body) => { const r = await call(url(id, action), body); if (r.error) msg.textContent = T(r.error); else load(); return r.error ? null : r; };
    const save = el("a", "btn-ghost small", T("Télécharger"));
    save.href = url(id, "file"); save.download = a.name + "." + a.kind;
    tools.append(
      btn("btn-primary small", T("Remixer"), () => remix(a, msg)),
      btn("btn-ghost small", T(a.app ? "Retirer des apps" : "Installer comme app"), async () => { if (await act("app", { app: !a.app })) view(id, !a.app); }),
      save,
      btn("btn-ghost small", T("Supprimer"), async () => { if (confirm(T("Supprimer cet artefact ?")) && await act("delete", {})) viewer.close(); }),
    );
    const parts = [tools, msg];
    if (a.run) {
      // the enclosed page even for a preview: a clicked link must not take the frame to another address
      const frame = el("iframe", "dp-frame");
      if (running) {
        parts.push(el("p", "muted small", T("Cette app tourne enfermée : sans réseau, sans accès à Nemos, et rien n'est gardé à la fermeture.")));
        frame.setAttribute("sandbox", "allow-scripts");   // never allow-same-origin: it would reach Nemos
      } else frame.setAttribute("sandbox", "");
      frame.title = a.name;
      frame.srcdoc = a.run;
      box.appendChild(frame);
    } else if (window.DocsPanel) window.DocsPanel.preview(box, a);
    viewer.body.replaceChildren(...parts, box);
    viewer.modal.hidden = false;
  }

  // a new conversation that holds a copy, as one of its documents
  async function remix(a, msg) {
    const before = window.DialogView.current();
    window.showView("dialog");
    window.DialogView.start();
    const session = window.DialogView.current();
    const r = session === before ? { error: "Nemos est occupé : réessaie dans un instant." } : await call(url(a.id, "remix"), { session });
    if (r.error) { msg.textContent = T(r.error); window.showView("notes"); return; }
    viewer.close(); shelf.close();
    if (session !== window.DialogView.current()) return;
    window.addMsg("memo", T("L'artefact est dans cette conversation : dis ce que tu veux changer."));
    await window.DocsPanel.refresh();
    window.DocsPanel.open(r.name);
  }

  // ---- import ----
  const TYPES = [".html", ".htm", ".svg", ".md", ".markdown", ".txt", ".jsx", ".tsx"];
  // the system's file window, opened on Documents where the page can ask for it (Chromium), else a plain file input
  async function chooseFile() {
    if (window.showOpenFilePicker) {
      try {
        const [h] = await window.showOpenFilePicker({ startIn: "documents", types: [{ description: T("Artefact"), accept: { "text/plain": TYPES } }] });
        return await h.getFile();
      } catch (e) { if (e.name === "AbortError") return null; }
    }
    return new Promise((done) => {
      const input = el("input");
      input.type = "file"; input.accept = TYPES.join(",");
      input.addEventListener("change", () => done(input.files[0] || null));
      input.addEventListener("cancel", () => done(null));
      input.click();
    });
  }
  function importForm() {
    let file = null;
    const drop = el("div", "art-drop"), what = el("p", "muted"), code = el("textarea"), msg = el("p", "dp-msg"), foot = el("div", "art-foot");
    const pick = btn("btn-ghost", T("Choisir un fichier"), async () => take(await chooseFile()));
    code.rows = 8; code.placeholder = T("Ou colle ici le code de l'artefact"); code.setAttribute("aria-label", code.placeholder);
    msg.setAttribute("role", "status");
    const go = btn("btn-primary", T("Importer"), async () => {
      const f = file;
      if (f && f.size > 1000000) { msg.textContent = T("Ce fichier est trop long."); return; }
      for (const x of [go, pick, code]) x.disabled = true;
      msg.textContent = T("Import en cours…");
      const r = await call("/api/artefacts/import", { name: f ? f.name : "", content: f ? await f.text() : code.value });
      for (const x of [go, pick, code]) x.disabled = false;
      if (r.error) { msg.textContent = T(r.error); return; }
      importer.close(); await load(); view(r.id, false);
    });
    function take(f) {
      if (f) file = f;
      what.textContent = file ? file.name : T("Dépose un fichier ici");
      what.classList.toggle("muted", !file);
      code.hidden = !!file;
      msg.textContent = "";
    }
    drop.addEventListener("dragover", (e) => { e.preventDefault(); drop.classList.add("over"); });
    drop.addEventListener("dragleave", () => drop.classList.remove("over"));
    drop.addEventListener("drop", (e) => { e.preventDefault(); drop.classList.remove("over"); if (!go.disabled) take(e.dataTransfer.files[0]); });
    what.dataset.noi18n = "";
    drop.append(what, pick);
    foot.append(msg, go);
    take(null);
    importer.title.textContent = T("Importer un artefact");
    importer.body.replaceChildren(
      el("p", "muted small", T("Un fichier .html, .svg ou .md de Claude, ou son code. Ce qui vient d'internet (polices, bibliothèques) ne se charge pas.")),
      drop, code, foot);
    importer.modal.hidden = false;
    pick.focus();
  }

  // ---- the two sections of artefacts ----
  const appsBox = el("div"), listBox = el("div"), designBox = el("div");
  shelf.title.textContent = T("Artefacts");
  window.openArtefacts = () => { shelf.body.replaceChildren(appsBox, listBox, designBox); load(); shelf.modal.hidden = false; };
  function row(a) {
    const b = btn("art-row", null, () => view(a.id, false));
    b.append(own("span", "art-name", a.name), el("span", "muted small", T(KINDS[a.kind] || "Document")));
    return b;
  }
  async function load() {
    const d = await call("/api/artefacts");
    const items = d.items || [];
    const apps = items.filter((a) => a.app);
    appsBox.replaceChildren();
    if (apps.length) {
      const grid = el("div", "art-apps");
      for (const a of apps) {
        const tile = btn("art-app", null, () => view(a.id, true));
        tile.append(own("span", "art-initial", [...a.name][0] || "?"), own("span", "art-name", a.name));
        tile.title = a.name;
        grid.appendChild(tile);
      }
      appsBox.append(el("div", "home-section", "Tes apps"), grid);
    }
    const head = el("div", "art-section");
    head.append(el("div", "home-section", "Épinglés et importés"), btn("btn-ghost", "Importer un artefact", importForm));
    listBox.replaceChildren(head);
    if (!items.length) { listBox.appendChild(el("p", "muted small art-none", "Épingle un document du Dialogue, ou importe un artefact de Claude : il reste ici.")); return; }
    const card = el("div", "list-card");
    for (const a of items) card.appendChild(row(a));
    listBox.appendChild(card);
  }

  // ---- the design charter ----
  let charter = { colors: [] };
  const FIELDS = [["titleFont", "Police des titres", 100], ["textFont", "Police du texte", 100], ["tone", "Ton des textes", 500], ["notes", "Logo et remarques", 2000]];
  function design() {
    const card = el("div", "list-card art-design"), words = el("div", "art-words");
    words.appendChild(el("p", "muted small", "Couleurs, polices et ton que Nemos suit quand il fabrique un document ou une maquette dans le Dialogue."));
    const colors = el("div", "art-swatches");
    for (const c of charter.colors) { const s = el("span", "art-swatch"); s.style.background = c; s.title = c; colors.appendChild(s); }
    words.appendChild(colors);
    const head = el("div", "art-section");
    head.append(words, btn("pill-btn", "Modifier la charte", form));
    card.appendChild(head);
    designBox.replaceChildren(el("div", "home-section", "Design"), card);
  }
  function form() {
    const f = el("form", "list-card art-design"), colors = el("div", "art-swatches"), msg = el("p", "dp-msg"), inputs = {};
    msg.setAttribute("role", "status");
    const add = btn("link-btn", "Ajouter une couleur", () => { colour("#5a2fd6"); });
    function colour(value) {
      const line = el("span", "art-colour"), input = el("input"), x = btn("link-btn", "×", () => { line.remove(); add.hidden = false; });
      input.type = "color"; input.value = value; input.setAttribute("aria-label", T("Couleur"));
      x.setAttribute("aria-label", T("Retirer cette couleur"));
      line.append(input, x); colors.appendChild(line);
      add.hidden = colors.children.length >= 8;
    }
    charter.colors.forEach(colour);
    f.append(el("span", "art-label", "Couleurs (la première est la principale)"), colors, add);
    for (const [key, label, max] of FIELDS) {
      const wrap = el("label", "art-label", label), input = el(max > 100 ? "textarea" : "input");
      input.maxLength = max; input.value = charter[key] || ""; input.dataset.noi18n = "";
      if (max > 100) input.rows = key === "notes" ? 4 : 2;
      inputs[key] = input; wrap.appendChild(input); f.appendChild(wrap);
    }
    const acts = el("div", "row"), ok = el("button", "btn-primary", "Enregistrer");
    ok.type = "submit";
    acts.append(ok, btn("btn-ghost", "Annuler", design));
    f.append(msg, acts);
    f.addEventListener("submit", async (e) => {
      e.preventDefault();
      const body = { colors: [...colors.querySelectorAll("input")].map((i) => i.value) };
      for (const [key] of FIELDS) body[key] = inputs[key].value;
      const r = await call("/api/charte", body);
      if (r.error) { msg.textContent = T(r.error); return; }
      charter = r; design();
    });
    designBox.replaceChildren(el("div", "home-section", "Design"), f);
  }

  document.addEventListener("nemos:artefacts", load);   // one was pinned (docs-panel.js)
  call("/api/charte").then((c) => { if (!c.error) charter = c; design(); });
})();
