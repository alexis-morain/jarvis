// Notes tab (#152): personal notes, written or dictated, stored by the server in <data>/notes/ (notes-perso.js).
// Dictation reuses the Ctrl + Windows pipeline of app.js (startPTT, dictTarget = "note", continuous dictation).
// Relies on globals from app.js: $, normalize, listenMode, toggleHandsFree, startPTT, stopPTT, postDictationState,
// dictTarget, continuousDictation, pttDictate, busy, isSpeaking, agendaDay, tFmt; and from notes.js (loaded after): homeRow, sectionTitle.
(function () {
  const ROOT = document.documentElement;
  const JSON_H = { "Content-Type": "application/json" };
  const api = (url, opts = {}) => fetch(url, { ...opts, signal: AbortSignal.timeout(10000) });
  const ic = (d, w = 18) => `<svg viewBox="0 0 24 24" width="${w}" height="${w}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const MIC = '<path d="M12 19v3"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><rect x="9" y="2" width="6" height="13" rx="3"/>';

  // Built here rather than in index.html, so the page markup stays untouched apart from the tab.
  const sec = document.createElement("section");
  sec.id = "perso";
  sec.className = "notes perso";
  sec.hidden = ROOT.dataset.view !== "perso";
  sec.innerHTML = `
    <div id="perso-home" class="notes-home">
      <div class="notes-home-head">
        <h2>Notes</h2>
        <button type="button" id="perso-new" class="btn-primary">${ic('<path d="M5 12h14"/><path d="M12 5v14"/>', 17)}<span>Nouvelle note</span></button>
      </div>
      <p class="notes-sub">Tes notes personnelles : écris-les, ou clique sur le micro pour les dicter.</p>
      <div id="perso-list"></div>
    </div>
    <div id="perso-view" class="perso-view" hidden>
      <div class="perso-bar">
        <span id="perso-saved" class="note-saved"></span>
        <button type="button" id="perso-mic" class="bar-circle perso-mic" title="Dicter dans la note" aria-label="Dicter dans la note" aria-pressed="false">${ic(MIC)}</button>
        <button type="button" id="perso-del" class="note-icon danger" title="Supprimer la note" aria-label="Supprimer la note">${ic('<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>')}</button>
      </div>
      <input id="perso-title" class="perso-title" type="text" placeholder="Titre" maxlength="200" autocomplete="off" />
      <p class="perso-date"><span id="perso-day"></span> · <span id="perso-time" data-noi18n></span></p>
      <textarea id="perso-text" class="perso-text" placeholder="Écris ou dicte ta note…" spellcheck="true"></textarea>
      <p id="perso-hint" class="perso-hint muted" hidden>Je t'écoute : parle, le texte s'écrit à l'endroit du curseur. Clique à nouveau sur le micro pour arrêter.</p>
    </div>`;
  $("notes").parentNode.insertBefore(sec, $("notes"));

  const titleEl = $("perso-title"), textEl = $("perso-text");
  let cur = null, dirty = false, saveTimer = 0, homeLoaded = false;
  const OPEN_KEY = "jarvis.persoOpen";

  // ---- list ----
  async function showHome() {
    await closeNote();
    $("perso-view").hidden = true;
    $("perso-home").hidden = false;
    let list = [];
    try { list = await (await api("/api/notes")).json(); } catch (_) {}
    renderList(Array.isArray(list) ? list : []);
  }

  function renderList(list) {
    const box = $("perso-list");
    box.innerHTML = "";
    if (!list.length) {
      const card = sectionTitle(box, "Tes notes");
      card.innerHTML = '<p class="empty home-empty">Aucune note pour l\'instant. Clique sur « Nouvelle note », ou dis « nouvelle note perso » à Jarvis.</p>';
      return;
    }
    let lastDay = "", card = null;
    for (const n of list) {
      const day = agendaDay(n.updatedAt);
      if (day !== lastDay) { card = sectionTitle(box, day); lastDay = day; }
      const row = homeRow({ time: tFmt(n.updatedAt), title: n.title || "Sans titre", meta: n.preview || "Note vide" });
      row.classList.add("clickable");
      row.tabIndex = 0;
      row.addEventListener("click", () => openNote(n.id));
      row.addEventListener("keydown", (e) => { if (e.key === "Enter") openNote(n.id); });
      card.appendChild(row);
    }
  }

  // ---- one note ----
  function fill(n) {
    cur = n;
    titleEl.value = n.title || "";
    textEl.value = n.text || "";
    $("perso-day").textContent = agendaDay(n.createdAt);
    $("perso-time").textContent = tFmt(n.createdAt);
    $("perso-saved").textContent = "";
    $("perso-home").hidden = true;
    $("perso-view").hidden = false;
    localStorage.setItem(OPEN_KEY, n.id);
    window.reportView();
  }

  async function openNote(id) {
    try {
      const r = await api("/api/notes/" + encodeURIComponent(id));
      if (!r.ok) throw new Error();
      fill(await r.json());
      textEl.focus();
    } catch (_) { localStorage.removeItem(OPEN_KEY); alert("Impossible d'ouvrir cette note."); }
  }

  async function createNote() {
    await closeNote();
    try {
      const r = await api("/api/notes", { method: "POST", headers: JSON_H, body: "{}" });
      if (!r.ok) throw new Error();
      fill(await r.json());
      return true;
    } catch (_) { alert("Impossible de joindre le moteur de Jarvis."); return false; }
  }

  function scheduleSave() {
    dirty = true;
    $("perso-saved").textContent = "";
    clearTimeout(saveTimer);
    saveTimer = setTimeout(saveNow, 700);
  }
  async function saveNow(keepalive = false) {
    clearTimeout(saveTimer);
    if (!cur || !dirty) return;
    dirty = false;
    const n = cur;
    n.title = titleEl.value;
    n.text = textEl.value;
    try {
      const r = await fetch("/api/notes/" + encodeURIComponent(n.id), { method: "PUT", headers: JSON_H, body: JSON.stringify({ title: n.title, text: n.text }), keepalive, signal: AbortSignal.timeout(10000) });
      if (!r.ok) throw new Error();
      if (cur === n) $("perso-saved").textContent = "Enregistré";
    } catch (_) { dirty = true; if (cur === n) $("perso-saved").textContent = "Non enregistré"; }
  }

  // Leaves the open note: saves it, or deletes it if it was left empty.
  async function closeNote() {
    micStop();
    if (!cur) return;
    const n = cur;
    if (!titleEl.value.trim() && !textEl.value.trim()) {
      clearTimeout(saveTimer);
      dirty = false;
      api("/api/notes/" + encodeURIComponent(n.id), { method: "DELETE" }).catch(() => {});
    } else await saveNow();
    cur = null;
    localStorage.removeItem(OPEN_KEY);
    window.reportView();
  }

  titleEl.addEventListener("input", scheduleSave);
  titleEl.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); textEl.focus(); } });
  textEl.addEventListener("input", scheduleSave);
  window.addEventListener("pagehide", () => saveNow(true));
  $("perso-new").addEventListener("click", async () => { if (await createNote()) titleEl.focus(); });
  $("perso-back").addEventListener("click", showHome);
  $("perso-del").addEventListener("click", async () => {
    if (!cur || !confirm("Supprimer définitivement cette note ?")) return;
    const n = cur;
    micStop();
    clearTimeout(saveTimer);
    dirty = false;
    try { await api("/api/notes/" + encodeURIComponent(n.id), { method: "DELETE" }); } catch (_) {}
    cur = null;
    localStorage.removeItem(OPEN_KEY);
    window.reportView();
    showHome();
  });

  // ---- dictation ----
  const dictatingHere = () => dictTarget === "note" && (continuousDictation || (listenMode === "ptt" && pttDictate));
  function micStart() {
    if (!cur || listenMode === "ptt") return;
    if (listenMode === "handsfree") toggleHandsFree();
    textEl.focus();
    dictTarget = "note";
    continuousDictation = true;
    startPTT(true);
    renderMic();
  }
  function micStop() {
    if (!continuousDictation || dictTarget !== "note") return;
    continuousDictation = false;
    stopPTT();
    postDictationState();   // the launcher may have started it (double press): clear its state too
    renderMic();
  }
  function renderMic() {
    const on = !!cur && dictatingHere();
    const b = $("perso-mic");
    b.classList.toggle("on", on);
    b.setAttribute("aria-pressed", on ? "true" : "false");
    b.title = on ? "Arrêter la dictée" : "Dicter dans la note";
    b.setAttribute("aria-label", b.title);
    $("perso-hint").hidden = !on;
  }
  $("perso-mic").addEventListener("click", () => (dictatingHere() ? micStop() : micStart()));
  // Dictation can also stop by itself (engine error, Ctrl + Windows): keep the button in step.
  setInterval(() => { if (!sec.hidden) renderMic(); }, 400);

  // Dictated text goes where the cursor is (or over the selection), with a space and a capital where needed.
  window.insertDictation = (text) => {
    if (!cur) return;
    let t = String(text || "");
    const s = textEl.selectionStart, e = textEl.selectionEnd, before = textEl.value.slice(0, s);
    if (before && !/\s$/.test(before)) t = " " + t.trimStart();
    if (!before.trim() || /[.!?…]\s*$/.test(before)) t = t.replace(/^(\s*)(\S)/, (m, sp, c) => sp + c.toLocaleUpperCase());
    textEl.setRangeText(t, s, e, "end");
    scheduleSave();
  };
  window.canDictateIntoNote = () => !sec.hidden && !!cur;
  // The view, still reported for an older Jarvis.exe that routes Ctrl + Windows by it (since #347 it sends dictate-field).
  window.reportView = () => {
    const view = ROOT.dataset.view === "perso" && cur ? "notes" : "dialog";
    fetch("/api/view", { method: "POST", headers: JSON_H, body: JSON.stringify({ view }), signal: AbortSignal.timeout(5000) }).catch(() => {});
  };

  // Called by showView (notes.js) each time the tab is shown.
  window.onPersoShown = () => {
    if (cur) return;
    const last = localStorage.getItem(OPEN_KEY);
    if (!homeLoaded && last) { homeLoaded = true; openNote(last); return; }
    homeLoaded = true;
    showHome();
  };
  // Leaving the tab saves the note and stops a dictation started from it.
  new MutationObserver(() => { if (ROOT.dataset.view !== "perso") { micStop(); saveNow(); } })
    .observe(ROOT, { attributes: true, attributeFilter: ["data-view"] });

})();
