// Every window of the page (.modal) behaves the same for the keyboard and screen readers (#554): the focus goes into it
// when it opens, Tab stays inside, Escape closes it like its × button, and closing gives the focus back to where it was.
// The modules only show and hide their window (hidden). The tutorial does all this by itself (tutorial.js).
(() => {
  const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"]), [contenteditable="true"]';
  const open = [];   // the open windows, the last one on top: { modal, opener }
  let outside = null;   // last element focused: by the time a window is seen open, its own code may have moved the focus in it
  const shown = (e) => !!(e.offsetWidth || e.offsetHeight || e.getClientRects().length);
  const top = () => open[open.length - 1];
  const boxOf = (modal) => modal.querySelector(".modal-box") || modal;

  function onShow(modal) {
    if (open.some((o) => o.modal === modal)) return;
    const opener = document.activeElement && document.activeElement !== document.body && !modal.contains(document.activeElement) ? document.activeElement : outside;
    open.push({ modal, opener });
    const box = boxOf(modal);
    if (!box.hasAttribute("tabindex")) box.tabIndex = -1;
    // the window itself rather than its first button: its name is read, and nothing is triggered by a stray key
    setTimeout(() => { if (!modal.hidden && top() && top().modal === modal && !modal.contains(document.activeElement)) box.focus({ preventScroll: true }); }, 80);
  }
  function onHide(modal) {
    const i = open.findIndex((o) => o.modal === modal);
    if (i < 0) return;
    const [{ opener }] = open.splice(i, 1);
    const at = document.activeElement;
    // something else already took the focus (another window, a field): leave it there
    if (at && at !== document.body && !modal.contains(at) && shown(at)) return;
    if (opener && document.contains(opener) && shown(opener)) opener.focus({ preventScroll: true });
  }
  const check = (modal) => (modal.hidden || !modal.isConnected ? onHide(modal) : onShow(modal));
  const isModal = (n) => n.nodeType === 1 && n.classList.contains("modal") && n.id !== "tutorial";

  document.addEventListener("focusin", (e) => { if (!e.target.closest(".modal")) outside = e.target; });
  new MutationObserver((list) => {
    for (const m of list) {
      if (m.type === "attributes") { if (isModal(m.target)) check(m.target); continue; }
      for (const n of m.addedNodes) if (isModal(n)) check(n);
      for (const n of m.removedNodes) if (isModal(n)) onHide(n);
    }
  }).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["hidden"] });
  document.querySelectorAll(".modal").forEach((m) => { if (isModal(m) && !m.hidden) onShow(m); });

  document.addEventListener("keydown", (e) => {
    const t = top();
    if (e.key !== "Tab" || !t || e.defaultPrevented) return;
    const f = [...t.modal.querySelectorAll(FOCUSABLE)].filter(shown);
    if (!f.length) { e.preventDefault(); return; }
    const at = document.activeElement, first = f[0], last = f[f.length - 1], inside = t.modal.contains(at);
    if (e.shiftKey ? at === first || at === boxOf(t.modal) || !inside : at === last || !inside) { e.preventDefault(); (e.shiftKey ? last : first).focus(); }
  });
  // The window on top is noted before anyone acts on the key: a window that closes itself on Escape must not let the one
  // below close too. What is open inside it (a list, a menu) keeps the key for itself (stopPropagation, preventDefault).
  let target = null;
  window.addEventListener("keydown", (e) => { if (e.key === "Escape") target = top() ? top().modal : null; }, true);
  window.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !target || target.hidden || e.defaultPrevented) return;
    const x = target.querySelector(".modal-x");
    if (x && !x.hidden) x.click();   // no × shown: the window has to be finished (first launch)
  });
})();
