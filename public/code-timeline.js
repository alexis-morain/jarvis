// The issues of a session's repository as a timeline over the page: columns from left to right, cards to drag, and
// "bloquée par" links. The links come from GitHub; the arrangement and the links added here stay on this computer.
(() => {
  // every open blocker of each issue: those read on GitHub, and those added here
  function blockersOf(issues, links) {
    const open = new Set(issues.map((i) => i.number));
    const map = new Map(issues.map((i) => [i.number, new Set(i.blockedBy || [])]));
    for (const [a, b] of links || []) if (open.has(a) && map.has(b) && a !== b) map.get(b).add(a);
    return map;
  }
  // an issue sits one column after the last of its blockers; a loop does not hang it
  function levels(blockers) {
    const done = new Map(), seen = new Set();
    const level = (n) => {
      if (done.has(n)) return done.get(n);
      if (seen.has(n)) return 0;
      seen.add(n);
      const v = Math.max(0, ...[...blockers.get(n)].map((b) => level(b) + 1));
      seen.delete(n);
      done.set(n, v);
      return v;
    };
    for (const n of blockers.keys()) level(n);
    return done;
  }
  // columns of issue numbers: where the user put them, otherwise by their blockers, then milestone and number
  function arrange(issues, cards, links) {
    const level = levels(blockersOf(issues, links));
    const at = (i) => (cards && cards[i.number]) || [level.get(i.number), 1e6];
    const sorted = [...issues].sort((a, b) => at(a)[1] - at(b)[1] || String(a.milestone || "￿").localeCompare(String(b.milestone || "￿")) || a.number - b.number);
    const columns = [];
    for (const i of sorted) (columns[Math.min(at(i)[0], 50)] ||= []).push(i.number);
    return Array.from(columns, (c) => c || []);
  }
  function moved(columns, n, col, row) {
    const next = columns.map((c) => c.filter((x) => x !== n));
    while (next.length <= col) next.push([]);
    next[col].splice(Math.max(0, Math.min(row, next[col].length)), 0, n);
    while (next.length && !next[next.length - 1].length) next.pop();
    return next;
  }
  const positions = (columns) => Object.fromEntries(columns.flatMap((c, x) => c.map((n, y) => [n, [x, y]])));
  globalThis.CodeTimelineLayout = { blockersOf, levels, arrange, moved, positions };
  if (typeof document === "undefined") return;

  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const button = (cls, text, act) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", act); return b; };
  const hashes = (list) => own("span", "", list.map((n) => "#" + n).join(", "));

  let session = "", data = null, columns = [], cards = new Map(), back = null, seq = 0, saving = Promise.resolve();

  const open = button("pill-btn code-tl-open", "Frise des issues", () => show());
  $("code-gh-panel").querySelector(".code-gh-tabs").after(open);

  const veil = el("div", "code-tl");
  veil.hidden = true;
  const dialog = el("div", "code-tl-box");
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-label", "Frise des issues");
  const top = el("div", "code-tl-head");
  const name = own("span", "muted small");
  const refresh = button("pill-btn", "Actualiser", () => load(true));
  const reset = button("pill-btn", "Rangement automatique", () => { if (!data) return; columns = arrange(data.issues, {}, data.links); data.cards = {}; draw(); save(); });
  const close = button("icon-btn", "✕", () => hide());
  close.setAttribute("aria-label", "Fermer");
  top.append(el("h3", "", "Frise des issues"), name, el("span", "code-side-gap"), reset, refresh, close);
  const help = el("p", "muted small", "Glisse les cartes, ou Maj + flèches. Rien n'est écrit sur GitHub : ton rangement reste sur cet ordinateur.");
  const status = el("p", "small code-tl-status");
  status.setAttribute("role", "status");
  const scroll = el("div", "code-tl-scroll");
  const plane = el("div", "code-tl-plane");
  const wires = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  wires.setAttribute("class", "code-tl-wires");
  wires.setAttribute("aria-hidden", "true");
  const lanes = el("div", "code-tl-lanes");
  plane.append(wires, lanes);
  scroll.append(plane);
  dialog.append(top, help, status, scroll);
  veil.append(dialog);
  document.body.append(veil);

  function say(text, error) { status.textContent = text || ""; status.classList.toggle("code-load-error", !!error); }
  function show() {
    session = window.CodeView.current();
    if (!session) return;
    back = document.activeElement;
    veil.hidden = false;
    data = null; lanes.replaceChildren(); wires.replaceChildren(); name.textContent = "";
    close.focus();
    load(false);
  }
  function hide() {
    veil.hidden = true;
    seq++;
    if (back && back.isConnected) back.focus();
  }
  async function load(again) {
    const mine = ++seq;
    say(T("Chargement…"));
    await saving;
    let d = null;
    try {
      const r = await fetch("/api/code/timeline?session=" + encodeURIComponent(session) + (again ? "&refresh=1" : ""), { headers: { "X-Nemos": "1" } });
      d = await r.json();
    } catch (_) {}
    if (mine !== seq) return;
    if (!d || d.error || !d.issues) { say(T((d && d.error) || "Impossible de joindre le moteur de Nemos."), true); return; }
    data = d;
    name.textContent = d.repo;
    say(!d.issues.length ? T("Aucune issue ouverte.") : d.partial ? T("Liste ou liens incomplets : limite de GitHub.") : "");
    columns = arrange(d.issues, d.cards, d.links);
    draw();
  }
  function save() {
    data.cards = positions(columns);
    const body = JSON.stringify({ id: session, cards: data.cards, links: data.links });
    saving = saving.then(async () => {
      try {
        const r = await fetch("/api/code/timeline", { method: "PUT", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body });
        if (!r.ok) say(T((await r.json()).error || "Impossible d'enregistrer la frise."), true);
      } catch (_) { say(T("Impossible d'enregistrer la frise."), true); }
    });
  }

  const place = (n) => { const x = columns.findIndex((c) => c.includes(n)); return [x, columns[x].indexOf(n)]; };
  function move(n, col, row) {
    columns = moved(columns, n, Math.max(0, col), row);
    draw();
    save();
    cards.get(n).focus();
  }
  function draw() {
    const blockers = blockersOf(data.issues, data.links);
    const issues = new Map(data.issues.map((i) => [i.number, i]));
    cards = new Map();
    lanes.replaceChildren();
    // one empty column at the end, to push something later
    [...columns, []].forEach((numbers, x) => {
      const lane = el("div", "code-tl-lane");
      lane.dataset.col = x;
      for (const n of numbers) {
        const card = draw1(issues.get(n), blockers);
        cards.set(n, card);
        lane.append(card);
      }
      lanes.append(lane);
    });
    wire(blockers);
  }
  function draw1(issue, blockers) {
    const n = issue.number, by = [...blockers.get(n)].sort((a, b) => a - b);
    const unlocks = [...blockers].filter(([, set]) => set.has(n)).map(([k]) => k);
    const card = el("div", "code-tl-card " + (by.length ? "blocked" : "ready"));
    card.tabIndex = 0;
    card.dataset.n = n;
    card.setAttribute("role", "group");
    card.setAttribute("aria-label", "#" + n + " " + issue.title);
    const link = own("a", "", "#" + n);
    link.href = issue.url; link.target = "_blank"; link.rel = "noopener noreferrer";
    const badge = el("span", "code-tl-badge", by.length ? "Bloquée" : "Prête");
    const line = el("div", "code-tl-line");
    line.append(link, badge);
    card.append(line, own("strong", "", issue.title));
    const about = [issue.milestone, ...(issue.labels || [])].filter(Boolean).join(" · ");
    if (about) card.append(own("span", "muted small", about));
    const note = (label, list) => { const p = el("span", "small"); p.append(el("span", "", label), " ", hashes(list)); card.append(p); };
    if (by.length) note("Bloquée par", by);
    if (unlocks.length) note("Débloque", unlocks);
    if (issue.parent) note("Sous-issue de", [issue.parent]);

    // the links added here: chosen in a menu, removed by choosing them again
    const mine = data.links.filter(([, b]) => b === n).map(([a]) => a);
    const pick = el("select", "code-tl-pick");
    pick.setAttribute("aria-label", T("Ajouter ou retirer un blocage") + " #" + n);
    const first = el("option", "", "Ajouter ou retirer un blocage");
    first.value = "";
    pick.append(first);
    for (const other of data.issues) {
      const m = other.number;
      if (m === n || (issue.blockedBy || []).includes(m)) continue;
      const o = own("option", "", (mine.includes(m) ? "✓ " : "") + "#" + m + " " + other.title.slice(0, 60));
      o.value = m;
      pick.append(o);
    }
    pick.addEventListener("change", () => {
      const m = +pick.value;
      data.links = mine.includes(m) ? data.links.filter(([a, b]) => a !== m || b !== n) : [...data.links, [m, n]];
      draw();
      save();
      cards.get(n).querySelector("select").focus();
    });
    card.append(pick);

    card.addEventListener("keydown", (e) => {
      if (e.target !== card) return;
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
      if (!step) return;
      e.preventDefault();
      const [x, y] = place(n);
      if (e.shiftKey) { move(n, x + step[0], y + step[1]); return; }
      let cx = x + step[0];
      while (step[0] && columns[cx] && !columns[cx].length) cx += step[0];
      const next = (columns[cx] || [])[Math.max(0, Math.min(y + step[1], (columns[cx] || []).length - 1))];
      if (next) cards.get(next).focus();
    });
    card.addEventListener("pointerdown", (e) => drag(e, card, n));
    for (const type of ["pointerenter", "focusin"]) card.addEventListener(type, () => light(n));
    for (const type of ["pointerleave", "focusout"]) card.addEventListener(type, () => light(0));
    return card;
  }
  // pointer events rather than the browser's drag and drop, which the desktop window keeps for dropped files
  function drag(e, card, n) {
    if (e.button !== 0 || e.target.closest("a, select")) return;
    const x = e.clientX, y = e.clientY;
    let going = false;
    const onMove = (ev) => {
      if (!going && Math.hypot(ev.clientX - x, ev.clientY - y) < 6) return;
      going = true;
      card.classList.add("dragged");
      card.style.transform = `translate(${ev.clientX - x}px, ${ev.clientY - y}px)`;
    };
    const stop = (ev) => {
      card.removeEventListener("pointermove", onMove);
      card.removeEventListener("pointerup", stop);
      card.removeEventListener("pointercancel", stop);
      if (!going) return;
      const lane = ev.type === "pointerup" && document.elementFromPoint(ev.clientX, ev.clientY)?.closest(".code-tl-lane");
      card.classList.remove("dragged");
      card.style.transform = "";
      if (!lane) return;
      const others = [...lane.querySelectorAll(".code-tl-card")].filter((c) => c !== card);
      const at = others.findIndex((c) => { const r = c.getBoundingClientRect(); return ev.clientY < r.top + r.height / 2; });
      move(n, +lane.dataset.col, at < 0 ? others.length : at);
    };
    card.setPointerCapture(e.pointerId);
    card.addEventListener("pointermove", onMove);
    card.addEventListener("pointerup", stop);
    card.addEventListener("pointercancel", stop);
  }
  function wire(blockers) {
    wires.replaceChildren();
    const base = plane.getBoundingClientRect();
    wires.setAttribute("width", plane.scrollWidth);
    wires.setAttribute("height", plane.scrollHeight);
    for (const [n, set] of blockers) for (const b of set) {
      const from = cards.get(b), to = cards.get(n);
      if (!from || !to) continue;
      const a = from.getBoundingClientRect(), z = to.getBoundingClientRect();
      const x1 = a.right - base.left, y1 = a.top + a.height / 2 - base.top;
      const x2 = z.left - base.left, y2 = z.top + z.height / 2 - base.top;
      const bend = Math.max(40, Math.abs(x2 - x1) / 2);
      const path = document.createElementNS(wires.namespaceURI, "path");
      path.setAttribute("d", `M${x1} ${y1} C${x1 + bend} ${y1} ${x2 - bend} ${y2} ${x2} ${y2}`);
      const local = data.links.some(([p, q]) => p === b && q === n);
      path.setAttribute("class", local ? "local" : "");
      path.dataset.ends = ` ${b} ${n} `;
      wires.append(path);
    }
  }
  function light(n) {
    for (const p of wires.children) p.classList.toggle("on", !!n && p.dataset.ends.includes(` ${n} `));
  }

  window.addEventListener("resize", () => { if (!veil.hidden && data) wire(blockersOf(data.issues, data.links)); });
  veil.addEventListener("click", (e) => { if (e.target === veil) hide(); });
  veil.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") { e.preventDefault(); hide(); return; }
    if (e.key !== "Tab") return;
    const all = [...dialog.querySelectorAll("button, a[href], select, [tabindex]")];
    const first = all[0], last = all[all.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  });
})();
