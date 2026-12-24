// The "Design" window (left panel, Agents): named colours, text styles, and the elements the user adds to them (radius,
// shadow, button, card, imported HTML…). It is saved as it is changed (design.rs); Nemos follows it in its documents.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // the user's own words
  const btn = (cls, text, act) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", act); return b; };
  const { call, windowOf, chooseFile } = window.Artefacts;

  // design.rs has the same styles, for the AI
  const TEXTS = [["title", "Titre", 40, 700], ["h1", "Titre 1", 32, 700], ["h2", "Titre 2", 24, 600], ["h3", "Titre 3", 20, 600], ["h4", "Titre 4", 18, 600], ["h5", "Titre 5", 16, 600],
    ["subtitle", "Sous-titre", 18, 400], ["text", "Texte", 16, 400], ["small", "Petit texte", 14, 400], ["caption", "Légende", 12, 400]];
  const WEIGHTS = [[300, "Fin"], [400, "Normal"], [500, "Moyen"], [600, "Demi-gras"], [700, "Gras"], [900, "Très gras"]];
  const FONTS = ["Arial", "Bahnschrift", "Calibri", "Cambria", "Candara", "Century Gothic", "Consolas", "Constantia", "Corbel", "Courier New", "Franklin Gothic Medium", "Garamond", "Georgia", "Helvetica", "Impact", "Inter", "Palatino Linotype", "Segoe UI", "Tahoma", "Times New Roman", "Trebuchet MS", "Verdana"];
  const GROUPS = [
    ["Identité", [["logo", "Logo"], ["tone", "Ton et remarques"]]],
    ["Styles", [["radius", "Arrondi"], ["shadow", "Ombre"], ["border", "Bordure"]]],
    ["Composants", [["button", "Bouton"], ["nav", "Navigation"], ["section", "Section"], ["badge", "Pastille"], ["card", "Carte"], ["highlight", "Bloc de mise en avant"], ["banner", "Bandeau"], ["table", "Tableau"], ["form", "Formulaire"], ["html", "Composant HTML"]]],
  ];
  const LABEL = Object.fromEntries(GROUPS.flatMap((g) => g[1]));
  const COLOR_NAMES = ["Principale", "Secondaire", "Accent", "Fond", "Texte"];
  const START = ["#5a2fd6", "#ec608e", "#ff9240", "#faf8ff", "#1f1835", "#2fb36d", "#2350b5", "#f59e0b"];

  const win = windowOf("design-box", "Design"), status = el("p", "ok-msg design-saved");
  status.setAttribute("role", "status");
  win.title.textContent = "Design";
  win.title.after(status);
  let d = null, openId = "", adding = "", extra = new Set(), redraw = [];

  // ---- saving: a moment after the last change, one at a time, and at once when the window closes ----
  let timer = 0, chain = Promise.resolve();
  function push() {
    clearTimeout(timer); timer = 0;
    const body = JSON.parse(JSON.stringify(d));
    chain = chain.then(async () => {
      const r = await call("/api/charte", body);
      status.textContent = T(r.error || "✓ Enregistré.");
      status.classList.toggle("warn", !!r.error);
    });
  }
  function changed() {
    for (const f of redraw) f();
    status.textContent = "";
    clearTimeout(timer); timer = setTimeout(push, 600);
  }
  new MutationObserver(() => { if (win.modal.hidden && timer) push(); }).observe(win.modal, { attributes: true, attributeFilter: ["hidden"] });
  addEventListener("pagehide", () => { if (timer) push(); });

  const newId = (p, list) => { let n = 1; while (list.some((x) => x.id === p + n)) n++; return p + n; };
  const colorOf = (id) => { const c = d.colors.find((x) => x.id === id); return c ? c.hex : ""; };
  const elementOf = (id) => d.elements.find((x) => x.id === id);
  const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  // black or white, whichever reads best on it
  function onColor(hex) {
    const [r, g, b] = rgb(hex).map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 ? "#000000" : "#ffffff";
  }

  // ---- the colour picker: saturation and brightness on a square, the hue on a bar, the exact value beside ----
  const toHsv = (hex) => {
    const [r, g, b] = rgb(hex).map((v) => v / 255), max = Math.max(r, g, b), c = max - Math.min(r, g, b);
    const h = !c ? 0 : max === r ? ((g - b) / c + 6) % 6 : max === g ? (b - r) / c + 2 : (r - g) / c + 4;
    return [h * 60, max ? c / max : 0, max];
  };
  const toHex = (h, s, v) => "#" + [5, 3, 1].map((n) => { const k = (n + h / 60) % 6; return Math.round(255 * (v - v * s * Math.max(0, Math.min(k, 4 - k, 1)))).toString(16).padStart(2, "0"); }).join("");
  function picker(hex, onPick) {
    let [h, s, v] = toHsv(hex);
    const box = el("div", "cp"), square = el("div", "cp-square"), dot = el("span", "cp-dot"), hue = el("input", "cp-hue"), code = own("input", "cp-code");
    square.tabIndex = 0;
    square.setAttribute("role", "slider");
    square.setAttribute("aria-label", T("Saturation et luminosité (flèches du clavier)"));
    hue.type = "range"; hue.min = 0; hue.max = 359; hue.setAttribute("aria-label", T("Teinte"));
    code.maxLength = 7; code.spellcheck = false; code.setAttribute("aria-label", T("Code de la couleur"));
    function draw(typed) {
      const now = toHex(h, s, v);
      square.style.backgroundColor = toHex(h, 1, 1);
      square.setAttribute("aria-valuenow", Math.round(v * 100));
      square.setAttribute("aria-valuetext", Math.round(s * 100) + " %, " + Math.round(v * 100) + " %");
      dot.style.left = s * 100 + "%"; dot.style.top = (1 - v) * 100 + "%"; dot.style.background = now;
      hue.value = h;
      if (!typed) code.value = now;
      return now;
    }
    const pick = (typed) => onPick(draw(typed));
    const at = (e) => {
      const r = square.getBoundingClientRect(), part = (n) => Math.max(0, Math.min(1, n));
      s = part((e.clientX - r.left) / r.width); v = 1 - part((e.clientY - r.top) / r.height); pick();
    };
    square.addEventListener("pointerdown", (e) => { square.setPointerCapture(e.pointerId); at(e); });
    square.addEventListener("pointermove", (e) => { if (square.hasPointerCapture(e.pointerId)) at(e); });
    square.addEventListener("keydown", (e) => {
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key], by = e.shiftKey ? 0.1 : 0.02;
      if (!step) return;
      e.preventDefault();
      s = Math.max(0, Math.min(1, s + step[0] * by)); v = Math.max(0, Math.min(1, v + step[1] * by)); pick();
    });
    hue.addEventListener("input", () => { h = +hue.value; pick(); });
    code.addEventListener("input", () => {
      let c = code.value.trim().toLowerCase().replace(/^#?/, "#");
      if (/^#[0-9a-f]{3}$/.test(c)) return;   // the start of a longer one, perhaps: read when leaving the field
      if (/^#[0-9a-f]{6}$/.test(c)) { [h, s, v] = toHsv(c); pick(true); }
    });
    code.addEventListener("change", () => {
      const c = code.value.trim().toLowerCase().replace(/^#?/, "#");
      if (/^#[0-9a-f]{3}$/.test(c)) { [h, s, v] = toHsv("#" + [...c.slice(1)].map((x) => x + x).join("")); pick(); } else draw();
    });
    const side = el("div", "cp-side");
    side.append(hue, code);
    if (window.EyeDropper) side.append(btn("btn-ghost small", "Pipette", async () => { try { [h, s, v] = toHsv((await new EyeDropper().open()).sRGBHex.toLowerCase()); pick(); } catch (_) { /* given up */ } }));
    square.append(dot);
    box.append(square, side);
    draw();
    return box;
  }

  // ---- small fields ----
  function field(label, input) { const l = el("label", "design-field"); l.append(el("span", "", label), input); return l; }
  function textField(o, key, label, max) {
    const i = own("input"); i.value = o[key] || ""; i.maxLength = max;
    i.addEventListener("input", () => { o[key] = i.value; changed(); });
    return field(label, i);
  }
  function number(o, key, label, min, max, unit) {
    const i = el("input"), wrap = el("span", "design-number");
    i.type = "number"; i.min = min; i.max = max; i.value = o[key];
    i.addEventListener("input", () => { if (i.value === "" || !i.checkValidity()) return; o[key] = Math.round(+i.value); changed(); });
    i.addEventListener("change", () => { i.value = o[key]; });
    wrap.append(i, own("span", "muted small", unit));
    return field(label, wrap);
  }
  function choice(o, key, label, options) {   // options: [value, text, the user's own name]
    const s = el("select");
    for (const [value, text, mine] of options) { const p = el("option", "", mine ? text : T(text)); p.value = value; p.dataset.noi18n = ""; s.append(p); }
    s.value = o[key];
    s.addEventListener("change", () => { o[key] = typeof o[key] === "number" ? +s.value : s.value; changed(); });
    return field(label, s);
  }
  const colorChoice = (o, key, label, none) => choice(o, key, label, [["", none], ...d.colors.map((c) => [c.id, c.name || c.hex, true])]);
  const styleChoice = (o, kind, label) => choice(o, kind, label, [["", "Aucun"], ...d.elements.filter((e) => e.kind === kind).map((e) => [e.id, e.name || T(LABEL[kind]), true])]);

  // ---- how things look ----
  const shadowCss = (e) => { const [r, g, b] = rgb(colorOf(e.color) || "#000000"); return `${e.x}px ${e.y}px ${e.blur}px rgba(${r},${g},${b},${e.opacity / 100})`; };
  const borderCss = (e) => `${e.width}px ${e.line} ${colorOf(e.color) || "#000000"}`;
  function dress(node, style, color) {   // a text style; the smaller ones stand for those that are not there
    const near = { h2: ["h2", "h1", "title"], h4: ["h4", "h5", "h3", "h2"], text: ["text", "small"] }[style] || [style];
    const t = near.map((s) => d.texts.find((x) => x.style === s)).find(Boolean);
    if (!t) return node;
    Object.assign(node.style, { fontFamily: (t.font ? '"' + t.font.replace(/["\\]/g, "") + '", ' : "") + "var(--police-texte)", fontSize: Math.min(t.size, 48) + "px", fontWeight: t.weight, lineHeight: t.line / 100, color: color || colorOf(t.color) || "" });
    return node;
  }
  function look(node, e) {
    const bg = colorOf(e.bg), r = elementOf(e.radius), b = elementOf(e.border), s = elementOf(e.shadow);
    const fg = colorOf(e.fg) || (bg ? onColor(bg) : "");
    Object.assign(node.style, { background: bg || "transparent", color: fg, borderRadius: (r ? r.value : 0) + "px", border: b ? borderCss(b) : "none", boxShadow: s ? shadowCss(s) : "none", padding: e.padding + "px" });
    return fg;
  }
  function component(e) {
    const box = el("div", "dz dz-" + e.kind), fg = look(box, e);
    const say = (style, text, tag = "span") => dress(el(tag, "", text), style, fg);
    if (e.kind === "button") { box.style.padding = `${Math.round(e.padding / 2)}px ${e.padding}px`; box.append(say("text", "Continuer")); }
    else if (e.kind === "badge") { box.style.padding = `${Math.round(e.padding / 3)}px ${e.padding}px`; box.append(say("small", "Nouveau")); }
    else if (e.kind === "nav") {
      if (d.logo) { const i = el("img"); i.src = d.logo; i.alt = ""; box.append(i); }
      for (const t of ["Accueil", "Services", "Contact"]) box.append(say("text", t));
    } else if (e.kind === "table") {
      const line = colorOf(e.fg) || "var(--line)", t = el("table");
      for (const [i, row] of [["Nom", "Date", "Prix"], ["Atelier", "12/03", "90 €"], ["Suivi", "28/03", "60 €"]].entries()) {
        const tr = el("tr");
        for (const c of row) { const x = say("text", c, i ? "td" : "th"); if (!i) x.style.fontWeight = 700; else x.style.borderTop = "1px solid " + line; tr.append(x); }
        t.append(tr);
      }
      box.append(t);
    } else if (e.kind === "form") {
      box.append(say("text", "Ton e-mail"));
      const i = el("span", "dz-input"), b = elementOf(e.border), r = elementOf(e.radius);
      if (b) i.style.border = borderCss(b);
      if (r) i.style.borderRadius = Math.min(r.value, 24) + "px";
      const send = d.elements.find((x) => x.kind === "button");
      box.append(i, send ? component(send) : say("text", "Envoyer"));
    } else {
      box.append(say(e.kind === "highlight" ? "h4" : "h2", { card: "Une carte", section: "Une section", banner: "Une annonce importante", highlight: "À retenir" }[e.kind], "strong"), say("text", "Un court texte pour voir le résultat."));
    }
    return box;
  }
  function htmlFrame(code) {
    const f = el("iframe", "design-frame");
    f.setAttribute("sandbox", "");   // imported code: nothing runs, nothing is fetched, and no click reaches it (style.css)
    f.tabIndex = -1; f.title = T("Aperçu du composant");
    f.srcdoc = '<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; img-src data:; font-src data:">' + code;
    return f;
  }
  function preview(e) {
    const at = el("div", "design-preview");
    const draw = () => {
      if (e.kind === "html") { if (at.dataset.code !== e.code) { at.dataset.code = e.code; at.replaceChildren(e.code ? htmlFrame(e.code) : el("p", "muted small", "Importe un fichier ou colle du code.")); } return; }
      if (["radius", "shadow", "border"].includes(e.kind)) {
        const s = el("span", "design-sample");
        if (e.kind === "radius") s.style.borderRadius = e.value + "px"; else if (e.kind === "shadow") s.style.boxShadow = shadowCss(e); else s.style.border = borderCss(e);
        at.replaceChildren(s);
      } else at.replaceChildren(component(e));
    };
    draw(); redraw.push(draw);
    return at;
  }

  // ---- the page ----
  const toggle = (id) => { openId = openId === id ? "" : id; render(id); };
  function head(title, add, id) {
    const h = el("div", "design-head"); h.append(el("h3", "", title));
    if (add) { const b = btn("link-btn", add, () => { adding = adding === id ? "" : id; render(); }); b.setAttribute("aria-expanded", String(adding === id)); h.append(b); }
    return h;
  }
  function editor(...parts) { const e = el("div", "design-editor"); e.append(...parts); return e; }

  function colors() {
    const s = el("section", "design-section"), grid = el("div", "design-colors");
    s.append(head("Couleurs"), grid);
    d.colors.forEach((c, i) => {
      const b = btn("design-color", null, () => toggle(c.id)), swatch = el("span", "design-swatch"), name = own("b"), code = own("span", "muted small");
      b.dataset.key = c.id; b.setAttribute("aria-expanded", String(openId === c.id));
      const draw = () => { swatch.style.background = c.hex; name.textContent = c.name || c.hex; code.textContent = c.name ? c.hex : ""; };
      draw(); redraw.push(draw);
      if (!i) swatch.append(el("span", "design-main", "Principale"));
      b.append(swatch, name, code); grid.append(b);
    });
    if (d.colors.length < 24) {
      const add = btn("design-color design-plus", null, () => {
        const n = d.colors.length, id = newId("c", d.colors);
        d.colors.push({ id, name: COLOR_NAMES[n] ? T(COLOR_NAMES[n]) : T("Couleur") + " " + (n + 1), hex: START[n % START.length] });
        openId = id; changed(); render(id);
      });
      add.append(el("span", "design-swatch", "+"), el("b", "", "Ajouter une couleur"));
      grid.append(add);
    }
    const c = d.colors.find((x) => x.id === openId);
    if (c) {
      const side = el("div", "design-fields");
      side.append(textField(c, "name", "Nom", 60));
      if (d.colors[0] !== c) side.append(btn("link-btn", "En faire la couleur principale", () => { d.colors = [c, ...d.colors.filter((x) => x !== c)]; changed(); render(c.id); }));
      side.append(btn("link-btn design-remove", "Retirer cette couleur", () => {
        d.colors = d.colors.filter((x) => x !== c);
        for (const x of [...d.texts, ...d.elements]) for (const k of ["color", "bg", "fg"]) if (x[k] === c.id) x[k] = "";
        openId = ""; changed(); render();
      }));
      s.append(editor(picker(c.hex, (hex) => { c.hex = hex; changed(); }), side));
    }
    return s;
  }

  function texts() {
    const s = el("section", "design-section"), missing = TEXTS.filter((t) => !d.texts.some((x) => x.style === t[0]));
    s.append(head("Textes", missing.length ? "Ajouter un style" : "", "text"));
    if (adding === "text") s.append(chips(missing.map(([style, label, size, weight]) => [label, () => {
      d.texts.push({ style, font: (d.texts.find((t) => t.style === (["small", "caption"].includes(style) ? "text" : "title")) || {}).font || "", size, weight, line: 130, color: "" });
      d.texts.sort((a, b) => TEXTS.findIndex((t) => t[0] === a.style) - TEXTS.findIndex((t) => t[0] === b.style));
      adding = ""; openId = "text-" + style; changed(); render(openId);
    }])));
    const list = el("div", "design-list");
    for (const t of d.texts) {
      const label = TEXTS.find((x) => x[0] === t.style)[1], id = "text-" + t.style, b = btn("design-row", null, () => toggle(id)), sample = el("span", "design-text", label), meta = own("span", "muted small");
      b.dataset.key = id; b.setAttribute("aria-expanded", String(openId === id));
      const draw = () => { dress(sample, t.style); meta.textContent = [t.font || T("Police du système"), t.size + " px"].join(" · "); };
      draw(); redraw.push(draw);
      b.append(sample, meta); list.append(b);
      if (openId !== id) continue;
      const f = el("div", "design-fields"), font = textField(t, "font", "Police", 100);
      font.querySelector("input").setAttribute("list", "design-fonts");
      font.querySelector("input").placeholder = T("Police du système");
      f.append(font, number(t, "size", "Taille", 6, 200, "px"), choice(t, "weight", "Graisse", WEIGHTS.some((w) => w[0] === t.weight) ? WEIGHTS : [...WEIGHTS, [t.weight, String(t.weight), true]]), number(t, "line", "Interligne", 80, 300, "%"), colorChoice(t, "color", "Couleur", "Automatique"),
        btn("link-btn design-remove", "Retirer ce style", () => { d.texts = d.texts.filter((x) => x !== t); openId = ""; changed(); render(); }));
      list.append(editor(f));
    }
    s.append(list);
    return s;
  }

  function chips(list) {
    const box = el("div", "design-chips");
    for (const [label, act] of list) box.append(btn("pill-btn", label, act));
    return box;
  }

  function add(kind) {
    adding = "";
    if (kind === "logo" || kind === "tone") { extra.add(kind); openId = kind; return render(kind); }
    const [main, second] = d.colors, same = d.elements.filter((e) => e.kind === kind).length, first = (k) => (d.elements.find((e) => e.kind === k) || {}).id || "";
    const e = { id: newId("e", d.elements), kind, name: T(LABEL[kind]) + (same ? " " + (same + 1) : "") };
    if (kind === "radius") e.value = [8, 16, 999][same] || 8;
    else if (kind === "shadow") Object.assign(e, { x: 0, y: 4, blur: 16, opacity: 15, color: "" });
    else if (kind === "border") Object.assign(e, { width: 1, line: "solid", color: main ? main.id : "" });
    else if (kind === "html") e.code = "";
    else {
      const strong = ["button", "badge", "banner"].includes(kind) && main;
      Object.assign(e, { bg: strong ? (same && second ? second : main).id : "", fg: "", radius: first("radius"), border: strong ? "" : first("border"), shadow: kind === "card" ? first("shadow") : "", padding: { button: 20, badge: 12, table: 12 }[kind] || 24 });
    }
    d.elements.push(e);
    openId = e.id; changed(); render(e.id);
  }

  function fieldsOf(e) {
    const f = el("div", "design-fields");
    f.append(textField(e, "name", "Nom", 60));
    if (e.kind === "radius") f.append(number(e, "value", "Arrondi", 0, 999, "px"));
    else if (e.kind === "shadow") f.append(number(e, "x", "Décalage horizontal", -100, 100, "px"), number(e, "y", "Décalage vertical", -100, 100, "px"), number(e, "blur", "Flou", 0, 200, "px"), number(e, "opacity", "Opacité", 0, 100, "%"), colorChoice(e, "color", "Couleur", "Noir"));
    else if (e.kind === "border") f.append(number(e, "width", "Épaisseur", 0, 20, "px"), choice(e, "line", "Trait", [["solid", "Plein"], ["dashed", "Tirets"], ["dotted", "Points"]]), colorChoice(e, "color", "Couleur", "Noir"));
    else if (e.kind === "html") {
      const code = own("textarea"), msg = el("p", "warn");
      code.rows = 6; code.maxLength = 50000; code.value = e.code; code.spellcheck = false; code.placeholder = T("Colle ici le code HTML du composant, avec son style");
      code.addEventListener("input", () => { e.code = code.value; changed(); });
      msg.setAttribute("role", "status");
      f.append(btn("btn-ghost small", "Importer un fichier HTML", async () => {
        const file = await chooseFile([".html", ".htm", ".svg"]);
        if (!file) return;
        const text = file.size > 200000 ? "" : await file.text();
        if (!text || text.length > 50000) { msg.textContent = T("Ce fichier est trop long."); return; }
        msg.textContent = ""; e.code = code.value = text; changed();
      }));
      const wide = field("Code", code); wide.classList.add("wide");
      f.append(msg, wide);
    } else f.append(colorChoice(e, "bg", "Fond", "Aucun"), colorChoice(e, "fg", "Texte", "Automatique"), styleChoice(e, "radius", "Arrondi"), styleChoice(e, "border", "Bordure"), styleChoice(e, "shadow", "Ombre"), number(e, "padding", "Espace intérieur", 0, 120, "px"));
    f.append(btn("link-btn design-remove", "Retirer cet élément", () => {
      d.elements = d.elements.filter((x) => x !== e);
      for (const x of d.elements) for (const k of ["radius", "border", "shadow"]) if (x[k] === e.id) x[k] = "";
      openId = ""; changed(); render();
    }));
    return f;
  }

  function logo() {
    const s = el("section", "design-section"), at = el("div", "design-preview"), msg = el("p", "warn");
    msg.setAttribute("role", "status");
    if (d.logo) { const i = el("img", "design-logo"); i.src = d.logo; i.alt = T("Ton logo"); at.append(i); } else at.append(el("p", "muted small", "Une image .png, .jpg, .webp ou .svg, de 500 Ko au plus."));
    const pick = btn("btn-ghost small", d.logo ? "Changer de logo" : "Importer un logo", async () => {
      const file = await chooseFile([".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg"], "image/*");
      if (!file) return;
      const type = { png: "png", jpg: "jpeg", jpeg: "jpeg", webp: "webp", gif: "gif", svg: "svg+xml" }[file.name.split(".").pop().toLowerCase()];
      if (!type) { msg.textContent = T("Choisis une image .png, .jpg, .webp ou .svg."); return; }
      if (file.size > 500000) { msg.textContent = T("Cette image dépasse 500 Ko."); return; }
      const data = await new Promise((ok) => { const r = new FileReader(); r.onload = () => ok(String(r.result)); r.onerror = () => ok(""); r.readAsDataURL(file); });
      const url = "data:image/" + type + ";base64," + data.split(",")[1], test = new Image();
      test.src = url;
      try { await test.decode(); } catch (_) { msg.textContent = T("Cette image est illisible."); return; }
      d.logo = url; changed(); render("logo");
    });
    pick.dataset.key = "logo";
    const acts = el("div", "design-acts");
    acts.append(pick, btn("link-btn design-remove", "Retirer le logo", () => { d.logo = ""; extra.delete("logo"); changed(); render(); }));
    s.append(head("Logo"), at, msg, acts);
    return s;
  }
  function tone() {
    const s = el("section", "design-section"), f = el("div", "design-fields");
    for (const [key, label, max, rows] of [["tone", "Ton des textes", 500, 2], ["notes", "Remarques", 2000, 3]]) {
      const t = own("textarea"); t.rows = rows; t.maxLength = max; t.value = d[key];
      if (key === "tone") t.dataset.key = "tone";
      t.addEventListener("input", () => { d[key] = t.value; changed(); });
      const l = field(label, t); l.classList.add("wide"); f.append(l);
    }
    f.append(btn("link-btn design-remove", "Retirer cet élément", () => { d.tone = d.notes = ""; extra.delete("tone"); changed(); render(); }));
    s.append(head("Ton et remarques"), f);
    return s;
  }

  const SMALL = ["radius", "shadow", "border", "button", "badge"];
  function elements() {
    const out = [];
    for (const [group, kinds] of GROUPS.slice(1)) {
      const rank = (e) => kinds.findIndex((k) => k[0] === e.kind) + (SMALL.includes(e.kind) ? 0 : 100);   // the small ones side by side, first
      const mine = d.elements.filter((e) => kinds.some((k) => k[0] === e.kind)).sort((a, b) => rank(a) - rank(b));
      if (!mine.length) continue;
      const s = el("section", "design-section"), list = el("div", "design-elements");
      s.append(head(group), list);
      for (const e of mine) {
        const on = openId === e.id, card = el("div", "design-element" + (on ? " open" : SMALL.includes(e.kind) ? "" : " wide")), b = btn("design-name", null, () => toggle(e.id)), name = own("b"), kind = el("span", "muted small", LABEL[e.kind]);
        const draw = () => { name.textContent = e.name || T(LABEL[e.kind]); kind.hidden = name.textContent === T(LABEL[e.kind]); };
        b.dataset.key = e.id; b.setAttribute("aria-expanded", String(on));
        draw(); redraw.push(draw);
        b.append(name, kind, el("span", "link-btn", on ? "Fermer" : "Modifier"));
        card.append(preview(e), b);
        if (on) card.append(editor(fieldsOf(e)));
        list.append(card);
      }
      out.push(s);
    }
    return out;
  }

  function adder() {
    const s = el("section", "design-section design-add"), b = btn("btn-ghost", "+ Ajouter un élément", () => { adding = adding === "element" ? "" : "element"; render("add"); });
    b.dataset.key = "add"; b.setAttribute("aria-expanded", String(adding === "element"));
    s.append(b);
    if (adding === "element") {
      for (const [group, kinds] of GROUPS) {
        const free = kinds.filter(([k]) => !(k === "logo" && (d.logo || extra.has(k))) && !(k === "tone" && (d.tone || d.notes || extra.has(k))));
        if (free.length) s.append(el("p", "muted small", group), chips(free.map(([k, label]) => [label, () => add(k)])));
      }
    }
    return s;
  }

  // `key`: what keeps the focus once the page is drawn again
  function render(key) {
    const top = win.body.scrollTop;
    redraw = [];
    const fonts = el("datalist"); fonts.id = "design-fonts";
    for (const f of FONTS) { const o = el("option"); o.value = f; fonts.append(o); }
    const parts = [el("p", "muted small", "Nemos suit ce design quand il fabrique un document ou une maquette dans le Dialogue."), colors(), texts()];
    if (d.logo || extra.has("logo")) parts.push(logo());
    parts.push(...elements());
    if (d.tone || d.notes || extra.has("tone")) parts.push(tone());
    win.body.replaceChildren(fonts, ...parts, adder());
    win.body.scrollTop = top;
    if (window.richSelect) window.richSelect.enhanceAll(win.body);
    const at = key && win.body.querySelector(`[data-key="${CSS.escape(key)}"]`);
    if (at) { at.focus({ preventScroll: true }); (at.closest(".design-element, .design-section") || at).scrollIntoView({ block: "nearest" }); }
  }

  window.openDesign = async () => {
    await chain;   // the last change is written before it is read again
    const r = await call("/api/charte");
    openId = adding = ""; extra = new Set(); status.textContent = "";
    if (r.error) win.body.replaceChildren(el("p", "warn", r.error)); else { d = r; render(); }
    win.modal.hidden = false;
    win.body.scrollTop = 0;
  };
})();
