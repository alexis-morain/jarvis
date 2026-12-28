
const $ = (id) => document.getElementById(id);
const statusEl = $("status");
const interimEl = $("interim");
const logEl = $("log");
const sphere = new window.NemosSphere($("orb"));

let session = { id: newId(), messages: [] };
let listenMode = null;
let busy = false;
let rec = null;
let pttBuffer = "";
let pttInterim = "";
let pttDictate = false;
let pttClip = false;
let pttReleased = false; // the key went up (or the second click came) while the system engine was still listening
// Continuous dictation: started by Ctrl + Windows + Windows (in Nemos too since #347), stopped by the next Ctrl + Windows press.
// dictTarget says where dictated text goes: "app" = the window the user was in (typed by the launcher), "note" = the open note,
// "field" = a text field of this page (#347: Focus, the Dialogue's box…), kept in dictField; "none" = nowhere to write.
let continuousDictation = false;
let dictTarget = "app";
let dictField = null;

// Ctrl + Windows with Nemos's window in front (#347): the focused field, else the open note, else the Dialogue's box.
const isTextField = (el) => !!el && !el.disabled && !el.readOnly && (el.isContentEditable
  || el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && /^(text|search|email|url|)$/i.test(el.getAttribute("type") || "")));
function pickDictTarget() {
  dictField = null;
  const el = document.activeElement;
  // the meeting and personal notes keep their own insertion (caret, capital letters, save)
  if (window.canDictateIntoNote && window.canDictateIntoNote() && (!isTextField(el) || el.id === "note-editor" || !!el.closest("#note-editor"))) return "note";
  if (isTextField(el)) { dictField = el; return "field"; }
  const modalOpen = [...document.querySelectorAll(".modal")].some((m) => !m.hidden);
  if (!modalOpen && document.documentElement.dataset.view === "dialog" && $("text-input")) { dictField = $("text-input"); return "field"; }
  return "none";
}
// Inserts at the caret (or over the selection), with a space before when needed, and tells the field it changed.
function insertIntoField(el, text) {
  if (!el || !el.isConnected || !text) return;
  el.focus();
  if (el.closest(".code-term") && window.CodeView) { window.CodeView.type(text); return; }   // a terminal has no text of its own (#549)
  if (el.isContentEditable) { document.execCommand("insertText", false, text); return; }
  const start = el.selectionStart ?? el.value.length, end = el.selectionEnd ?? el.value.length;
  const before = el.value.slice(0, start);
  if (before && !/\s$/.test(before)) text = " " + text.trimStart();
  el.setRangeText(text, start, end, "end");
  el.dispatchEvent(new Event("input", { bubbles: true }));
}

function dictToast(text) {
  let el = document.getElementById("dict-toast");
  if (!el) {
    el = document.createElement("div");
    el.id = "dict-toast";
    el.style.cssText = "position:fixed;left:50%;bottom:28px;transform:translateX(-50%);max-width:80vw;padding:10px 16px;border-radius:10px;background:rgba(20,20,28,.94);color:#fff;font-size:14px;z-index:99999;box-shadow:0 4px 18px rgba(0,0,0,.35);pointer-events:none";
    document.body.appendChild(el);
  }
  el.textContent = text;
  el.hidden = false;
  clearTimeout(el._t);
  el._t = setTimeout(() => { el.hidden = true; }, 5000);
}

// Tells the server (hence the launcher and the bubble) that dictation is over on the page side.
function postDictationState(beacon) {
  const url = "/api/dictation/state";
  if (beacon && navigator.sendBeacon) navigator.sendBeacon(url, new Blob(["{}"], { type: "application/json" }));
  else fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" }).catch(() => {});
}

// Sends dictated text to its target. more = more text will follow (continuous dictation).
// error = "ai" (the transcription engine failed) or "mic": the launcher shows it on the cursor sphere.
let listenStart = 0, lastSink = 0;
function countDictation(text) {
  const words = (text.match(/\S+/g) || []).length;
  if (!words) return;
  const now = Date.now(), seconds = (now - Math.max(listenStart, lastSink)) / 1000;
  lastSink = now;
  fetch("/api/stats/dictation", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ words, seconds: seconds < 120 ? seconds : 0 }) }).catch(() => {});
}
function dictSink(text, more, error = "") {
  if (text && window.applySnippets) text = window.applySnippets(text); // saved text snippets (dictionary.js)
  countDictation(text);
  if (dictTarget === "note") {
    if (text && window.insertDictation) window.insertDictation(text + " ");
    return;
  }
  if (dictTarget === "field") {
    if (text) insertIntoField(dictField, text + " ");
    return;
  }
  // Always notify the launcher when the dictation ends, even without text, so it restores the previous window.
  fetch("/api/dictation", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: text ? text + " " : "", more: !!more, error }) }).catch(() => {});
}

// Voice level for the sphere next to the cursor, 15 times a second at most.
let levelSentAt = 0, levelPeak = 0;
function relayLevel(peak) {
  levelPeak = Math.max(levelPeak, peak);
  const now = performance.now();
  if (now - levelSentAt < 66) return;
  levelSentAt = now;
  const level = Math.min(1, levelPeak * 4);
  levelPeak = 0;
  fetch("/api/dictation/level", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ level }) }).catch(() => {});
}
function dictatingToApp() { return listenMode === "ptt" && pttDictate && dictTarget === "app"; }

// Stops everything after an engine failure, clears the state everywhere and tells the user why.
function abortContinuous(msg, kind = "ai") {
  continuousDictation = false;
  clearInterval(clipLoop);
  if (listenMode === "ptt") {
    listenMode = null;
    if (pttClip) { clipSeq++; clipRec.stop().catch(() => {}); } else stopRecognition();
  }
  pttDictate = false;
  dictTarget = "app";
  pttBuffer = pttInterim = "";
  interimEl.textContent = "";
  postDictationState();
  fetch("/api/dictation", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: "", error: kind }) }).catch(() => {});
  setMode("off", msg);
  dictToast(msg);
  setTimeout(startWake, 400);
}
window.addEventListener("pagehide", () => { if (continuousDictation) postDictationState(true); });

function newId() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}-${Math.random().toString(36).slice(2, 6)}`;
}

const STATUS_IDLE = "Clique sur la sphère, ou maintiens Ctrl + Espace pour parler";
const helpEl = $("hotkey-help");
// The how-to lives in the "?" bubble next to the sphere (#408): the live hint, then the current shortcuts;
// #status keeps only the live states. No permanent note under the composer any more (#154, #343, #408).
function setHelp(text) { helpEl.querySelector(".orb-help-now").textContent = text; }
const HELP_ROWS = [["dialog", "Parler à Nemos"], ["dialogfree", "Mains libres"], ["talk", "Dicter"], ["handsfree", "Dictée continue"], ["selection", "Texte sélectionné"]];
const HELP_KEY_NAMES = { Ctrl: "Ctrl", Alt: "Alt", Shift: "Maj", Win: "Windows", Space: "Espace" };
async function renderHelpKeys() {
  let keys = { dialog: "Ctrl+Space", dialogfree: "Ctrl+Space+Space", talk: "Ctrl+Win", handsfree: "Ctrl+Win+Win" };
  try { const r = await (await fetch("/api/shortcuts", { signal: AbortSignal.timeout(5000) })).json(); if (r && r.shortcuts) keys = { ...r.shortcuts, ...(r.available === false && { selection: "" }) }; } catch (_) {}
  const list = helpEl.querySelector(".orb-help-keys");
  list.replaceChildren();
  for (const [field, name] of HELP_ROWS) {
    if (!keys[field]) continue;   // a shortcut turned off
    const li = document.createElement("li");
    const combo = document.createElement("span");
    // "Ctrl+Space+Space": hold Ctrl, press Space twice
    keys[field].split("+").forEach((k, i, all) => {
      if (i) combo.append(all[i - 1] === k ? " " : " + ");
      combo.append(Object.assign(document.createElement("kbd"), { textContent: HELP_KEY_NAMES[k] || k }));
    });
    li.append(Object.assign(document.createElement("span"), { textContent: name }), combo);
    list.append(li);
  }
  const stop = document.createElement("li");
  stop.append(Object.assign(document.createElement("span"), { textContent: "Un simple appui sur les mêmes touches arrête les mains libres et la dictée continue." }));
  list.append(stop);
}
setHelp(STATUS_IDLE);

// The launcher reads the window title to know whether Nemos is busy.
const TITLES = { listening: "Nemos · écoute", thinking: "Nemos · réfléchit", speaking: "Nemos · parle" };

function setMode(mode, text) {
  const wasListening = document.body.className === "mode-listening";
  document.body.className = "mode-" + mode;
  document.title = TITLES[mode] || "Nemos";
  sphere.setMode(mode === "off" ? "idle" : mode);
  if (mode === "listening" || mode === "thinking") sphere.setMood("");   // the answer's mood (#523) belongs to that answer
  if (mode === "listening" && !wasListening) listenStart = Date.now();
  if (mode === "listening") sphere.useMic(); else sphere.stopMic();
  if (text !== undefined) statusEl.textContent = text;
}

function idle() {
  if (listenMode === "handsfree") return;
  setHelp(wakeOn() ? "Dis « Nemos » suivi de ta question, ou maintiens Ctrl + Espace" : STATUS_IDLE);
  setMode("off", "");
  setTimeout(startWake, 400);
}

// A link to Réglages > Usage des modèles at the end of an error message.
function addAiSettingsLink(msg) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "link-btn";
  b.style.cssText = "color: inherit; text-decoration: underline; font-size: inherit";
  b.textContent = "Ouvrir les réglages de l'IA";
  b.addEventListener("click", () => openSetup("", "ia"));
  msg.append(" ", b);
}

// via: the provider and model that wrote an answer ("Groq · openai/gpt-oss-120b"), shown discreetly under it.
// agent: id of the agent that answered (identity.js); its avatar and, for an added agent, its name head the bubble.
// m: the message of the session it shows, for the actions under the last exchange (#514).
const nodeOf = new WeakMap(), sentOf = new WeakMap();   // message -> its bubble, and what the AI was given (#522)
function addMsg(role, text, container = logEl, via, agent, m = null) {
  const div = document.createElement("div");
  div.className = "msg " + role;
  if (role === "assistant" || role === "user") { div.classList.add("md"); div.innerHTML = answerHtml(text); } else div.textContent = text;
  const cites = m && m.cites;
  if (role === "assistant") window.Cites.link(div, cites, (id, t) => window.openCite(id, t));
  if (role === "assistant" && window.Identity) {
    const it = window.Identity.get(agent || "dialogue");
    if (it.avatar !== "g:nemos") { const av = window.Identity.avatarEl(it, 40); av.classList.add("msg-avatar"); div.prepend(av); div.classList.add("has-avatar"); }
    if (agent && agent !== "dialogue" && agent !== "nemos") { const who = document.createElement("small"); who.className = "msg-who"; who.dataset.noi18n = ""; who.textContent = it.name; div.prepend(who); }
  }
  if (via && role === "assistant") {
    const v = document.createElement("small");
    v.className = "msg-via";
    v.dataset.noi18n = "";
    v.textContent = via;
    div.appendChild(v);
  }
  if (role === "assistant" && text && !text.startsWith("[[")) {
    // keep a good answer as a reusable skill: opens the Skills form on the home page, prefilled
    const T = window.tr || ((x) => x);
    const users = container.querySelectorAll(".msg.user");
    const question = (users.length ? users[users.length - 1] : { textContent: "" }).textContent || "";
    const acts = document.createElement("div");
    acts.className = "msg-acts";
    const sk = document.createElement("button");
    sk.type = "button";
    sk.className = "link-btn msg-skill-btn";
    sk.dataset.noi18n = "";
    sk.textContent = T("→ Skill");
    sk.addEventListener("click", () => { if (window.openSkillFromConversation) window.openSkillFromConversation({ question: question.trim(), answer: window.Cites.unspoken(text, cites) }); });
    acts.append(sk);
    if (div.querySelector(".msg-via")) acts.append(div.querySelector(".msg-via"));
    if (m && sentOf.get(m)) acts.append(window.TurnUI.sentLink(sentOf.get(m)));
    div.appendChild(acts);
  }
  container.appendChild(div);
  if (m) nodeOf.set(m, div);
  if (m && m.docs && window.DocsPanel && container === logEl) container.append(window.DocsPanel.made(m.docs));
  if (container === logEl) window.TurnUI.follow(logEl, role === "user"); else container.scrollTop = container.scrollHeight;
  return div;
}

// ---- the last exchange (#514): redo the answer, change or cancel the question ----
let editing = null;            // the question being changed: it leaves the conversation when the new one is answered (#797)
let lastAsk = null;            // { m, opts, atts }: how the last question was asked, files included (in memory only)
const lastQuestion = () => { for (let i = session.messages.length - 1; i >= 0; i--) if (session.messages[i].role === "user") return session.messages[i]; return null; };
const opening = (m) => (lastAsk && lastAsk.m === m ? lastAsk : { opts: {}, atts: [] });
const spokenText = (m) => opening(m).text || m.text;   // without the mention of the attached files

function markLast() {
  placeLastActs();
  // the row placed under the last question comes after the thread went to its end: it stays there
  window.TurnUI.keep(logEl);
}
function placeLastActs() {
  closeCompare();
  logEl.querySelectorAll(".turn-act, .turn-acts").forEach((n) => n.remove());
  const q = lastQuestion(), node = q && nodeOf.get(q);
  if (busy || !node || !node.isConnected) return;
  const btn = (text, on) => { const b = window.TurnUI.linkBtn(text, on); b.classList.add("turn-act"); return b; };
  const acts = document.createElement("div");
  acts.className = "msg-acts turn-acts";
  acts.append(btn("Modifier", () => startEdit(q)), btn("Annuler l'échange", () => { if (!busy) { const did = dropExchange(q); addMsg("system", did ? DROPPED_DID : "— Échange annulé —"); markLast(); } }));
  node.after(acts);
  const a = session.messages[session.messages.length - 1];
  const bar = a.role === "assistant" && nodeOf.get(a) && nodeOf.get(a).querySelector(".msg-acts");
  if (!bar) return;
  bar.append(btn("Refaire", () => redo(q)), btn("Refaire avec…", (b) => chooseModel(b, "Refaire avec…", (m) => redo(q, m))));
  // the server keeps what was sent for the last answer only, in memory (#740)
  if (sentOf.get(a)) bar.append(btn("Comparer avec…", (b) => chooseModel(b, "Comparer avec…", (m) => compare(a, m), modelOf(a.via))));
}
const modelOf = (via) => String(via || "").split(" · ").pop();
// ---- the same question to a second model, side by side (#740): text only, it does nothing and nothing is kept ----
let comparing = null;          // { box, node, abort }: the bubble it stands for is hidden meanwhile
function closeCompare() {
  if (!comparing) return;
  comparing.abort.abort();
  comparing.box.remove();
  comparing.node.hidden = false;
  comparing = null;
}
async function compare(a, model) {
  const node = nodeOf.get(a);
  if (busy || !node || !node.isConnected) return;
  const box = document.createElement("div"), abort = new AbortController();
  box.className = "compare";
  const side = (name, keep) => {
    const card = document.createElement("section"), head = document.createElement("small"), body = document.createElement("div"), b = document.createElement("button");
    card.className = "compare-side"; card.setAttribute("aria-label", name);
    head.className = "muted"; head.dataset.noi18n = ""; head.textContent = name;
    body.className = "md"; body.setAttribute("aria-live", "polite");
    b.type = "button"; b.className = "pill-btn"; b.textContent = "Garder celle-ci";
    b.addEventListener("click", () => { keep(); markLast(); const last = logEl.querySelector(".turn-act"); if (last) last.focus(); });
    card.append(head, body, b);
    box.append(card);
    return { head, body, b };
  };
  const left = side(a.via, () => {});
  left.body.innerHTML = answerHtml(a.text);
  window.Cites.link(left.body, a.cites, (id, t) => window.openCite(id, t));
  let reply = null;
  const right = side(window.AiSetup.optionText(model), () => {
    a.text = reply.text;
    a.via = reply.via;
    delete a.cites;
    persist();
    renderSession();
  });
  right.body.textContent = "Je réfléchis…";
  right.b.hidden = true;
  node.after(box);
  node.hidden = true;
  comparing = { box, node, abort };
  window.TurnUI.follow(logEl);
  left.b.focus();
  try {
    reply = await (await fetch("/api/chat/compare", { signal: abort.signal, method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ sent: sentOf.get(a), provider: model.provider, model: model.model }) })).json();
  } catch (_) { reply = { error: "Nemos n'a pas reçu de réponse de l'IA. Réessaie dans un instant." }; }
  if (!box.isConnected) return;
  if (reply.error) { right.body.textContent = reply.error; right.body.classList.add("compare-error"); return; }
  right.head.textContent = reply.via;
  right.body.innerHTML = answerHtml(reply.text);
  right.b.hidden = false;
  window.TurnUI.follow(logEl);
}
const DROPPED_DID = "— Échange annulé. Ce que Nemos a déjà fait (action, souvenir…) n'est pas annulé —";
// Takes the question, its answer and all that followed out of the thread, without writing it.
function takeOut(q) {
  const i = session.messages.indexOf(q), node = nodeOf.get(q), nodes = [];
  let did = session.messages.slice(i).some((m) => m.did);
  if (node && node.isConnected) {
    while (node.nextSibling) { const n = node.nextSibling; if (n.matches && n.matches(".tool-card.done, .learn-done")) did = true; nodes.push(n); n.remove(); }
    nodes.unshift(node);
    node.remove();
    if (window.DocsPanel) window.DocsPanel.fill();   // a file it had written again shows where it was before
  }
  return { from: i, did, nodes, messages: session.messages.splice(i) };
}
// ---- the exchange a new answer replaces (#797): out of the thread, still on the disk until that answer is there ----
let aside = null;              // { from, did, nodes, messages, session, ask, before }
function putAside(q) {
  writeNow();   // what waits is written with the exchange still in it
  const node = nodeOf.get(q), before = node && node.isConnected ? node.previousSibling : null, ask = lastAsk;
  aside = { ...takeOut(q), session, ask, before };
  aside.nodes = aside.nodes.filter((n) => !(n.matches && n.matches(".msg.error")));   // the failure of an earlier try is over
  return aside;
}
// No answer came: the exchange is back as it was.
function giveBack() {
  const { from, nodes, messages, session: home, ask, before } = aside;
  aside = null;
  if (home !== session) return;   // another conversation is there: the file still has it
  // what the failed answer had already done stays done: say so, its cards leave with it
  const asked = session.messages[from], { did } = asked ? takeOut(asked) : { did: false };
  session.messages.push(...messages);
  lastAsk = ask;
  if (nodes.length && (!before || before.isConnected)) {
    while (before ? before.nextSibling : logEl.firstChild) (before ? before.nextSibling : logEl.firstChild).remove();
    logEl.append(...nodes);
    if (window.DocsPanel) window.DocsPanel.fill();
    setTitle(session.messages.find((m) => m.role === "user").text);
  } else renderSession();   // the thread was drawn again meanwhile
  if (did) addMsg("system", DROPPED_DID);
}
// Takes the exchange out of the conversation for good. -> true when something had been done.
function dropExchange(q) {
  if (!session.messages.includes(q)) return false;
  const { did } = takeOut(q);
  if (!session.messages.length) setTitle("");
  // an empty list is never written over a session: the file goes instead
  if (session.messages.length) persist(); else { clearTimeout(saveTimer); unsaved = null; fetch("/api/sessions/" + encodeURIComponent(session.id) + "?keepDocs=1", { method: "DELETE" }).catch(() => {}); }
  stopEdit();
  return did;
}
function redo(q, model) {
  if (busy) return;
  const { opts, atts } = opening(q), text = spokenText(q);
  handleUserText(text, { ...opts, atts, model, replace: q });
}
// except: the name of a model left out of the list
async function chooseModel(b, label, on, except = "") {
  let models = [];
  try { models = (await (await fetch("/api/chat/models")).json()).models || []; } catch (_) {}
  if (!b.isConnected) return;
  const sel = document.createElement("select");
  sel.className = "turn-act turn-model"; sel.dataset.noi18n = ""; sel.setAttribute("aria-label", tr(label));
  sel.add(new Option(tr("Choisis un modèle"), ""));
  models.forEach((m, i) => (except && m.model === except) || sel.add(new Option(window.AiSetup.optionText(m), String(i))));
  sel.addEventListener("change", () => { if (sel.value) on(models[Number(sel.value)]); });
  b.replaceWith(sel);
  sel.focus();
}
function startEdit(q) {
  if (busy) return;
  editing = q;
  const box = $("text-input");
  box.value = spokenText(q);
  saveDraft();
  $("edit-hint").hidden = false;
  box.focus();
}
// The new version of a question got no answer: it is back in the box, still in place of the old one.
function editAgain(q, text) {
  if ($("text-input").value.trim()) return;   // something else was typed meanwhile
  setDraft(text);
  // another conversation is there, or the next words spoken are a new question: plain text in the box
  if (q !== lastQuestion() || listenMode === "handsfree") return;
  editing = q;
  $("edit-hint").hidden = false;
}
function stopEdit() { editing = null; $("edit-hint").hidden = true; }
// Another conversation opens: the question being edited stays behind, as with "Ne pas modifier".
function leaveEdit() { if (editing) { clearDraft(); stopEdit(); } }

// ---- the text being typed survives a reload (#519) ----
const DRAFT = "nemos.draft";
function saveDraft() { try { const v = $("text-input").value; if (v.trim()) localStorage.setItem(DRAFT, v); else localStorage.removeItem(DRAFT); } catch (_) {} }
function setDraft(text) { const box = $("text-input"); if (!box.value.trim()) { box.value = text; saveDraft(); } }
function clearDraft() { $("text-input").value = ""; saveDraft(); }

// A question without an answer (#519) stays in the conversation, with a button to ask it again.
function retryBtn(q, node, again = null) {
  const b = window.TurnUI.linkBtn("Réessayer", () => {
    if (busy) return;
    if (again) return again();
    if (session.messages.includes(q)) return redo(q);
    node.remove();
    handleUserText(spokenText(q), opening(q).opts);
  });
  b.classList.add("retry-btn");
  node.append(" ", b);
}

// The conversation's title (#554): its first sentence, cut after a whole word; the full question stays in the tooltip.
function setTitle(text) {
  const t = String(text || "").replace(/\s+/g, " ").trim();
  let short = t.split(/(?<=[.?!…])\s/)[0];
  if (short.length > 48) short = short.slice(0, 48).replace(/\s+\S*$/, "").replace(/[\s,;:]+$/, "") + "…";
  $("session-label").textContent = short;
  $("session-label").title = short === t ? "" : t;
}
function renderSession() {
  logEl.innerHTML = "";
  for (const m of session.messages) addMsg(m.role, m.text, logEl, m.via, m.agent, m);
  // the page was closed, or the AI failed, before the answer
  const last = session.messages[session.messages.length - 1];
  if (last && last.role === "user" && !busy) retryBtn(last, addMsg("error", "Cette question est restée sans réponse."));
  window.TurnUI.follow(logEl, true);
  markLast();
  const first = session.messages.find((m) => m.role === "user");
  setTitle(first ? first.text : "");
  document.dispatchEvent(new CustomEvent("nemos:session", { detail: session.id }));   // docs-panel.js, plan-panel.js
}
// The identities arrive after the first paint: draw the bubbles again once, with the right avatars.
if (window.Identity) {
  let drawn = false;
  window.Identity.onChange(() => { if (!drawn && session && session.messages.some((m) => m.role === "assistant")) renderSession(); drawn = true; });
}

let saveTimer = null;
// The conversation whose last change is not written yet. It is the one written when the delay ends, never
// "the current one": another conversation may have opened in between.
let unsaved = null;
function writeNow() {
  clearTimeout(saveTimer);
  const s = unsaved;
  unsaved = null;
  if (!s) return;
  fetch("/api/sessions/" + encodeURIComponent(s.id), {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ messages: s.messages }),
  }).then(() => { if (window.LeftPanel) window.LeftPanel.refresh(); }).catch(() => {});
}
function persist() {
  localStorage.setItem("nemos.currentId", session.id);
  if (aside && aside.session === session) return;   // the file keeps the exchange being replaced (#797)
  if (unsaved && unsaved !== session) writeNow();
  unsaved = session;
  clearTimeout(saveTimer);
  saveTimer = setTimeout(writeNow, 300);
}

function pushMsg(role, text, via, agent, extra) {
  const m = { role, text, at: new Date().toISOString() };
  if (via) m.via = via;
  if (agent) m.agent = agent;
  if (extra) { if (extra.did) m.did = true; if (extra.sent) sentOf.set(m, extra.sent); if (extra.cites) m.cites = extra.cites; if ((extra.docs || []).length) m.docs = extra.docs; }
  session.messages.push(m);
  persist();
  addMsg(role, text, logEl, via, agent, m);
  if (role === "user" && session.messages.filter((m) => m.role === "user").length === 1)
    setTitle(text);
  return m;
}

async function loadCurrentSession() {
  const id = localStorage.getItem("nemos.currentId");
  if (!id) return renderSession();
  try {
    const r = await fetch("/api/sessions/" + encodeURIComponent(id));
    const s = r.ok ? await r.json() : null;
    // another conversation was asked for meanwhile: its own answer shows it, this one is too late
    if (localStorage.getItem("nemos.currentId") !== id) return;
    if (s) {
      // the question being edited belongs to the conversation that is left: it ends now that the other one is there,
      // not before (one that does not open leaves the page, and the edit, where they were)
      if (s.id !== session.id) leaveEdit();
      session = { id: s.id, messages: s.messages };
      // a change of this same conversation was still to be written: what has just been read replaces it, as before
      if (unsaved && unsaved.id === session.id) unsaved = session;
    }
  } catch (_) {}
  renderSession();
}

let voice = null;
function frenchVoices() {
  return speechSynthesis.getVoices().filter((v) => v.lang.toLowerCase().startsWith(LANG));
}
function pickVoice() {
  const voices = frenchVoices();
  const saved = localStorage.getItem("nemos.voice");
  const prefs = [(v) => v.name === saved, (v) => /Henri|Remy|Paul|Claude|Thomas/i.test(v.name) && /Natural|Online/i.test(v.name),
    (v) => /Natural|Online/i.test(v.name), (v) => /Google/i.test(v.name), (v) => /Paul/i.test(v.name)];
  for (const p of prefs) {
    const v = voices.find(p);
    if (v) return v;
  }
  return voices[0] || null;
}
function refreshVoices() {
  voice = pickVoice();
  const sel = $("voice-select");
  sel.innerHTML = "";
  for (const v of frenchVoices()) {
    const o = document.createElement("option");
    o.value = v.name;
    o.textContent = v.name.replace(/^Microsoft /, "").replace(/ - [^-]*$/, "");
    if (voice && v.name === voice.name) o.selected = true;
    sel.appendChild(o);
  }
}
speechSynthesis.onvoiceschanged = refreshVoices;
refreshVoices();

let speaking = [];   // Chrome drops utterances it holds no reference to, and then never fires "end".
let speakingNow = false, endSpeech = null;
function isSpeaking() { return speakingNow || speechSynthesis.speaking; }
// Chrome's online voices sometimes ignore cancel(), so cut any utterance that starts after a stop.
let hushed = false;
// The assistant message being read out loud: cutting the voice marks it as interrupted, and the model is told (#225).
let speakingMsg = null;
function stopSpeaking() {
  if (speakingMsg && isSpeaking()) { speakingMsg.interrupted = true; persist(); }
  hushed = true;
  speakTurn++;
  if (apiAudio) { try { apiAudio.pause(); } catch (_) {} }
  const hush = () => { try { speechSynthesis.pause(); speechSynthesis.cancel(); } catch (_) {} };
  hush();
  setTimeout(hush, 60);
  setTimeout(hush, 300);
  setTimeout(() => { try { speechSynthesis.resume(); } catch (_) {} }, 400);   // Otherwise speech synthesis stays paused for the next utterance.
  if (endSpeech) endSpeech();
}
let speakOn = localStorage.getItem("nemos.speak") !== "0";
function setSpeakOn(on) {
  speakOn = on;
  localStorage.setItem("nemos.speak", on ? "1" : "0");
  $("speak-toggle").checked = on;
  const btn = $("mute-btn"), label = on ? "Couper la voix de Nemos" : "Rétablir la voix de Nemos";
  btn.setAttribute("aria-pressed", String(!on));
  btn.title = label;
  btn.setAttribute("aria-label", label);
  if (!on && isSpeaking()) stopSpeaking();
}
// Nemos's voice (#625): the first model of the "Pour te parler" list, through the engine (POST /api/tts). The system
// voice when it heads the list, when it comes next after failures, and whenever the API fails: the answer is still read.
let apiAudio = null, speakTurn = 0;
// force: a voice test speaks even when Nemos is muted. voiceName: an agent's own voice (identity.js), when installed;
// testing one (force + voiceName) always uses the system.
async function speak(text, force = false, voiceName = "") {
  if (!speakOn && !force) return;
  if (!(force && voiceName) && await speakApi(text)) return;
  return speakSystem(text, force, voiceName);
}
// true once the audio of a model was played (or cut by the user); false: read it with the system voice
async function speakApi(text) {
  const turn = ++speakTurn;
  hushed = false;
  speakingNow = true;
  let r;
  try {
    r = await fetch("/api/tts", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ text, language: SPEECH_LOCALE }), signal: AbortSignal.timeout(60000) });
  } catch (_) { r = null; }
  if (turn !== speakTurn) { speakingNow = false; return true; }   // cut while the audio was being made
  if (!r || !(r.headers.get("content-type") || "").startsWith("audio/")) {
    speakingNow = false;
    if (r && !r.ok) { try { const e = await r.json(); console.warn("Voix : " + (e.error || r.status)); } catch (_) {} }
    return false;
  }
  let url = "";
  try { url = URL.createObjectURL(await r.blob()); } catch (_) { speakingNow = false; return false; }
  if (turn !== speakTurn) { URL.revokeObjectURL(url); speakingNow = false; return true; }
  return new Promise((resolve) => {
    const audio = new Audio(url);
    apiAudio = audio;
    let done = false;
    const pulse = setInterval(() => { if (!audio.paused) sphere.kick(0.8); }, 250);
    const finish = (played) => {
      if (done) return; done = true;
      clearInterval(pulse); URL.revokeObjectURL(url);
      if (apiAudio === audio) apiAudio = null;
      speakingNow = false; if (endSpeech === stop) endSpeech = null;
      resolve(played);
    };
    const stop = () => { try { audio.pause(); } catch (_) {} finish(true); };
    endSpeech = stop;
    audio.onended = () => finish(true);
    audio.onpause = () => { if (turn !== speakTurn) finish(true); };
    // a file the webview cannot play: the system voice reads it
    audio.onerror = () => finish(false);
    audio.play().catch(() => finish(false));
  });
}
function speakSystem(text, force = false, voiceName = "") {
  const own = voiceName ? frenchVoices().find((v) => v.name === voiceName) : null;
  if (!speakOn && !force) return Promise.resolve();
  return new Promise((resolve) => {
    hushed = false;
    speechSynthesis.cancel();
    try { speechSynthesis.resume(); } catch (_) {}
    const parts = text.match(/[^.!?…]+[.!?…]*/g) || [text]; // Chrome cuts long utterances off, so speak sentence by sentence.
    let left = parts.length, done = false;
    // Chrome sometimes never reports the end: time out instead of hanging.
    const finish = () => { if (done) return; done = true; clearTimeout(safety); clearInterval(keepAlive); speaking = []; speakingNow = false; endSpeech = null; resolve(); };
    speakingNow = true;
    endSpeech = finish;
    const safety = setTimeout(finish, 4000 + text.length * 90);
    const keepAlive = setInterval(() => { if (!speechSynthesis.speaking && !speechSynthesis.pending) finish(); }, 1500);
    speaking = [];
    for (const part of parts) {
      const u = new SpeechSynthesisUtterance(part.trim());
      u.lang = SPEECH_LOCALE;
      if (own || voice) u.voice = own || voice;
      u.rate = 1.05;
      u.onstart = () => { if (hushed || done) { speechSynthesis.cancel(); return; } sphere.kick(1); };
      u.onboundary = () => { if (hushed || done) { speechSynthesis.cancel(); return; } sphere.kick(0.8); };
      u.onend = u.onerror = () => { if (--left === 0) finish(); };
      speaking.push(u);
      speechSynthesis.speak(u);
    }
  });
}

// agent: the added agent that answered, if any; its voice, or the Dialogue's own voice, reads the answer.
async function say(text, record = true, via, agent, extra) {
  if (record) pushMsg("assistant", text, via, agent, extra);
  const msg = record ? session.messages[session.messages.length - 1] : null;
  if (speakOn) setMode("speaking", "Nemos parle… (clique sur la sphère pour l'interrompre)");
  speakingMsg = msg;
  try { await speak(mdSpoken(window.Cites.unspoken(text, extra && extra.cites)), false, window.Identity ? window.Identity.voiceFor(agent || "dialogue") : ""); } finally { if (speakingMsg === msg) speakingMsg = null; }
}
// What the model sees of the history: a message cut off by the user says so.
const historyForModel = () => session.messages.map(({ role, text, interrupted }) => ({ role, text: interrupted && role === "assistant" ? text + " [réponse orale interrompue par l'utilisateur avant la fin]" : text }));

const isStopPhrase = (text) => window.VoiceWords.isStop(text);
const SR = window.SpeechRecognition || window.webkitSpeechRecognition;

function stopRecognition() {
  if (rec) {
    const r = rec;
    rec = null;
    r.onend = r.onresult = r.onerror = null;
    try { r.abort(); } catch (_) {}
  }
}

// Chrome refuses the mic to a hidden or minimised page.
function whenVisible(fn) {
  if (!document.hidden) return fn();
  let done = false;
  const go = () => {
    if (done) return;
    done = true;
    document.removeEventListener("visibilitychange", onVis);
    fn();
  };
  const onVis = () => { if (!document.hidden) go(); };
  document.addEventListener("visibilitychange", onVis);
  setTimeout(go, 2000);
}

let micRetry = 0;

// The first mic refusal is often transient (window not shown yet), so retry once.
function handleRecError(e, r, retry) {
  if (e.error === "not-allowed" || e.error === "service-not-allowed") {
    if (retry && micRetry < 1) {
      micRetry++;
      r.onend = r.onerror = r.onresult = null;
      if (rec === r) rec = null;
      try { r.abort(); } catch (_) {}
      setTimeout(() => whenVisible(retry), 600);
      return true;
    }
    micRetry = 0;
    listenMode = null;
    setMode("off", "Micro refusé : clique sur l'icône à gauche de l'adresse, autorise le micro, puis recharge (F5).");
    return true;
  }
  if (e.error === "audio-capture") {
    listenMode = null;
    setMode("off", "Aucun micro détecté. Branches-en un, puis réessaie.");
    return true;
  }
  if (e.error === "network") addMsg("error", "La reconnaissance vocale a besoin d'Internet.");
  return false;
}

// Dictation engine for push-to-talk. Hands-free and the "Nemos" wake word stay on Chrome's recognition:
// they need continuous listening with live results, which a clip sent on release cannot give.
let sttEngine = "chrome";
// Chrome first in the dictation list: when its recognition fails (offline, service down), push-to-talk sends
// clips to the next models of the list through the server for a while (#134).
let sttFallback = false, chromeDownUntil = 0;
const CHROME_DOWN_MS = 5 * 60 * 1000;
const useClip = () => sttEngine !== "chrome" || (sttFallback && Date.now() < chromeDownUntil);
async function refreshSttEngine() {
  try {
    const r = await fetch("/api/engines");
    if (r.ok) sttEngine = ((await r.json()).dictation || {}).engine || "chrome";
  } catch (_) {}
  try {
    const r = await fetch("/api/ai");
    if (r.ok) {
      const chain = ((await r.json()).chains || {}).dictation || [];
      sttFallback = chain.some((e) => e.provider !== "chrome" && e.ready !== false);
      const selected = chain.find((e) => e.ready !== false);
      if (selected) sttEngine = selected.provider;
    }
  } catch (_) {}
  if (sttEngine === "chrome") clipRec.release();
  else whenVisible(() => clipRec.warm().then(() => clipRec.idleSoon(), () => {}));
}

let nativeSession = "", nativeUnsubscribe = null;
function nativeSpeechStart(mode, onEvent) {
  if (!window.NemosSpeech) return Promise.resolve(null);
  nativeUnsubscribe = window.NemosSpeech.subscribe(onEvent);
  return window.NemosSpeech.start(mode).then((result) => {
    if (result.error) { if (nativeUnsubscribe) nativeUnsubscribe(); nativeUnsubscribe = null; return null; }
    nativeSession = result.id;
    return result.id;
  }).catch(() => { if (nativeUnsubscribe) nativeUnsubscribe(); nativeUnsubscribe = null; return null; });
}
function nativeSpeechStop() {
  const id = nativeSession;
  nativeSession = "";
  if (nativeUnsubscribe) nativeUnsubscribe();
  nativeUnsubscribe = null;
  if (id && window.NemosSpeech) window.NemosSpeech.stop(id);
}
function nativeSpeechFinish() {
  nativeSession = "";
  if (nativeUnsubscribe) nativeUnsubscribe();
  nativeUnsubscribe = null;
}

// Records the mic as 16 kHz mono WAV, which every engine reads without conversion on the server.
// The stream stays open between presses, since opening the mic takes several hundred ms on some PCs,
// but closes after a minute without use so Chrome's recording indicator does not stay on.
const CLIP_RATE = 16000;
const CLIP_IDLE_MS = 60000;
const clipRec = {
  ctx: null, stream: null, node: null, chunks: [], warming: null, idleTimer: 0,
  idleSoon() {
    clearTimeout(this.idleTimer);
    this.idleTimer = setTimeout(() => { if (listenMode !== "ptt") this.release(); }, CLIP_IDLE_MS);
  },
  async warm() {
    if (this.stream && this.stream.active && this.node) return;
    if (this.warming) return this.warming;
    this.warming = (async () => {
      this.release();
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } });
      let ctx;
      try { ctx = new AudioContext({ sampleRate: CLIP_RATE }); } catch (_) { ctx = new AudioContext(); }
      // The worklet keeps the last 300 ms so the first syllable, spoken before the hotkey event arrives, is not lost.
      const code = `class C extends AudioWorkletProcessor {
        constructor() { super(); this.on = false; this.ring = new Float32Array(Math.round(sampleRate * 0.3)); this.pos = 0; this.full = false;
          this.port.onmessage = (e) => { if (e.data === "start") { const r = this.full ? [this.ring.slice(this.pos), this.ring.slice(0, this.pos)] : [this.ring.slice(0, this.pos)]; for (const b of r) if (b.length) this.port.postMessage(b); this.on = true; } else this.on = false; }; }
        process(inputs) { const ch = inputs[0] && inputs[0][0]; if (!ch) return true;
          if (this.on) this.port.postMessage(ch.slice(0));
          else for (let i = 0; i < ch.length; i++) { this.ring[this.pos++] = ch[i]; if (this.pos === this.ring.length) { this.pos = 0; this.full = true; } }
          return true; } }
        registerProcessor("nemos-clip", C);`;
      const url = URL.createObjectURL(new Blob([code], { type: "application/javascript" }));
      try { await ctx.audioWorklet.addModule(url); } finally { URL.revokeObjectURL(url); }
      const node = new AudioWorkletNode(ctx, "nemos-clip");
      node.port.onmessage = (e) => {
        this.chunks.push(e.data);
        if (dictatingToApp()) { let p = 0; for (let i = 0; i < e.data.length; i++) { const a = Math.abs(e.data[i]); if (a > p) p = a; } relayLevel(p); }
      };
      ctx.createMediaStreamSource(stream).connect(node);
      stream.getAudioTracks().forEach((t) => { t.onended = () => { if (this.stream === stream) this.release(); }; });
      Object.assign(this, { ctx, stream, node });
    })();
    try { await this.warming; } finally { this.warming = null; }
  },
  async start() {
    clearTimeout(this.idleTimer);
    try { await this.warm(); } catch (e) {
      // Chrome may refuse to open the mic for a hidden window; it is shown during dictation shortly after.
      if (!document.hidden) throw e;
      await new Promise((r) => whenVisible(r));
      await this.warm();
    }
    if (this.ctx.state !== "running") await this.ctx.resume().catch(() => {});
    this.chunks = [];
    this.node.port.postMessage("start");
  },
  async stop() {
    if (!this.node) return null;
    this.node.port.postMessage("stop");
    // Let the last audio frames already in flight reach the page.
    await new Promise((r) => setTimeout(r, 60));
    const chunks = this.chunks;
    this.chunks = [];
    this.idleSoon();
    return encodeWav(chunks, this.ctx.sampleRate);
  },
  release() {
    clearTimeout(this.idleTimer);
    if (this.stream) this.stream.getTracks().forEach((t) => t.stop());
    if (this.ctx) this.ctx.close().catch(() => {});
    this.ctx = this.stream = this.node = null;
    this.chunks = [];
  },
};

// Returns null for a clip too short or too quiet to hold words: Whisper-type models invent sentences from silence.
function encodeWav(chunks, rate) {
  let len = 0;
  for (const c of chunks) len += c.length;
  const step = rate / CLIP_RATE;
  const out = new Float32Array(Math.floor(len / step));
  let peak = 0, i = 0, acc = 0, n = 0, next = step;
  let k = 0;
  for (const c of chunks) for (let j = 0; j < c.length; j++, k++) {
    acc += c[j]; n++;
    if (k + 1 >= next && i < out.length) { const v = acc / n; out[i++] = v; peak = Math.max(peak, Math.abs(v)); acc = n = 0; next += step; }
  }
  if (out.length < CLIP_RATE * 0.4 || peak < 0.02) return null;
  const buf = new ArrayBuffer(44 + out.length * 2);
  const v = new DataView(buf);
  const str = (o, t) => { for (let x = 0; x < t.length; x++) v.setUint8(o + x, t.charCodeAt(x)); };
  str(0, "RIFF"); v.setUint32(4, 36 + out.length * 2, true); str(8, "WAVE"); str(12, "fmt ");
  v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
  v.setUint32(24, CLIP_RATE, true); v.setUint32(28, CLIP_RATE * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true);
  str(36, "data"); v.setUint32(40, out.length * 2, true);
  for (let x = 0; x < out.length; x++) v.setInt16(44 + x * 2, Math.max(-1, Math.min(1, out[x])) * 0x7fff, true);
  return new Blob([buf], { type: "audio/wav" });
}

function micError(e) {
  listenMode = null;
  pttDictate = false;
  const name = e && e.name;
  if (continuousDictation) {
    abortContinuous(name === "NotAllowedError" || name === "SecurityError" ? "Micro refusé : la dictée continue est arrêtée."
      : name === "NotFoundError" || name === "OverconstrainedError" ? "Aucun micro détecté : la dictée continue est arrêtée." : "Le micro ne répond pas : la dictée continue est arrêtée.", "mic");
    return;
  }
  dictTarget = "app";
  if (name === "NotAllowedError" || name === "SecurityError") setMode("off", "Micro refusé : clique sur l'icône à gauche de l'adresse, autorise le micro, puis recharge (F5).");
  else if (name === "NotFoundError" || name === "OverconstrainedError") setMode("off", "Aucun micro détecté. Branches-en un, puis réessaie.");
  else setMode("off", "Le micro ne répond pas. Réessaie dans un instant.");
}

let clipSeq = 0;
let clipStarting = null;
function startClipPTT(dictate) {
  const seq = ++clipSeq;
  setMode("listening", pttStatus(dictate));
  clipStarting = clipRec.start().then(() => { if (seq === clipSeq && continuousDictation) startClipLoop(seq); return true; }, (e) => {
    if (seq !== clipSeq) return false;
    clipSeq++;
    if (dictate && dictTarget === "app") fetch("/api/dictation", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: "", error: "mic" }) }).catch(() => {});
    micError(e);
    return false;
  });
}

// Sends a clip to the dictation engine. Returns { text, error }.
async function transcribeClip(clip) {
  const started = performance.now();
  let text = "", error = "";
  try {
    const r = await fetch("/api/stt/clip", { method: "POST", headers: { "Content-Type": clip.type }, body: clip });
    const j = await r.json().catch(() => ({}));
    text = String(j.text || "").trim();
    if (!r.ok || j.error) error = j.error || "La reconnaissance vocale n'a pas répondu.";
  } catch (_) {
    error = "Le serveur de Nemos ne répond pas.";
  }
  // Kept for the latency figures: clip sent to text ready, in ms.
  console.info("[stt] clip", Math.round(clip.size / 1024), "KB,", Math.round(performance.now() - started), "ms");
  return { text, error };
}

// Continuous dictation with a clip engine: the mic stays open, a phrase is cut after a pause (or after 20 s)
// and transcribed while the next one is already being recorded. Clips are sent in order.
const CLIP_SILENCE_MS = 800;
const CLIP_MAX_MS = 20000;
let clipLoop = 0;
let clipQueue = Promise.resolve();
function startClipLoop(seq) {
  clearInterval(clipLoop);
  let scanned = 0, voiced = false, lastVoice = 0, segStart = performance.now();
  clipLoop = setInterval(() => {
    if (seq !== clipSeq || !continuousDictation || !clipRec.ctx) return clearInterval(clipLoop);
    const now = performance.now();
    const chunks = clipRec.chunks;
    for (; scanned < chunks.length; scanned++) {
      const c = chunks[scanned];
      let peak = 0;
      for (let i = 0; i < c.length; i++) { const a = Math.abs(c[i]); if (a > peak) peak = a; }
      if (peak >= 0.02) { voiced = true; lastVoice = now; }
    }
    if (voiced && (now - lastVoice > CLIP_SILENCE_MS || now - segStart > CLIP_MAX_MS)) {
      clipRec.chunks = [];
      scanned = 0; voiced = false; segStart = now;
      const clip = encodeWav(chunks, clipRec.ctx.sampleRate);
      if (!clip) return;
      clipQueue = clipQueue.then(async () => {
        if (seq !== clipSeq || !continuousDictation) return;
        const { text, error } = await transcribeClip(clip);
        if (seq !== clipSeq || !continuousDictation) return;
        if (error) abortContinuous(error);
        else if (text) dictSink(text, true);
      });
    } else if (!voiced && now - segStart > 1500) {
      // Only silence so far: keep the last 400 ms (the start of a word) and drop the rest.
      let keep = 0, n = 0;
      const rate = clipRec.ctx.sampleRate;
      for (let i = chunks.length - 1; i >= 0 && keep < rate * 0.4; i--) { keep += chunks[i].length; n++; }
      clipRec.chunks = chunks.slice(chunks.length - n);
      scanned = clipRec.chunks.length;
      segStart = now;
    }
  }, 150);
}

async function stopClipPTT() {
  const seq = clipSeq;
  clearInterval(clipLoop);
  const released = performance.now();
  if (!(await clipStarting) || seq !== clipSeq) return;
  let clip = null;
  try { clip = await clipRec.stop(); } catch (_) {}
  if (seq !== clipSeq) return;
  await clipQueue;   // The phrases already cut go out before the last one.
  if (seq !== clipSeq) return;
  if (!clip) return finishPTT("");
  setMode("thinking", "Je transcris…");
  const { text, error } = await transcribeClip(clip);
  if (seq !== clipSeq) return;
  console.info("[stt] release to text", Math.round(performance.now() - released), "ms");
  if (error) {
    addAiSettingsLink(addMsg("error", error));
    if (dictTarget === "note" || dictTarget === "field") dictToast(error);
  }
  finishPTT(text, error ? "ai" : "");
}

function pttStatus(dictate) {
  if (!dictate) return "Je t'écoute… (relâche pour envoyer)";
  if (continuousDictation) return dictTarget === "note" ? "Dictée continue dans la note… (Ctrl + Windows pour arrêter)" : dictTarget === "field" ? "Dictée continue dans le champ… (Ctrl + Windows pour arrêter)" : "Dictée continue… (Ctrl + Windows pour arrêter)";
  return dictTarget === "note" ? "Dictée dans la note… (relâche pour arrêter)" : dictTarget === "field" ? "Dictée dans le champ… (relâche pour arrêter)" : "Dictée… (relâche : j'écris dans ta fenêtre)";
}

function startNativePTT(dictate) {
  const T = window.tr || ((x) => x);
  stopSpeaking(); stopRecognition(); nativeSpeechStop();
  pttDictate = dictate; pttClip = false; pttReleased = false; listenMode = "ptt"; pttBuffer = pttInterim = "";
  setMode("listening", pttStatus(dictate));
  nativeSpeechStart("dictation", (event) => {
    if (!nativeSession || event.id !== nativeSession || listenMode !== "ptt") return;
    if (event.type === "interim") pttInterim = event.text || "";
    if (event.type === "final") {
      const text = String(event.text || "").trim();
      if (continuousDictation) dictSink(text, true);
      else pttBuffer += (pttBuffer ? " " : "") + text;
      pttInterim = "";
    }
    interimEl.textContent = (pttBuffer + " " + pttInterim).trim();
    if (event.type === "interim" || event.type === "final") { sphere.kick(0.5); if (dictatingToApp()) relayLevel(0.2); }
    if (event.type === "error") {
      const error = T(window.NemosSpeech.message(event.code));
      nativeSpeechStop(); listenMode = null; addMsg("error", error);
      // The key is already up: starting the browser's engine now would leave it listening with nothing to stop it.
      if (SR && !pttReleased) { sttEngine = "chrome"; startPTT(dictate); }
      else finishPTT("", "mic");
    }
    if (event.type === "stopped" && listenMode === "ptt") { listenMode = null; nativeSpeechFinish(); finishPTT(); }
  }).then((id) => { if (!id && listenMode === "ptt") { listenMode = null; sttEngine = "chrome"; startPTT(dictate); } });
}

function startPTT(dictate = false) {
  if (!dictate && busy && !isSpeaking()) return;
  if (["windows", "apple"].includes(sttEngine)) return startNativePTT(dictate);
  if (useClip()) {
    stopSpeaking();
    stopRecognition();
    pttDictate = dictate;
    listenMode = "ptt";
    pttClip = true;
    return startClipPTT(dictate);
  }
  if (!SR) return unsupported();
  stopSpeaking();
  pttClip = false;
  pttDictate = dictate;
  listenMode = "ptt";
  stopRecognition();
  pttBuffer = "";
  pttInterim = "";
  const r = new SR();
  r.lang = SPEECH_LOCALE;
  r.continuous = true;
  r.interimResults = true;
  r.onresult = (e) => {
    let interim = "";
    for (let i = e.resultIndex; i < e.results.length; i++) {
      if (e.results[i].isFinal) {
        // Continuous dictation writes each phrase as soon as it is recognised.
        if (continuousDictation) dictSink(e.results[i][0].transcript.trim(), true);
        else pttBuffer += " " + e.results[i][0].transcript;
      } else interim += e.results[i][0].transcript;
    }
    pttInterim = interim;
    interimEl.textContent = (pttBuffer + " " + interim).trim();
    sphere.kick(0.5);
    if (dictatingToApp()) relayLevel(0.2);
  };
  r.onaudiostart = () => { micRetry = 0; };
  r.onerror = (e) => {
    if (e.error === "network" && sttFallback) {
      chromeDownUntil = Date.now() + CHROME_DOWN_MS;
      addMsg("error", "La reconnaissance vocale de Chrome ne répond pas : Nemos passe au modèle suivant de ta liste. Recommence ta phrase.");
      return;
    }
    if (handleRecError(e, r, () => { if (listenMode === "ptt") startPTT(pttDictate); }) && rec === r) rec = null;
  };
  r.onend = () => {
    if (rec === r) rec = null;
    if (listenMode === "ptt") {
      try { r.start(); rec = r; } catch (_) {}
      return;
    }
    finishPTT();
  };
  rec = r;
  setMode("listening", pttStatus(dictate));
  whenVisible(() => {
    if (rec !== r || listenMode !== "ptt") return;
    try { r.start(); r._started = true; } catch (_) {}
  });
}

function stopPTT() {
  if (listenMode !== "ptt") return;
  if (nativeSession) { pttReleased = true; window.NemosSpeech.stop(nativeSession); return; }
  listenMode = null;
  if (pttClip) return void stopClipPTT();
  if (rec && rec._started) {
    try { rec.stop(); } catch (_) { finishPTT(); }
  } else { stopRecognition(); finishPTT(); }
}

// "Dicter" under the terminal of the App Code (#549): one click starts it, the next one writes.
window.isDictating = () => listenMode === "ptt" && pttDictate;
window.toggleDictation = (el) => {
  if (window.isDictating()) { stopPTT(); return; }
  if (listenMode === "handsfree") toggleHandsFree();
  dictTarget = "field";
  dictField = el;
  startPTT(true);
};

// The assistant shortcut: Nemos.exe captured the window it was held on; the spoken question goes with that capture.
let pttAssistant = false;
const dropAssistantShot = () => fetch("/api/screen/drop", { method: "POST" }).catch(() => {});

function finishPTT(clipText, error = "") {
  const withShot = pttAssistant;
  pttAssistant = false;
  const text = clipText !== undefined ? clipText : (pttBuffer.trim() || pttInterim.trim());
  pttBuffer = pttInterim = "";
  interimEl.textContent = "";
  if (continuousDictation) {
    // The engine ended by itself while continuous dictation was on (the user's stop clears the flag first).
    return abortContinuous("La dictée continue s'est arrêtée : la reconnaissance vocale a échoué.");
  }
  if (pttDictate) {
    pttDictate = false;
    const target = dictTarget;
    dictSink(text, false, error);
    dictTarget = "app";
    if (busy) return;
    setTimeout(startWake, 400);
    const shown = target === "note" ? "✓ Écrit dans la note : « " : target === "field" ? "✓ Écrit dans le champ : « " : "✓ Écrit dans ta fenêtre : « ";
    setMode("off", text ? shown + (text.length > 60 ? text.slice(0, 57) + "…" : text) + " »" : "");
    return;
  }
  if (text) handleUserText(text, { screen: withShot, fromShortcut: withShot });
  else { if (withShot) dropAssistantShot(); idle(); }
}

function toggleHandsFree() {
  if (!SR && !["windows", "apple"].includes(sttEngine)) return unsupported();
  if (listenMode === "handsfree") {
    listenMode = null;
    stopRecognition();
    nativeSpeechStop();
    speechSynthesis.cancel();
    interimEl.textContent = "";
    setMode("off", "Mode mains libres désactivé.");
    setTimeout(startWake, 400);
    return;
  }
  stopRecognition();
  listenMode = "handsfree";
  if (!busy) listenHandsFree();
}

function listenHandsFree() {
  const T = window.tr || ((x) => x);
  if (listenMode !== "handsfree" || busy) return;
  stopRecognition();
  if (["windows", "apple"].includes(sttEngine)) {
    nativeSpeechStart("handsfree", (event) => {
      if (!nativeSession || event.id !== nativeSession || listenMode !== "handsfree") return;
      if (event.type === "interim") { interimEl.textContent = event.text || ""; sphere.kick(0.5); }
      if (event.type === "final" && String(event.text || "").trim()) {
        const text = String(event.text).trim();
        interimEl.textContent = "";
        nativeSpeechStop();
        if (isStopPhrase(text)) { if (window.actionsVoiceStop) window.actionsVoiceStop(text); toggleHandsFree(); return; }
        const w = matchAgentName(text);
        if (w && w.id !== "nemos") return routeAgentName(w, "mains libres");
        handleUserText(text);
      }
      if (event.type === "error") {
        const error = T(window.NemosSpeech.message(event.code));
        nativeSpeechStop();
        if (SR) { addMsg("error", error); sttEngine = "chrome"; listenHandsFree(); }
        else { listenMode = null; setMode("off", error); }
      }
      if (event.type === "stopped" && listenMode === "handsfree" && !busy) { nativeSpeechFinish(); setTimeout(listenHandsFree, 250); }
    }).then((id) => { if (!id && listenMode === "handsfree") { sttEngine = "chrome"; if (SR) listenHandsFree(); else { listenMode = null; setMode("off", T(window.NemosSpeech.message("nativeSpeechUnavailable"))); } } });
    setMode("listening", "Mode mains libres : je t'écoute… (Ctrl + Espace pour arrêter)");
    return;
  }
  const r = new SR();
  r.lang = SPEECH_LOCALE;
  r.continuous = false;
  r.interimResults = true;
  r.onresult = (e) => {
    let interim = "", final = "";
    for (let i = e.resultIndex; i < e.results.length; i++) {
      const t = e.results[i][0].transcript;
      if (e.results[i].isFinal) final += t; else interim += t;
    }
    interimEl.textContent = interim;
    sphere.kick(0.5);
    if (final.trim()) {
      interimEl.textContent = "";
      stopRecognition();
      if (isStopPhrase(final)) {   // only "stop": leave hands-free mode, send nothing (#225)
        if (window.actionsVoiceStop) window.actionsVoiceStop(final.trim());
        toggleHandsFree();
        return;
      }
      // another agent's name opens the sentence (#247); "Nemos" and the Dialogue's own name go on as before
      const w = matchAgentName(final);
      if (w && w.id !== "nemos") return routeAgentName(w, "mains libres");
      handleUserText(final.trim());
    }
  };
  r.onaudiostart = () => { micRetry = 0; };
  r.onerror = (e) => handleRecError(e, r, listenHandsFree);
  r.onend = () => {
    if (rec === r) rec = null;
    if (listenMode === "handsfree" && !busy) setTimeout(listenHandsFree, 200);
  };
  rec = r;
  whenVisible(() => {
    if (rec !== r || listenMode !== "handsfree") return;
    try { r.start(); } catch (_) {}
  });
  setMode("listening", "Mode mains libres : je t'écoute… (Ctrl + Espace pour arrêter)");
}

const WAKE_RE = /\b(?:hey |ok |dis )?(?:nemos+e?|nemo|nemoz|nimos)\b(.*)$/;
function wakeOn() { return !!SR && localStorage.getItem("nemos.wake") === "1"; }
// the small sphere is talking with the user (voice.js): this page leaves the microphone to it
let sphereTalks = false;
function setWakeBadge(on) {
  const b = $("wake-badge");
  if (b) b.hidden = !on;
}
function startWake() {
  if (window.isMeetingRecording && window.isMeetingRecording()) { if (rec && rec._wake) stopRecognition(); setWakeBadge(false); return; }
  if (!wakeOn() || sphereTalks || listenMode || busy || rec || isSpeaking()) { if (!rec || !rec._wake) setWakeBadge(false); return; }
  const r = new SR();
  r._wake = true;
  r.lang = SPEECH_LOCALE;
  r.continuous = true;
  r.interimResults = true;
  let heard = false, waitTimer = null;
  r.onresult = (e) => {
    for (let i = e.resultIndex; i < e.results.length; i++) {
      const n = normalize(e.results[i][0].transcript);
      const m = n.match(WAKE_RE);
      if (!m) {
        // another agent's name (#247): acted on once the sentence is final
        const w = matchAgentName(e.results[i][0].transcript);
        if (!w || (w.common && !e.results[i].isFinal)) continue;   // a common word: wait for the whole sentence
        if (!heard) { heard = true; sphere.kick(0.8); setMode("listening", "Oui ? Je t'écoute…"); }
        interimEl.textContent = w.rest;
        clearTimeout(waitTimer);
        if (e.results[i].isFinal) {
          interimEl.textContent = "";
          stopRecognition();
          setWakeBadge(false);
          routeAgentName(w, "nom");
          return;
        }
        continue;
      }
      const rest = m[1].trim();
      if (!heard) { heard = true; if (window.showView) window.showView("dialog"); sphere.kick(0.8); setMode("listening", "Oui ? Je t'écoute…"); }
      interimEl.textContent = rest;
      clearTimeout(waitTimer);
      if (e.results[i].isFinal) {
        if (!rest) { waitTimer = setTimeout(() => { if (rec === r) { stopRecognition(); listenOnce(); } }, 50); return; }
        interimEl.textContent = "";
        stopRecognition();
        setWakeBadge(false);
        handleUserText(original(e.results[i][0].transcript));
        return;
      }
    }
  };
  r.onerror = (e) => {
    if (e.error === "not-allowed" || e.error === "service-not-allowed" || e.error === "audio-capture") {
      if (rec === r) rec = null;
      setWakeBadge(false);
      clearTimeout(startWake.t);
      startWake.t = setTimeout(startWake, 15000);
    }
  };
  r.onend = () => {
    if (rec === r) {
      rec = null;
      if (heard && !busy && !listenMode) idle();
      clearTimeout(startWake.t);
      startWake.t = setTimeout(startWake, 300);   // Chrome stops recognition every now and then.
    }
  };
  rec = r;
  try { r.start(); setWakeBadge(true); } catch (_) { rec = null; setWakeBadge(false); }
}
setInterval(startWake, 20000);
function original(t) {
  const words = t.trim().split(/\s+/);
  const i = words.findIndex((w) => /^(nemos+e?|nemo|nemoz|nimos)$/.test(normalize(w)));
  return (i >= 0 ? words.slice(i + 1) : words).join(" ").replace(/^[,.!?;:\s]+/, "").trim() || t.trim();
}
// ---- every agent answers to its name (#247): wake-words.js matches, this routes ----
let agentNames = [];
function refreshAgentNames() { agentNames = window.WakeWords && window.Identity ? window.WakeWords.build(window.Identity.list()) : []; }
if (window.Identity) window.Identity.onChange(refreshAgentNames);
refreshAgentNames();
function matchAgentName(text) { return agentNames.length && window.WakeWords ? window.WakeWords.match(text, agentNames) : null; }
// The added agent named with nothing after its name answers the next request (one turn only).
let namedAgent = "";
// The Dialogue's agent picker (#311): who answers, remembered between visits. It replaces the agents bar,
// which #310 removes from the page.
let agentPicker = null;
if (window.AgentPicker) {
  agentPicker = window.AgentPicker({ app: "dialogue" });
  const bar = $("agent-picker-bar");
  if (bar) bar.append(agentPicker.el);
}
// One line in nemos.log: which agent and how, never what was said.
function logAgentName(id, via) {
  fetch("/api/wake-log", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ agent: id, via }) }).catch(() => {});
}
// via: "nom" (wake listening) or "mains libres" (hands-free mode).
function routeAgentName(w, via) {
  logAgentName(w.id, via);
  const handsFree = listenMode === "handsfree";
  const again = () => { if (handsFree && listenMode === "handsfree") listenHandsFree(); else idle(); };
  if (w.id === "nemos") {   // Nemos renamed: its new name acts as "Nemos"
    if (window.showView) window.showView("dialog");
    if (w.rest) return handleUserText(w.rest);
    return handsFree ? again() : listenOnce();
  }
  // an added agent answers in the app where you are (#313): Réunion takes the question, the Dialogue elsewhere.
  // A button agent stays chosen, any other answers this request only.
  const view = document.documentElement.dataset.view;
  if (w.rest && view === "notes" && window.askMeeting) return window.askMeeting(w.rest, w.id);
  if (w.rest && view !== "dialog" && window.showView) window.showView("dialog");
  if (w.manual && window.activateAgent) window.activateAgent(w.id);
  if (w.rest) return handleUserText(w.rest, { agentId: w.id });
  if (view !== "dialog" && window.showView) window.showView("dialog");
  namedAgent = w.id;
  if (!w.manual) addMsg("memo", tr("Agent appelé") + " : " + w.name);
  return handsFree ? again() : listenOnce();
}
function listenOnce() {
  if (busy || listenMode) return;
  const r = new SR();
  r.lang = SPEECH_LOCALE;
  r.continuous = false;
  r.interimResults = true;
  let got = false;
  r.onresult = (e) => {
    let interim = "", final = "";
    for (let i = e.resultIndex; i < e.results.length; i++) {
      if (e.results[i].isFinal) final += e.results[i][0].transcript; else interim += e.results[i][0].transcript;
    }
    interimEl.textContent = interim;
    sphere.kick(0.5);
    if (final.trim()) { got = true; interimEl.textContent = ""; stopRecognition(); handleUserText(final.trim()); }
  };
  r.onerror = () => {};
  r.onend = () => { if (rec === r) rec = null; if (!got && !busy && !listenMode) idle(); };
  rec = r;
  setMode("listening", "Oui ? Je t'écoute…");
  try { r.start(); } catch (_) { rec = null; idle(); }
}

function unsupported() {
  setMode("off", "Ce navigateur ne gère pas la voix : ouvre Nemos dans Google Chrome ou Microsoft Edge.");
}

function normalize(t) {
  return t.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^a-z0-9 ]/g, " ").replace(/\s+/g, " ").trim();
}
function isScreenRequest(text) {
  const n = normalize(text);
  return /\b(mon|l|cet|ce|a l) ?ecran\b/.test(n) && /\b(regarde|vois|lis|lire|voir|montre|affiche|dessus|sur|analyse|explique|resume|aide|corrige|traduis|quoi|qu est)/.test(n)
    || /\bqu est ce que tu vois\b|\btu vois quoi\b|\bce que je regarde\b|\bcette fenetre\b|\bcette page\b/.test(n);
}
function isNewSessionCommand(text) {
  const n = normalize(text);
  return /\b(nouvelle|nouvel) (session|conversation|discussion)\b/.test(n) && n.split(" ").length <= 6;
}

async function newSession({ announce = true } = {}) {
  leaveEdit();
  writeNow();
  // the session that ends gets its review, if turned on (learning-ui.js, #221)
  if (session.messages.length && window.reviewSession) window.reviewSession(session.id);
  session = { id: newId(), messages: [] };
  localStorage.setItem("nemos.currentId", session.id);
  renderSession();
  addMsg("system", "— Nouvelle session —");
  if (announce) await say("Nouvelle session. Je t'écoute.", false);
}

let thinking = null, cancelled = false;
function pauseNemos() {
  if (isSpeaking()) { stopSpeaking(); return true; }
  if (thinking) { cancelled = true; thinking.abort(); return true; }
  return false;
}

// atts: the files of a question asked again; model: the one chosen for this answer (#514); replace: the question it takes the place of; typed: with a new text, found back in the box if no answer comes (#797).
async function handleUserText(text, { screen = false, fromShortcut = false, agentId = "", atts: again = null, model = null, replace = null, typed = false } = {}) {
  if (busy) return;
  const edited = typed || (!replace && !!editing);
  // only the last exchange can be replaced: an old "Réessayer" never takes away what was asked since
  replace = [replace || editing].find((q) => q && q === lastQuestion()) || null;
  if (edited && replace) again = again || opening(replace).atts;
  stopEdit();
  // an agent called by its name (#247): this turn goes to it, whatever its triggers
  const byName = agentId || namedAgent;
  namedAgent = "";
  // files and photos of this question (attach-ui.js, #163): in memory for this call; the session keeps only a mention
  const own = window.takeAttachments ? window.takeAttachments() : [];
  const atts = own.length ? own : again || [];
  const withScreen = !atts.length && (screen || isScreenRequest(text));
  busy = true;
  markLast();
  stopRecognition();
  let turn = null;
  try {
    if (window.actionsVoiceStop && window.actionsVoiceStop(text)) { addMsg("user", text); return; }   // "stop Nemos" (actions.js)
    if (window.pendingToolConfirm && window.VoiceWords.isYes(text)
      || (window.pendingToolConfirm && window.pendingToolConfirm.handover && /^(c est (fait|fini|bon)|j ai fini|continue|reprends)( (continue|tu peux continuer|nemos?|merci))*$/.test(normalize(text)))) {
      addMsg("user", text);
      await window.pendingToolConfirm(text);
      return;
    }
    if (isNewSessionCommand(text)) {
      addMsg("user", text);
      await newSession();
      return;
    }
    if (replace) {
      // an exchange with an answer comes back if the new one fails; a question without an answer has nothing to lose
      const answered = session.messages.slice(session.messages.indexOf(replace)).some((m) => m.role === "assistant");
      const did = answered ? putAside(replace).did : dropExchange(replace);
      if (did) addMsg("system", DROPPED_DID);
      // the page may close before the answer: the new question is then found in the box
      if (aside && edited) try { if (!$("text-input").value.trim()) localStorage.setItem(DRAFT, text); } catch (_) {}
    }
    // one unanswered question at most: the next one takes its place
    if (session.messages.length && session.messages[session.messages.length - 1].role === "user") session.messages.pop();
    const asked = pushMsg("user", atts.length ? `${text}\n${window.attachmentsMention(atts)}` : text);
    lastAsk = { m: asked, text, atts, opts: { screen, fromShortcut: false, agentId: byName } };
    setMode("thinking", withScreen ? "Je regarde ton écran…" : atts.length ? "Je regarde ce que tu as joint…" : "Je réfléchis…");

    let reply;
    // a long task goes on as long as its steps arrive (a command alone may take 15 minutes)
    let timer = 0;
    const patience = (ms) => { clearTimeout(timer); timer = setTimeout(() => thinking && thinking.abort(), ms); };
    turn = window.TurnUI.listen((step) => { if (busy && thinking) { setMode("thinking", step); patience(16 * 60000); } });   // each step as it starts (#520)
    thinking = new AbortController();
    patience(90000);
    try {
      const res = await fetch(withScreen ? "/api/screen" : "/api/chat", {
        signal: thinking.signal,
        method: "POST",
        headers: { "Content-Type": "application/json" },
        // agentId: the agent chosen in the Dialogue (agent-picker.js, #311)
        body: JSON.stringify({ history: historyForModel(), sessionId: session.id, fromShortcut: withScreen && fromShortcut, attachments: atts, agentId: byName || (agentPicker ? agentPicker.value : ""), byName: !!byName, turn: turn.id, ...(window.PlanPanel ? window.PlanPanel.body() : {}), ...(model ? { model: { provider: model.provider, model: model.model } } : {}) }),
      });
      reply = await res.json();
    } catch (_) {
      reply = cancelled ? { cancelled: true } : { error: window.TurnUI.noAnswer(turn) };
    } finally {
      turn.close();
      clearTimeout(timer);
      thinking = null;
    }
    if ((cancelled || reply.cancelled || reply.error) && window.putBackAttachments) window.putBackAttachments();
    if (cancelled || reply.cancelled) {
      cancelled = false;
      if (aside) { giveBack(); if (edited) editAgain(replace, text); }
      else {
        dropExchange(asked);
        setDraft(text);   // nothing typed is lost: it comes back in the box
      }
      addMsg("system", "— Question annulée —");
      return;
    }

    if (reply.error) {
      const back = !!aside;
      if (back) giveBack(); else { asked.failed = true; persist(); }
      const shown = addMsg("error", reply.error);
      retryBtn(asked, shown, back ? () => {
        if ($("text-input").value.trim() === text.trim()) clearDraft();
        shown.remove();
        handleUserText(text, { screen, agentId: byName, atts, model, replace, typed: edited });
      } : null);
      if (back && edited) editAgain(replace, text);
      if (reply.errorCode === "outOfLimits") addAiSettingsLink(shown);   // every model out of its limits (#304)
      setMode("speaking", "");
      await speak(reply.error);
    } else {
      if (aside) { aside = null; saveDraft(); persist(); }   // the new answer is there: it takes the place of the old one
      if (reply.seen) addMsg("memo", "Regardé : " + reply.seen);
      if (reply.agent && window.onAgentReply) window.onAgentReply(reply.agent);
      if (reply.openApp && window.AppLaunch) window.AppLaunch.handle(reply.openApp);   // Nemos opened an app (#313)
      for (const d of reply.delegations || []) if (d.error) addMsg("memo", "Agent indisponible : " + d.name);
      const steps = window.TurnUI.stepsBox(reply);   // the casquette, the agents (#479), what was read or run (#478)
      if (steps) logEl.appendChild(steps);
      for (const pr of reply.proposals || []) if (window.showToolProposal) window.showToolProposal(pr);
      for (const a of reply.actions || []) if (window.handleNemosAction) window.handleNemosAction(a);
      for (const m of reply.memorized || []) addMsg("memo", "Retenu : " + m);
      for (const m of reply.forgotten || []) addMsg("memo", "Oublié : " + m);
      for (const m of reply.memoryRefused || []) addMsg("memo", window.memoryRefusedText(m));
      if (reply.cut) addMsg("memo", "Conversation trop longue pour ce modèle : Nemos n'en a lu qu'une partie.");
      // proposals to keep, notices of what changed, end-of-session timer (learning-ui.js, #221)
      if (window.onLearning) window.onLearning(reply, withScreen ? "" : session.id);
      // done for good, whatever happens to this exchange (#514)
      const did = (reply.reads || []).some((r) => r.kind === "commande") || (reply.proposals || []).some((p) => p.autoResult && !p.autoResult.error)
        || [reply.actions, reply.memorized, reply.forgotten, reply.learned].some((l) => (l || []).length);
      if (reply.mood) sphere.setMood(reply.mood);   // the sphere's mood (#523), chosen by the AI in its answer
      const spoken = say(reply.text, true, typeof reply.via === "string" ? reply.via : "", reply.agent && reply.agent.id, { did, sent: reply.sent, cites: reply.cites, docs: reply.documents });
      document.dispatchEvent(new CustomEvent("nemos:reply", { detail: reply }));
      // clarifying question (#302): the answer clicked or typed is the next message, sent once Nemos is free
      if (reply.ask && window.AskCard) {
        const sendAnswer = (t, n = 0) => (busy && n < 300 ? setTimeout(() => sendAnswer(t, n + 1), 200) : handleUserText(t));
        const card = window.AskCard.build(reply.ask, (t) => sendAnswer(t));
        logEl.appendChild(card);
        window.TurnUI.follow(logEl);
      }
      // an MCP server is needed but not connected ([[CONNECTER_MCP]], mcp.js): open the settings on click
      if (reply.connect && window.ConnectCard) {
        // once plugged in, the same question goes again, as soon as Nemos is free (#345)
        const again = (n = 0) => (busy && n < 300 ? setTimeout(() => again(n + 1), 200) : handleUserText(text, { agentId: byName }));
        const card = window.ConnectCard.build(reply.connect, () => { openSetup("", "connecteurs"); if (window.loadConnectors) window.loadConnectors(reply.connect.service); }, () => again());
        logEl.appendChild(card);
        window.TurnUI.follow(logEl);
      }
      await spoken;
    }
  } finally {
    if (aside) { giveBack(); if (edited) editAgain(replace, text); }
    busy = false;
    if (turn) turn.close();
    markLast();
    if (listenMode === "handsfree") listenHandsFree();
    else if (listenMode !== "ptt") idle();
  }
}

// With a note or a field of the page as target, it must still be there; otherwise say so and do nothing (never switch view).
function noteTargetReady(continuous) {
  if (dictTarget === "field" && dictField && dictField.isConnected) return true;
  if (dictTarget === "note" && window.canDictateIntoNote && window.canDictateIntoNote()) return true;
  if (dictTarget !== "note" && dictTarget !== "field" && dictTarget !== "none") return true;
  const was = dictTarget;
  dictTarget = "app";
  dictField = null;
  dictToast(was === "note" ? "Ouvre une note pour dicter dedans." : "Clique dans un champ pour dicter dedans.");
  if (continuous) postDictationState();
  return false;
}
// Banner shown in Dialogue and Notes while chunks of a recording fail to be transcribed.
// The server sends the list of blocked meetings (SSE "transcription", and GET /api/meeting/current after a reload).
const TR_REASONS = {
  noGeminiKey: "Il manque la clé Gemini : ajoute-la dans les réglages.",
  geminiQuota: "Limite gratuite de Gemini atteinte : la transcription reprendra toute seule.",
  geminiDown: "Gemini ne répond pas pour le moment. Vérifie ta connexion Internet.",
  noUrl: "Adresse du service de transcription manquante : complète-la dans les réglages.",
  down: "Le service de transcription ne répond pas pour le moment. Vérifie ta connexion Internet.",
  badKey: "Le service de transcription refuse la clé. Vérifie-la dans les réglages.",
  quota: "Le service de transcription a atteint sa limite, ou ton crédit est épuisé. Réessaie plus tard.",
  refused: "Le service de transcription a refusé l'audio. Vérifie l'adresse et le modèle dans les réglages.",
  unreadable: "Le service de transcription a renvoyé une réponse illisible. Réessaie dans un instant.",
  localDown: "La transcription sur ce PC ne répond pas pour le moment. Réessaie dans un instant.",
  localMissing: "La transcription sur ce PC n'est pas encore installée : ouvre les réglages pour l'installer.",
  localStart: "La transcription sur ce PC n'a pas pu démarrer. Essaie un modèle plus léger dans les réglages.",
  // every model of the transcription list is paused (limit reached, overloaded): chunks wait on disk
  allPaused: "Toutes les IA de transcription sont en pause ; la transcription reprendra dès qu'une sera disponible.",
  noModel: "Aucune IA n'est choisie pour la transcription : ajoute-en une dans les réglages.",
  noKey: "Il manque la clé du service de transcription : ajoute-la dans les réglages.",
};
const TR_GENERIC = "La transcription a échoué. Vérifie les réglages de l'IA, puis réessaie.";
window.onTranscriptionHealth = (list) => {
  list = Array.isArray(list) ? list : [];
  const box = $("tr-health");
  box.hidden = !list.length;
  if (!list.length) return;
  $("tr-health-msg").textContent = " " + tr(TR_REASONS[list[0].code] || TR_GENERIC);
  const n = list.reduce((a, h) => a + (h.pending || 0), 0);
  $("tr-health-count").textContent = n ? n + " " + tr(n > 1 ? "extraits à récupérer" : "extrait à récupérer") + "." : "";
};
$("tr-health-settings").addEventListener("click", () => openSetup("", "ia"));
$("tr-health-retry").addEventListener("click", async () => {
  try { await fetch("/api/meeting/retry-transcription", { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}" }); } catch (_) {}
});
fetch("/api/meeting/current").then((r) => r.json()).then((st) => window.onTranscriptionHealth(st.transcription)).catch(() => {});

let ignorePttStop = false;
function connectHotkeys() {
  const es = new EventSource("/api/events");
  es.onopen = () => { if (window.reportView) window.reportView(); };
  es.onmessage = (e) => {
    let msg;
    try { msg = JSON.parse(e.data); } catch (_) { return; }
    switch (msg.action) {
      case "transcript":
        if (window.onTranscript) window.onTranscript(msg);
        break;
      case "transcription":
        window.onTranscriptionHealth(msg.health);
        break;
      case "focus":
        if (window.onFocusState) window.onFocusState(msg.state);
        break;
      case "pc-actions":
        if (window.onActionsState) window.onActionsState(msg.state);
        break;
      case "meeting":
        if (window.onMeetingState) window.onMeetingState(msg.state);
        break;
      case "ptt-start":
        if (window.showView) window.showView("dialog");
        if (listenMode === "handsfree") { toggleHandsFree(); ignorePttStop = true; }
        else startPTT();
        break;
      case "assistant-start":
        if (window.showView) window.showView("dialog");
        if (listenMode === "handsfree") toggleHandsFree();
        startPTT();
        pttAssistant = listenMode === "ptt";
        if (pttAssistant) setMode("listening", "Je t'écoute, avec ta fenêtre sous les yeux… (relâche pour envoyer)");
        else dropAssistantShot();
        break;
      case "assistant-session":
        // a meeting cited in the Assistant (#645) opens here instead
        if (window.openPendingCite && window.openPendingCite()) break;
        // "Agrandir" (#340): the Assistant handed this conversation to the Dialogue; it is in localStorage.
        if (window.showView) window.showView("dialog");
        loadCurrentSession();
        break;
      case "dictate-field":
        // The next dictate-start / continuous-dictation-on writes into this page (#347): focused field, open note or Dialogue box.
        dictTarget = pickDictTarget();
        break;
      case "dictate-note":
        // Older Nemos.exe: the open note.
        dictTarget = "note";
        break;
      case "dictate-start":
        if (!noteTargetReady()) break;
        if (listenMode === "handsfree") { toggleHandsFree(); ignorePttStop = true; }
        else startPTT(true);
        break;
      case "ptt-stop":
        if (ignorePttStop) ignorePttStop = false; else stopPTT();
        break;
      case "continuous-dictation-on":
        if (continuousDictation || !noteTargetReady(true)) break;
        if (listenMode === "handsfree") toggleHandsFree();
        continuousDictation = true;
        startPTT(true);
        break;
      case "continuous-dictation-off":
        if (!continuousDictation) break;
        continuousDictation = false;
        stopPTT();
        break;
      case "open-ai-settings":
        openSetup("", "ia");
        break;
      case "open-connectors-settings":
        openSetup("", "connecteurs");
        if (window.loadConnectors) window.loadConnectors();
        break;
      case "ctrlwin-tap":
        if (listenMode === "handsfree") toggleHandsFree();
        break;
      case "handsfree-on":
        if (window.showView) window.showView("dialog");
        if (listenMode !== "handsfree") toggleHandsFree();
        break;
      case "voice-start":
        if (listenMode === "handsfree") toggleHandsFree();
        sphereTalks = true;
        stopSpeaking();
        stopRecognition();
        break;
      case "voice-end":
        sphereTalks = false;
        setTimeout(startWake, 400);
        break;
      case "nemos-actions":   // timers asked aloud to the sphere
        for (const a of msg.actions || []) if (window.handleNemosAction) window.handleNemosAction(a);
        break;
      case "handsfree-toggle":
        toggleHandsFree();
        break;
    }
  };
}

(() => {
  const stage = document.querySelector(".stage");
  const update = () => stage.classList.toggle("has-conv", !!logEl.querySelector(".msg:not(.system)"));
  new MutationObserver(update).observe(logEl, { childList: true });
  update();
})();

sphere.attachDrag($("orb-btn"));
$("orb-btn").addEventListener("click", () => {
  if (sphere.consumeDrag()) return;
  if (pauseNemos()) return;
  toggleHandsFree();
});

$("composer-mic").addEventListener("click", () => {
  if (pauseNemos()) return;
  toggleHandsFree();
});

async function putSettings(patch) {
  const r = await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(patch) });
  if (!r.ok) throw new Error();
  $("cp-msg").textContent = "✓ Enregistré";
  clearTimeout(putSettings.t);
  putSettings.t = setTimeout(() => { $("cp-msg").textContent = ""; }, 1800);
}
async function loadComposerPrefs() {
  try {
    const s = await (await fetch("/api/settings")).json();
    const radio = document.querySelector(`input[name="clength"][value="${s.length || "normal"}"]`);
    if (radio) radio.checked = true;
    const sel = $("model-select");
    const { models = [], label, provider, error } = await (await fetch("/api/models")).json().catch(() => ({}));
    $("model-select").title = provider ? "Modèles " + provider : "";
    if (error) $("cp-msg").textContent = error;
    sel.innerHTML = "";
    const auto = new Option(label ? `Automatique (${label})` : "Automatique (recommandé)", "auto");
    sel.add(auto);
    const list = models.slice();
    if (s.model && s.model !== "auto" && !list.some((m) => m.id === s.model)) list.unshift({ id: s.model, name: s.model });
    for (const m of list) sel.add(new Option(m.name, m.id));
    sel.value = s.model || "auto";
  } catch (_) {}
}
function setComposerPanel(open) {
  $("composer-panel").hidden = !open;
  $("composer-tune").setAttribute("aria-expanded", String(open));
  $("composer-tune").classList.toggle("on", open);
  if (open) loadComposerPrefs();
}
$("composer-tune").addEventListener("click", () => setComposerPanel($("composer-panel").hidden));
document.addEventListener("click", (e) => {
  if (!$("composer-panel").hidden && !e.target.closest("#composer-panel, #composer-tune")) setComposerPanel(false);
});
// Escape closes it like the other panels. A window open above closes first: it is noted before anyone acts on the key,
// some windows close themselves before the key gets here (modals.js does the same).
let windowAbove = false;
document.addEventListener("keydown", (e) => { if (e.key === "Escape") windowAbove = !!document.querySelector(".modal:not([hidden])"); }, true);
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.isComposing || e.defaultPrevented || $("composer-panel").hidden || windowAbove) return;
  // the settings panel closes on its own Escape when the key is pressed inside: one Escape closes one thing.
  // Where the key was pressed, not where the focus is now: the settings have already given it back to their button.
  const at = e.target;
  if (at && at.closest && at.closest("#side-panel")) return;
  const inside = $("composer-panel").contains(at);
  setComposerPanel(false);
  // the focus cannot stay in what is now hidden; a question being typed keeps it
  if (inside) $("composer-tune").focus();
});
document.querySelectorAll('input[name="clength"]').forEach((r) =>
  r.addEventListener("change", () => putSettings({ length: r.value }).catch(() => { $("cp-msg").textContent = "Impossible d'enregistrer."; })));
$("model-select").addEventListener("change", (e) =>
  putSettings({ model: e.target.value }).catch(() => { $("cp-msg").textContent = "Impossible d'enregistrer."; }));

$("composer-screen").addEventListener("click", () => {
  if (busy) return;
  const v = $("text-input").value.trim();
  clearDraft();
  stopSpeaking();
  handleUserText(v || "Regarde mon écran : qu'est-ce que tu vois, et qu'est-ce qui pourrait m'être utile ?", { screen: true });
});
$("text-form").addEventListener("submit", (e) => {
  e.preventDefault();
  const withFiles = window.hasAttachments && window.hasAttachments();
  const v = $("text-input").value.trim() || (withFiles ? "Regarde ce que je t'ai joint : qu'est-ce que tu vois, et qu'est-ce qui pourrait m'être utile ?" : "");
  if (!v) return;
  sendTyped(v);
});
// While Nemos talks, a message cuts its voice and goes at once; while it thinks, the text waits in the box (#519).
async function sendTyped(v) {
  if (busy && isSpeaking()) {
    stopSpeaking();
    for (let i = 0; busy && i < 40; i++) await new Promise((ok) => setTimeout(ok, 50));
  }
  if (busy) return dictToast("Nemos réfléchit encore : ton texte reste ici, envoie-le dès qu'il a répondu.");
  if (!$("text-input").value.trim() && !(window.hasAttachments && window.hasAttachments())) return;   // sent meanwhile
  clearDraft();
  handleUserText(v);
}
$("text-input").addEventListener("input", saveDraft);
try { setDraft(localStorage.getItem(DRAFT) || ""); } catch (_) {}
$("edit-cancel").addEventListener("click", () => { clearDraft(); stopEdit(); });

// The Dialogue shrinks by itself (#340): when it is left (another page, another window, Nemos closed), its conversation
// goes to the Assistant, which shows it the next time it opens (Ctrl + click on the sphere).
const shrunk = () => session.id + ":" + session.messages.length;
let handedOver = "";
function leaveDialog() {
  if (document.documentElement.dataset.view !== "dialog" || !session.messages.length || busy || handedOver === shrunk()) return;
  handedOver = shrunk();
  clearTimeout(saveTimer);
  unsaved = null;
  // the conversation is written now rather than after persist()'s delay (#442)
  fetch("/api/sessions/" + encodeURIComponent(session.id), { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ messages: session.messages }), keepalive: JSON.stringify(session.messages).length < 60000 }).catch(() => {});
  try { localStorage.setItem("nemos.assistantHandoff", session.id); } catch (_) {}
}
window.addEventListener("blur", leaveDialog);
window.addEventListener("pagehide", leaveDialog);
document.addEventListener("visibilitychange", () => { if (document.hidden) leaveDialog(); });

// What the left panel does with the Dialogue
async function openDialog(id) {
  if (busy || id === session.id) return;
  // what the conversation that is left still has to write goes now
  writeNow();
  localStorage.setItem("nemos.currentId", id);
  await loadCurrentSession();
  handedOver = shrunk();
  if (window.LeftPanel) window.LeftPanel.refresh();
}
function startDialog(agent) {
  if (busy) return;
  if (agent) chooseAgent(agent);
  busy = true;
  newSession({ announce: false }).finally(() => {
    busy = false;
    if (listenMode === "handsfree") listenHandsFree(); else idle();
    $("text-input").focus();
    if (window.LeftPanel) window.LeftPanel.refresh();
  });
}
// choose() says whether the picker changed
function chooseAgent(id) {
  if (!agentPicker || agentPicker.value === id) return false;
  agentPicker.set(id);
  localStorage.setItem("nemos.agent.dialogue", id);
  return true;
}
window.DialogView = { current: () => session.id, messages: () => session.messages, open: openDialog, start: startDialog, leave: leaveDialog, history: () => openDrawer(), agent: () => (agentPicker ? agentPicker.value : ""), choose: chooseAgent };

const drawer = $("drawer"), scrim = $("scrim");
let viewing = null;
// the tags of the cards take a full line: hidden by default, the Tags button shows them
let tagsShown = false;

function fmtDate(iso, withDay) {
  const d = new Date(iso);
  return d.toLocaleString(LOCALE, withDay ? { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" } : { hour: "2-digit", minute: "2-digit" });
}
function dayLabel(iso) {
  const d = new Date(iso), today = new Date();
  const y = new Date(); y.setDate(today.getDate() - 1);
  if (d.toDateString() === today.toDateString()) return "Aujourd'hui";
  if (d.toDateString() === y.toDateString()) return "Hier";
  return d.toLocaleDateString(LOCALE, { weekday: "long", day: "numeric", month: "long", year: d.getFullYear() === today.getFullYear() ? undefined : "numeric" });
}

async function openDrawer() {
  drawer.classList.add("open");
  drawer.setAttribute("aria-hidden", "false");
  scrim.hidden = false;
  showList();
}
function closeDrawer() {
  drawer.classList.remove("open");
  drawer.setAttribute("aria-hidden", "true");
  scrim.hidden = true;
}

async function showList() {
  $("drawer-title").textContent = "Historique";
  $("drawer-detail").hidden = true;
  $("history-search-box").hidden = false;
  $("tags-toggle").hidden = false;
  $("tags-toggle").setAttribute("aria-pressed", String(tagsShown));
  renderTagFilter();   // hidden in a conversation's detail
  const q = $("history-search").value.trim();
  if (q) return showSearch(q);
  const all = await loadSessions();
  if ($("history-search").value.trim() || !$("drawer-detail").hidden) return;   // typed or opened meanwhile
  const list = $("drawer-list");
  list.hidden = false;
  list.innerHTML = "";
  const sessions = all.filter((s) => matchesTags(s.id));
  if (!sessions.length) {
    const p = document.createElement("p");
    p.className = "empty";
    p.textContent = all.length ? tr("Aucune conversation avec ces tags.") : tr("Aucune session pour l'instant. Parlez à Nemos, vos conversations apparaîtront ici.");
    list.appendChild(p);
    return;
  }
  let lastDay = "";
  for (const s of sessions) {
    const day = dayLabel(s.updatedAt);
    if (day !== lastDay) {
      const h = document.createElement("div");
      h.className = "day";
      h.textContent = day;
      list.appendChild(h);
      lastDay = day;
    }
    list.appendChild(sessRow(s, `${fmtDate(s.updatedAt)} · ${s.count} message${s.count > 1 ? "s" : ""}` + (s.id === session.id ? " · en cours" : "")));
  }
}

// Tags (#250): chosen per conversation and kept in its file; the chips above the list filter it, and the search too.
let sessionTags = new Map(), sessionAgents = new Map();
const tagFilter = new Set();   // lower-cased tags; a conversation must carry all of them
const tagKey = (t) => t.toLocaleLowerCase();
function allTags() {
  const m = new Map();
  for (const ts of sessionTags.values()) for (const t of ts) if (!m.has(tagKey(t))) m.set(tagKey(t), t);
  return [...m.values()].sort((a, b) => a.localeCompare(b, LOCALE));
}
const matchesTags = (id) => { const ts = (sessionTags.get(id) || []).map(tagKey); return [...tagFilter].every((k) => ts.includes(k)); };
async function loadSessions() {
  let sessions = [];
  try { sessions = await (await fetch("/api/sessions")).json(); } catch (_) {}
  if (!Array.isArray(sessions)) sessions = [];
  sessionTags = new Map(sessions.map((s) => [s.id, s.tags || []]));
  sessionAgents = new Map(sessions.map((s) => [s.id, s.agents || []]));
  renderTagFilter();
  return sessions;
}
function renderTagFilter() {
  const tags = allTags(), box = $("history-tags"), dl = $("tag-suggest");
  for (const k of [...tagFilter]) if (!tags.some((t) => tagKey(t) === k)) tagFilter.delete(k);   // a tag removed everywhere
  box.innerHTML = "";
  box.hidden = !tags.length;
  dl.innerHTML = "";
  for (const t of tags) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "tag-chip tag-filter";
    b.dataset.noi18n = "";
    b.textContent = t;
    b.setAttribute("aria-pressed", String(tagFilter.has(tagKey(t))));
    b.addEventListener("click", () => { const k = tagKey(t); if (!tagFilter.delete(k)) tagFilter.add(k); showList(); });
    box.appendChild(b);
    const o = document.createElement("option");
    o.value = t;
    dl.appendChild(o);
  }
}
async function saveTags(id, tags) {
  let r = null;
  try { r = await (await fetch("/api/sessions/" + encodeURIComponent(id) + "/tags", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ tags }) })).json(); } catch (_) {}
  if (r && Array.isArray(r.tags)) { sessionTags.set(id, r.tags); renderTagFilter(); }
}
// The chips of one conversation: × removes a tag, the field adds one (suggestions: the tags already used),
// and the added agents that answered are offered with a "+".
function tagEditor(id, onChange) {
  const wrap = document.createElement("div");
  wrap.className = "sess-tags editing";
  const changed = async (tags) => { await saveTags(id, tags); draw(); if (onChange) onChange(); const i = wrap.querySelector(".tag-input"); if (i) i.focus(); };
  function draw() {
    wrap.innerHTML = "";
    const tags = sessionTags.get(id) || [];
    for (const t of tags) {
      const c = document.createElement("span");
      c.className = "tag-chip";
      const n = document.createElement("span");
      n.dataset.noi18n = "";
      n.textContent = t;
      const x = document.createElement("button");
      x.type = "button";
      x.className = "tag-x";
      x.textContent = "×";
      x.title = tr("Retirer ce tag");
      x.setAttribute("aria-label", tr("Retirer ce tag") + " : " + t);
      x.addEventListener("click", (e) => { e.stopPropagation(); changed(tags.filter((y) => y !== t)); });
      c.append(n, x);
      wrap.appendChild(c);
    }
    for (const a of sessionAgents.get(id) || []) {
      const it = window.Identity ? window.Identity.get(a) : null;
      if (!it || it.id !== a || tags.some((t) => tagKey(t) === tagKey(it.name))) continue;
      const b = document.createElement("button");
      b.type = "button";
      b.className = "tag-chip tag-proposed";
      b.title = tr("Tag proposé : l'agent qui a répondu");
      const n = document.createElement("span");
      n.dataset.noi18n = "";
      n.textContent = "+ " + it.name;
      b.appendChild(n);
      b.addEventListener("click", (e) => { e.stopPropagation(); changed([...tags, it.name]); });
      wrap.appendChild(b);
    }
    if (tags.length >= 8) return;
    const input = document.createElement("input");
    input.type = "text";
    input.className = "tag-input";
    input.maxLength = 30;
    input.setAttribute("list", "tag-suggest");
    input.placeholder = tr("Ajouter un tag…");
    input.setAttribute("aria-label", tr("Ajouter un tag"));
    input.addEventListener("click", (e) => e.stopPropagation());
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();   // Escape would close the drawer
      if (e.key === "Escape") input.blur();
      if (e.key === "Enter" && input.value.trim()) { e.preventDefault(); changed([...tags, input.value.trim()]); }
    });
    wrap.appendChild(input);
  }
  draw();
  return wrap;
}
// One conversation of the list: the button opens it; its tags under it, and a small tag button edits them in place.
function sessRow(s, metaText, snippet) {
  const row = document.createElement("div");
  row.className = "sess-row";
  const b = document.createElement("button");
  b.className = "sess" + (s.id === session.id ? " current" : "");
  const title = document.createElement("span");
  title.className = "sess-title";
  title.textContent = s.title;
  const meta = document.createElement("span");
  meta.className = "sess-meta";
  meta.textContent = metaText;
  b.append(title, meta);
  if (snippet) {
    const snip = document.createElement("span");
    snip.className = "sess-snippet";
    snip.setAttribute("data-noi18n", "");
    snip.textContent = snippet;
    b.append(snip);
  }
  const chips = document.createElement("span");
  chips.className = "sess-tags";
  const drawChips = () => {
    chips.innerHTML = "";
    for (const t of sessionTags.get(s.id) || []) { const c = document.createElement("span"); c.className = "tag-chip small"; c.textContent = t; chips.appendChild(c); }
    chips.hidden = !tagsShown || !chips.childElementCount;
  };
  drawChips();
  b.append(chips);
  b.addEventListener("click", () => showDetail(s.id));
  const edit = document.createElement("button");
  edit.type = "button";
  edit.className = "sess-tag-btn";
  edit.textContent = "#";
  edit.title = tr("Ajouter un tag");
  edit.setAttribute("aria-label", tr("Ajouter un tag"));
  edit.setAttribute("aria-expanded", "false");
  edit.addEventListener("click", () => {
    const open = row.querySelector(".sess-tags.editing");
    edit.setAttribute("aria-expanded", String(!open));
    if (open) { open.remove(); drawChips(); return; }
    const ed = tagEditor(s.id, drawChips);
    row.appendChild(ed);
    const i = ed.querySelector(".tag-input");
    if (i) i.focus();
  });
  row.append(b, edit);
  return row;
}

// Search in past conversations (#218): the best extract of each matching session.
let searchSeq = 0;
async function showSearch(q) {
  const seq = ++searchSeq;
  let found = [];
  try { found = await (await fetch("/api/sessions-search?q=" + encodeURIComponent(q))).json(); } catch (_) {}
  if (!sessionTags.size) await loadSessions();   // the tags of the results, for the filter
  if (seq !== searchSeq) return;
  const list = $("drawer-list");
  list.hidden = false;
  list.innerHTML = "";
  found = (Array.isArray(found) ? found : []).filter((s) => matchesTags(s.id));
  if (!found.length) {
    const p = document.createElement("p");
    p.className = "empty";
    p.textContent = tr("Aucune conversation ne correspond.");   // #drawer-list is skipped by i18n.js
    list.appendChild(p);
    return;
  }
  for (const s of found) list.appendChild(sessRow(s, s.at ? fmtDate(s.at) : "", s.snippet));
}
let searchTimer = null;
$("history-search").addEventListener("input", () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(showList, 250);
});

async function showDetail(id) {
  let s;
  try { s = await (await fetch("/api/sessions/" + encodeURIComponent(id))).json(); } catch (_) { return; }
  if (!s || !s.messages) return;
  viewing = s;
  $("drawer-list").hidden = true;
  $("history-search-box").hidden = true;
  $("history-tags").hidden = true;
  $("tags-toggle").hidden = true;
  $("drawer-detail").hidden = false;
  $("drawer-title").textContent = s.title;
  $("detail-meta").textContent = `Commencée le ${fmtDate(s.startedAt, true)} · ${s.messages.length} messages`;
  if (!sessionTags.has(s.id)) sessionTags.set(s.id, s.tags || []);
  $("detail-tags").replaceChildren(tagEditor(s.id));
  const box = $("detail-log");
  box.innerHTML = "";
  for (const m of s.messages) addMsg(m.role, m.text, box, m.via, m.agent);
  box.scrollTop = 0;
  $("detail-resume").hidden = s.id === session.id;
}

$("tags-toggle").addEventListener("click", () => {
  tagsShown = !tagsShown;
  $("tags-toggle").setAttribute("aria-pressed", String(tagsShown));
  showList();
});
$("drawer-close").addEventListener("click", closeDrawer);
scrim.addEventListener("click", () => { closeDrawer(); });
$("detail-back").addEventListener("click", showList);
$("detail-resume").addEventListener("click", () => {
  if (!viewing || busy) return;
  leaveEdit();
  writeNow();
  session = { id: viewing.id, messages: viewing.messages };
  localStorage.setItem("nemos.currentId", session.id);
  renderSession();
  addMsg("system", "— Session reprise —");
  closeDrawer();
});
$("detail-delete").addEventListener("click", async () => {
  if (!viewing || !confirm(tr("Supprimer définitivement cette session, avec ses documents et ses fichiers joints ?"))) return;
  await fetch("/api/sessions/" + encodeURIComponent(viewing.id), { method: "DELETE" }).catch(() => {});
  if (window.LeftPanel) window.LeftPanel.refresh();
  if (unsaved && unsaved.id === viewing.id) { clearTimeout(saveTimer); unsaved = null; }
  if (viewing.id === session.id) {
    leaveEdit();
    session = { id: newId(), messages: [] };
    localStorage.setItem("nemos.currentId", session.id);
    renderSession();
  }
  viewing = null;
  showList();
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") closeDrawer();   // the windows: modals.js
});

// "My computer": measured only while the side panel is open and the page is visible.
let machineTimer = null, machineBusy = false, machineLighter = "";
const sideOpen = () => !$("side-panel").hidden;
const machineActive = () => sideOpen() && !document.hidden;
function syncMachinePolling() {
  if (machineActive()) {
    if (!machineTimer) { refreshMachineInfo(); machineTimer = setInterval(refreshMachineInfo, 2000); }
  } else if (machineTimer) { clearInterval(machineTimer); machineTimer = null; }
}
// closing the panel just sets [hidden]
new MutationObserver(syncMachinePolling).observe($("side-panel"), { attributes: true, attributeFilter: ["hidden"] });
document.addEventListener("visibilitychange", syncMachinePolling);
const goFmt = (n) => n.toLocaleString(LOCALE, { maximumFractionDigits: 1 }) + " Go";
const moFmt = (n) => (n >= 1000 ? goFmt(n / 1000) : Math.round(n) + " Mo");
// elements missing from the panel are skipped
const mEls = (id) => [$("machine-" + id), $("side-machine-" + id)].filter(Boolean);
const mText = (id, t) => { for (const el of mEls(id)) el.textContent = t; };
const mHide = (id, h) => { for (const el of mEls(id)) el.hidden = h; };
// Usage gauges: low = green, high = red. Battery (inverse = true): full = green, empty = red.
function setGauge(id, pct, inverse) {
  const v = pct || 0;
  const lvl = inverse ? (v >= 50 ? "ok" : v >= 20 ? "mid" : "hot") : (v < 60 ? "ok" : v < 85 ? "mid" : "hot");
  for (const bar of mEls(id)) {
    bar.style.width = Math.max(0, Math.min(100, v)) + "%";
    bar.classList.remove("lvl-ok", "lvl-mid", "lvl-hot");
    bar.classList.add("lvl-" + lvl);
  }
}
async function refreshMachineInfo() {
  if (machineBusy || !machineActive()) return;
  machineBusy = true;
  try {
    const r = await fetch("/api/machine");
    if (!r.ok || !machineActive()) return;
    const m = await r.json();
    if (!machineActive()) return;

    const ramTotal = m.ramGb || 0, ramFree = m.ramAvailableGb ?? 0;
    const ramUsed = Math.max(0, ramTotal - ramFree), ramPct = ramTotal > 0 ? (ramUsed / ramTotal) * 100 : 0;
    mText("ram-used", ramUsed.toLocaleString(LOCALE, { maximumFractionDigits: 1 }) + " sur " + Math.round(ramTotal) + " Go");
    setGauge("ram-bar", ramPct);

    mText("cpu", m.cpuPercent == null ? "—" : m.cpuPercent + " %");
    setGauge("cpu-bar", m.cpuPercent);

    mText("disk", m.freeDiskGb == null ? "—" : Math.round(m.freeDiskGb).toLocaleString(LOCALE) + " Go libres");
    setGauge("disk-bar", m.diskUsedPercent);

    const hasBattery = m.batteryPercent != null;
    mHide("battery-gauge", !hasBattery);
    if (hasBattery) { mText("battery", m.batteryPercent + " %"); setGauge("battery-bar", m.batteryPercent, true); }

    const loc = m.local || {};
    const model = loc.installed ? (loc.models || []).find((x) => x.id === loc.model) : null, e = m.engine;
    mText("local-status", loc.progress != null ? "Moteur local : Installation en cours…" : !loc.installed ? "Moteur local : Non installé."
      : loc.running && e ? tr("Moteur local en marche") + " : " + moFmt(e.rssMb) : "Moteur local arrêté");
    if (!model) return mHide("low-ram-warn", true);
    // rough memory the model needs while transcribing, on top of what the system keeps
    const needFree = Math.max(1, (model.sizeMb * 3) / 1000);
    const tooBig = model.minRamGb > ramTotal, lowFree = ramFree < needFree;
    const lighter = (loc.models || []).filter((x) => x.sizeMb < model.sizeMb).sort((a, b) => b.sizeMb - a.sizeMb)[0];
    machineLighter = lighter ? lighter.id : "";
    mHide("low-ram-warn", !(tooBig || lowFree));
    mHide("warn-total", !tooBig);
    mHide("warn-free", tooBig || !lowFree);
    mHide("switch-model", !lighter);
  } catch (e) {
    console.error("Failed to fetch machine info:", e);
  } finally { machineBusy = false; }
}
// the local model is picked in Settings > Fournisseurs d'IA, in the whisper.cpp form
$("side-machine-switch-model").addEventListener("click", () => {
  openSetup("", "fournisseurs");
  loadProvider();
  aiProviders.pickLocalModel(machineLighter);
});
function showSetupSection(name) {
  // the former "Mode focus" section is now the Focus app's settings
  // so are the meeting templates and the folder of the code tools
  const part = { focus: "focus", syntheses: "reunion", harnais: "code" }[name], at = $("app-" + name);
  if (part) { window.AppSettings.pick(part); name = "apps"; }
  const secs = [...document.querySelectorAll(".set-sec")];
  if (!secs.some((s) => s.dataset.sec === name)) name = "general";
  for (const s of secs) s.hidden = s.dataset.sec !== name;
  for (const b of document.querySelectorAll("#set-nav button")) b.classList.toggle("on", b.dataset.sec === (name === "pc" ? "studios" : name));
  localStorage.setItem("nemos.setupSection", name);
  document.querySelector(".set-body").scrollTop = 0;
  window.docsLink("docs-setup", name);
  if (name === "skills" && window.refreshCasquettes) window.refreshCasquettes();
  if (name === "studios" && window.Studios) window.Studios.load();
  if (name === "pc" && window.loadComputerControl) window.loadComputerControl();
  if (name === "apps" && window.AppSettings) window.AppSettings.show();
  if (part && at) at.scrollIntoView();
}
$("set-nav").addEventListener("click", (e) => {
  const b = e.target.closest("[data-sec]");
  if (!b) return;
  showSetupSection(b.dataset.sec);
  // the two AI sections change each other (a model added here, a key added there): redraw the one opened
  if (b.dataset.sec === "fournisseurs" && aiProviders) aiProviders.refresh();
  if (b.dataset.sec === "ia" && aiSettings) aiSettings.refresh();
});
function openSetup(_msg = "", section = "") {
  $("settings-msg").textContent = "";
  $("setup").hidden = false;
  // every section: the menu leads from one to the other, whatever the one it was opened on
  refreshKeyState(); loadProvider(); loadStartup(); loadUpdateSettings(); loadNotesFolder(); loadNotesMarkdown();
  if (window.loadConnectors) window.loadConnectors();
  if (window.loadNotify) window.loadNotify();   // phone notifications (#524): the ntfy state may have changed
  showSetupSection(section || localStorage.getItem("nemos.setupSection") || "general");
  refreshVoices();
  loadSettings();
}
window.openSetup = openSetup;
async function refreshKeyState() {
  try {
    const s = await (await fetch("/api/status")).json();
    return s.ready !== undefined ? s.ready : s.hasKey;
  } catch (_) { return true; }
}

async function loadSettings() {
  try {
    const s = await (await fetch("/api/settings")).json();
    $("profile-input").value = s.profile || "";
    $("prefs-input").value = s.preferences || "";
    $("profile-source").value = s.profileSource || "text";
    $("profile-file").value = s.profileFile || "";
    $("profile-url").value = s.profileUrl || "";
    showProfileSource();
    if (window.reloadMemories) window.reloadMemories();
    if (window.loadLearning) window.loadLearning(s);
    if ($("mood-check")) $("mood-check").checked = s.sphereMood === true;
  } catch (_) {}
}
if ($("mood-check")) $("mood-check").addEventListener("change", async (e) => {
  try {
    const r = await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ sphereMood: e.target.checked }) });
    if (!r.ok) throw new Error();
    if (!e.target.checked) sphere.setMood("");
  } catch (_) { e.target.checked = !e.target.checked; }
});

// External profile source: file path or web address, tested through the server (it only returns a short preview)
const profileSourceFields = () => ({ profileSource: $("profile-source").value, profileFile: $("profile-file").value, profileUrl: $("profile-url").value });
function showProfileSource() {
  const v = $("profile-source").value;
  $("profile-file").hidden = v !== "file";
  $("profile-url").hidden = v !== "url";
  $("profile-test-row").hidden = v === "text";
  if (v === "text") { $("profile-preview").hidden = true; $("profile-status").textContent = ""; }
}
$("profile-source").addEventListener("change", showProfileSource);
$("profile-test").addEventListener("click", async () => {
  const T = window.tr || ((x) => x);
  const status = $("profile-status"), box = $("profile-preview");
  status.textContent = "Lecture…";
  box.hidden = true;
  try {
    await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(profileSourceFields()) });
    const r = await (await fetch("/api/profile-source/test", { method: "POST" })).json();
    const parts = [];
    if (r.ok) {
      const at = new Date(r.readAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
      parts.push(T("✓ Lu à") + " " + at + " · " + r.size + " " + T("caractères") + (r.truncated ? " " + T("(tronqué)") : ""));
      if (r.stale) parts.push(T(r.error), T("Dernière version gardée."));
      box.textContent = r.preview;
      box.hidden = false;
    } else parts.push(T(r.error || "Lecture impossible."));
    status.textContent = parts.join(" · ");
  } catch (_) {
    status.textContent = "Lecture impossible.";
  }
});

// Saved as you type (#554), a moment after the last key and when leaving the field
let settingsTimer = 0;
async function saveProfile() {
  clearTimeout(settingsTimer); settingsTimer = 0;
  try {
    await fetch("/api/settings", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ profile: $("profile-input").value, preferences: $("prefs-input").value, ...profileSourceFields() }),
      keepalive: true,
    });
    $("settings-msg").textContent = "✓ Enregistré";
    setTimeout(() => { $("settings-msg").textContent = ""; }, 2500);
  } catch (_) {
    $("settings-msg").textContent = "Impossible d'enregistrer.";
  }
}
for (const id of ["profile-input", "prefs-input", "profile-file", "profile-url", "profile-source"]) {
  $(id).addEventListener("input", () => { clearTimeout(settingsTimer); settingsTimer = setTimeout(saveProfile, 1000); });
  $(id).addEventListener("change", saveProfile);
}
window.addEventListener("pagehide", () => { if (settingsTimer) saveProfile(); });

// The gear toggles a side panel docked in the main layout; "Paramètres" there opens the full settings as the gear used to.
function openSettings() { openSetup(); }
function setSidePanel(open, { focus = false } = {}) {
  $("side-panel").hidden = !open;
  $("settings-btn").setAttribute("aria-expanded", String(open));
  $("settings-btn").hidden = open; // the panel has its own close button and "Paramètres" (Penpot: Dialogue / Mon ordinateur)
  if (open && focus) $("side-settings").focus();
}
$("settings-btn").addEventListener("click", () => setSidePanel(!sideOpen(), { focus: true }));
$("side-close").addEventListener("click", () => { setSidePanel(false); $("settings-btn").focus(); });
$("side-settings").addEventListener("click", openSettings);
// a window too low for the whole panel: "Dictionnaire" and "Paramètres" share a line
(() => {
  const panel = $("side-panel"), top = panel.querySelector(".side-body");
  const fit = () => {
    panel.classList.remove("tight");
    panel.classList.toggle("tight", top.scrollHeight > top.clientHeight + 1);
  };
  const seen = new ResizeObserver(fit);
  seen.observe(panel);
  for (const card of panel.querySelectorAll(".side-card")) seen.observe(card);
})();
// Esc only when focus is inside, so it doesn't fight the other Escape handlers (drawers, modals)
$("side-panel").addEventListener("keydown", (e) => { if (e.key === "Escape") { setSidePanel(false); $("settings-btn").focus(); } });

// Settings > Usage des modèles (one ordered list per use, as in the first-launch guide) and Fournisseurs d'IA
// (one card per account), both drawn by chain-ui.js (#625).
let aiSettings = null, aiProviders = null;
function loadProvider() {
  const composer = () => { if (!$("composer-panel").hidden) loadComposerPrefs(); };
  if (!aiSettings) aiSettings = ChainUi.mount($("set-ai"), { view: "models", onChange: composer });
  else aiSettings.refresh();
  if (!aiProviders) aiProviders = ChainUi.mount($("set-providers"), { view: "providers", onChange: composer });
  else aiProviders.refresh();
  if (window.loadLocalModels) window.loadLocalModels(() => { aiSettings.refresh(); aiProviders.refresh(); });
}

// Donation link (issue #69): the ONE place to paste the Stripe Payment Link ("customer chooses price"). Empty = link hidden. See docs/funding.md.
const DONATION_URL = "https://buy.stripe.com/dRmcMX1PEcXmc0raIH9k406";

async function loadStartup() {
  if (DONATION_URL) { $("donate-link").href = DONATION_URL; $("donate-row").hidden = false; }
  try {
    const s = await (await fetch("/api/startup")).json();
    $("startup-row").hidden = !s.available;
    $("startup-na").hidden = !!s.available;
    const st = await (await fetch("/api/status")).json();
    $("about-version").textContent = "Nemos " + (st.version || "") + " · assistant vocal gratuit, tes données restent sur ton PC.";
    $("startup-check").checked = !!s.enabled;
  } catch (_) {}
}
// where the meeting notes are saved (issue #7)
function showNotesFolder(f, text, warn) {
  $("notes-dir").value = f.dir || "";
  $("notes-dir").dataset.current = f.dir || "";
  $("notes-dir-reset").hidden = !!f.isDefault;
  const msg = $("notes-dir-msg");
  msg.className = warn || f.missing ? "warn" : "ok-msg";
  msg.textContent = text || (f.missing ? "Le dossier choisi est introuvable (" + f.custom + ") : tes notes vont dans le dossier par défaut en attendant." : "");
}
async function loadNotesFolder() {
  try { showNotesFolder(await (await fetch("/api/notes-folder")).json()); } catch (_) {}
}
async function saveNotesFolder(dir) {
  const msg = $("notes-dir-msg");
  try {
    const r = await (await fetch("/api/notes-folder", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ dir, move: $("notes-dir-move").checked }) })).json();
    if (r.error) { msg.className = "warn"; msg.textContent = r.error; return; }
    showNotesFolder(r, r.moved || r.skipped ? "✓ Dossier enregistré · " + r.moved + " note(s) déplacée(s)" + (r.skipped ? ", " + r.skipped + " laissée(s) à l'ancien endroit" : "") : "✓ Dossier enregistré.");
    if (window.showHome && !$("notes").hidden && $("note-view").hidden) window.showHome();   // the notes list may have moved
  } catch (_) { msg.className = "warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; }
}
$("notes-dir-save").addEventListener("click", () => {
  const dir = $("notes-dir").value.trim();
  if (!dir) return saveNotesFolder("");
  if (dir === $("notes-dir").dataset.current) { $("notes-dir-msg").className = "ok-msg"; $("notes-dir-msg").textContent = "C'est déjà le dossier utilisé."; return; }
  saveNotesFolder(dir);
});
$("notes-dir-reset").addEventListener("click", () => saveNotesFolder(""));
// Settings > General > Disk space (#409): what Nemos keeps on the computer, per category
const DISK_LABELS = {
  app: "L'application", whisper: "Transcription locale (modèle Whisper)", notes: "Tes notes de réunion",
  browser: "Profil du navigateur de la fenêtre Nemos", data: "Réglages, historique et journaux", installers: "Anciens installeurs de mise à jour",
};
function fmtBytes(n) {
  const [v, unit] = n >= 1e9 ? [n / 1e9, "gigabyte"] : n >= 1e6 ? [n / 1e6, "megabyte"] : [Math.max(n, 0) / 1e3, "kilobyte"];
  try { return new Intl.NumberFormat(document.documentElement.lang || "fr", { style: "unit", unit, maximumFractionDigits: v < 10 ? 1 : 0 }).format(v); } catch (_) { return Math.round(v) + " " + unit; }
}
function showDiskUsage(r) {
  const table = $("disk-usage-table");
  table.replaceChildren();
  const row = (label, bytes, title, cls) => {
    const line = table.insertRow();
    if (cls) line.className = cls;
    const a = line.insertCell(); a.textContent = label; if (title) a.title = title;
    const b = line.insertCell(); b.textContent = fmtBytes(bytes); b.dataset.noi18n = "";
  };
  for (const x of r.rows || []) row(DISK_LABELS[x.id] || x.id, x.bytes, x.dir, "");
  row("Total", r.total || 0, "", "total");
  table.hidden = false;
  $("disk-clean-btn").hidden = !(r.rows || []).some((x) => x.id === "installers");
}
$("disk-usage-btn").addEventListener("click", async () => {
  const msg = $("disk-usage-msg");
  msg.className = "ok-msg"; msg.textContent = "Calcul en cours…";
  try { showDiskUsage(await (await fetch("/api/disk-usage", { signal: AbortSignal.timeout(60000) })).json()); msg.textContent = ""; }
  catch (_) { msg.className = "warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; }
});
$("disk-clean-btn").addEventListener("click", async () => {
  const msg = $("disk-usage-msg");
  try {
    const r = await (await fetch("/api/disk-usage/clean", { method: "POST", signal: AbortSignal.timeout(60000) })).json();
    showDiskUsage(r);
    msg.className = "ok-msg"; msg.textContent = "✓ Anciens installeurs supprimés.";
  } catch (_) { msg.className = "warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; }
});
$("notes-dir-open").addEventListener("click", () => { fetch("/api/notes-folder/open", { method: "POST" }).catch(() => {}); });
$("notes-dir-pick").addEventListener("click", async () => {
  const msg = $("notes-dir-msg");
  msg.className = "ok-msg"; msg.textContent = "Choisis le dossier dans la fenêtre qui vient de s'ouvrir…";
  try {
    const r = await (await fetch("/api/notes-folder/pick", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ title: tr("Où Nemos doit-il enregistrer tes notes ?") }) })).json();
    if (r.unsupported) { msg.textContent = "Tape le chemin complet du dossier, puis clique sur « Utiliser ce dossier »."; $("notes-dir").focus(); return; }
    msg.textContent = "";
    if (r.dir) { $("notes-dir").value = r.dir; saveNotesFolder(r.dir); }
  } catch (_) { msg.className = "warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; }
});
// a Markdown copy of each note in a folder of the user's (Obsidian, Logseq, a synced folder)
function showNotesMarkdown(r, text, warn) {
  $("md-dir-on").checked = !!r.dir;
  $("md-dir-row").hidden = !r.dir;
  $("md-dir").value = r.dir || "";
  const msg = $("md-dir-msg");
  msg.className = warn || r.missing ? "warn" : "ok-msg";
  msg.textContent = text || (r.missing ? "Le dossier choisi est introuvable (" + r.dir + ") : Nemos écrira les fichiers Markdown quand il sera de retour." : "");
}
async function loadNotesMarkdown() {
  try { showNotesMarkdown(await (await fetch("/api/notes-markdown")).json()); } catch (_) {}
}
async function saveNotesMarkdown(dir) {
  const msg = $("md-dir-msg");
  try {
    const r = await (await fetch("/api/notes-markdown", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ dir }) })).json();
    if (r.error) { msg.className = "warn"; msg.textContent = r.error; return; }
    showNotesMarkdown(r, dir ? "✓ Tes notes seront aussi écrites dans ce dossier." : "Les fichiers Markdown ne sont plus écrits. Ceux déjà écrits restent dans leur dossier.");
  } catch (_) { msg.className = "warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; }
}
$("md-dir-on").addEventListener("change", () => {
  if ($("md-dir-on").checked) { $("md-dir-row").hidden = false; $("md-dir").focus(); return; }
  $("md-dir-row").hidden = true;
  saveNotesMarkdown("");
});
$("md-dir-save").addEventListener("click", () => {
  const dir = $("md-dir").value.trim();
  if (!dir) { $("md-dir-msg").className = "warn"; $("md-dir-msg").textContent = "Choisis d'abord un dossier."; return; }
  saveNotesMarkdown(dir);
});
$("md-dir-pick").addEventListener("click", async () => {
  const msg = $("md-dir-msg");
  msg.className = "ok-msg"; msg.textContent = "Choisis le dossier dans la fenêtre qui vient de s'ouvrir…";
  try {
    const r = await (await fetch("/api/notes-folder/pick", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ title: tr("Où Nemos doit-il écrire tes notes en Markdown ?"), start: $("md-dir").value.trim() }) })).json();
    if (r.unsupported) { msg.textContent = "Tape le chemin complet du dossier, puis clique sur « Utiliser ce dossier »."; $("md-dir").focus(); return; }
    msg.textContent = "";
    if (r.dir) { $("md-dir").value = r.dir; saveNotesMarkdown(r.dir); }
  } catch (_) { msg.className = "warn"; msg.textContent = "Impossible de joindre le moteur de Nemos."; }
});
// language: kept by the engine (for answers and notes) and in this browser (for the interface)
async function loadLanguage() {
  try {
    const s = await (await fetch("/api/settings")).json();
    const l = Object.prototype.hasOwnProperty.call(LANGS, s.language) ? s.language : "fr";
    $("set-language").value = l;
    if (l !== LANG) { localStorage.setItem("nemos.lang", l); location.reload(); }
  } catch (_) { $("set-language").value = LANG; }
}
$("set-language").addEventListener("change", async (e) => {
  const l = Object.prototype.hasOwnProperty.call(LANGS, e.target.value) ? e.target.value : "fr";
  try {
    await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ language: l }) });
    localStorage.setItem("nemos.lang", l);
    localStorage.removeItem("nemos.voice");
    location.reload();
  } catch (_) { e.target.value = LANG; }
});
loadLanguage();
$("startup-check").addEventListener("change", async (e) => {
  try {
    const s = await (await fetch("/api/startup", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ enabled: e.target.checked }) })).json();
    e.target.checked = !!s.enabled;
  } catch (_) {}
});
$("setup-close").addEventListener("click", () => { $("setup").hidden = true; });
$("setup-x").addEventListener("click", () => { $("setup").hidden = true; });

let agendaData = { configured: false, events: [], error: "", loaded: false };
const dismissedMeetings = new Set(JSON.parse(localStorage.getItem("nemos.rdvIgnores") || "[]"));
const tFmt = (iso) => new Date(iso).toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });

async function loadAgenda(force = false) {
  try {
    agendaData = { events: [], ...(await (await fetch("/api/agenda" + (force ? "?refresh=1" : ""), { signal: AbortSignal.timeout(20000) })).json()), loaded: true };
  } catch (_) {}
  refreshAgendaState();
  if (window.refreshUpcoming) window.refreshUpcoming();
  if (window.renderNotePeople) window.renderNotePeople();
  checkMeetingStart();
}

function agendaDay(iso) {
  const d = new Date(iso), today = new Date();
  const k = (x) => x.toDateString();
  const tomorrow = new Date(today); tomorrow.setDate(today.getDate() + 1);
  if (k(d) === k(today)) return "Aujourd'hui";
  if (k(d) === k(tomorrow)) return "Demain";
  const s = d.toLocaleDateString(LOCALE, { weekday: "long", day: "numeric", month: "long" });
  return s.charAt(0).toUpperCase() + s.slice(1);
}

let bannerEvent = null;
function checkMeetingStart() {
  const now = Date.now();
  const e = agendaData.events.find((x) => !x.allDay && !dismissedMeetings.has(x.id) &&
    now >= Date.parse(x.start) - 60000 && now <= Date.parse(x.start) + 10 * 60000);
  bannerEvent = e || null;
  $("meeting-banner").hidden = !e;
  if (e) $("meeting-banner-text").textContent = `Ton rendez-vous « ${e.title} » commence à ${tFmt(e.start)}.`;
}
$("meeting-dismiss").addEventListener("click", () => {
  if (!bannerEvent) return;
  dismissedMeetings.add(bannerEvent.id);
  localStorage.setItem("nemos.rdvIgnores", JSON.stringify([...dismissedMeetings].slice(-100)));
  checkMeetingStart();
});

// Settings > Agenda: the list and the add form live in agenda-ui.js.
function refreshAgendaState() {
  if (window.renderAgendaSettings) window.renderAgendaSettings(agendaData);
}

loadAgenda();
setInterval(() => loadAgenda(), 60000);


$("voice-select").addEventListener("change", (e) => {
  localStorage.setItem("nemos.voice", e.target.value);
  voice = pickVoice();
});
$("wake-toggle").checked = localStorage.getItem("nemos.wake") === "1";
$("wake-toggle").addEventListener("change", (e) => {
  localStorage.setItem("nemos.wake", e.target.checked ? "1" : "0");
  if (e.target.checked) { if (!busy && !listenMode) idle(); }
  else { if (rec && rec._wake) stopRecognition(); setWakeBadge(false); if (!busy && !listenMode) idle(); }
});
// the voice chosen in this menu is a system voice: tried as such, whatever heads the "Pour te parler" list
$("voice-test").addEventListener("click", () => speakSystem((window.tr || String)("Salut ! C'est Nemos. Je suis là si tu as besoin de moi."), true));
$("mute-btn").addEventListener("click", () => setSpeakOn(!speakOn));
$("speak-toggle").addEventListener("change", (e) => setSpeakOn(e.target.checked));
setSpeakOn(speakOn);
// The "?" button opens the hotkey help as a popover, with the shortcuts as set in Settings > Voix.
const closeHelp = () => { helpEl.classList.remove("open"); $("help-btn").setAttribute("aria-expanded", "false"); };
$("help-btn").addEventListener("click", (e) => { e.stopPropagation(); const open = helpEl.classList.toggle("open"); $("help-btn").setAttribute("aria-expanded", String(open)); if (open) renderHelpKeys(); });
document.addEventListener("click", (e) => { if (!helpEl.contains(e.target)) closeHelp(); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape") closeHelp(); });
loadCurrentSession();
connectHotkeys();
refreshSttEngine();
document.addEventListener("visibilitychange", () => { if (!document.hidden) refreshSttEngine(); });
// a fresh install gets the guided first launch (welcome.js) instead of the bare settings;
// once the guide is done (or tried without a key, #585), the AI settings no longer open by themselves
refreshKeyState().then((has) => {
  if (!has && localStorage.getItem("nemos.welcome") === "done" && localStorage.getItem("nemos.tried") !== "1") openSetup("", "ia");
});
if (!SR) unsupported(); else idle();

window.fmtMinutes = (m) => (m < 60 ? m + " min" : Math.floor(m / 60) + " h" + (m % 60 ? " " + String(m % 60).padStart(2, "0") : ""));
let focusDurations = [25, 45, 60, 90], focusDefault = 45;
function renderFocusChips() {
  const box = $("set-focus-chips");
  box.innerHTML = "";
  for (const m of focusDurations) {
    const chip = document.createElement("span");
    chip.className = "dur-chip" + (m === focusDefault ? " on" : "");
    const pick = document.createElement("button");
    pick.type = "button"; pick.className = "dur-pick";
    pick.textContent = (m === focusDefault ? "★ " : "") + window.fmtMinutes(m);
    pick.title = m === focusDefault ? "Durée par défaut" : "En faire la durée par défaut";
    pick.addEventListener("click", () => { focusDefault = m; renderFocusChips(); saveFocusSettings(); });
    const x = document.createElement("button");
    x.type = "button"; x.className = "dur-x"; x.textContent = "×"; x.title = "Retirer"; x.setAttribute("aria-label", "Retirer " + window.fmtMinutes(m));
    x.addEventListener("click", () => {
      if (focusDurations.length === 1) { $("set-focus-msg").className = "warn"; $("set-focus-msg").textContent = "Garde au moins une durée."; return; }
      focusDurations = focusDurations.filter((v) => v !== m);
      if (focusDefault === m) focusDefault = focusDurations[0];
      renderFocusChips();
      saveFocusSettings();
    });
    chip.append(pick, x);
    box.append(chip);
  }
}
function addFocusDuration() {
  const m = Math.round(Number($("set-focus-add").value));
  if (!(m >= 5 && m <= 240)) { $("set-focus-msg").className = "warn"; $("set-focus-msg").textContent = "Choisis une durée entre 5 et 240 minutes."; return; }
  if (!focusDurations.includes(m)) focusDurations = [...focusDurations, m].sort((a, b) => a - b).slice(0, 8);
  $("set-focus-add").value = "";
  renderFocusChips();
  saveFocusSettings();
}
$("set-focus-add-btn").addEventListener("click", addFocusDuration);
$("set-focus-add").addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); addFocusDuration(); } });
async function loadFocusSettings() {
  try {
    const d = await (await fetch("/api/focus")).json();
    focusDurations = d.durations || [25, 45, 60, 90];
    focusDefault = d.defaultMinutes || focusDurations[0];
    if (!focusDurations.includes(focusDefault)) focusDurations = [...focusDurations, focusDefault].sort((a, b) => a - b);
    renderFocusChips();
    $("set-focus-distract").value = d.distractions || "";
  } catch (_) {}
}
async function saveFocusSettings() {
  const r = await fetch("/api/focus/settings", {
    method: "PUT", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ defaultMinutes: focusDefault, durations: focusDurations, distractions: $("set-focus-distract").value }),
  }).then((x) => x.json()).catch(() => ({ error: "Impossible de joindre le moteur de Nemos." }));
  $("set-focus-msg").className = r.error ? "warn" : "ok-msg";
  $("set-focus-msg").textContent = r.error || "✓ Enregistré";
  if (!r.error) setTimeout(() => { $("set-focus-msg").textContent = ""; }, 2500);
  if (!r.error && window.reloadFocusDefaults) window.reloadFocusDefaults();
}
$("set-focus-distract").addEventListener("change", saveFocusSettings);
loadFocusSettings();

// ---- a new version of Nemos is out (issue #20) ----
// The server asks GitHub (at startup, then every 12 hours) and caches the answer; the page only reads it.
let updateInfo = null;
// GitHub's notes as plain text, for this card and for the bubble shown once after the update (tips.js, #118).
function cleanNotes(md) {
  // GitHub's generated notes: keep only the user-facing PR titles
  return String(md || "").replace(/\r/g, "").split("\n")
    .filter((l) => !/^\s*(#+\s*What's Changed|\*\*Full Changelog\*\*|#+\s*New Contributors)/i.test(l))
    .filter((l) => !/^\s*[-*+]\s+(chore: release|Release \d+\.\d+\.\d+)/i.test(l))
    .map((l) => l.replace(/ by @[\w-]+ in https:\/\/\S+$/, "").replace(/^(\s*[-*+]\s+)\w+(\([^)]*\))?!?:\s*/, "$1"))
    .join("\n")
    .replace(/^\s{0,3}#{1,6}\s*(.*?)\s*#*\s*$/gm, "$1")   // headings -> plain line
    .replace(/^(\s*)[-*+]\s+/gm, "$1• ")                      // bullets
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")             // links -> their text
    .replace(/(\*\*|__|`)/g, "")
    .replace(/\n{3,}/g, "\n\n").trim();
}
// The Settings > Updates button follows availability only; the discreet "Mises à jour" chip (issue #65)
// also honours "Skip this version" and the on/off check. Clicking it opens the card as a popover.
function showUpdateCard(u) {
  updateInfo = u;
  const card = $("update-card");
  const avail = !!(u && u.available && u.latest);
  $("update-install").hidden = !avail;
  $("update-notes-settings-toggle").hidden = true;
  $("update-notes-settings").hidden = true;
  $("update-msg-settings").textContent = "";
  const hide = !avail || !u.enabled || u.skipped;
  if (hide) setUpdatePopover(false);
  $("update-chip").hidden = hide;
  if (!avail) return;
  $("update-version").textContent = u.latest.version;
  const notes = cleanNotes(u.latest.notes);
  $("update-notes").textContent = notes;
  $("update-notes").hidden = true;
  $("update-notes-toggle").hidden = !notes;
  $("update-notes-toggle").textContent = "Voir les nouveautés";
  $("update-notes-settings").textContent = notes;
  $("update-notes-settings-toggle").hidden = !notes;
  $("update-notes-settings-toggle").textContent = "Voir les nouveautés";
  $("update-howto").hidden = !!(u.oneClick || u.blocker) || !(u.platform === "darwin" || u.platform === "linux");
  const buttonText = u.oneClick ? "Mettre à jour" : "Ouvrir la page de téléchargement";
  $("update-go").textContent = buttonText;
  $("update-install").textContent = buttonText;
  $("update-go").disabled = false;
  $("update-install").disabled = false;
  // why a Mac cannot replace itself (#651)
  $("update-msg").textContent = u.blocker || "";
  $("update-msg-settings").textContent = u.blocker || "";
}
// The chip sits before the gear; when the window leaves no room for its label it shrinks to its dot (the label stays for screen readers).
function placeUpdateChip() {
  const bar = document.querySelector(".topbar"), chip = $("update-chip");
  const cs = getComputedStyle(bar), actions = bar.querySelector(".top-actions");
  bar.classList.remove("chip-dot", "tabs-tight", "tabs-icons");
  if (!chip.hidden) bar.classList.add("chip-dot");   // the tabs are measured with the chip at its smallest
  // The tabs tighten, then keep only their icons, before they slide under the gear: the docked panels take their share of the
  // window, so its width alone does not tell (first column: 58 px, see style.css).
  const crowded = () => bar.querySelector(".brand").offsetWidth + actions.offsetWidth + 58 + 2 * parseFloat(cs.columnGap) + parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight) > bar.clientWidth;
  for (const c of ["tabs-tight", "tabs-icons"]) if (crowded()) bar.classList.add(c);
  bar.classList.remove("chip-dot");
  if (chip.hidden) return;
  const col = (bar.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) - 2 * parseFloat(cs.columnGap) - bar.querySelector(".brand").offsetWidth) / 2;
  if (bar.querySelector(".top-actions").offsetWidth > col) bar.classList.add("chip-dot");
}
new ResizeObserver(placeUpdateChip).observe(document.querySelector(".topbar"));
new ResizeObserver(placeUpdateChip).observe(document.querySelector(".topbar .brand"));
new MutationObserver(placeUpdateChip).observe($("update-chip"), { attributes: true, attributeFilter: ["hidden"] });
new MutationObserver(placeUpdateChip).observe($("settings-btn"), { attributes: true, attributeFilter: ["hidden"] });
function setUpdatePopover(open) {
  if (open) {
    // the card opens under the chip, on its side of the window
    const r = $("update-chip").getBoundingClientRect(), card = $("update-card").style;
    card.top = Math.round(r.bottom + 8) + "px";
    if (r.left + r.width / 2 < innerWidth / 2) { card.left = Math.max(16, Math.round(r.left)) + "px"; card.right = "auto"; }
    else { card.right = Math.max(16, Math.round(innerWidth - r.right)) + "px"; card.left = "auto"; }
  }
  $("update-card").hidden = !open;
  $("update-chip").setAttribute("aria-expanded", String(open));
}
$("update-chip").addEventListener("click", () => setUpdatePopover($("update-card").hidden));
document.addEventListener("click", (e) => {
  if (!$("update-card").hidden && !e.target.closest("#update-card, #update-chip")) setUpdatePopover(false);
});
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !$("update-card").hidden) { setUpdatePopover(false); $("update-chip").focus(); } });
async function refreshUpdate(force) {
  try { const u = await (await fetch("/api/update" + (force ? "?refresh=1" : ""))).json(); showUpdateCard(u); return u; }
  catch (_) { return null; }
}
$("update-notes-toggle").addEventListener("click", () => {
  const open = $("update-notes").hidden;
  $("update-notes").hidden = !open;
  $("update-notes-toggle").textContent = open ? "Masquer les nouveautés" : "Voir les nouveautés";
});
$("update-notes-settings-toggle").addEventListener("click", () => {
  const open = $("update-notes-settings").hidden;
  $("update-notes-settings").hidden = !open;
  $("update-notes-settings-toggle").textContent = open ? "Masquer les nouveautés" : "Voir les nouveautés";
});
$("update-close").addEventListener("click", () => setUpdatePopover(false));
$("update-skip").addEventListener("click", async () => {
  setUpdatePopover(false);
  $("update-chip").hidden = true;
  if (!updateInfo || !updateInfo.latest) return;
  try { await fetch("/api/update/skip", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ version: updateInfo.latest.version }) }); } catch (_) {}
});
async function performUpdate() {
  const u = updateInfo;
  if (!u || !u.latest) return;
  if (!u.oneClick) { window.open(u.latest.url, "_blank", "noopener"); return; }
  $("update-go").disabled = true;
  $("update-install").disabled = true;
  const msg = "Téléchargement de la mise à jour…";
  $("update-msg").textContent = msg;
  $("update-msg-settings").textContent = msg;
  const r = await fetch("/api/update/install", { method: "POST" }).then((x) => x.json()).catch(() => ({ error: "Impossible de joindre le moteur de Nemos." }));
  if (r.error) {
    $("update-msg").textContent = r.error;
    $("update-msg-settings").textContent = r.error;
    $("update-go").disabled = false;
    $("update-install").disabled = false;
    const newText = "Ouvrir la page de téléchargement";
    $("update-go").textContent = newText;
    $("update-install").textContent = newText;
    u.oneClick = false;   // next click: the release page
    return;
  }
  const msg2 = u.platform === "darwin" ? "Mise à jour installée : Nemos redémarre." : "L'installation s'ouvre : suis ses étapes, Nemos redémarre tout seul.";
  $("update-msg").textContent = msg2;
  $("update-msg-settings").textContent = msg2;
}
$("update-go").addEventListener("click", performUpdate);
$("update-install").addEventListener("click", performUpdate);
// Settings > General > Updates
const UPDATE_ERRORS = { offline: "Pas de connexion à GitHub.", timeout: "GitHub n'a pas répondu à temps.", http: "GitHub a répondu par une erreur.", "invalid response": "La réponse de GitHub est inattendue." };
function updateErrorText(code) {   // "HTTP 403", "offline: ENOTFOUND", "timeout"… -> a sentence, with the technical reason after it
  if (!code) return "";
  const k = /^HTTP /.test(code) ? "http" : code.split(":")[0];
  return tr(UPDATE_ERRORS[k] || "Impossible de vérifier pour l'instant.") + " (" + code + ")";
}
// installed version + last successful check (diagnosis of issue #84)
function showUpdateInfo(u) {
  const when = u.checkedAt ? new Date(u.checkedAt).toLocaleString(document.documentElement.lang || undefined) : tr("jamais");
  $("update-info").textContent = tr("Version installée :") + " " + u.current + " · " + tr("dernière vérification réussie :") + " " + when;
  $("update-error").textContent = updateErrorText(u.error);
}
async function loadUpdateSettings() {
  try {
    const u = await (await fetch("/api/update")).json();
    $("update-check").checked = !!u.enabled;
    $("update-state").textContent = u.available ? "Une nouvelle version est disponible." : u.checkedAt ? "✓ Nemos est à jour." : "";
    $("update-install").hidden = !u.available || !u.latest;
    showUpdateInfo(u);
  } catch (_) {}
}
$("update-check").addEventListener("change", async (e) => {
  try {
    const u = await (await fetch("/api/update/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ enabled: e.target.checked }) })).json();
    e.target.checked = !!u.enabled;
    showUpdateCard(u);
  } catch (_) {}
});
$("update-now").addEventListener("click", async () => {
  $("update-state").textContent = "Vérification…";
  $("update-error").textContent = "";
  const u = await refreshUpdate(true);
  if (!u) {
    $("update-state").textContent = "Impossible de vérifier pour l'instant (pas de connexion ?).";
    $("update-install").hidden = true;
    return;
  }
  // the engine says whether this very check worked: no guessing from dates
  if (u.error) {
    $("update-state").textContent = "Impossible de vérifier pour l'instant (pas de connexion ?).";
    $("update-install").hidden = true;
  } else {
    $("update-state").textContent = u.available ? "Une nouvelle version est disponible." : "✓ Nemos est à jour.";
    $("update-install").hidden = !u.available || !u.latest;
  }
  showUpdateInfo(u);
});
refreshUpdate(false);
// the server re-checks GitHub hourly (6 h cache); the page only reads its answer, so the chip appears without a reload
setInterval(() => refreshUpdate(false), 30 * 60 * 1000);
document.addEventListener("visibilitychange", () => { if (!document.hidden) refreshUpdate(false); });

// After an update the browser window may keep the old page: reload when the server reports a different version than at load.
let loadedVersion = null;
async function checkServerVersion() {
  try {
    const u = await (await fetch("/api/update")).json();
    if (!u || !u.current) return;
    if (loadedVersion === null) loadedVersion = u.current;
    else if (u.current !== loadedVersion) location.reload();
  } catch (_) { /* server restarting: try again later */ }
}
checkServerVersion();
setInterval(checkServerVersion, 30 * 1000);
document.addEventListener("visibilitychange", () => { if (!document.hidden) checkServerVersion(); });
