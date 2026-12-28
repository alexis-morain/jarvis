// What depends on the computer the page runs on, loaded right after i18n.js:
// - NEMOS_OS ("win", "mac" or "linux") and <html data-os>, so the CSS can hide what only Nemos.exe does (.win-only);
// - outside Windows, the default keys of that system instead of Ctrl + Windows; on a Mac, key names shown as ⌃ ⌥ ⇧ ⌘ instead of Ctrl, Alt, Maj, Windows (#177)
//   and "Mac" where the app's own texts say "PC", in every language;
// - web links opened in the default browser through the server, not in Nemos's own Chrome window (#179).
(function () {
  const OS = /Win/i.test(navigator.platform) ? "win" : /Mac/i.test(navigator.platform) ? "mac" : "linux";
  window.NEMOS_OS = OS;
  document.documentElement.dataset.os = OS;
  // the "reduce animations" setting of the computer (#521)
  window.scrollMotion = () => (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth");

  // Whether the shortcuts work from every app: not under Wayland, nor in a plain browser (/api/shortcuts).
  window.NEMOS_KEYS = OS === "win";
  fetch("/api/shortcuts", { signal: AbortSignal.timeout(5000) }).then((r) => r.json()).then((s) => { window.NEMOS_KEYS = s.available !== false; }).catch(() => {});

  // ---------- Mac key names ----------
  const MAC = { Ctrl: "⌃", Control: "⌃", Alt: "⌥", Option: "⌥", Maj: "⇧", Shift: "⇧", Windows: "⌘", "⊞ Win": "⌘", Win: "⌘" };
  // A key name of shortcuts.js ("Ctrl", "Win"…) as this computer shows it, or "" to keep the page's own name.
  window.macKey = (k) => (OS === "mac" && MAC[k]) || "";
  if (OS !== "win") {
    // Only Windows lets a shortcut be made of Ctrl + Windows alone: elsewhere the texts show the keys of shortcuts.rs.
    const t = (s) => (window.tr ? window.tr(s) : s);
    const own = (s) => s.replace(/Ctrl ?\+ ?Win(dows)?\b/g, () => "Ctrl + " + t("Maj") + " + " + t("Espace")).replace(/Alt ?\+ ?Win(dows)?\b/g, "Ctrl + Alt + A");
    const TOK = "Ctrl|Control|Alt|Option|Maj|Shift|Windows|⊞ Win|Win|Échap|Esc";
    const SEP = "\\s*[+,]\\s*|\\s+(?:ou|et|or|and)\\s+";
    // Only key combinations and lists ("Ctrl + Windows", "Ctrl, Alt, Maj, Windows"): "Windows" alone is the system's name.
    const COMBO = new RegExp("(^|[^\\wÀ-ÿ])((?:" + TOK + ")(?:(?:" + SEP + ")(?:" + TOK + "))+)(?![\\wÀ-ÿ])", "g");
    const ONE = new RegExp("(" + TOK + ")", "g");
    const keys = (s) => (OS === "mac" ? own(s).replace(COMBO, (m, pre, combo) => pre + combo.replace(ONE, (k) => MAC[k] || k)) : own(s));
    window.macKeys = keys;
    // A Mac is not a "PC": the texts and their translations keep the word, and tr() (i18n.js) says "Mac" there
    // ("sur ce PC", "on this PC"), in the sentences of the app only. A title or a proposal written by the user keeps its "PC".
    const PC = /(^|[^\wÀ-ÿ])PC(s?)(?![\wÀ-ÿ])/g;
    if (OS === "mac") window.osWords = (s) => s.replace(PC, "$1Mac$2");
    // A text of the page as this computer shows it. In another language i18n.js already put it through tr(); the French page has no such pass.
    const swap = (s) => { const k = keys(s); return OS === "mac" && window.LANG === "fr" && window.tr ? window.tr(k) : k; };
    window.pageText = swap;
    // never the user's own content
    const SKIP = "[contenteditable], [data-noi18n], textarea, script, style, .msg.user, .msg.assistant, #transcript, #note-summary, #summary-body, #memory-list, #drawer-list, .home-title-text, .home-meta, #focus-task";
    const ATTRS = ["placeholder", "title", "aria-label"];
    const skip = (el) => !el || (el.closest && el.closest(SKIP));
    // The names and titles the user gave (the list i18n.js keeps, and those it translates when they are the app's own) and an answer
    // being compared: a text that is, letter for letter, a sentence of the app stays as written there. The keys are still the Mac's.
    const THEIRS = [window.userContent, "#drawer-title, #summary-template, .compare-side .md, #skill-list strong"].filter(Boolean).join(", ");
    const theirs = (el) => el.closest && el.closest(THEIRS);
    // A tooltip is a text of the app, unless it repeats a name kept as written inside its element (the title of a conversation, in full on hover).
    const ownName = (el, v) => [...el.querySelectorAll("[data-noi18n]")].some((c) => c.textContent === v);
    function doText(n) {
      const p = n.parentElement;
      if (skip(p)) return;
      const v = n.nodeValue;
      // <kbd>Ctrl</kbd> + <kbd>⊞ Win</kbd>: each key on its own
      const t = p.tagName === "KBD" && window.macKey(v.trim()) ? MAC[v.trim()] : theirs(p) ? keys(v) : swap(v);
      if (t !== v) n.nodeValue = t;
    }
    function doEl(el) {
      if (el.nodeType !== 1 || (el.closest && el.closest("[data-noi18n]"))) return;
      for (const a of ATTRS) {
        const v = el.getAttribute(a);
        if (!v) continue;
        let t = swap(v);
        // the one example of a path in the page's texts; never in swap(), which also sees what an approval card quotes
        if (el.id === "profile-file") t = t.replace(/C:\\Users\\([^\\\s]+)\\/, (OS === "mac" ? "/Users/" : "/home/") + "$1/");
        // looked at only when a word would change: rare, and the search inside the element is not free
        if (t !== v && ownName(el, v)) t = keys(v);
        if (t !== v) el.setAttribute(a, t);
      }
    }
    function walk(root) {
      if (root.nodeType === 3) return doText(root);
      if (root.nodeType !== 1) return;
      doEl(root);
      const w = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
      let n;
      while ((n = w.nextNode())) { if (n.nodeType === 3) doText(n); else doEl(n); }
    }
    // Started after i18n.js (same event, registered later), so the names are swapped in the translated text.
    const start = () => {
      walk(document.body);
      new MutationObserver((list) => {
        for (const m of list) {
          if (m.type === "characterData") doText(m.target);
          else if (m.type === "attributes") doEl(m.target);
          else m.addedNodes.forEach(walk);
        }
      }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start); else start();
  }

  // ---------- web links in the default browser ----------
  const webUrl = (href) => {
    try {
      const u = new URL(String(href), location.href);
      return (u.protocol === "http:" || u.protocol === "https:") && u.host !== location.host ? u.href : "";
    } catch (_) { return ""; }
  };
  const nativeOpen = window.open;
  // The server opens it with the system (ShellExecute, open, xdg-open); if that fails, Chrome opens it as before.
  async function openExternal(url) {
    try {
      const r = await fetch("/api/open-url", {
        method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" },
        body: JSON.stringify({ url }), signal: AbortSignal.timeout(5000),
      });
      if (r.ok) return true;
    } catch (_) {}
    nativeOpen.call(window, url, "_blank", "noopener");
    return false;
  }
  window.openExternal = openExternal;
  window.open = function (url) {
    const web = url && webUrl(url);
    if (web) { openExternal(web); return null; }
    return nativeOpen.apply(window, arguments);
  };
  // Bubbling phase: a link whose own handler already took the click (preventDefault) is left alone.
  const onLink = (e) => {
    if (e.defaultPrevented || (e.type === "click" && e.button !== 0) || (e.type === "auxclick" && e.button !== 1)) return;
    const a = e.target && e.target.closest && e.target.closest("a[href]");
    if (!a || a.isContentEditable || a.hasAttribute("download")) return;
    const web = webUrl(a.href);
    if (!web) return;
    e.preventDefault();
    openExternal(web);
  };
  document.addEventListener("click", onLink);
  document.addEventListener("auxclick", onLink);
})();
