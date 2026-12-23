// Relies on globals from app.js: $, agendaData, agendaDay, tFmt, bannerEvent, listenMode, toggleHandsFree.

const escHtml = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

function mdInline(s) {
  const codes = [], kept = [];
  // a backslash keeps the next character as text (names and words escaped by NoteExport.mdText)
  s = s.replace(/\\([\\`*_[\]<>#])/g, (_, c) => { kept.push(c); return "\u0001" + (kept.length - 1) + "\u0001"; });
  let t = escHtml(s).replace(/`([^`]+)`/g, (_, c) => { codes.push(c); return "\u0000" + (codes.length - 1) + "\u0000"; });
  t = t.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>');
  t = t.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  t = t.replace(/(^|[^*])\*([^*\s][^*]*?)\*(?!\*)/g, "$1<em>$2</em>");
  t = t.replace(/(^|[^\w])_([^_\s][^_]*?)_(?![\w])/g, "$1<em>$2</em>");
  t = t.replace(/\u0000(\d+)\u0000/g, (_, i) => "<code>" + codes[i] + "</code>");
  return t.replace(/\u0001(\d+)\u0001/g, (_, i) => escHtml(kept[i]));
}

// deep: headings down to ###### (exports nest the summary under a section); the editor keeps three levels.
function mdToHtml(md, deep) {
  const lines = String(md || "").replace(/\r/g, "").split("\n");
  let html = "";
  const stack = [];
  const closeAll = () => { while (stack.length) html += "</li></" + stack.pop().type + ">"; };
  for (const line of lines) {
    const m = line.match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/);
    if (m) {
      const top0 = stack[stack.length - 1];
      const indent = Math.min(Math.floor(m[1].replace(/\t/g, "  ").length / 2), top0 ? top0.indent + 1 : 0);
      const type = /\d/.test(m[2]) ? "ol" : "ul";
      while (stack.length && stack[stack.length - 1].indent > indent) html += "</li></" + stack.pop().type + ">";
      let top = stack[stack.length - 1];
      if (top && top.indent === indent && top.type !== type) { html += "</li></" + stack.pop().type + ">"; top = stack[stack.length - 1]; }
      if (top && top.indent === indent) html += "</li><li>";
      else { html += "<" + type + "><li>"; stack.push({ type, indent }); }
      html += mdInline(m[3]) || "<br>";
      continue;
    }
    closeAll();
    let h;
    if ((h = line.match(deep ? /^(#{1,6})\s+(.*)$/ : /^(#{1,3})\s+(.*)$/))) html += `<h${h[1].length}>${mdInline(h[2]) || "<br>"}</h${h[1].length}>`;
    else if ((h = line.match(/^>\s?(.*)$/))) html += `<blockquote>${mdInline(h[1]) || "<br>"}</blockquote>`;
    else html += `<p>${mdInline(line) || "<br>"}</p>`;
  }
  closeAll();
  return html;
}

const BLOCK_TAGS = /^(P|DIV|H[1-6]|UL|OL|LI|BLOCKQUOTE)$/;

function htmlToMd(root) {
  const out = [];
  const wrap = (inner, mark) => {
    const m = inner.match(/^(\s*)([\s\S]*?)(\s*)$/);
    return m[2] ? m[1] + mark + m[2] + mark + m[3] : inner;
  };
  const inline = (node) => {
    let s = "";
    for (const n of node.childNodes) {
      if (n.nodeType === 3) { s += n.nodeValue; continue; }
      if (n.nodeType !== 1) continue;
      const tag = n.tagName;
      if (tag === "BR") s += "\n";
      else if (tag === "STRONG" || tag === "B") s += wrap(inline(n), "**");
      else if (tag === "EM" || tag === "I") s += wrap(inline(n), "*");
      else if (tag === "CODE") s += n.textContent.trim() ? "`" + n.textContent + "`" : "";
      else if (tag === "A") {
        const href = n.getAttribute("href") || "";
        s += /^https?:\/\//.test(href) ? `[${inline(n)}](${href})` : inline(n);
      } else if (tag === "UL" || tag === "OL") { }
      else s += inline(n);
    }
    return s;
  };
  const clean = (s) => s.replace(/[ ]/g, " ").replace(/​/g, "").replace(/\n+$/, "");
  const lines = (s) => clean(s).split("\n");
  const list = (el, depth) => {
    let i = 1;
    for (const c of el.children) {
      if (c.tagName === "LI") {
        const own = document.createElement("div");
        for (const n of c.childNodes) if (!(n.nodeType === 1 && /^(UL|OL)$/.test(n.tagName))) own.appendChild(n.cloneNode(true));
        const mark = el.tagName === "OL" ? i++ + ". " : "- ";
        out.push("  ".repeat(depth) + mark + clean(inline(own)).replace(/\n/g, " "));
        for (const sub of c.children) if (/^(UL|OL)$/.test(sub.tagName)) list(sub, depth + 1);
      } else if (/^(UL|OL)$/.test(c.tagName)) list(c, depth + 1);
    }
  };
  const block = (el) => {
    let run = null;
    const flush = () => { if (run) { const t = clean(inline(run)); if (t.trim()) out.push(...lines(t)); run = null; } };
    for (const n of el.childNodes) {
      if (n.nodeType === 3 || (n.nodeType === 1 && !BLOCK_TAGS.test(n.tagName) && n.tagName !== "BR")) {
        (run = run || document.createElement("div")).appendChild(n.cloneNode(true));
        continue;
      }
      if (n.nodeType !== 1) continue;
      flush();
      const tag = n.tagName;
      if (/^H[1-6]$/.test(tag)) out.push("#".repeat(Math.min(3, +tag[1])) + " " + clean(inline(n)).replace(/\n/g, " "));
      else if (tag === "UL" || tag === "OL") list(n, 0);
      else if (tag === "BLOCKQUOTE") {
        const start = out.length;
        if ([...n.children].some((c) => BLOCK_TAGS.test(c.tagName))) block(n); else out.push(...lines(inline(n)));
        for (let k = start; k < out.length; k++) out[k] = "> " + out[k];
      } else if (tag === "BR") out.push("");
      else if ([...n.children].some((c) => BLOCK_TAGS.test(c.tagName))) block(n);
      else out.push(...lines(inline(n)));
    }
    flush();
  };
  block(root);
  return out.join("\n").replace(/\s+$/, "");
}

const editor = $("note-editor");
document.execCommand("defaultParagraphSeparator", false, "p");

function caretBlock() {
  const sel = getSelection();
  if (!sel.rangeCount || !editor.contains(sel.focusNode)) return null;
  let n = sel.focusNode;
  while (n && n !== editor) {
    if (n.nodeType === 1 && BLOCK_TAGS.test(n.tagName) && n.tagName !== "UL" && n.tagName !== "OL") return n;
    n = n.parentNode;
  }
  return null;
}
function textBeforeCaret(block) {
  const sel = getSelection();
  const r = document.createRange();
  r.setStart(block, 0);
  r.setEnd(sel.focusNode, sel.focusOffset);
  return { text: r.toString().replace(/ /g, " "), range: r };
}

function blockShortcut() {
  const b = caretBlock();
  if (!b || b.tagName === "LI" || /^H\d$/.test(b.tagName)) return;
  const { text, range } = textBeforeCaret(b);
  const cmds = { "# ": ["formatBlock", "h1"], "## ": ["formatBlock", "h2"], "### ": ["formatBlock", "h3"],
    "- ": ["insertUnorderedList"], "* ": ["insertUnorderedList"], "1. ": ["insertOrderedList"], "> ": ["formatBlock", "blockquote"] };
  const c = cmds[text];
  if (!c) return;
  const sel = getSelection();
  sel.removeAllRanges();
  sel.addRange(range);
  document.execCommand("delete");
  document.execCommand(c[0], false, c[1]);
}

function inlineShortcut() {
  const sel = getSelection();
  const tn = sel.focusNode;
  if (!tn || tn.nodeType !== 3 || !editor.contains(tn)) return;
  const before = tn.nodeValue.slice(0, sel.focusOffset);
  const rules = [
    [/\*\*([^*\n]+)\*\*$/, "strong", 0],
    [/(^|[^*])\*([^*\s][^*\n]*)\*$/, "em", 1],
    [/(^|[^\w])_([^_\s][^_\n]*)_$/, "em", 1],
    [/`([^`\n]+)`$/, "code", 0],
  ];
  for (const [re, tag, pre] of rules) {
    const m = before.match(re);
    if (!m) continue;
    const inner = pre ? m[2] : m[1];
    if (!inner.trim()) return;
    const start = m.index + (pre ? m[1].length : 0);
    const r = document.createRange();
    r.setStart(tn, start);
    r.setEnd(tn, sel.focusOffset);
    sel.removeAllRanges();
    sel.addRange(r);
    document.execCommand("insertHTML", false, `<${tag}>${escHtml(inner)}</${tag}>` + (tag === "code" ? "​" : ""));
    if (tag === "strong" && document.queryCommandState("bold")) document.execCommand("bold");
    if (tag === "em" && document.queryCommandState("italic")) document.execCommand("italic");
    return;
  }
}

function refreshPlaceholder() {
  editor.classList.toggle("is-empty", !editor.textContent.trim() && !editor.querySelector("li,h1,h2,h3,blockquote"));
}

editor.addEventListener("input", (e) => {
  if (e.inputType === "insertText" && e.data === " ") blockShortcut();
  else if (e.inputType === "insertText" && /[*_`]/.test(e.data || "")) inlineShortcut();
  if (!editor.firstElementChild) editor.innerHTML = "<p><br></p>";
  refreshPlaceholder();
  scheduleSave();
});

editor.addEventListener("keydown", (e) => {
  const b = caretBlock();
  if (e.key === "Tab" && b && b.tagName === "LI") {
    e.preventDefault();
    document.execCommand(e.shiftKey ? "outdent" : "indent");
    return;
  }
  if (!b || !getSelection().isCollapsed) return;
  const special = /^H\d$/.test(b.tagName) || b.tagName === "BLOCKQUOTE";
  if (e.key === "Backspace" && special && textBeforeCaret(b).text === "") {
    e.preventDefault();
    document.execCommand("formatBlock", false, "p");
  }
  if (e.key === "Enter" && !e.shiftKey && b.tagName === "BLOCKQUOTE" && !b.textContent.trim()) {
    e.preventDefault();
    document.execCommand("formatBlock", false, "p");
  }
});

editor.addEventListener("paste", (e) => {
  e.preventDefault();
  const t = e.clipboardData.getData("text/plain");
  if (!t) return;
  if (/\n/.test(t) || /^(#{1,3} |[-*] |\d+\. |> )/.test(t)) document.execCommand("insertHTML", false, mdToHtml(t));
  else document.execCommand("insertText", false, t);
});

let openNote = null;
let notesCache = [];
let recState = { active: false };
window.isMeetingRecording = () => !!(recState.active && (recState.recording || recState.stopping));

// The views: "notes" (Réunions, the one the app opens on), "dialog", "code" (App Code, #344), "focus", and "agents" (an agent's page).
const PAGES = { notes: "notes", code: "code", focus: "focus", agents: "agents" };
function showView(v) {
  const view = PAGES[v] ? v : "dialog", before = document.documentElement.dataset.view;
  const notes = view === "notes";
  if (before === "dialog" && view !== "dialog" && window.DialogView) window.DialogView.leave();
  document.documentElement.dataset.view = view;
  for (const [name, id] of Object.entries(PAGES)) if ($(id)) $(id).hidden = view !== name;
  for (const [id, name] of [["view-notes", "notes"], ["view-dialog", "dialog"], ["view-code", "code"], ["focus-btn", "focus"]]) {
    $(id).classList.toggle("on", view === name);
    if (view === name) $(id).setAttribute("aria-current", "page"); else $(id).removeAttribute("aria-current");
  }
  if (view === "code" && window.CodeView) window.CodeView.refresh();
  if (view === "focus" && window.FocusView) window.FocusView.refresh();
  if (window.reportView) window.reportView();
  // No continuous listening outside Dialogue, or Nemos would answer the meeting or the dictation.
  if (view !== "dialog" && listenMode === "handsfree") toggleHandsFree();
  if (notes && !openNote) showHome();
}
window.showView = showView;
$("view-dialog").addEventListener("click", () => showView("dialog"));
// the tab of the page you are on brings back its first screen
$("view-notes").addEventListener("click", () => { if (document.documentElement.dataset.view === "notes" && openNote) showHome(); else showView("notes"); });
$("view-code").addEventListener("click", () => showView("code"));
window.openNoteId = () => (openNote ? openNote.id : "");
window.recordingId = () => (window.isMeetingRecording() ? recState.id : "");
const panelChanged = () => { if (window.LeftPanel) window.LeftPanel.refresh(); };

const isLive = (e) => { const now = Date.now(); return now >= Date.parse(e.start) - 15 * 60000 && now < Date.parse(e.end); };

async function showHome() {
  await saveNow();
  openNote = null;
  $("note-view").hidden = true;
  window.reportView();
  $("notes-home").hidden = false;
  renderUpcoming();
  try { notesCache = await (await fetch("/api/meetings")).json(); } catch (_) { notesCache = []; }
  renderUpcoming();
  panelChanged();
}
window.showHome = showHome;

function sectionTitle(box, text) {
  const h = document.createElement("div");
  h.className = "home-section";
  h.textContent = text;
  box.appendChild(h);
  const card = document.createElement("div");
  card.className = "list-card";
  box.appendChild(card);
  return card;
}

// The heading of the day after.
function groupTitle(box, text) {
  const h = document.createElement("h3");
  h.className = "home-group";
  h.textContent = text;
  box.appendChild(h);
}

function homeRow({ time, sub, title, meta, live, tag }) {
  const row = document.createElement("div");
  row.className = "home-row" + (live ? " live" : "");
  const t = document.createElement("div");
  t.className = "home-time";
  t.textContent = time;
  if (sub) { const sm = document.createElement("small"); sm.textContent = sub; t.appendChild(sm); }
  const txt = document.createElement("div");
  txt.className = "home-text";
  const ti = document.createElement("span");
  ti.className = "home-title";
  const tt = document.createElement("span");
  tt.className = "home-title-text";
  tt.textContent = title;
  ti.appendChild(tt);
  if (tag) { const tg = document.createElement("span"); tg.className = "home-tag"; tg.textContent = tag; ti.appendChild(tg); }
  const me = document.createElement("span");
  me.className = "home-meta";
  me.textContent = meta;
  txt.append(ti, me);
  row.append(t, txt);
  return row;
}

// The guests' names, without the user: "Moi" already stands for them (#452). The server leaves them out of new
// events; this also covers notes made before, which still hold the user's own address.
function othersOf(attendees) {
  const me = (agendaData && agendaData.me) || [];
  return (attendees || []).filter((a) => !me.includes(String(a.email || "").toLowerCase())).map((a) => a.name || a.email).filter(Boolean);
}

// Today's events, then tomorrow's. Without a calendar: a card to link one, or a single line once the user chose to go without.
const NO_AGENDA = "nemos.noAgenda";
const openAgendas = () => window.openSetup("", "agenda");
function linkBtn(text, fn) { const b = document.createElement("button"); b.type = "button"; b.className = "link-btn"; b.textContent = text; b.addEventListener("click", fn); return b; }
function agendaInvite(box) {
  if (localStorage.getItem(NO_AGENDA)) {
    const p = document.createElement("p");
    p.className = "agenda-none muted";
    const s = document.createElement("span");
    s.textContent = "Aucun agenda relié.";
    p.append(s, " ", linkBtn("Relier mon agenda", openAgendas));
    box.appendChild(p);
    return;
  }
  const card = document.createElement("div");
  card.className = "list-card agenda-invite";
  const h = document.createElement("h3"), p = document.createElement("p"), acts = document.createElement("div"), go = document.createElement("button");
  h.textContent = "Tes rendez-vous s'affichent ici";
  p.className = "muted";
  p.textContent = "Relie ton agenda (Google, Outlook, Yahoo, iCloud, Nextcloud…) : chaque rendez-vous aura un bouton pour préparer sa note ou lancer l'enregistrement. Compte environ deux minutes.";
  acts.className = "row";
  go.type = "button"; go.className = "btn-primary"; go.textContent = "Relier mon agenda";
  go.addEventListener("click", openAgendas);
  acts.append(go, linkBtn("Continuer sans agenda", () => { localStorage.setItem(NO_AGENDA, "1"); renderUpcoming(); }));
  card.append(h, p, acts);
  box.appendChild(card);
}
function eventRow(e, now) {
  const live = isLive(e);
  const started = now >= Date.parse(e.start);
  const existing = notesCache.find((n) => n.eventId === e.id);
  const who = othersOf(e.attendees);
  const row = homeRow({
    time: tFmt(e.start), sub: tFmt(e.end), title: e.title, live,
    tag: live ? (started ? "En cours" : "Bientôt") : "",
    meta: who.length ? `${who.length} ${tr(who.length > 1 ? "participants" : "participant")}` : "",
  });
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = live ? "btn-primary small" : "btn-ghost";
  btn.textContent = existing ? "Ouvrir la note" : live ? "Démarrer" : "Préparer";
  btn.addEventListener("click", () => openFromEvent(e, live));
  row.appendChild(btn);
  return row;
}
function renderUpcoming() {
  const box = $("notes-upcoming");
  box.innerHTML = "";
  const today = new Date().toLocaleDateString(LOCALE, { weekday: "long", day: "numeric", month: "long" });
  $("notes-date").textContent = today.charAt(0).toUpperCase() + today.slice(1);
  $("notes-agendas").hidden = !agendaData.configured;
  const newCard = () => { const c = document.createElement("div"); c.className = "list-card"; box.appendChild(c); return c; };
  // a note being recorded without an event of its own stays one click away
  const rec = window.isMeetingRecording() && notesCache.find((n) => n.id === recState.id);
  if (rec && !agendaData.events.some((e) => e.id === rec.eventId)) {
    const row = homeRow({ time: tFmt(rec.createdAt), title: rec.title || tr("Sans titre"), meta: "", live: true, tag: "Enregistrement" });
    const b = document.createElement("button");
    b.type = "button"; b.className = "btn-primary small"; b.textContent = "Ouvrir la note";
    b.addEventListener("click", () => openNoteById(rec.id));
    row.appendChild(b);
    newCard().appendChild(row);
  }
  if (!agendaData.configured) { if (agendaData.loaded) agendaInvite(box); return; }
  const broken = (agendaData.calendars || []).filter((c) => c.error);
  if (broken.length) {
    const p = document.createElement("p"), s = document.createElement("span");
    p.className = "agenda-none warn";
    s.textContent = "Un de tes agendas est illisible pour l'instant.";
    p.append(s, " ", linkBtn("Voir mes agendas", openAgendas));
    box.appendChild(p);
  }
  const now = Date.now(), midnight = new Date(); midnight.setHours(24, 0, 0, 0);
  const limit = new Date(midnight); limit.setDate(limit.getDate() + 1);
  const list = agendaData.events.filter((e) => !e.allDay && Date.parse(e.end) > now && Date.parse(e.start) < +limit);
  const first = list.filter((e) => Date.parse(e.start) < +midnight), next = list.filter((e) => Date.parse(e.start) >= +midnight);
  if (first.length) { const card = newCard(); for (const e of first) card.appendChild(eventRow(e, now)); }
  else if (!rec) { const p = document.createElement("p"); p.className = "agenda-none muted"; p.textContent = "Plus aucun rendez-vous aujourd'hui."; box.appendChild(p); }
  if (next.length) { groupTitle(box, "Demain"); const card = newCard(); for (const e of next) card.appendChild(eventRow(e, now)); }
}
window.refreshUpcoming = () => { if (!$("notes-home").hidden) renderUpcoming(); };
$("notes-agendas").addEventListener("click", openAgendas);
window.newMeeting = (agentId) => newNote({ agentId }, true);

$("note-new").addEventListener("click", () => newNote({}, true));

async function newNote(info, record) {
  let note;
  try {
    note = await (await fetch("/api/meeting/new", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(info),
    })).json();
  } catch (_) { return alert("Impossible de joindre le moteur de Nemos."); }
  showNote(note);
  if (record) startRecording();
  (note.title ? editor : $("note-title")).focus();
}

async function openFromEvent(e, record) {
  showView("notes");
  try { notesCache = await (await fetch("/api/meetings")).json(); } catch (_) {}
  const existing = notesCache.find((n) => n.eventId === e.id);
  if (existing) {
    await openNoteById(existing.id);
    if (record && !(recState.active && recState.recording)) startRecording();
    return;
  }
  newNote({ title: e.title, eventId: e.id, attendees: e.attendees, eventStart: e.start, eventEnd: e.end, meetLink: e.link || "" }, record);
}

$("meeting-notes").addEventListener("click", () => { if (bannerEvent) openFromEvent(bannerEvent, true); });

async function openNoteById(id) {
  try {
    const r = await fetch("/api/meeting/" + encodeURIComponent(id));
    if (!r.ok) throw new Error();
    showNote(await r.json());
  } catch (_) { alert("Impossible d'ouvrir cette note."); }
}

let askHistory = [];

// The meeting's agent (#311): one picker, re-pointed at each open note; the same agent answers the
// questions and writes the summary (the server keeps the choice in reunion.json).
let meetingPicker = null;
function meetingPickerEl() {
  if (!meetingPicker && window.AgentPicker && $("note-agent")) {
    meetingPicker = window.AgentPicker({ app: "reunion" });
    $("note-agent").append(meetingPicker.el);
  }
  return meetingPicker;
}

function showNote(note) {
  openNote = note;
  askHistory = [];
  const mp = meetingPickerEl();
  if (mp) mp.set(note.agentId);
  $("note-answers").hidden = true;
  $("rec-panel").hidden = true;
  $("rec-msg").textContent = "";
  $("notes-home").hidden = true;
  $("note-view").hidden = false;
  $("note-title").value = note.title || "";
  requestAnimationFrame(fitTitle);
  editor.innerHTML = mdToHtml(note.notes) || "<p><br></p>";
  transcriptError = "";
  panelClosedByUser = false;
  trQuery = ""; trIndex = 0; $("tr-q").value = "";
  renderTranscript(true);
  if (note.recording) openPanel();
  summaryState = note.summaryRunning ? "generating" : "";
  summaryError = "";
  renderSummary();
  refreshPlaceholder();
  $("note-saved").textContent = "";
  const when = note.eventStart || note.createdAt;
  $("chip-date").lastElementChild.textContent = `${agendaDay(when)} · ${tFmt(when)}`;
  renderPeople(note);
  renderAiBadge(note);
  renderRecBar();
  window.reportView();
  panelChanged();
}

function renderPeople(note) {
  const who = othersOf(note.attendees);
  const chip = $("chip-people");
  chip.lastElementChild.textContent = who.length ? tr("Moi") + ", " + who.slice(0, 2).join(", ") + (who.length > 2 ? ` +${who.length - 2}` : "") : tr("Moi");
  chip.title = who.length ? tr("Participants") + " : " + tr("Moi") + ", " + who.join(", ") : "";
}
// the agenda may answer after the note opened: the owner's address is known only then (#452)
window.renderNotePeople = () => { if (openNote) renderPeople(openNote); };

function aiBadge(note) {
  const b = window.AiSetup && window.AiSetup.noteBadge(note);
  if (!b) return null;
  const el = document.createElement("span");
  el.className = "ai-badge z-" + b.zone;
  el.title = "Où l'audio de cette réunion a été transcrit";
  el.textContent = b.label;
  return el;
}
function renderAiBadge(note) {
  const b = window.AiSetup && window.AiSetup.noteBadge(note);
  const chip = $("chip-ai");
  chip.hidden = !b;
  if (!b) return;
  chip.className = "chip ai-chip z-" + b.zone;
  chip.lastElementChild.textContent = b.label;
}

$("note-back").addEventListener("click", showHome);
function fitTitle() { const t = $("note-title"); t.style.height = "auto"; t.style.height = t.scrollHeight + "px"; }
$("note-title").addEventListener("input", () => { $("note-title").value = $("note-title").value.replace(/\n/g, " "); fitTitle(); scheduleSave(); });
window.addEventListener("resize", fitTitle);
$("note-title").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); editor.focus(); }
});
(() => {
  const btn = $("note-delete"), pop = $("del-pop");
  const close = () => { pop.hidden = true; btn.setAttribute("aria-expanded", "false"); };
  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    if (!openNote) return;
    if (!pop.hidden) return close();
    pop.hidden = false;
    btn.setAttribute("aria-expanded", "true");
    $("del-ok").focus();
  });
  $("del-cancel").addEventListener("click", close);
  pop.addEventListener("click", (e) => e.stopPropagation());
  document.addEventListener("click", () => { if (!pop.hidden) close(); });
  $("del-ok").addEventListener("click", async () => {
    if (!openNote) return;
    const r = await (await fetch("/api/meeting/" + openNote.id, { method: "DELETE" })).json().catch(() => ({ error: "Moteur injoignable." }));
    close();
    if (r.error) { $("note-saved").textContent = r.error; return; }
    dirty = false;
    openNote = null;
      showHome();
  });
})();

// Ctrl + Windows dictation into the open meeting note: at the caret (or over the selection), else at the end.
function insertIntoMeetingNote(text) {
  let t = String(text || "");
  const sel = getSelection();
  let range = sel.rangeCount && editor.contains(sel.getRangeAt(0).commonAncestorContainer) ? sel.getRangeAt(0).cloneRange() : null;
  if (!range) {
    range = document.createRange();
    range.selectNodeContents(editor.lastElementChild || editor);
    range.collapse(false);
  }
  // execCommand only edits the focused element: focus first, then put the caret back.
  editor.focus();
  sel.removeAllRanges();
  sel.addRange(range);
  const b = caretBlock();
  const before = b ? textBeforeCaret(b).text : "";
  if (before && !/\s$/.test(before)) t = " " + t.trimStart();
  if (!before.trim() || /[.!?…]\s*$/.test(before)) t = t.replace(/^(\s*)(\S)/, (m, sp, c) => sp + c.toLocaleUpperCase());
  document.execCommand("insertText", false, t);
  refreshPlaceholder();
  scheduleSave();
}
(() => {
  const meetingNoteOpen = () => document.documentElement.dataset.view === "notes" && !!openNote && !$("note-view").hidden;
  window.insertDictation = (text) => { if (meetingNoteOpen()) insertIntoMeetingNote(text); };
  window.canDictateIntoNote = meetingNoteOpen;
  // The view, still reported for an older Nemos.exe that routes Ctrl + Windows by it (since #347 it sends dictate-field).
  window.reportView = () => {
    const view = window.canDictateIntoNote() ? "notes" : "dialog";
    fetch("/api/view", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ view }), signal: AbortSignal.timeout(5000) }).catch(() => {});
  };
})();

let noteSaveTimer = null, dirty = false;
function scheduleSave() {
  if (!openNote) return;
  dirty = true;
  $("note-saved").textContent = "";
  clearTimeout(noteSaveTimer);
  noteSaveTimer = setTimeout(saveNow, 800);
}
async function saveNow(keepalive = false) {
  clearTimeout(noteSaveTimer);
  if (!openNote || !dirty) return;
  dirty = false;
  const body = { title: $("note-title").value.trim(), notes: htmlToMd(editor) };
  openNote.title = body.title;
  openNote.notes = body.notes;
  try {
    const r = await fetch("/api/meeting/" + openNote.id, {
      method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), keepalive,
    });
    $("note-saved").textContent = r.ok ? "Enregistré" : "Non enregistré";
  } catch (_) {
    dirty = true;
    $("note-saved").textContent = "Non enregistré (moteur injoignable)";
  }
}
window.addEventListener("beforeunload", () => { if (dirty) saveNow(true); });

async function startRecording() {
  if (!openNote) return;
  await saveNow();
  $("rec-msg").textContent = "";
  try {
    const r = await (await fetch("/api/meeting/start", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id: openNote.id }),
    })).json();
    if (r.error) $("rec-msg").textContent = r.error;
    else if (r.notice) $("rec-msg").textContent = r.notice;
    if (!r.error && listenMode === "handsfree") toggleHandsFree();
  } catch (_) {
    $("rec-msg").textContent = "Impossible de joindre le moteur de Nemos.";
  }
}
$("rec-start").addEventListener("click", startRecording);
$("rec-stop").addEventListener("click", () => fetch("/api/meeting/stop", { method: "POST" }).catch(() => {}));
$("rec-idle-keep").addEventListener("click", () => fetch("/api/meeting/keep", { method: "POST" }).catch(() => {}));
let panelClosedByUser = false;
function openPanel() {
  if (panelClosedByUser || !$("rec-panel").hidden) return;
  $("rec-panel").hidden = false;
  renderRecBar();
  renderTranscript(true);
}
$("rec-toggle").addEventListener("click", () => {
  const open = $("rec-panel").hidden;
  $("rec-panel").hidden = !open;
  panelClosedByUser = !open;
  renderRecBar();
  if (open) renderTranscript(true);
});

const mmss = (s) => { s = Math.floor(s || 0); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };
const lvl = (x) => Math.min(1, Math.sqrt(x || 0) * 1.6);
// While recording, a mic level that stays under MIC_LOW for MIC_LOW_MS shows a hint to raise the input level.
const MIC_LOW = 0.003, MIC_LOW_MS = 10000;
let micLowSince = 0;
function renderMicWarn(st, mine) {
  const live = mine && st.recording && !st.stopping && !st.micError;
  if (!live || (st.mic || 0) >= MIC_LOW) micLowSince = 0;
  else if (!micLowSince) micLowSince = Date.now();
  $("rec-warn").textContent = micLowSince && Date.now() - micLowSince >= MIC_LOW_MS ? "Micro très faible : vérifie le niveau d'entrée dans Windows." : "";
}

// the last recording of the open note ended on its own, after a long silence (#477)
const stoppedBySilence = () => { const r = (openNote && openNote.recordings) || []; return !!r.length && r[r.length - 1].stoppedBy === "silence"; };
function renderRecBar() {
  const st = recState;
  const anyRec = st.active && (st.recording || st.stopping);
  $("view-notes").classList.toggle("rec", !!anyRec);
  if (!openNote) { document.documentElement.classList.remove("recording"); if (window.MeetingConsent) window.MeetingConsent.update("", false); return; }
  const mine = anyRec && st.id === openNote.id;
  if (window.MeetingConsent) window.MeetingConsent.update(openNote.id, mine && !st.stopping);
  const pill = $("rec-pill");
  pill.classList.toggle("on", !!mine);
  pill.classList.toggle("open", !$("rec-panel").hidden);
  $("rec-stop").hidden = !mine || st.stopping;
  $("rec-start").hidden = !!anyRec;
  $("rec-meters").hidden = !mine;
  const nSeg = (openNote.transcript || []).length;
  const errs = [st.micError && tr("Micro") + " : " + tr(st.micError), st.sysError && tr("Son de l'ordinateur") + " : " + tr(st.sysError), st.error].filter(Boolean);
  let label;
  document.documentElement.classList.toggle("recording", !!mine);
  if (mine) label = st.stopping ? "Arrêt…" : "Transcription · " + mmss(st.elapsed);
  else if (anyRec) label = "Une autre note enregistre";
  else if (nSeg) label = "Transcription";
  else if (openNote.pending) label = "Transcription en cours…";
  else label = (openNote.chunks || (st.active && st.id === openNote.id)) ? "Enregistrement arrêté" : "Pas d'enregistrement";
  $("rec-label").textContent = label + (errs.length ? " · !" : "");
  const dots = pill.querySelectorAll(".dots i");
  const a = mine ? lvl(st.mic) : 0, b = mine ? lvl(st.sys) : 0;
  [a, Math.max(a, b), b].forEach((v, i) => { dots[i].style.transform = `scaleY(${1 + v * 2.2})`; });
  $("meter-mic").style.width = Math.round(a * 100) + "%";
  $("meter-sys").style.width = Math.round(b * 100) + "%";
  renderMicWarn(st, mine);
  // nothing heard for 5 min (#477): asked once more before the recording stops by itself at 15 min
  const idle = !!(mine && st.idleWarn);
  $("rec-idle").hidden = !idle;
  if (idle) $("rec-idle-text").textContent = tr("Toujours là ? Rien n'est entendu depuis") + " " + Math.floor(st.idleSeconds / 60) + " min : " + tr("l'écoute s'arrêtera seule à") + " " + Math.round(st.idleStopAt / 60) + " min.";
  $("rec-detail").textContent = errs.length ? errs.join(" · ")
    : mine ? "Enregistrement en cours : " + mmss(st.elapsed) + ". L'audio est découpé aux pauses de la conversation."
    : stoppedBySilence() ? "L'écoute s'est arrêtée seule après 15 min sans aucun son."
    : nSeg || openNote.pending ? "" : "Clique sur le micro pour enregistrer la réunion.";
  renderTranscriptStatus();
  updateSynthPill();
  if (errs.length && !$("rec-msg").textContent) $("rec-msg").textContent = errs[0];
}

let lastRecId = null;
// false until the page has opened the note being recorded at launch (end of this file)
let followRecordings = false;
window.onMeetingState = (st) => {
  const wasRec = recState.active && recState.recording;
  recState = st || { active: false };
  if (recState.active) lastRecId = recState.id;
  if (openNote && recState.active && recState.id === openNote.id && recState.recording) {
    openNote.chunks = openNote.chunks || 1;
    openPanel();
  }
  // a recording started outside this window (the call offer, #642): show its note
  if (followRecordings && !wasRec && recState.active && recState.recording && (!openNote || openNote.id !== recState.id)) {
    showView("notes");
    openNoteById(recState.id);
  }
  renderRecBar();
  if (wasRec !== !!(recState.active && recState.recording)) panelChanged();
  if (wasRec && !(recState.active && recState.recording) && !$("notes-home").hidden && !$("notes").hidden) showHome();
};

let transcriptError = "";
// Meetings listed by the orange banner (app.js): their reason and the count of waiting chunks are shown there only.
let blockedIds = new Set();
const transcriptBlocked = () => !!openNote && (blockedIds.has(openNote.id) || !!transcriptError);
(() => {
  const showHealth = window.onTranscriptionHealth;
  window.onTranscriptionHealth = (list) => {
    showHealth(list);
    blockedIds = new Set((Array.isArray(list) ? list : []).map((h) => h.id));
    if (openNote) renderTranscript(false);
  };
})();

// "En direct": a live stream with the first model of the `live` list that can open (#625), short chunks (5 to 10 s) otherwise.
// Saved for the next recordings, applied at once to the current one.
const liveBtn = document.createElement("button");
liveBtn.type = "button";
liveBtn.id = "tr-live";
liveBtn.className = "tr-live";
liveBtn.hidden = true;
liveBtn.title = "Transcription en direct : le texte apparaît pendant que les gens parlent, puis la transcription par morceaux le remplace. Si le direct ne suit pas, Nemos revient aux morceaux de 15 à 30 secondes.";
$("tr-copy").before(liveBtn);
function renderLiveToggle() {
  const on = !!recState.liveMode;
  liveBtn.classList.toggle("on", on);
  liveBtn.textContent = on ? "Arrêter le direct" : "Afficher le texte en direct";
  // it changes how this recording is transcribed: nothing to show on a finished meeting (#554)
  liveBtn.hidden = !(openNote && recState.active && recState.recording && recState.id === openNote.id);
}
liveBtn.addEventListener("click", async () => {
  const mode = recState.liveMode ? "chunks" : "live";
  try {
    const r = await fetch("/api/meeting/transcription-mode", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ mode }), signal: AbortSignal.timeout(5000) });
    const j = await r.json();
    if (j.mode) recState.liveMode = j.mode === "live";
  } catch (_) {}
  renderLiveToggle();
  renderTranscriptStatus();
});

// Live text (#159): what the stream heard and the chunks have not transcribed yet, shown under the transcript.
// Never saved: the chunks' transcript replaces it as it comes.
let liveText = null;   // { id, text: [..], interim, streaming }
function renderLive() {
  const box = $("transcript");
  let row = $("transcript-live");
  const lv = liveText && openNote && liveText.id === openNote.id ? liveText : null;
  const has = lv && (lv.text.length || lv.interim);
  if (!has) { if (row) row.remove(); box.hidden = !box.children.length; return; }
  const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
  if (!row) {
    row = document.createElement("div");
    row.id = "transcript-live";
    row.className = "tseg live";
    const bubble = document.createElement("div");
    bubble.className = "tseg-bubble";
    const head = document.createElement("span");
    head.className = "tseg-head";
    const b = document.createElement("b");
    b.textContent = "En direct";
    head.append(b);
    const text = document.createElement("span");
    text.className = "tseg-text";
    bubble.append(head, text);
    row.append(bubble);
  }
  if (row !== box.lastElementChild) box.append(row);
  const text = row.querySelector(".tseg-text");
  text.textContent = lv.text.join(" ");
  if (lv.interim) {
    const i = document.createElement("i");
    i.className = "tseg-interim";
    i.textContent = (lv.text.length ? " " : "") + lv.interim;
    text.append(i);
  }
  box.hidden = false;
  if (nearBottom && !trQuery) box.scrollTop = box.scrollHeight;
}

let trQuery = "", trIndex = 0;
const fold = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
const hms = (iso) => new Date(iso).toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit", second: "2-digit" });

function renderTranscript(jump) {
  const box = $("transcript");
  const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
  box.innerHTML = "";
  const items = ((openNote && openNote.transcript) || []).map((s) => ({ s, rec: s.rec || 1, t: s.start_time || 0 }));
  // Minutes kept on disk get a marker only while transcription is blocked: otherwise they are simply queued.
  // Consecutive ones make a single marker, so an overload shows one line instead of one per chunk.
  if (transcriptBlocked()) for (const c of openNote.missing || []) items.push({ gap: c, rec: c.rec || 1, t: (c.offset || 0) - 0.001 });
  items.sort((a, b) => a.rec - b.rec || a.t - b.t);
  const rows = [];
  for (const it of items) {
    const p = rows[rows.length - 1];
    if (it.gap && p && p.gap && p.gap.rec === it.rec) { p.gap.duration = it.gap.offset + (it.gap.duration || 30) - p.gap.offset; continue; }
    // Consecutive segments of the same speaker share one bubble.
    if (it.s && p && p.segs && p.rec === it.rec && p.segs[0].speaker === it.s.speaker && p.segs[0].attribution === it.s.attribution) { p.segs.push(it.s); continue; }
    rows.push(it.gap ? { gap: { ...it.gap } } : { segs: [it.s], rec: it.rec });
  }
  for (const { gap, segs } of rows) {
    if (gap) {
      const row = document.createElement("div");
      row.className = "tseg-gap";
      const mm = Math.floor(gap.offset / 60), ss = Math.round(gap.offset % 60);
      const secs = Math.max(1, Math.round(gap.duration || 30));
      const dur = secs >= 90 ? Math.round(secs / 60) + " min" : secs + " s";
      row.textContent = `⚠ ${dur} ${tr("non transcrite")} — ${mm}:${String(ss).padStart(2, "0")}`;
      box.appendChild(row);
      continue;
    }
    const first = segs[0], me = first.attribution === "me";
    const row = document.createElement("div");
    row.className = "tseg " + (me ? "me" : "them");
    const bubble = document.createElement("div");
    bubble.className = "tseg-bubble";
    const head = document.createElement("span");
    head.className = "tseg-head";
    const label = first.speaker || (me ? "Moi" : "Les autres");
    const who = document.createElement("button");
    who.type = "button";
    who.className = "tseg-who";
    // stored labels stay French in reunion.json; only their display is translated (#595), a chosen name never
    who.textContent = speakerLabel(label);
    who.title = tr("Renommer ce locuteur dans toute la note");
    who.addEventListener("click", (ev) => { ev.stopPropagation(); openSpeakerPop(who, label); });
    head.append(who, " · " + hms(first.at));
    bubble.append(head);
    for (const s of segs) bubble.append(segmentPart(s));
    if (!me) {
      // a person, never Nemos's sphere: someone else is talking (#554)
      const av = document.createElement("span");
      av.className = "tseg-avatar";
      av.setAttribute("aria-hidden", "true");
      av.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/></svg>';
      row.appendChild(av);
    }
    row.appendChild(bubble);
    box.appendChild(row);
  }
  renderLive();
  box.hidden = !box.children.length;
  const hits = box.querySelectorAll("mark");
  updateSearchCount(hits.length);
  if (trQuery && hits.length) {
    if (trIndex >= hits.length) trIndex = hits.length - 1;
    focusHit(hits, false);
  } else if (jump || nearBottom) box.scrollTop = box.scrollHeight;
  renderTranscriptStatus();
}

// The name the user gave a speaker (kept in speakerNames, the segments untouched), else its label translated.
function speakerLabel(label) {
  const name = window.NoteExport.speakerOf({ speaker: label }, (openNote && openNote.speakerNames) || {});
  return name !== label ? name : tr(label);
}

// Click on a speaker's name: rename it everywhere in the note, with the event's guests offered.
const openSpeakerPop = (() => {
  const pop = document.createElement("div");
  pop.className = "spk-pop";
  pop.hidden = true;
  pop.setAttribute("role", "dialog");
  const head = document.createElement("p");
  head.className = "spk-head";
  const input = document.createElement("input");
  input.type = "text";
  input.maxLength = 80;
  input.setAttribute("data-noi18n", "");
  input.setAttribute("aria-label", tr("Nom du locuteur"));
  const guests = document.createElement("div");
  guests.className = "spk-guests";
  guests.setAttribute("data-noi18n", "");
  const row = document.createElement("div");
  row.className = "spk-row";
  const ok = document.createElement("button");
  ok.type = "button";
  ok.className = "btn-primary small";
  ok.textContent = "Renommer";
  const back = document.createElement("button");
  back.type = "button";
  back.className = "btn-ghost small";
  const msg = document.createElement("p");
  msg.className = "spk-msg";
  msg.setAttribute("role", "status");
  row.append(ok, back);
  pop.append(head, input, guests, row, msg);
  document.body.append(pop);
  let label = "";
  const close = () => { pop.hidden = true; };
  async function save(name) {
    if (!openNote) return;
    const r = await fetch(`/api/meeting/${encodeURIComponent(openNote.id)}/speakers`, {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ speakerNames: { [label]: name } }), signal: AbortSignal.timeout(10000),
    }).then((x) => x.json()).catch(() => ({ error: "Impossible de joindre le moteur de Nemos." }));
    if (r.error) { msg.textContent = tr(r.error); return; }
    openNote.speakerNames = r.speakerNames || {};
    close();
    renderTranscript(false);
  }
  ok.addEventListener("click", () => save(input.value.trim()));
  back.addEventListener("click", () => save(""));
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { e.preventDefault(); save(input.value.trim()); }
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
  });
  pop.addEventListener("click", (e) => e.stopPropagation());
  document.addEventListener("click", () => { if (!pop.hidden) close(); });
  return (anchor, lab) => {
    label = lab;
    const names = (openNote && openNote.speakerNames) || {};
    head.textContent = tr("Renommer") + " « " + tr(lab) + " »";
    input.value = names[lab] || "";
    input.placeholder = tr(lab);
    back.textContent = tr("Revenir à") + " « " + tr(lab) + " »";
    back.hidden = !names[lab];
    msg.textContent = "";
    guests.innerHTML = "";
    for (const g of othersOf(openNote && openNote.attendees)) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "chip spk-guest";
      b.textContent = g;
      b.addEventListener("click", () => save(g));
      guests.append(b);
    }
    guests.hidden = !guests.children.length;
    const r = anchor.getBoundingClientRect();
    pop.hidden = false;
    pop.style.top = Math.min(r.bottom + 6, innerHeight - pop.offsetHeight - 8) + "px";
    pop.style.left = Math.max(8, Math.min(r.left, innerWidth - pop.offsetWidth - 8)) + "px";
    input.focus();
    input.select();
  };
})();

// One segment inside a bubble, with its own delete button (two clicks).
function segmentPart(s) {
  const part = document.createElement("div");
  part.className = "tseg-part";
  const t = document.createElement("span");
  t.className = "tseg-text";
  markText(t, s.text);
  const del = document.createElement("button");
  del.type = "button";
  del.className = "tseg-del";
  del.title = "Supprimer ce bloc de la transcription";
  del.setAttribute("aria-label", "Supprimer ce bloc");
  del.innerHTML = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/></svg>';
  const segIndex = openNote.transcript.indexOf(s);
  part.dataset.seg = segIndex;
  del.addEventListener("click", (ev) => {
    ev.stopPropagation();
    if (!del.classList.contains("armed")) {
      del.classList.add("armed");
      del.title = "Cliquer encore pour supprimer";
      setTimeout(() => { del.classList.remove("armed"); del.title = "Supprimer ce bloc de la transcription"; }, 3000);
      return;
    }
    deleteSegment(segIndex, s);
  });
  part.append(t, del);
  return part;
}

function markText(el, text) {
  text = String(text || "");
  if (!trQuery) { el.textContent = text; return; }
  const hay = fold(text), q = fold(trQuery);
  let i = 0, j;
  // fold() must keep the text length so match offsets map back to the original text.
  const same = hay.length === text.length;
  if (!same) { el.textContent = text; if (hay.includes(q)) { const m = document.createElement("mark"); m.textContent = text; el.textContent = ""; el.append(m); } return; }
  while ((j = hay.indexOf(q, i)) !== -1) {
    if (j > i) el.append(text.slice(i, j));
    const m = document.createElement("mark");
    m.textContent = text.slice(j, j + q.length);
    el.append(m);
    i = j + q.length;
  }
  if (i < text.length) el.append(text.slice(i));
}
function updateSearchCount(n) {
  $("tr-count").textContent = trQuery ? (n ? `${Math.min(trIndex, n - 1) + 1}/${n}` : "0") : "";
  $("tr-prev").hidden = $("tr-next").hidden = !trQuery || n < 2;
}
function focusHit(hits, smooth) {
  hits.forEach((h, k) => h.classList.toggle("cur", k === trIndex));
  const h = hits[trIndex];
  if (!h) return;
  const box = $("transcript");
  const top = h.getBoundingClientRect().top - box.getBoundingClientRect().top + box.scrollTop - box.clientHeight / 3;
  box.scrollTo({ top, behavior: smooth ? "smooth" : "auto" });
  updateSearchCount(hits.length);
}
function stepHit(d) {
  const hits = $("transcript").querySelectorAll("mark");
  if (!hits.length) return;
  trIndex = (trIndex + d + hits.length) % hits.length;
  focusHit(hits, true);
}
$("tr-q").addEventListener("input", (e) => { trQuery = e.target.value.trim(); trIndex = 0; renderTranscript(false); });
$("tr-q").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); stepHit(e.shiftKey ? -1 : 1); }
  if (e.key === "Escape" && trQuery) { e.preventDefault(); e.stopPropagation(); e.target.value = ""; trQuery = ""; renderTranscript(true); }
});
$("tr-next").addEventListener("click", () => stepHit(1));
$("tr-prev").addEventListener("click", () => stepHit(-1));
$("tr-copy").addEventListener("click", () => copyNote("transcript"));
$("tr-close").addEventListener("click", () => {
  $("rec-panel").hidden = true;
  panelClosedByUser = true;
  renderRecBar();
});

function renderTranscriptStatus() {
  if (!openNote) return;
  const p = openNote.pending || 0;
  const rec = recState.active && recState.recording && recState.id === openNote.id;
  const banner = blockedIds.has(openNote.id);
  let t = "";
  if (banner) t = "";
  else if (transcriptError) t = transcriptError;
  else if (p && openNote.source === "import" && openNote.chunks >= p) t = `Transcription de l'enregistrement : ${openNote.chunks - p} sur ${openNote.chunks} extraits`;
  else if (p) t = `Transcription en cours… (${p} extrait${p > 1 ? "s" : ""} en attente)`;
  else if (rec && recState.live && recState.stream) t = "En direct : le texte apparaît pendant que les gens parlent, puis la transcription le remplace.";
  else if (rec && recState.live) t = "En direct : le texte apparaît quelques secondes après avoir été dit.";
  else if (rec && recState.liveFallback === "stream") t = "Le direct s'est coupé : Nemos continue par morceaux de 15 à 30 secondes, sans perte d'audio.";
  else if (rec && recState.liveFallback) t = "Le direct ne suivait plus : Nemos est revenu aux morceaux de 15 à 30 secondes.";
  else if (rec) t = "Le texte apparaît 15 à 30 secondes après avoir été dit.";
  else if (!(openNote.transcript || []).length && openNote.chunks) t = "Aucune parole transcrite.";
  $("transcript-status").textContent = t;
  // Three dots under the last segment while a chunk is queued or being transcribed; a blocked transcription hides them.
  $("transcript-dots").hidden = !(p && !transcriptBlocked());
  renderLiveToggle();
  updateSynthPill();
}

window.onTranscript = (msg) => {
  if (!openNote || msg.id !== openNote.id) return;
  if (msg.summaryStatus) {
    summaryState = msg.summaryStatus === "generating" ? "generating" : "";
    summaryError = msg.summaryStatus === "error" ? msg.summaryError || "Échec de la synthèse." : "";
    if (msg.summary !== undefined) { openNote.summary = msg.summary; openNote.summaryCut = !!msg.summaryCut; }
    if (msg.summaryTemplate) openNote.summaryTemplate = msg.summaryTemplate;
    renderSummary();
    return;
  }
  if (msg.live) liveText = { id: msg.id, ...msg.live };
  // Live text only: update the live bubble, not the whole transcript.
  if (msg.live && !Array.isArray(msg.segments) && !("pending" in msg) && !("error" in msg)) {
    renderLive();
    if (recState.active && recState.recording && recState.id === openNote.id && liveText.text.length) openPanel();
    return;
  }
  if (Array.isArray(msg.segments)) openNote.transcript = msg.segments;
  if (typeof msg.pending === "number") openNote.pending = msg.pending;
  if (Array.isArray(msg.missing)) openNote.missing = msg.missing;
  // A "pending only" message (chunk just queued) must not clear an error shown for an earlier chunk.
  if ("error" in msg) transcriptError = msg.error || "";
  renderTranscript(false);
  if (recState.active && recState.recording && recState.id === openNote.id && (openNote.transcript || []).length) openPanel();
  renderRecBar();
};

// A citation of an answer (#645): the note opens on the transcript, at the segment, briefly highlighted.
window.openCite = async (id, t) => {
  await saveNow();
  let note;
  try {
    const r = await fetch("/api/meeting/" + encodeURIComponent(id));
    if (!r.ok) throw new Error();
    note = await r.json();
  } catch (_) { alert("Impossible d'ouvrir cette note."); return; }
  showNote(note);
  showView("notes");
  panelClosedByUser = false;
  openPanel();
  const part = $("transcript").querySelector(`[data-seg="${window.NoteExport.segmentAt(note, t)}"]`);
  if (!part) return;
  requestAnimationFrame(() => {
    part.scrollIntoView({ block: "center", behavior: window.scrollMotion() });
    part.classList.add("cited");
    setTimeout(() => part.classList.remove("cited"), 2500);
  });
};

// The Assistant's window leaves the citation clicked there in localStorage. -> true when there was one.
window.openPendingCite = () => {
  let c = null;
  try { c = JSON.parse(localStorage.getItem("nemos.openCite") || "null"); localStorage.removeItem("nemos.openCite"); } catch (_) {}
  if (!c || !c.id) return false;
  window.openCite(String(c.id), Number(c.t) || 0);
  return true;
};
// without the desktop host, the Assistant is a popup of this browser: no event from the server
window.addEventListener("storage", (e) => { if (e.key === "nemos.openCiteNow") window.openPendingCite(); });

function renderAnswers() {
  const box = $("note-answers-list");
  box.innerHTML = "";
  for (const m of askHistory) {
    const d = document.createElement("div");
    d.className = "msg " + m.role;
    if (m.role === "assistant") { d.classList.add("md"); d.innerHTML = mdToHtml(m.text); window.Cites.link(d, m.cites, window.openCite); } else d.textContent = m.text;
    box.appendChild(d);
    if (m.cards) box.append(...m.cards);   // what Nemos proposes to keep, with its state
  }
  $("note-answers").hidden = !askHistory.length;
  box.scrollTop = box.scrollHeight;
}
$("note-answers-x").addEventListener("click", () => { askHistory = []; renderAnswers(); });
$("note-ask").addEventListener("submit", async (e) => {
  e.preventDefault();
  const q = $("note-ask-input").value.trim();
  if (!q || !openNote) return;
  $("note-ask-input").value = "";
  askHistory.push({ role: "user", text: q });
  askHistory.push({ role: "assistant", text: "…" });
  renderAnswers();
  await saveNow();
  let r;
  try {
    r = await (await fetch("/api/meeting/ask", {
      method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: openNote.id, history: askHistory.slice(0, -1).map(({ role, text }) => ({ role, text })), agentId: meetingPicker ? meetingPicker.value : "" }),
    })).json();
  } catch (_) { r = { error: "Impossible de joindre le moteur de Nemos." }; }
  askHistory[askHistory.length - 1] = { role: "assistant", text: r.text || r.error || "Pas de réponse.", cites: r.cites,
    cards: window.learnCard ? (r.learn || []).map(window.learnCard) : [] };
  renderAnswers();
  for (const l of r.learned || []) window.notifyLearned(l);
});

// "Nemos, résume la réunion" (#247): the question goes to the open meeting note, or to the latest one.
// agentId (#313): the agent called by its name answers here; empty means the meeting's own choice.
window.askMeeting = async (q, agentId = "") => {
  if (!openNote) {
    try { notesCache = await (await fetch("/api/meetings")).json(); } catch (_) {}
    if (!notesCache.length) return;
    await openNoteById(notesCache[0].id);
    if (!openNote) return;
  }
  $("note-ask-input").value = q;
  $("note-ask").requestSubmit();
};

// Nemos opens a meeting from the Dialogue ([[OUVRIR_APP]], #313): true when the note opened.
window.openMeeting = async (id) => {
  try {
    const r = await fetch("/api/meeting/" + encodeURIComponent(id));
    if (!r.ok) return false;
    showNote(await r.json());
    return true;
  } catch (_) { return false; }
};

(async () => {
  let st = { active: false };
  try { st = await (await fetch("/api/meeting/current")).json(); } catch (_) {}
  if (st.liveText && st.id) liveText = { id: st.id, ...st.liveText };
  window.onMeetingState(st);
  const recId = st.active && (st.recording || st.stopping) ? st.id : null;
  // the app opens on today's events; only a note being recorded comes back by itself
  if (recId) {
    try {
      const r = await fetch("/api/meeting/" + encodeURIComponent(recId));
      if (r.ok) showNote(await r.json());
    } catch (_) {}
  }
  // Réunions (meetings) opens first at launch (#192), unless the user already switched tab meanwhile;
  // a meeting being recorded always brings it back.
  if (recId || document.documentElement.dataset.view === "notes") showView("notes");
  followRecordings = true;
})();


let summaryState = "", summaryError = "", summaryTemplates = [];
async function loadTplOptions() {
  try { summaryTemplates = await (await fetch("/api/summary/templates")).json(); } catch (_) { if (!summaryTemplates.length) summaryTemplates = [{ id: "reunion", name: "Réunion" }]; }
  const sel = $("summary-template"), prev = sel.value;
  sel.innerHTML = "";
  for (const t of summaryTemplates) sel.add(new Option(t.name, t.id));
  if (prev && summaryTemplates.some((t) => t.id === prev)) sel.value = prev;
  if (openNote) renderSummary();
}
loadTplOptions();

function noteMeetLink(n) {
  if (n.meetLink) return n.meetLink;
  const ev = n.eventId && typeof agendaData !== "undefined" ? (agendaData.events || []).find((e) => e.id === n.eventId) : null;
  return (ev && ev.link) || "";
}
function updateSynthPill() {
  const pill = $("synth-pill");
  updateJoinPill();
  if (!openNote) { pill.hidden = true; return; }
  const rec = recState.active && (recState.recording || recState.stopping) && recState.id === openNote.id;
  const hasText = (openNote.transcript || []).length > 0 || !!String(openNote.notes || "").trim();
  const gen = summaryState === "generating";
  pill.hidden = !(gen || (hasText && !rec && !openNote.pending));
  pill.classList.toggle("busy", gen);
  updateJoinPill();
  $("summary-run").disabled = gen;
  $("summary-run").lastElementChild.textContent = gen ? "Amélioration en cours…" : String(openNote.summary || "").trim() ? "Régénérer les notes améliorées" : "Améliorer mes notes";
}

function renderSummary() {
  const card = $("note-summary");
  if (!openNote) { card.hidden = true; updateSynthPill(); return; }
  const has = !!String(openNote.summary || "").trim();
  const gen = summaryState === "generating";
  card.hidden = !has && !gen && !summaryError;
  const tpl = openNote.summaryTemplate && summaryTemplates.find((t) => t.id === openNote.summaryTemplate);
  if (tpl) $("summary-template").value = tpl.id;
  else if (!$("summary-template").value && summaryTemplates.length) $("summary-template").value = summaryTemplates[0].id;
  $("summary-tpl-name").textContent = tpl && has && !gen ? "· " + tr(tpl.name) : "";
  card.classList.toggle("busy", gen);
  const body = $("summary-body");
  if (gen) {
    body.hidden = false;
    body.innerHTML = '<div class="summary-skel"><i></i><i></i><i></i><i></i></div>';
    $("summary-msg").textContent = "Nemos rédige la synthèse…";
  } else {
    body.innerHTML = has ? mdToHtml(openNote.summary) : "";
    if (has) markMine(body, openNote.notes);
    body.hidden = !has;
    $("summary-msg").textContent = summaryError || (has && openNote.summaryCut ? "Réunion trop longue pour ce modèle : une partie n'a pas pu être lue en entier." : "");
  }
  updateSynthPill();
  applyNoteView();
}

function noteViewOf(n) {
  const saved = localStorage.getItem("nemos.noteView." + n.id);
  if (saved === "mine" || saved === "enh") return saved;
  return String(n.summary || "").trim() ? "enh" : "mine";
}
function applyNoteView() {
  const tog = $("note-viewtog"), card = $("note-summary");
  if (!openNote) { tog.hidden = true; return; }
  const has = !!String(openNote.summary || "").trim();
  const gen = summaryState === "generating";
  const avail = has || gen || !!summaryError;
  tog.hidden = !avail;
  const v = avail ? noteViewOf(openNote) : "mine";
  for (const b of tog.querySelectorAll("button")) {
    const on = b.dataset.v === v;
    b.classList.toggle("on", on);
    b.setAttribute("aria-selected", on ? "true" : "false");
    b.tabIndex = on ? 0 : -1;   // one stop for Tab, the arrows do the rest
  }
  if (avail) card.hidden = v !== "enh";
  editor.hidden = v === "enh";
}
$("note-viewtog").addEventListener("click", (e) => {
  const b = e.target.closest("button[data-v]");
  if (!b || !openNote) return;
  localStorage.setItem("nemos.noteView." + openNote.id, b.dataset.v);
  applyNoteView();
  if (b.dataset.v === "mine") editor.focus();
});
$("note-viewtog").addEventListener("keydown", (e) => {
  const tabs = [...$("note-viewtog").querySelectorAll("button[data-v]")], i = tabs.indexOf(document.activeElement);
  const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key] * (document.documentElement.dir === "rtl" ? -1 : 1);
  const to = e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : step ? (i + step + tabs.length) % tabs.length : -1;
  if (i < 0 || to < 0 || !openNote) return;
  e.preventDefault();
  localStorage.setItem("nemos.noteView." + openNote.id, tabs[to].dataset.v);
  applyNoteView();
  tabs[to].focus();
});
// Lines the AI marks with ◆ come from the user's notes; without any marker, match them by similarity.
function markMine(root, notes) {
  const items = [...root.querySelectorAll("li, p")];
  let marked = 0;
  for (const el of items) {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = walker.nextNode())) {
      if (node.parentElement.closest("li, p") !== el) continue;
      if (node.nodeValue.includes("◆")) { node.nodeValue = node.nodeValue.replace(/◆\s?/g, ""); el.classList.add("mine"); marked++; }
    }
  }
  if (marked) return;
  const norm = (t) => t.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9 ]/g, " ").split(/\s+/).filter((w) => w.length > 3);
  const lines = String(notes || "").split(/\n/).map(norm).filter((w) => w.length >= 2);
  if (!lines.length) return;
  for (const el of items) {
    const w = new Set(norm(el.textContent));
    if (!w.size) continue;
    if (lines.some((l) => l.filter((x) => w.has(x)).length / l.length >= 0.6)) el.classList.add("mine");
  }
}

$("summary-run").addEventListener("click", async () => {
  if (!openNote || summaryState === "generating") return;
  const id = openNote.id;
  if (dirty) await saveNow();
  summaryState = "generating"; summaryError = ""; localStorage.setItem("nemos.noteView." + id, "enh");
  renderSummary();
  const r = await fetch(`/api/meeting/${id}/summary`, {
    method: "POST", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ template: $("summary-template").value, agentId: meetingPicker ? meetingPicker.value : "" }),
  }).then((x) => x.json()).catch(() => ({ error: "Moteur injoignable." }));
  if (!openNote || openNote.id !== id) return;
  summaryState = "";
  if (r.error) summaryError = r.error;
  else { openNote.summary = r.summary; openNote.summaryCut = !!r.summaryCut; openNote.summaryTemplate = r.summaryTemplate; localStorage.setItem("nemos.noteView." + id, "enh"); }
  renderSummary();
  if (!r.error) $("note-summary").scrollIntoView({ behavior: window.scrollMotion(), block: "start" });
});
$("synth-pill").addEventListener("mouseenter", () => loadTplOptions());

function updateJoinPill() {
  const j = $("join-pill");
  if (!j) return;
  const link = openNote ? noteMeetLink(openNote) : "";
  const end = openNote && Date.parse(openNote.eventEnd || "");
  const over = end ? Date.now() > end + 15 * 60000 : false;
  j.hidden = !link || over || !$("synth-pill").hidden;
  if (link) j.href = link;
}
setInterval(updateJoinPill, 60000);
$("join-pill").addEventListener("click", () => {
  if (openNote && !(recState.active && (recState.recording || recState.stopping) && recState.id === openNote.id)) startRecording();
});
$("synth-edit").addEventListener("click", () => { if (window.openSetup) window.openSetup("", "syntheses"); });

async function deleteSegment(index, seg) {
  if (!openNote) return;
  const r = await fetch(`/api/meeting/${openNote.id}/transcript/delete`, {
    method: "POST", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ index, at: seg.at }),
  }).then((x) => x.json()).catch(() => ({ error: "Moteur injoignable." }));
  if (r.error) { $("note-saved").textContent = r.error; return; }
  openNote.transcript = r.transcript;
  renderTranscript(false);
  $("note-saved").textContent = "Bloc retiré de la transcription.";
  setTimeout(() => { if ($("note-saved").textContent === "Bloc retiré de la transcription.") $("note-saved").textContent = ""; }, 2500);
}

// Copy as HTML too, so formatting survives pasting into Notion.
const hm = (iso) => new Date(iso).toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
function transcriptMd(note) {
  return window.NoteExport.transcriptMd(note, hm);
}
function copyParts(kind) {
  const n = openNote;
  const notes = kind === "notes" || kind === "all" ? (dirty ? htmlToMd(editor) : String(n.notes || "")).trim() : "";
  const parts = [];
  const enh = String(n.summary || "").replace(/◆\s?/g, "");
  const under = (md) => window.NoteExport.nestHeadings(md, 3);
  if ((kind === "summary" || kind === "all") && enh) parts.push(kind === "all" ? "## Notes améliorées\n\n" + under(enh) : enh);
  if (notes) parts.push(kind === "all" ? "## Mes notes\n\n" + under(notes) : notes);
  if ((kind === "transcript" || kind === "all") && (n.transcript || []).length) parts.push(kind === "all" ? "## Transcription\n\n" + transcriptMd(n) : transcriptMd(n));
  let md = parts.join("\n\n");
  if (kind === "all" && md) md = `# ${window.NoteExport.mdText(n.title || "Sans titre")}\n\n` + md;
  return md;
}
async function copyNote(kind) {
  if (!openNote) return;
  const md = copyParts(kind);
  const label = { summary: "la synthèse", transcript: "la transcription", notes: "tes notes", all: "la note" }[kind];
  if (!md) { $("note-saved").textContent = `Rien à copier pour ${label}.`; return; }
  const plain = window.NoteExport.plainText(md);
  try {
    if (window.ClipboardItem) {
      await navigator.clipboard.write([new ClipboardItem({
        "text/html": new Blob([mdToHtml(md, true)], { type: "text/html" }),
        "text/plain": new Blob([plain], { type: "text/plain" }),
      })]);
    } else await navigator.clipboard.writeText(plain);
    $("note-saved").textContent = `✓ Copié : ${label}`;
  } catch (_) {
    $("note-saved").textContent = "Copie impossible.";
  }
  setTimeout(() => { if ($("note-saved").textContent.startsWith("✓ Copié")) $("note-saved").textContent = ""; }, 2500);
}
(() => {
  const btn = $("note-copy"), pop = $("copy-pop");
  const close = () => { pop.hidden = true; btn.setAttribute("aria-expanded", "false"); };
  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    if (!pop.hidden) return close();
    const n = openNote || {};
    pop.querySelector('[data-copy="summary"]').disabled = !n.summary;
    pop.querySelector('[data-copy="transcript"]').disabled = !(n.transcript || []).length;
    pop.hidden = false;
    btn.setAttribute("aria-expanded", "true");
  });
  pop.addEventListener("click", (e) => {
    const b = e.target.closest("[data-copy]");
    if (!b || b.disabled) return;
    close();
    copyNote(b.dataset.copy);
  });
  document.addEventListener("click", (e) => { if (!pop.hidden && !e.target.closest(".copy-menu")) close(); });
})();

// A note as a file: Markdown, subtitles, or a PDF through the system's print dialog.
(() => {
  const btn = $("note-download"), pop = $("dl-pop");
  const close = () => { pop.hidden = true; btn.setAttribute("aria-expanded", "false"); };
  const named = () => ({ ...openNote, title: openNote.title || tr("Sans titre") });
  // the desktop host saves it in the Downloads folder (same as a browser)
  function saveFile(name, text, type) {
    const url = URL.createObjectURL(new Blob([text], { type }));
    const a = document.createElement("a");
    a.href = url;
    a.download = name;
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
    $("note-saved").textContent = "✓ Téléchargé : " + name;
  }
  function sheet() {
    let s = $("print-sheet");
    if (!s) {
      s = document.createElement("div");
      s.id = "print-sheet";
      s.className = "print-sheet";
      s.setAttribute("data-noi18n", "");
      document.body.append(s);
    }
    return s;
  }
  async function printNote() {
    const n = openNote, when = n.eventStart || n.createdAt;
    const s = sheet();
    s.innerHTML = mdToHtml(copyParts("all"), true);
    for (const p of s.querySelectorAll("p")) if (!p.textContent.trim()) p.remove();
    const meta = document.createElement("p");
    meta.className = "print-meta";
    const who = othersOf(n.attendees);
    // a file outlives "today": the full date
    const day = new Date(when).toLocaleDateString(LOCALE, { weekday: "long", day: "numeric", month: "long", year: "numeric" });
    meta.textContent = `${day} · ${tFmt(when)}` + (who.length ? " · " + speakerLabel("Moi") + ", " + who.join(", ") : "");
    const h1 = s.querySelector("h1");
    if (h1) h1.after(meta); else s.prepend(meta);
    document.documentElement.classList.add("print-note");
    // the print dialog names the PDF after the page title
    const title = document.title;
    document.title = window.NoteExport.fileName(named(), "pdf").replace(/\.pdf$/, "");
    const r = await fetch("/api/print", { method: "POST", signal: AbortSignal.timeout(5000) }).then((x) => x.json()).catch(() => ({ browser: true }));
    if (r.browser) window.print();
    setTimeout(() => { document.title = title; }, 4000);
  }
  window.addEventListener("afterprint", () => document.documentElement.classList.remove("print-note"));
  function download(kind) {
    if (!openNote) return;
    const label = (s) => tr(s);
    if (kind === "md") {
      const md = copyParts("all");
      if (!md) { $("note-saved").textContent = "Rien à télécharger : la note est vide."; return; }
      saveFile(window.NoteExport.fileName(named(), "md"), md + "\n", "text/markdown;charset=utf-8");
    } else if (kind === "srt") {
      // Windows players read a subtitle file without this mark as ANSI
      saveFile(window.NoteExport.fileName(named(), "srt"), "﻿" + window.NoteExport.srt(openNote, label), "application/x-subrip;charset=utf-8");
    } else if (kind === "vtt") {
      saveFile(window.NoteExport.fileName(named(), "vtt"), window.NoteExport.vtt(openNote, label), "text/vtt;charset=utf-8");
    } else if (kind === "pdf") printNote();
  }
  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    if (!pop.hidden) return close();
    const n = openNote || {};
    const said = !!(n.transcript || []).length;
    pop.querySelector('[data-dl="srt"]').disabled = !said;
    pop.querySelector('[data-dl="vtt"]').disabled = !said;
    pop.hidden = false;
    btn.setAttribute("aria-expanded", "true");
  });
  pop.addEventListener("click", (e) => {
    const b = e.target.closest("[data-dl]");
    if (!b || b.disabled) return;
    close();
    download(b.dataset.dl);
  });
  document.addEventListener("click", (e) => { if (!pop.hidden && !e.target.closest(".dl-menu")) close(); });
})();


(() => {
  const btn = $("note-notion"), pop = $("notion-pop"), msg = $("np-msg");
  let opts = null, notionId = "";   // Notion lists of the connector chosen in the menu
  const sameConnector = (n) => !!(n.exported && (!n.exported.connector || n.exported.connector === notionId));
  const close = () => { pop.hidden = true; btn.setAttribute("aria-expanded", "false"); };
  const byName = (a, b) => a.name.localeCompare(b.name, "fr");
  const done = (o) => (/termin|annul|archiv|fini/i.test(o.state || "") ? 1 : 0);
  const fold = (x) => String(x).normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  // One control per Notion property: a list for select/status, chips + search for a relation (several pages, #339).
  // get() is a string for a list, an array of page ids for a relation; set() takes either (older exports kept one id).
  let ctls = [];
  const optOf = (f, id) => f.options.find((o) => o.id === id);
  const asIds = (v) => (Array.isArray(v) ? v : v ? [v] : []).filter(Boolean);
  function optionsFor(f) {
    let list = f.options;
    if (f.type === "relation") {
      for (const c of ctls) {
        if (c.f === f || c.f.type !== "relation") continue;
        const chosen = c.get().map((id) => optOf(c.f, id)).filter(Boolean);
        if (!chosen.length) continue;
        const linked = list.filter((o) => chosen.some((x) => o.links.includes(x.id) || x.links.includes(o.id)));
        if (linked.length) list = linked;
      }
    }
    return list.slice().sort((a, b) => done(a) - done(b) || byName(a, b));
  }
  function selectCtl(f) {
    const s = document.createElement("select");
    s.dataset.name = f.name;
    s.setAttribute("data-noi18n", ""); // Notion property options are the user's own data (the list lives outside #np-fields while open)
    const c = { f, el: s, get: () => s.value, set: (v) => { s.value = asIds(v)[0] || ""; } };
    c.refresh = () => {
      const prev = s.value, list = optionsFor(f);
      s.innerHTML = "";
      s.add(new Option("— Aucun —", ""));
      for (const o of list) s.add(new Option(o.name + (done(o) ? " (" + o.state + ")" : ""), o.id));
      if (prev && !list.some((o) => o.id === prev) && optOf(f, prev)) s.add(new Option(optOf(f, prev).name, prev));
      s.value = prev;
    };
    s.addEventListener("change", () => refill(c));
    return c;
  }
  function relationCtl(f) {
    let chosen = [];
    const box = document.createElement("div");
    box.className = "np-rel";
    const chips = document.createElement("div");
    chips.className = "np-rel-chips";
    chips.setAttribute("data-noi18n", ""); // page names are the user's own
    const q = document.createElement("input");
    q.type = "search"; q.className = "np-rel-q"; q.autocomplete = "off";
    q.placeholder = "Rechercher dans « " + (f.target || f.name) + " »…";
    q.setAttribute("aria-label", f.name);
    const list = document.createElement("div");
    list.className = "np-rel-list"; list.hidden = true;
    list.setAttribute("role", "listbox");
    list.setAttribute("data-noi18n", "");
    box.append(chips, q, list);
    const c = { f, el: box, get: () => chosen.slice(), set: (v) => { chosen = asIds(v).filter((id) => optOf(f, id)); drawChips(); } };
    function drawChips() {
      chips.innerHTML = "";
      for (const id of chosen) {
        const o = optOf(f, id);
        const chip = document.createElement("span");
        chip.className = "np-chip";
        chip.append(o ? o.name : "…");
        const x = document.createElement("button");
        x.type = "button"; x.textContent = "×";
        x.title = tr("Retirer"); x.setAttribute("aria-label", x.title); // chips are skipped by i18n.js (page names)
        x.addEventListener("click", () => { chosen = chosen.filter((y) => y !== id); drawChips(); refill(c); });
        chip.append(x);
        chips.append(chip);
      }
    }
    function pick(o) {
      if (!chosen.includes(o.id)) chosen.push(o.id);
      q.value = ""; list.hidden = true;
      drawChips(); refill(c);
    }
    let active = 0, shown = [];
    function drawList(note) {
      const term = fold(q.value.trim());
      shown = optionsFor(f).filter((o) => !chosen.includes(o.id) && (!term || fold(o.name).includes(term))).slice(0, 30);
      list.innerHTML = "";
      active = Math.min(active, Math.max(0, shown.length - 1));
      shown.forEach((o, i) => {
        const it = document.createElement("div");
        it.className = "np-rel-item" + (i === active ? " active" : "");
        it.setAttribute("role", "option");
        it.textContent = o.name + (done(o) ? " (" + o.state + ")" : "");
        it.addEventListener("mousedown", (e) => { e.preventDefault(); pick(o); }); // mousedown: the input keeps the focus
        list.append(it);
      });
      if (!shown.length || note) {
        const p = document.createElement("div");
        p.className = "np-rel-note";
        p.textContent = tr(note || "Aucun résultat");
        list.append(p);
      }
      list.hidden = false;
    }
    // Bases over the listed limit (or a name not in the list yet) are searched in Notion as you type.
    let timer = 0, seq = 0;
    function remote() {
      clearTimeout(timer);
      const term = q.value.trim();
      if (term.length < 2 || (!f.more && shown.length)) return;
      timer = setTimeout(async () => {
        const mine = ++seq;
        drawList("Recherche dans Notion…");
        try {
          const r = await (await fetch("/api/connectors/" + encodeURIComponent(notionId) + "/search?field=" + encodeURIComponent(f.name) + "&q=" + encodeURIComponent(term))).json();
          if (mine !== seq) return;
          for (const o of r.options || []) if (!optOf(f, o.id)) f.options.push(o);
          drawList(r.error || "");
        } catch (_) { if (mine === seq) drawList("Impossible de joindre le moteur de Nemos."); }
      }, 350);
    }
    q.addEventListener("focus", () => drawList());
    q.addEventListener("input", () => { active = 0; drawList(); remote(); });
    q.addEventListener("blur", () => { list.hidden = true; });
    q.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); active = Math.max(0, Math.min(shown.length - 1, active + (e.key === "ArrowDown" ? 1 : -1))); drawList(); }
      else if (e.key === "Enter") { e.preventDefault(); if (!list.hidden && shown[active]) pick(shown[active]); }
      else if (e.key === "Escape" && !list.hidden) { e.preventDefault(); e.stopPropagation(); list.hidden = true; }
      else if (e.key === "Backspace" && !q.value && chosen.length) { chosen.pop(); drawChips(); refill(c); }
    });
    c.refresh = () => { if (!list.hidden) drawList(); };
    return c;
  }
  function refill(except) { for (const c of ctls) if (c !== except) c.refresh(); }
  function buildFields() {
    const box = $("np-fields");
    box.innerHTML = "";
    ctls = [];
    for (const f of opts.fields) {
      const lab = document.createElement(f.type === "relation" ? "div" : "label");
      lab.className = "np-field";
      const name = document.createElement("span");
      name.setAttribute("data-noi18n", "");
      name.textContent = f.name;
      lab.append(name);
      if (f.error) {
        const p = document.createElement("span");
        p.className = "np-hint";
        p.textContent = f.error;
        lab.append(p);
        box.append(lab);
        continue;
      }
      const c = f.type === "relation" ? relationCtl(f) : selectCtl(f);
      lab.append(c.el);
      box.append(lab);
      if (c.el.tagName === "SELECT" && window.richSelect) window.richSelect(c.el); // created after load, so not covered by enhanceAll
      ctls.push(c);
    }
    refill();
  }
  const mode = () => (document.querySelector('input[name="np-mode"]:checked') || {}).value || "new";
  function setExportMode(v) {
    const r = document.querySelector(`input[name="np-mode"][value="${v}"]`);
    if (r) r.checked = true;
    $("np-existing").hidden = v !== "existing";
    $("np-send").textContent = v === "existing" ? "Compléter la réunion" : "Envoyer";
  }
  document.querySelectorAll('input[name="np-mode"]').forEach((r) => r.addEventListener("change", () => setExportMode(mode())));
  function guess(n) {
    const prev = (sameConnector(n) && n.exported.values) || {};
    const hay = ((n.title || "") + " " + (n.attendees || []).map((a) => a.name || a.email || "").join(" ")).toLowerCase();
    for (const c of ctls) c.set("");
    refill();
    let found = false;
    for (const c of ctls) {
      const f = c.f, was = asIds(prev[f.name]).filter((id) => optOf(f, id));
      if (was.length) { c.set(f.type === "relation" ? was : was[0]); found = true; continue; }
      if (f.type !== "relation") continue;
      const hit = f.options.filter((o) => o.name.length >= 3 && hay.includes(o.name.toLowerCase())).sort((a, b) => b.name.length - a.name.length)[0];
      if (hit) { c.set([hit.id]); found = true; }
    }
    refill();
    if (found) for (const c of ctls) {
      const f = c.f;
      if (c.get().length || f.type !== "relation" || prev[f.name] === "") continue;
      const list = optionsFor(f);
      if (list.length === 1 && list.length < f.options.length) c.set([list[0].id]);
    }
    const tpl = { coaching: "coaching", decouverte: "1er appel" }[n.summaryTemplate] || "";
    if (tpl) for (const c of ctls) {
      const f = c.f;
      if (f.type === "relation" || c.get()) continue;
      const o = f.options.find((x) => x.name.toLowerCase() === tpl.toLowerCase());
      if (o) c.set(o.id);
    }
    refill();
    const day = (d) => (d ? String(d).slice(0, 10) : "");
    const when = day(n.eventStart || n.startedAt || n.createdAt);
    const words = (s) => new Set(String(s || "").toLowerCase().split(/[^a-zà-ÿ0-9]+/).filter((w) => w.length > 2));
    const tw = words(n.title);
    const match = (opts.meetings || []).find((x) => day(x.date) === when && [...words(x.name)].some((w) => tw.has(w)));
    $("np-url").value = "";
    $("np-meeting").value = match ? match.id : "";
    setExportMode((sameConnector(n) && n.exported.updated) || match ? "existing" : "new");
  }
  function showExported(n) {
    msg.innerHTML = "";
    if (!sameConnector(n)) return;
    msg.className = "np-msg ok";
    msg.append("✓ Déjà envoyée le " + new Date(n.exported.at).toLocaleDateString(LOCALE) + " · ");
    const a = document.createElement("a");
    a.href = n.exported.url; a.target = "_blank"; a.rel = "noopener"; a.textContent = "Ouvrir dans Notion";
    msg.append(a);
  }
  async function load(force) {
    $("np-form").hidden = true;
    msg.className = "np-msg";
    msg.textContent = "Lecture de tes listes Notion…";
    try {
      const r = await (await fetch("/api/connectors/" + encodeURIComponent(notionId) + "/options" + (force ? "?refresh=1" : ""))).json();
      if (r.error) { msg.className = "np-msg warn"; msg.textContent = r.error; return false; }
      opts = r;
    } catch (_) { msg.className = "np-msg warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; return false; }
    buildFields();
    const fmt = (d) => d ? new Date(d).toLocaleString(LOCALE, { weekday: "short", day: "numeric", month: "short", hour: d.length > 10 ? "2-digit" : undefined, minute: d.length > 10 ? "2-digit" : undefined }) + " · " : "";
    const ms = $("np-meeting");
    ms.innerHTML = "";
    ms.add(new Option("— Choisir —", ""));
    for (const x of opts.meetings || []) ms.add(new Option(fmt(x.date) + x.name, x.id));
    $("np-form").hidden = false;
    msg.textContent = "";
    return true;
  }
  btn.addEventListener("click", async (e) => {
    e.stopPropagation();
    if (!pop.hidden) return close();
    if (!openNote) return;
    pop.hidden = false;
    btn.setAttribute("aria-expanded", "true");
    sendView("list");
    msg.className = "np-msg"; msg.textContent = "";
    const items = $("sv-items");
    items.innerHTML = '<p class="np-hint">Chargement…</p>';
    let all = ((await fetch("/api/connectors").then((r) => r.json()).catch(() => ({}))).connectors || []);
    const toChoose = all.find((c) => c.type === "notion" && c.connected && !c.ready);
    all = all.filter((c) => c.ready);
    const mcp = window.mcpTaskDestinations ? await window.mcpTaskDestinations(openNote.id) : [];
    items.innerHTML = "";
    const add = (label, sub, onClick) => {
      const b = document.createElement("button");
      b.type = "button"; b.className = "sv-item";
      const s1 = document.createElement("strong"); s1.textContent = label;
      // the item is skipped by i18n.js (the name is the user's own): only the line below is translated
      const s2 = document.createElement("span"); s2.textContent = tr(sub);
      b.append(s1, s2);
      b.addEventListener("click", onClick);
      items.append(b);
    };
    // connected, but Nemos does not know where to file the meetings yet
    if (toChoose) add(toChoose.name, "Choisir ta base de réunions", () => { close(); window.openAppSettings("reunion"); });
    for (const c of all) {
      if (c.type === "email") add(c.name, "Envoyer les notes améliorées aux participants", () => { close(); window.openMailComposer && window.openMailComposer(openNote, c.id); });
      else if (c.type === "notion") {
        add(c.name, "Ranger la réunion dans ta base de réunions", async () => {
          sendView("notion");
          if (notionId !== c.id) { notionId = c.id; opts = null; }
          if (opts || (await load(false))) { guess(openNote); showExported(openNote); }
        });
        if (c.tasks) add(c.name, "Créer les tâches à partir des actions de la réunion", () => toTasks(c.id));
      } else if (c.tasks) add(c.name, "Créer les tâches à partir des actions de la réunion", () => toTasks(c.id, c.name));
      else add(c.name, c.type === "webhook" ? "Envoyer la réunion à ce webhook" : "Publier les notes améliorées dans ce canal", () => openTool(c));
    }
    // connected MCP servers that can create a task or an issue (#650)
    for (const d of mcp) {
      add(d.name, "Créer les tâches à partir des actions de la réunion", () => toTasks("mcp:" + d.id, d.name));
    }
    const toSettings = () => { close(); if (window.loadConnectors) window.loadConnectors(); if (window.openSetup) window.openSetup("", "connecteurs"); };
    if (!items.children.length) {
      msg.className = "np-msg warn";
      msg.textContent = "Aucun service connecté pour l'instant.";
      const go = document.createElement("button"); go.type = "button"; go.className = "np-link"; go.textContent = " En connecter un dans les réglages";
      go.addEventListener("click", toSettings);
      msg.append(go);
    } else {
      // always offer more destinations (#337): Réglages > Services
      add("+ Ajouter un service", "Notion, e-mail, Slack, webhook… dans les réglages", toSettings);
      items.lastChild.classList.add("sv-add");
      items.lastChild.querySelector("strong").textContent = tr("+ Ajouter un service");
    }
  });
  // dest: the name of Todoist or Things, for the result line; Notion keeps its own
  function toTasks(id, dest) {
    sendView("tasks");
    const box = $("sv-tasks-box");
    box.innerHTML = "";
    if (window.buildTaskPicker) box.append(window.buildTaskPicker(openNote.id, openNote.title, false, id, dest));
  }
  function sendView(v) {
    $("sv-list").hidden = v !== "list";
    $("sv-notion").hidden = v !== "notion";
    $("sv-tool").hidden = v !== "tool";
    $("sv-tasks").hidden = v !== "tasks";
    msg.className = "np-msg"; msg.textContent = "";
  }
  pop.querySelectorAll(".np-back").forEach((b) => b.addEventListener("click", () => sendView("list")));
  let toolChoice = null;
  function openTool(c) {
    toolChoice = c;
    sendView("tool");
    $("sv-tool-title").textContent = c.name;
    $("sv-tool-hint").textContent = c.type !== "webhook"
      ? "Nemos publie le titre, la date et les notes améliorées (ou tes notes s'il n'y en a pas encore). Rien ne part avant que tu cliques « Envoyer »."
      : "Nemos envoie à ce webhook le titre, la date, les participants, les notes améliorées, tes notes et la transcription.";
    $("sv-tool-send").disabled = false;
  }
  $("sv-tool-send").addEventListener("click", async () => {
    if (!toolChoice || !openNote) return;
    const send = $("sv-tool-send");
    send.disabled = true;
    msg.className = "np-msg"; msg.textContent = "Envoi en cours…";
    try {
      const r = await (await fetch("/api/meeting/" + encodeURIComponent(openNote.id) + "/send", {
        method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ connector: toolChoice.id }),
      })).json();
      msg.className = r.error ? "np-msg warn" : "np-msg ok";
      msg.textContent = r.error ? r.error : "✓ " + (r.message || "Envoyé.");
      if (r.error) send.disabled = false;
    } catch (_) { msg.className = "np-msg warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; send.disabled = false; }
  });
  $("np-refresh").addEventListener("click", async () => { if (await load(true)) { guess(openNote); showExported(openNote); } });
  $("np-url").addEventListener("input", () => { if ($("np-url").value.trim()) $("np-meeting").value = ""; });
  $("np-meeting").addEventListener("change", () => { if ($("np-meeting").value) $("np-url").value = ""; });
  $("np-send").addEventListener("click", async () => {
    if (!openNote) return;
    const send = $("np-send");
    const existing = mode() === "existing";
    const pageId = existing ? $("np-meeting").value : "", pageUrl = existing ? $("np-url").value.trim() : "";
    if (existing && !pageId && !pageUrl) { msg.className = "np-msg warn"; msg.textContent = "Choisis la réunion préparée, ou colle son lien Notion."; return; }
    send.disabled = true;
    msg.className = "np-msg";
    msg.textContent = "Envoi vers Notion…";
    try {
      if (dirty) await saveNow();
      const r = await (await fetch(`/api/meeting/${openNote.id}/export`, {
        method: "POST", headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ connector: notionId, values: Object.fromEntries(ctls.map((c) => [c.f.name, c.get()])), pageId, pageUrl }),
      })).json();
      if (r.error) { msg.className = "np-msg warn"; msg.textContent = r.error; return; }
      openNote.exported = r.exported || { url: r.url, at: new Date().toISOString() };
      showExported(openNote);
      msg.firstChild.textContent = r.updated ? "✓ Réunion complétée dans Notion · " : "✓ Réunion créée dans Notion · ";
    } catch (_) {
      msg.className = "np-msg warn"; msg.textContent = "Impossible de joindre le moteur de Nemos.";
    } finally { send.disabled = false; }
  });
  pop.addEventListener("click", (e) => e.stopPropagation());
  // A rich-select list lives in <body> while open, and re-renders its items on a pick: the clicked item may already be
  // detached here. Neither is a click outside the popup (#338).
  document.addEventListener("click", (e) => { if (!pop.hidden && e.target.isConnected && !e.target.closest(".notion-menu, .rich-select-dropdown")) close(); });
})();
