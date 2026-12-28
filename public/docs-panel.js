// The right side of the Dialogue: the document open (preview, resizable), or else a slim bar with the
// conversation's documents, attached files and connectors. Server side: documents_api.rs.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // names and content
  const btn = (cls, text, act) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", act); return b; };
  const workarea = document.querySelector(".workarea"), main = document.querySelector(".workmain");
  if (!workarea || !main) return;

  const COLLAPSED = "nemos.docsBar", SHARE = "nemos.docsShare";
  const MIN_CHAT = 360, MIN_FILE = 320, BAR = 200;
  const NARROW = matchMedia("(max-width: 1000px)");
  const root = el("aside", "docs-panel");
  root.id = "docs-panel"; root.hidden = true; root.setAttribute("aria-label", T("Documents"));
  workarea.appendChild(root);

  // ---- the room there really is (#754): the window less the panels on each side, never the window itself ----
  function room() {
    const s = getComputedStyle(workarea), plan = $("plan-panel");
    return workarea.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) - (plan ? plan.offsetWidth : 0);
  }
  const solo = () => room() < MIN_CHAT + MIN_FILE;   // no room for both: the file alone, or the conversation alone
  // The width is kept as a share of the room, so one chosen in a large window still fits a small one.
  function fit() {
    main.classList.toggle("wide", main.clientWidth >= 760);   // two columns in the conversation (style.css)
    const all = room();
    if (root.hidden || all <= 0) return;
    if (!shown) { root.classList.toggle("dp-over", !collapsed() && all < MIN_CHAT + BAR); return; }
    root.classList.toggle("dp-solo", solo());
    const share = Number(localStorage.getItem(SHARE)) || Math.min(0.5, 520 / all);
    root.style.width = solo() ? "" : Math.round(Math.max(MIN_FILE, Math.min(share * all, all - MIN_CHAT))) + "px";
  }

  // ---- the piloted browser, seen live (#787): a picture asked for every second while it is on screen ----
  const LIVE = { browser: true };
  let browsing = false, livePart = null;
  async function browser(take) {
    try {
      const r = await fetch("/api/browser" + (take === undefined ? "" : "/hand"), {
        method: take === undefined ? "GET" : "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" },
        body: take === undefined ? undefined : JSON.stringify({ take }), signal: AbortSignal.timeout(15000),
      });
      return r.ok ? await r.json() : null;
    } catch (_) { return null; }
  }
  // after an action or an answer: was the browser opened, or closed?
  async function checkBrowser() {
    const b = await browser();
    if (!b || b.open === browsing) return;
    browsing = b.open;
    if (browsing && !shown && !solo()) { shown = LIVE; render(); }
    else if (!shown) render();
  }
  function liveView() {
    root.hidden = false;
    root.className = "docs-panel dp-open";
    const head = el("div", "dp-head"), tools = el("div", "dp-tools"), msg = el("p", "dp-msg"), box = el("div", "dp-body");
    msg.setAttribute("role", "status");
    const leave = () => { shown = null; render(); load(); };
    const close = btn("dp-toggle", "×", leave);
    close.title = T("Fermer"); close.setAttribute("aria-label", close.title);
    const address = own("p", "dp-msg dp-url", ""), image = el("img", "dp-img");
    image.alt = T("Page ouverte dans le navigateur piloté"); image.hidden = true;
    let paused = false;
    const hand = btn("btn-ghost small", T("Prendre la main"), async () => { hand.disabled = true; draw(await browser(!paused)); hand.disabled = false; });
    const part = livePart = {};
    function draw(b) {
      if (livePart !== part || !b) return;
      if (!b.open) { browsing = false; leave(); return; }
      paused = !!b.paused;
      hand.textContent = T(paused ? "C'est fait, continue" : "Prendre la main");
      const say = T(paused ? "À toi, dans la fenêtre de Chrome : Nemos ne voit plus la page." : "Nemos a la main.");
      if (msg.textContent !== say) msg.textContent = say;
      address.textContent = b.url || "";
      if (b.image) image.src = "data:image/jpeg;base64," + b.image;
      image.hidden = paused || !image.src;
    }
    (async () => {
      while (livePart === part && shown === LIVE) {
        if (!document.hidden && root.offsetWidth) draw(await browser());
        await new Promise((r) => setTimeout(r, 1000));
      }
    })();
    head.append(el("strong", "dp-name", T("Navigateur")), close);
    tools.append(hand);
    box.append(image);
    root.replaceChildren(resizer(), btn("link-btn dp-back", "‹ " + T("Conversation"), leave), head, tools, msg, address, box);
  }

  let session = "", data = { docs: [], imports: [] }, services = [], shown = null, wanted = 0;
  const collapsed = () => (localStorage.getItem(COLLAPSED) === null ? NARROW.matches : localStorage.getItem(COLLAPSED) === "1");
  const base = () => "/api/docs/" + encodeURIComponent(session);
  const fileUrl = (name, imported) => base() + "/file?name=" + encodeURIComponent(name) + (imported ? "&import=1" : "");
  async function get(url) {
    try {
      const r = await fetch(url, { headers: { "X-Nemos": "1" }, signal: AbortSignal.timeout(15000) });
      return r.ok ? await r.json() : null;
    } catch (_) { return null; }
  }
  async function post(action, body) {
    try {
      const r = await fetch(base() + "/" + action, { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify(body), signal: AbortSignal.timeout(15000) });
      const d = await r.json();
      return r.ok ? d : { error: d.error || "Impossible d'ouvrir ce fichier." };
    } catch (_) { return { error: "Nemos ne répond pas. Réessaie." }; }
  }

  async function load() {
    const asked = session;
    if (!asked) return;
    const [list, mcp, con] = await Promise.all([get(base()), get("/api/mcp"), get("/api/connectors")]);
    if (asked !== session) return;
    data = list || { docs: [], imports: [] };
    services = [...((mcp && mcp.servers) || []).filter((s) => s.enabled !== false), ...((con && con.connectors) || []).filter((c) => c.ready)].map((s) => s.name);
    if (!shown) render();
  }

  // ---- the slim bar ----
  function section(title, names, open) {
    if (!names.length) return null;
    const s = el("div", "dp-section");
    s.appendChild(el("h3", "dp-h", T(title)));
    for (const name of names) {
      const b = btn("dp-item", null, () => open(name));
      b.appendChild(own("span", "", name)); b.title = name;
      s.appendChild(b);
    }
    return s;
  }
  function bar() {
    const names = data.docs.map((d) => d.name);
    root.hidden = !names.length && !data.imports.length && !services.length && !browsing;
    root.className = "docs-panel dp-bar" + (collapsed() ? " dp-collapsed" : "");
    root.style.width = "";
    const toggle = btn("dp-toggle", collapsed() ? "‹" : "›", () => { localStorage.setItem(COLLAPSED, collapsed() ? "0" : "1"); render(); });
    toggle.title = T(collapsed() ? "Afficher les documents" : "Replier");
    toggle.setAttribute("aria-label", toggle.title);
    toggle.setAttribute("aria-expanded", String(!collapsed()));
    root.replaceChildren(toggle);
    if (collapsed()) return;
    const parts = [
      section("Navigateur", browsing ? [T("Voir la page")] : [], () => { shown = LIVE; render(); }),
      section("Documents", names, (n) => openFile(n, false)),
      section("Fichiers importés", data.imports, (n) => openFile(n, true)),
      section("Connecteurs", services, () => window.openSetup("", "connecteurs")),
    ];
    root.append(...parts.filter(Boolean));
  }

  // ---- the open file ----
  function table(rows) {
    const t = el("table", "dp-table");
    rows.forEach((row, i) => {
      const tr = el("tr");
      for (const cell of row) tr.appendChild(own(i ? "td" : "th", "", cell));
      t.appendChild(tr);
    });
    return t;
  }
  // A mock-up in the enclosed page the server builds (artefacts.rs `run_page`): its scripts reach neither Nemos nor
  // the network. One written from outside content (a page, a mail…) stays still until the user starts it.
  function mockup(box, f, running = !f.untrusted) {
    const frame = el("iframe", "dp-frame");
    if (running) frame.setAttribute("sandbox", "allow-scripts");   // never allow-same-origin: it would reach Nemos
    else frame.setAttribute("sandbox", "");
    frame.title = T("Aperçu de la maquette");
    frame.srcdoc = f.run;
    const start = running ? [] : [btn("btn-ghost small dp-start", T("Lancer la maquette"), () => mockup(box, f, true))];
    box.replaceChildren(...start, frame);
  }

  // ---- what an answer made, under it (app.js `addMsg`): the mock-ups themselves, a button for the other files ----
  function made(names) {
    const box = el("div", "dp-made");
    for (const name of names) {
      const slot = el("div", "dp-slot"); slot.dataset.doc = name;
      box.append(slot);
    }
    return box;
  }
  // a picture Nemos made (images.rs), or one attached by the user
  const PICTURE = /\.(png|jpe?g|gif|webp)$/i;
  function picture(f, imported) {
    const im = el("img", "dp-img");
    im.src = fileUrl(f.name, imported); im.alt = f.source || f.name;   // its source is what was asked for
    return im;
  }
  function saveLink(name, imported) {
    const a = el("a", "btn-ghost small", T("Télécharger"));
    a.href = fileUrl(name, imported); a.download = name;
    return a;
  }
  async function fill() {
    const asked = session, last = new Map();
    for (const slot of document.querySelectorAll("#log .dp-slot")) {
      const before = last.get(slot.dataset.doc);
      if (before) { before.hidden = true; before.replaceChildren(); }   // written again since: only its last place shows it
      slot.hidden = false;
      last.set(slot.dataset.doc, slot);
    }
    await Promise.all([...last].map(async ([name, slot]) => {
      if (slot.firstChild) return;
      const drawn = PICTURE.test(name);
      if (!drawn && !/\.html$/i.test(name)) {
        const chip = btn("dp-chip", null, () => openFile(name, false));
        chip.append(el("span", "", T("Document :")), own("span", "", " " + name));
        slot.append(chip);
        return;
      }
      const f = await get(base() + "/doc?name=" + encodeURIComponent(name));
      if (!f || asked !== session || slot.firstChild) return;
      if (drawn) {
        const im = picture(f), foot = el("div", "dp-head"), acts = el("div", "dp-tools");
        im.addEventListener("load", () => window.TurnUI.follow($("log")));
        acts.append(btn("btn-ghost small", T("Agrandir"), () => openFile(name, false)), saveLink(name));
        foot.append(own("span", "muted small", f.by || ""), acts);   // the service that drew it
        slot.append(im, foot);
        return;
      }
      const head = el("div", "dp-head"), tools = el("div", "dp-tools"), msg = el("p", "dp-msg"), box = el("div", "dp-mock");
      msg.setAttribute("role", "status");
      tools.append(btn("btn-ghost small", T("Agrandir"), () => openFile(name, false)), btn("btn-ghost small", T("Garder en artefact"), () => pin(name, msg)));
      head.append(own("strong", "dp-name", f.name.replace(/\.html$/i, "")), tools);
      mockup(box, f);
      slot.append(head, msg, box);
      window.TurnUI.follow($("log"));
    }));
  }

  function preview(box, f) {
    if (PICTURE.test(f.name)) { box.appendChild(picture(f, f.imported)); return; }
    if (f.imported) {
      if (/\.(txt|md|csv|json|log|xml|ya?ml)$/i.test(f.name)) {
        const pre = own("pre", "dp-pre", "");
        box.appendChild(pre);
        fetch(fileUrl(f.name, true)).then((r) => r.text()).then((t) => { pre.textContent = t.slice(0, 200000); }).catch(() => {});
        return;
      }
      box.appendChild(el("p", "muted", T("Pas d'aperçu : ouvre le fichier.")));
    } else if (f.kind === "html") {
      mockup(box, f);
    } else if (f.kind === "xlsx") {
      for (const s of f.preview.sheets) box.append(own("h4", "", s.name), table(s.rows));
    } else if (f.kind === "pptx") {
      for (const s of f.preview.slides) {
        const card = own("div", "dp-slide" + (s.cover ? " dp-cover" : ""));
        card.appendChild(el("h4", "", s.title));
        for (const l of s.lines) card.appendChild(el("p", (l.bullet ? "dp-bullet " : "") + "dp-l" + l.level, l.text));
        box.appendChild(card);
      }
    } else if (window.answerHtml) {
      const md = own("div", "dp-md");
      md.innerHTML = window.answerHtml(f.source);   // escapes everything it did not make itself
      box.appendChild(md);
    } else box.appendChild(own("pre", "dp-pre", f.source));
  }

  function resizer() {
    const grip = el("div", "dp-grip");
    grip.setAttribute("role", "separator"); grip.setAttribute("aria-orientation", "vertical");
    grip.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      grip.setPointerCapture(e.pointerId);
      root.classList.add("dp-resizing");   // the frame would swallow the pointer
      const all = room(), side = root.getBoundingClientRect(), rtl = document.documentElement.dir === "rtl";
      let x = e.clientX, w = 0, frame = 0;
      const draw = () => {   // once per image: the mock-up is laid out again at every width
        frame = 0;
        w = Math.max(MIN_FILE, Math.min(rtl ? x - side.left : side.right - x, all - MIN_CHAT));
        root.style.width = Math.round(w) + "px";
      };
      const move = (ev) => { x = ev.clientX; if (!frame) frame = requestAnimationFrame(draw); };
      const up = () => {
        grip.removeEventListener("pointermove", move);
        if (frame) { cancelAnimationFrame(frame); draw(); }
        root.classList.remove("dp-resizing");
        if (w) localStorage.setItem(SHARE, String(w / all));
        fit();
      };
      grip.addEventListener("pointermove", move);
      grip.addEventListener("lostpointercapture", up, { once: true });   // released, or taken away by the system
    });
    return grip;
  }

  // a copy kept on the home (artefacts-ui.js)
  async function pin(name, msg) {
    try {
      const r = await fetch("/api/artefacts/pin", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ session, name }), signal: AbortSignal.timeout(15000) });
      const d = await r.json();
      msg.textContent = T(r.ok ? "Épinglé : retrouve-le dans la barre de gauche, onglet Agents, sous Artefacts." : d.error);
      if (r.ok) document.dispatchEvent(new CustomEvent("nemos:artefacts"));
    } catch (_) { msg.textContent = T("Nemos ne répond pas. Réessaie."); }
  }

  function view() {
    const f = shown;
    root.hidden = false;
    root.className = "docs-panel dp-open";
    const head = el("div", "dp-head"), tools = el("div", "dp-tools"), msg = el("p", "dp-msg");
    msg.setAttribute("role", "status");
    const leave = () => { shown = null; render(); load(); };
    const back = btn("link-btn dp-back", "‹ " + T("Conversation"), leave);   // shown when the file is alone (style.css)
    const close = btn("dp-toggle", "×", leave);
    close.title = T("Fermer"); close.setAttribute("aria-label", close.title);
    head.append(own("strong", "dp-name", f.name), close);
    const act = async (action, body) => { const r = await post(action, body); msg.textContent = r.error ? T(r.error) : ""; return !r.error; };
    const target = { name: f.name, import: f.imported };
    tools.append(
      btn("btn-ghost small", T("Ouvrir"), () => act("open", target)),
      btn("btn-ghost small", T("Afficher dans le dossier"), () => act("reveal", target)),
      saveLink(f.name, f.imported),
    );
    if (!f.imported && !PICTURE.test(f.name)) tools.appendChild(btn("btn-ghost small", T("Épingler"), () => pin(f.name, msg)));
    if (f.versions) tools.appendChild(btn("btn-ghost small", T("Annuler la dernière modification"), async () => { if (await act("undo", target)) { openFile(f.name, false); redraw(f.name); } }));
    const box = el("div", "dp-body");
    preview(box, f);
    root.replaceChildren(resizer(), back, head, tools, msg, box);
  }
  function render() {
    livePart = null;
    if (shown === LIVE) liveView(); else if (shown) view(); else bar();
    fit();
  }

  // the one shown in the conversation follows
  function redraw(name) {
    for (const slot of document.querySelectorAll("#log .dp-slot")) if (slot.dataset.doc === name) slot.replaceChildren();
    fill();
  }

  async function openFile(name, imported) {
    const turn = ++wanted, asked = session;
    const f = imported ? { name, imported: true } : await get(base() + "/doc?name=" + encodeURIComponent(name));
    if (turn !== wanted || asked !== session) return;
    shown = f ? { ...f, imported } : null;
    render();
    if (root.classList.contains("dp-solo")) root.querySelector(".dp-back").focus();   // the conversation is hidden
    if (!f) load();
  }

  function setSession(id) {
    if (!id) return;
    if (id === session) { fill(); return; }   // the same conversation, drawn again
    session = id; data = { docs: [], imports: [] };
    if (shown !== LIVE) { shown = null; root.hidden = true; }   // the browser is the same in every conversation
    load();
    fill();
  }

  document.addEventListener("nemos:session", (e) => setSession(e.detail));
  document.addEventListener("nemos:reply", async (e) => {
    const reply = e.detail || {};
    setSession(window.DialogView && window.DialogView.current());
    await load();
    checkBrowser();
    for (const m of reply.documentErrors || []) window.addMsg("memo", m);
    const written = reply.documents || [];
    // a mock-up or a picture is already in the conversation: the panel opens for the other files, or to follow the one it shows
    const beside = written.filter((n) => !(PICTURE.test(n) || /\.html$/i.test(n)) || (shown && shown.name === n));
    // alone on the screen it would hide the answer: its button under the answer opens it
    if (beside.length && (shown || !solo())) openFile(beside[beside.length - 1], false);
    if (window.TurnUI && written.length) window.TurnUI.follow($("log"));
  });
  document.addEventListener("nemos:pc", checkBrowser);   // actions.js: an action started or ended
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && shown && root.contains(document.activeElement)) { shown = null; render(); load(); } });

  // the window, the left and right panels, the plan: all of them change one of the two
  const seen = new ResizeObserver(() => { if (!root.classList.contains("dp-resizing")) fit(); });
  seen.observe(workarea); seen.observe(main);

  window.DocsPanel = { open: (name) => openFile(name, false), refresh: load, preview, made, fill };
  setSession(window.DialogView && window.DialogView.current());
  checkBrowser();   // the page was loaded again while it was open
})();
