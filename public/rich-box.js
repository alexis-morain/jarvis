// The boxes whose text goes to an AI: <textarea data-rich> becomes an editable box that grows, wraps, and formats while
// typing ("- " lists, # titles, ** or Ctrl + B bold, * or Ctrl + U underlined). `value` reads and writes Markdown,
// so the pages keep using the box as a field.
// data-rich="send": Enter sends the form, Shift + Enter goes to the next line. data-improve: a button that rewrites the request.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const EMPTY = "<p><br></p>";

  function caretToEnd(box) {
    const r = document.createRange();
    r.selectNodeContents(box.lastElementChild || box);
    r.collapse(false);
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(r);
  }

  function upgrade(ta) {
    const box = document.createElement("div");
    for (const a of ta.attributes) if (!["rows", "data-rich", "data-improve"].includes(a.name)) box.setAttribute(a.name, a.value);
    box.classList.add("rich-box");
    box.contentEditable = "true";
    box.spellcheck = true;
    box.setAttribute("role", "textbox");
    box.setAttribute("aria-multiline", "true");
    if (ta.rows > 1) box.style.minHeight = ta.rows * 1.5 + "em";
    let fresh = true;   // text put there by the page: the next focus() goes to its end
    const { refreshPlaceholder } = wireMarkdown(box);
    Object.defineProperty(box, "value", {
      get: () => htmlToMd(box).trim() ? htmlToMd(box) : "",
      set: (v) => { box.innerHTML = String(v || "").trim() ? mdToHtml(v) : EMPTY; fresh = true; refreshPlaceholder(); },
    });
    const focus = box.focus.bind(box);
    box.focus = (o) => { focus(o); if (fresh) caretToEnd(box); fresh = false; };
    box.addEventListener("input", () => { fresh = false; });
    box.addEventListener("pointerdown", () => { fresh = false; });
    box.addEventListener("keydown", (e) => {
      if (e.isComposing) return;
      if ((e.ctrlKey || e.metaKey) && !e.altKey && /^[ui]$/i.test(e.key)) { e.preventDefault(); document.execCommand("italic"); return; }
      if (e.key !== "Enter" || e.ctrlKey || e.metaKey) return;
      if (ta.dataset.rich === "send" && !e.shiftKey) {
        e.preventDefault();
        const form = box.closest("form");
        if (form) form.requestSubmit();
      } else if (e.shiftKey) { e.preventDefault(); document.execCommand("insertParagraph"); }   // a list goes on, too
    });
    ta.replaceWith(box);
    box.value = ta.value;
    if (ta.dataset.improve) improveButton(box, ta.dataset.improve);
  }

  // Rewrites what is typed into a clearer request, to read again before sending; a second click brings the first text back.
  function improveButton(box, cls) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = cls + " rich-improve";
    b.innerHTML = '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m12 3 1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9z"/><path d="M19 16v4"/><path d="M17 18h4"/></svg>';
    let before = null, after = "";
    const paint = () => {
      const undo = before !== null && box.value === after;
      const label = T(undo ? "Revenir à mon texte" : "Améliorer ma demande avant de l'envoyer");
      b.classList.toggle("on", undo);
      b.title = label;
      b.setAttribute("aria-label", label);
      b.hidden = !box.value.trim();
    };
    const put = (v) => { box.value = v; box.dispatchEvent(new Event("input", { bubbles: true })); box.focus(); };
    b.addEventListener("click", async () => {
      const text = box.value;
      if (before !== null && text === after) { const old = before; before = null; put(old); return; }
      b.disabled = true;
      b.classList.add("busy");
      let r;
      try { r = await (await fetch("/api/prompt/improve", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ text }), signal: AbortSignal.timeout(40000) })).json(); }
      catch (_) { r = { error: "Nemos ne répond pas : relance-le depuis le menu Démarrer." }; }
      b.disabled = false;
      b.classList.remove("busy");
      if (box.value !== text) return;   // sent or changed meanwhile
      if (r.error) { b.title = T(r.error); b.setAttribute("aria-label", b.title); if (typeof dictToast === "function") dictToast(b.title); return; }
      before = text;
      box.value = r.text;
      after = box.value;
      put(after);
      paint();
    });
    box.addEventListener("input", paint);
    new MutationObserver(paint).observe(box, { childList: true, subtree: true, characterData: true });
    box.after(b);
    paint();
  }

  document.querySelectorAll("textarea[data-rich]").forEach(upgrade);
})();
