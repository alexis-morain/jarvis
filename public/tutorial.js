// Guide shown once right after the first launch (welcome.js), replayed from Settings > General. Each step lights up a real
// part of the window, opens the section it is about, and the card sits next to it: a click on that part, or "Suivant", goes on. The rest is out of reach meanwhile.
// Texts are written in French like the rest of the page: i18n.js translates them.
(function () {
  const KEY = "nemos.tutorial";
  const ROOT = document.documentElement;
  const $ = (id) => document.getElementById(id);
  const panels = (left, right) => { if (window.LeftPanel) window.LeftPanel.open(left); setSidePanel(!!right); };   // setSidePanel: app.js
  const home = () => { window.showView("notes"); panels("sessions"); };
  const STEPS = [
    { at: "#notes-upcoming", open: home, title: "Ta journée commence ici", text: "Nemos s'ouvre sur tes rendez-vous du jour. « Préparer » ouvre la note d'une réunion, « Démarrer » lance l'enregistrement." },
    { at: "#note-new", click: true, open: home, title: "Une note, à tout moment", text: "Un appel imprévu ? Ce bouton ouvre une note : Nemos transcrit la réunion, en écrit la synthèse et en tire les tâches à faire." },
    { at: "#left-panel", click: true, open: () => { window.showView("notes"); panels("agents"); }, title: "Tes agents et tes sessions", text: "À gauche, tes sessions passées et, dans « Agents », ceux qui travaillent pour toi : chaque agent dirige un projet, et le + lui ouvre un dialogue, une réunion ou une session de code." },
    { at: "#view-dialog", click: true, open: () => { window.showView("dialog"); panels("sessions"); }, title: "Parle à Nemos", text: "Ici, tu lui parles ou tu lui écris : il répond et agit pour toi." },
    { at: "#focus-btn", click: true, open: () => { window.showView("focus"); panels("sessions"); }, title: "Reste concentré", text: "Focus découpe une tâche en petites étapes et garde le chrono au-dessus de tes fenêtres." },
    { at: "#side-panel", click: true, open: () => { window.showView("notes"); panels("sessions", true); }, title: "Tes réglages", text: "Le bouton en haut à droite ouvre cette barre : tes raccourcis clavier, ton ordinateur, et tous les paramètres." },
  ];
  let box = null, card = null, hole = null, idx = 0, opener = null, watch = null, before = null;
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt) e.textContent = txt; return e; };
  const target = () => document.querySelector(STEPS[idx].at);

  function build() {
    box = el("div", "tuto");
    box.id = "tutorial";
    box.hidden = true;
    hole = el("button", "tuto-hole");   // over the lit part: it takes the click, so nothing starts during the guide
    hole.type = "button";
    hole.addEventListener("click", next);
    card = el("div", "tuto-card");
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-modal", "true");
    card.setAttribute("aria-labelledby", "tuto-title");
    card.setAttribute("aria-describedby", "tuto-text");
    const count = el("p", "muted small tuto-count"); count.id = "tuto-count"; count.dataset.noi18n = "";
    const title = el("h2"); title.id = "tuto-title";
    const text = el("p", "tuto-text"); text.id = "tuto-text";
    const foot = el("div", "tuto-foot");
    const button = (id, cls, label, fn) => { const b = el("button", cls, label); b.type = "button"; b.id = id; b.addEventListener("click", fn); return b; };
    foot.append(button("tuto-skip", "link-btn", "Passer", close), button("tuto-back", "link-btn", "Précédent", () => go(idx - 1)), button("tuto-next", "btn-primary small", "Suivant", next));
    card.append(count, title, text, foot);
    box.append(hole, card);
    document.body.appendChild(box);
  }

  // Next to the lit part: below, above, then beside it, wherever the card fits
  function place() {
    const t = target();
    if (!t || box.hidden) return;
    const gap = 14, edge = 12, pad = 6, r = t.getBoundingClientRect(), W = innerWidth, H = innerHeight;
    const top = Math.max(edge / 2, r.top - pad), bottom = Math.min(H - edge / 2, r.bottom + pad), left = Math.max(edge / 2, r.left - pad), right = Math.min(W - edge / 2, r.right + pad);
    Object.assign(hole.style, { top: top + "px", left: left + "px", width: right - left + "px", height: Math.max(0, bottom - top) + "px" });
    const w = card.offsetWidth, h = card.offsetHeight, clampX = (x) => Math.max(edge, Math.min(W - w - edge, x)), clampY = (y) => Math.max(edge, Math.min(H - h - edge, y));
    const midX = clampX((left + right - w) / 2), midY = clampY((top + bottom - h) / 2);
    let x = midX, y = clampY(H - h - edge);
    if (bottom + gap + h <= H - edge) y = bottom + gap;
    else if (top - gap - h >= edge) y = top - gap - h;
    else if (right + gap + w <= W - edge) { x = right + gap; y = midY; }
    else if (left - gap - w >= edge) { x = left - gap - w; y = midY; }
    card.style.left = x + "px";
    card.style.top = y + "px";
  }

  function go(i) {
    if (i < 0 || i >= STEPS.length) return;
    idx = i;
    const s = STEPS[i], last = i === STEPS.length - 1;
    s.open();
    $("tuto-title").textContent = s.title;
    $("tuto-text").textContent = s.text;
    $("tuto-count").textContent = (i + 1) + " / " + STEPS.length;
    $("tuto-next").textContent = last ? "C'est parti !" : "Suivant";
    $("tuto-skip").hidden = last;
    $("tuto-back").hidden = i === 0;
    hole.classList.toggle("click", !!s.click);
    hole.disabled = !s.click;
    hole.setAttribute("aria-label", s.title);
    hole.tabIndex = -1;   // the keyboard uses "Suivant"
    const t = target();
    if (t) t.scrollIntoView({ block: "nearest" });
    watch.disconnect();
    if (t) watch.observe(t);
    watch.observe(document.body);
    place();
    $("tuto-next").focus({ preventScroll: true });
  }
  function next() {
    if (idx === STEPS.length - 1) close(); else go(idx + 1);
  }

  function onKey(e) {
    if (!box || box.hidden) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
    else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
      e.preventDefault();
      if ((e.key === "ArrowRight") !== (ROOT.dir === "rtl")) next(); else go(idx - 1);
    } else if (e.key === "Tab") {   // keep the focus inside the card
      const f = Array.from(card.querySelectorAll("button")).filter((b) => !b.hidden);
      const first = f[0], last = f[f.length - 1];
      if (!card.contains(document.activeElement)) { e.preventDefault(); first.focus(); }
      else if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    }
  }

  function show() {
    if (!box) { build(); watch = new ResizeObserver(place); }
    if (!box.hidden) return;
    opener = document.activeElement;
    localStorage.setItem(KEY, "done");   // seen once, whether finished or skipped
    ROOT.classList.add("tutoring");      // the update card and tips wait until the guide is closed
    before = { left: !$("left-panel").hidden, right: !$("side-panel").hidden };
    window.showView("notes");
    window.showHome();
    box.hidden = false;
    document.addEventListener("keydown", onKey, true);
    addEventListener("resize", place);
    addEventListener("scroll", place, true);
    go(0);
  }
  function close() {
    if (!box || box.hidden) return;
    box.hidden = true;
    watch.disconnect();
    ROOT.classList.remove("tutoring");
    document.removeEventListener("keydown", onKey, true);
    removeEventListener("resize", place);
    removeEventListener("scroll", place, true);
    // the window as it was, on the first screen
    window.showView("notes");
    panels("sessions", before.right);
    if (!before.left && window.LeftPanel) window.LeftPanel.close();
    if (opener && opener.focus && document.contains(opener)) opener.focus();
    opener = null;
  }

  window.openTutorial = show;
  // right after the first-launch guide closes, once
  document.addEventListener("nemos:welcome-closed", () => { if (localStorage.getItem(KEY) !== "done") show(); });
  const again = $("tutorial-again");
  if (again) again.addEventListener("click", () => { const s = $("setup"); if (s) s.hidden = true; show(); });
})();
