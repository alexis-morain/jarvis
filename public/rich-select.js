// Rich select: enhances a native <select> into a button + listbox (optionally with a logo, a short description and a "configured" dot).
// Every dropdown of the app goes through it (enhanceAll below), so they all share one design; only the AI menus pass `brand: true`
// to get the provider logos/descriptions. Other options are plain: just their label.
// The native <select> stays the source of truth (value, options, change event); the button + listbox mirror it.
// Descriptions are plain French text: i18n.js translates them as they appear in the page.
// Text always goes through textContent, never innerHTML (names can come from user-defined services).
// Optional per-<option> data: data-price (short text kept on the right of the row; data-free marks "Gratuit"),
// data-info (details shown in a bubble beside the open menu, on the right, or on the left when there is no room; #285).

(function () {
  const NS = "http://www.w3.org/2000/svg";
  // color: brand-ish background of the monogram; mono: letters shown; icon: inline SVG instead of letters
  const META = {
    gemini: { color: "#4285F4", mono: "G", desc: "Gratuit avec un compte Google" },
    openai: { color: "#10A37F", mono: "O" },
    anthropic: { color: "#C8643C", mono: "A", desc: "Claude" },
    mistral: { color: "#F2701A", mono: "M", desc: "Modèles français" },
    openrouter: { color: "#5B5FEF", mono: "OR", desc: "Des centaines de modèles" },
    ollama: { color: "#475569", icon: "computer", desc: "Sur ton ordinateur, sans internet" },
    custom: { color: "#64748B", mono: "+", desc: "Scaleway, Infomaniak ou ton propre serveur" },
    chrome: { color: "#E8912D", mono: "C", desc: "Rien à installer" },
    local: { color: "#0E9F78", icon: "computer", desc: "Sans envoyer ta voix sur internet" },
  };

  function computerIcon() {
    const svg = document.createElementNS(NS, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("width", "18");
    svg.setAttribute("height", "18");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "2");
    svg.setAttribute("stroke-linecap", "round");
    svg.setAttribute("stroke-linejoin", "round");
    svg.setAttribute("aria-hidden", "true");
    for (const [tag, attrs] of [["rect", { x: 3, y: 4, width: 18, height: 12, rx: 2 }], ["path", { d: "M8 20h8M12 16v4" }]]) {
      const el = document.createElementNS(NS, tag);
      for (const k in attrs) el.setAttribute(k, attrs[k]);
      svg.appendChild(el);
    }
    return svg;
  }

  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text) e.textContent = text;
    return e;
  }

  function logo(value, name, brand) {
    const m = brand ? META[value] : null;
    const d = el("span", "rich-select-logo");
    d.setAttribute("aria-hidden", "true");
    d.style.backgroundColor = m ? m.color : "#8A809E";
    if (m && m.icon) d.appendChild(computerIcon());
    else d.textContent = m ? m.mono : (String(name).trim().match(/[\p{L}\p{N}]/u) || ["•"])[0].toUpperCase();
    return d;
  }

  const fold = (s) => String(s).normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
  let uid = 0;

  // One bubble for the page: fixed, so it is never clipped, and beside the menu (not over it) so the other options stay readable.
  let bubble = null;
  function hideBubble() { if (bubble) bubble.hidden = true; }
  function showBubble(menu, item, text) {
    if (!text) { hideBubble(); return; }
    if (!bubble) { bubble = el("div", "rich-select-bubble"); bubble.setAttribute("aria-hidden", "true"); document.body.appendChild(bubble); }
    bubble.textContent = text;
    bubble.hidden = false;
    const m = menu.getBoundingClientRect(), r = item.getBoundingClientRect(), w = bubble.offsetWidth, h = bubble.offsetHeight;
    const vw = window.innerWidth, vh = window.innerHeight, gap = 8;
    const rtl = document.documentElement.dir === "rtl";
    const right = m.right + gap, leftSide = m.left - gap - w;
    const fitsRight = right + w <= vw - 8, fitsLeft = leftSide >= 8;
    // right first (left in rtl); the other side when it does not fit; else the side with more room, squeezed
    let x;
    if (rtl ? fitsLeft : fitsRight) x = rtl ? leftSide : right;
    else if (rtl ? fitsRight : fitsLeft) x = rtl ? right : leftSide;
    else x = Math.max(8, Math.min(vw - w - 8, vw - m.right >= m.left ? right : leftSide));
    // an item scrolled out of the menu is clamped to the menu's visible edge
    const y = Math.min(Math.max(r.top, m.top), m.bottom - 1);
    bubble.style.left = x + "px";
    bubble.style.top = Math.max(8, Math.min(y, vh - h - 8)) + "px";
  }

  // Accessible name from the wrapping/for label, without the text of the <option>s that a wrapping <label> also contains.
  function labelOf(select) {
    const lab = select.labels && select.labels[0];
    if (!lab) return "";
    let t = "";
    for (const n of lab.childNodes) if (n === select || (n.nodeType === 1 && n.contains(select))) continue; else t += n.textContent;
    return t.trim();
  }

  // opts: brand (true: provider logos/descriptions from META, monogram fallback; default: plain label only),
  // isConfigured(value) -> bool, descriptions: { value: "texte français" } overriding the defaults
  window.richSelect = function (select, opts) {
    if (!select || select.tagName !== "SELECT") return null;
    if (select._richSelect) return select._richSelect;
    const { brand = false, isConfigured = () => false, descriptions = {} } = opts || {};
    const id = "rs" + ++uid;
    const descOf = (v) => (v in descriptions ? descriptions[v] : brand && META[v] ? META[v].desc : "");

    const box = el("div", "rich-select-container");
    // Language names and user data (Notion bases, voices...) must not be machine-translated: the copy lives outside the select.
    if (select.hasAttribute("data-noi18n")) box.setAttribute("data-noi18n", "");
    select.parentNode.insertBefore(box, select);

    const btn = el("button", "rich-select-label");
    btn.type = "button";
    btn.id = id + "-btn";
    btn.setAttribute("aria-haspopup", "listbox");
    btn.setAttribute("aria-expanded", "false");
    btn.setAttribute("aria-controls", id + "-list");
    const aria = select.getAttribute("aria-label") || labelOf(select);
    const by = select.getAttribute("aria-labelledby");
    if (by) btn.setAttribute("aria-labelledby", by + " " + btn.id);   // the text on the page, then the chosen value
    else if (aria) btn.setAttribute("aria-label", aria);

    const list = el("div", "rich-select-dropdown");
    list.id = id + "-list";
    list.setAttribute("role", "listbox");
    list.tabIndex = -1;
    list.hidden = true;
    if (by) list.setAttribute("aria-labelledby", by);
    else if (btn.getAttribute("aria-label")) list.setAttribute("aria-label", btn.getAttribute("aria-label"));
    // Button first so a click on a wrapping <label> reaches it (the select is hidden).
    box.append(btn, list, select);
    if (select.hasAttribute("data-noi18n")) list.setAttribute("data-noi18n", "");

    // The button replaces the select for keyboard and screen readers; the select stays in the DOM for forms and logic.
    select.tabIndex = -1;
    select.setAttribute("aria-hidden", "true");
    select.classList.add("rich-select-native");

    let active = -1;
    const isOpen = () => !list.hidden;
    const items = () => [...list.querySelectorAll(".rich-select-item")];
    const enabled = (it) => it.getAttribute("aria-disabled") !== "true";

    function renderButton() {
      box.hidden = select.hidden;
      btn.disabled = select.disabled;
      if (select.title) btn.title = select.title; else btn.removeAttribute("title");
      const o = select.options[select.selectedIndex];
      const v = o ? o.value : "";
      const name = o ? o.text : "";
      btn.textContent = "";
      const text = el("span", "rich-select-label-text");
      text.appendChild(el("span", "rich-select-label-name", name));
      const d = descOf(v);
      if (d) text.appendChild(el("span", "rich-select-label-desc", d));
      if (brand) btn.append(logo(v, name, brand));
      btn.append(text);
      if (isConfigured(v)) {
        const dot = el("span", "rich-select-dot");
        dot.title = "Configuré";
        btn.appendChild(dot);
      }
      btn.appendChild(el("span", "rich-select-caret", "▾")).setAttribute("aria-hidden", "true");
    }

    function renderList() {
      list.textContent = "";
      let n = 0;
      for (const o of select.options) {
        if (o.hidden) continue;
        const it = el("div", "rich-select-item");
        it.id = id + "-o" + n++;
        it.setAttribute("role", "option");
        it.dataset.value = o.value;
        it.setAttribute("aria-selected", o.selected ? "true" : "false");
        if (o.disabled) it.setAttribute("aria-disabled", "true");
        const text = el("span", "rich-select-item-text");
        text.appendChild(el("span", "rich-select-item-name", o.text));
        const d = descOf(o.value);
        if (d) text.appendChild(el("span", "rich-select-item-desc", d));
        if (o.dataset.info) it.dataset.info = o.dataset.info;
        const status = el("span", "rich-select-item-status");
        if (isConfigured(o.value)) {
          const dot = el("span", "rich-select-dot");
          dot.title = "Configuré";
          status.appendChild(dot);
        }
        const check = el("span", "rich-select-check", o.selected ? "✓" : "");
        check.setAttribute("aria-hidden", "true");
        status.appendChild(check);
        if (brand) it.append(logo(o.value, o.text, brand));
        it.append(text);
        if (o.dataset.price) {
          const price = el("span", "rich-select-item-price" + ("free" in o.dataset ? " free" : ""), o.dataset.price);
          price.setAttribute("data-noi18n", "");
          it.append(price);
        }
        it.append(status);
        list.appendChild(it);
      }
      if (isOpen()) setActive(Math.min(Math.max(active, 0), items().length - 1), false);
    }

    function render() { renderButton(); renderList(); }

    function setActive(i, scroll = true) {
      const all = items();
      active = i;
      for (let k = 0; k < all.length; k++) all[k].classList.toggle("rich-select-highlighted", k === i);
      if (all[i]) {
        list.setAttribute("aria-activedescendant", all[i].id);
        if (scroll) all[i].scrollIntoView({ block: "nearest" });
        if (isOpen()) showBubble(list, all[i], all[i].dataset.info);
      } else { list.removeAttribute("aria-activedescendant"); hideBubble(); }
    }

    function move(from, step) {
      const all = items();
      for (let i = from + step; i >= 0 && i < all.length; i += step) if (enabled(all[i])) return i;
      return from;
    }

    function position() {
      const r = btn.getBoundingClientRect();
      const below = window.innerHeight - r.bottom - 8, above = r.top - 8;
      const up = below < 200 && above > below;
      const room = Math.max(120, Math.min(320, up ? above : below));
      list.style.left = r.left + "px";
      list.style.width = r.width + "px";
      list.style.maxHeight = room + "px";
      if (up) { list.style.top = "auto"; list.style.bottom = window.innerHeight - r.top + 4 + "px"; }
      else { list.style.bottom = "auto"; list.style.top = r.bottom + 4 + "px"; }
      const cur = items()[active];
      if (cur) showBubble(list, cur, cur.dataset.info);
    }

    function open(focusLast) {
      if (isOpen() || select.disabled) return;
      renderList();
      // Moved to <body> while open: an ancestor with its own stacking context or overflow (mail window, hover pill) could otherwise hide it.
      document.body.appendChild(list);
      list.hidden = false;
      btn.setAttribute("aria-expanded", "true");
      position();
      const all = items();
      let i = all.findIndex((it) => it.getAttribute("aria-selected") === "true");
      if (i < 0 || !enabled(all[i])) i = move(-1, 1);
      if (focusLast) i = move(all.length, -1);
      setActive(i);
      list.focus({ preventScroll: true });
      window.addEventListener("resize", position);
      window.addEventListener("scroll", onScroll, true);
    }

    function onScroll(e) { if (!list.contains(e.target)) position(); }

    function close(refocus) {
      if (!isOpen()) return;
      list.hidden = true;
      hideBubble();
      box.appendChild(list);
      btn.setAttribute("aria-expanded", "false");
      window.removeEventListener("resize", position);
      window.removeEventListener("scroll", onScroll, true);
      if (refocus) btn.focus();
    }

    function choose(it) {
      if (!it || !enabled(it)) return;
      const changed = select.value !== it.dataset.value;
      select.value = it.dataset.value; // patched setter re-renders
      close(true);
      if (changed) select.dispatchEvent(new Event("change", { bubbles: true }));
    }

    btn.addEventListener("click", () => (isOpen() ? close(true) : open()));
    btn.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); open(e.key === "ArrowUp"); }
    });

    // The list sits in <body> while open and its items are re-rendered by the pick: "click outside" handlers of the popup
    // holding the select would see a detached target and close it (#338). The pick is the click's only meaning.
    list.addEventListener("click", (e) => { e.stopPropagation(); choose(e.target.closest(".rich-select-item")); });
    list.addEventListener("mousemove", (e) => {
      const it = e.target.closest(".rich-select-item");
      if (it && enabled(it)) { const i = items().indexOf(it); if (i !== active) setActive(i, false); }
    });
    list.addEventListener("keydown", (e) => {
      const all = items();
      switch (e.key) {
        case "ArrowDown": e.preventDefault(); setActive(move(active, 1)); return;
        case "ArrowUp": e.preventDefault(); setActive(move(active, -1)); return;
        case "Home": e.preventDefault(); setActive(move(-1, 1)); return;
        case "End": e.preventDefault(); setActive(move(all.length, -1)); return;
        case "Enter": case " ": e.preventDefault(); choose(all[active]); return;
        case "Escape": e.preventDefault(); e.stopPropagation(); close(true); return;
        case "Tab": close(true); return; // focus is on the button: the browser then moves on from it
      }
      if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
        const c = fold(e.key);
        for (let k = 1; k <= all.length; k++) {
          const i = (active + k + all.length) % all.length;
          if (enabled(all[i]) && fold(all[i].querySelector(".rich-select-item-name").textContent).startsWith(c)) { e.preventDefault(); setActive(i); return; }
        }
      }
    });
    list.addEventListener("focusout", (e) => { if (!box.contains(e.relatedTarget) && !list.contains(e.relatedTarget)) close(false); });
    document.addEventListener("mousedown", (e) => { if (isOpen() && !box.contains(e.target) && !list.contains(e.target)) close(false); });

    // Programmatic changes: `select.value = x` is a property, not an attribute, so patch it on this instance.
    const nativeValue = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value");
    const nativeIndex = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "selectedIndex");
    Object.defineProperty(select, "value", {
      configurable: true,
      get() { return nativeValue.get.call(this); },
      set(v) { nativeValue.set.call(this, v); render(); },
    });
    Object.defineProperty(select, "selectedIndex", {
      configurable: true,
      get() { return nativeIndex.get.call(this); },
      set(v) { nativeIndex.set.call(this, v); render(); },
    });
    select.addEventListener("change", render);
    new MutationObserver(render).observe(select, {
      childList: true, subtree: true, characterData: true,
      attributes: true, attributeFilter: ["hidden", "disabled", "selected", "value", "label", "title"],
    });

    render();
    const api = { refresh: render, open, close };
    select._richSelect = api;
    return api;
  };

  // Enhances every plain <select> under root (opt out with data-native). The AI menus are enhanced earlier, with brand: true.
  window.richSelect.enhanceAll = function (root) {
    for (const s of (root || document).querySelectorAll("select:not([data-native])")) window.richSelect(s);
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", () => window.richSelect.enhanceAll());
  else window.richSelect.enhanceAll();
})();
