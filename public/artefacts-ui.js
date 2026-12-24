// The artefacts, pinned or imported: their list in the left panel (Agents), and the windows that show or import one. An artefact is untrusted:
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
      ...(!window.Studios || window.Studios.on(window.Studios.ofKind(a.kind)) ? [btn("btn-primary small", T("Remixer"), () => remix(a, msg))] : []),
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
    viewer.close();
    if (session !== window.DialogView.current()) return;
    window.addMsg("memo", T("L'artefact est dans cette conversation : dis ce que tu veux changer."));
    await window.DocsPanel.refresh();
    window.DocsPanel.open(r.name);
  }

  // ---- import ----
  const TYPES = [".html", ".htm", ".svg", ".md", ".markdown", ".txt", ".jsx", ".tsx"];
  // the system's file window, opened on Documents where the page can ask for it (Chromium), else a plain file input
  async function chooseFile(types = TYPES, mime = "text/plain") {
    if (window.showOpenFilePicker) {
      try {
        const [h] = await window.showOpenFilePicker({ startIn: "documents", types: [{ accept: { [mime]: types } }] });
        return await h.getFile();
      } catch (e) { if (e.name === "AbortError") return null; }
    }
    return new Promise((done) => {
      const input = el("input");
      input.type = "file"; input.accept = types.join(",");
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

  // ---- the list in the left panel, under the agents (left-panel.js) ----
  const FEW = 5;
  let items = [], all = false;
  // `leave`: closes the panel first where it floats over the page
  function section(leave) {
    const box = el("section", "lp-arts");
    box.append(el("h3", "lp-arts-title", "Artefacts"));
    for (const a of all ? items : items.slice(0, FEW)) {
      const b = btn("lp-session", null, () => { leave(); view(a.id, a.app); }), who = el("span", "lp-who");
      who.append(own("span", "lp-title", a.name), el("span", "lp-sub", a.app ? "App" : KINDS[a.kind] || "Document"));
      b.append(who); box.append(b);
    }
    if (!all && items.length > FEW) box.append(btn("link-btn lp-more", `Tout afficher (${items.length})`, () => { all = true; window.LeftPanel.refresh(); }));
    if (!items.length && (!window.Studios || window.Studios.files())) box.append(btn("link-btn lp-more", "Créer un artefact", () => window.startSession("dialog", "nemos")));
    box.append(btn("link-btn lp-more lp-import", "Importer un artefact", () => { leave(); importForm(); }));
    return box;
  }
  async function load() {
    const d = await call("/api/artefacts");
    if (d.error) return;
    items = d.items || [];
    window.LeftPanel.refresh();
  }

  window.Artefacts = { call, windowOf, chooseFile, section };   // design-ui.js uses the first three
  document.addEventListener("nemos:studios", () => window.LeftPanel.refresh());
  document.addEventListener("nemos:artefacts", load);   // one was pinned (docs-panel.js)
  load();
})();
