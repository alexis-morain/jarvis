// The Assistant's window (#251): a small chat about the window captured by Ctrl + click on the sphere (Jarvis.exe,
// installer/Assistant.cs). The capture lives on the server (window-context.js); this page asks questions, shows the
// draft between [[BROUILLON]] tags, copies it, or has it typed in the window through computer control, once confirmed.
(function () {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const H = { "Content-Type": "application/json", "X-Jarvis": "1" };
  const post = (url, body) => fetch(url, { method: "POST", headers: H, body: JSON.stringify(body || {}) }).then((r) => r.json()).catch(() => ({ error: "Jarvis ne répond pas : relance-le depuis le menu Démarrer." }));
  const log = $("asst-log");
  let history = [], session = newSession(), at = 0, busy = false, state = { ready: false }, pendingCard = null;

  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
  function scroll() { log.scrollTop = log.scrollHeight; }
  // one Dialogue history entry per conversation with the Assistant (a new capture or "forget" starts another)
  function newSession() {
    const d = new Date(), p = (n) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}-${Math.random().toString(36).slice(2, 6)}`;
  }
  function say(role, text) {
    const d = el("div", "msg " + role, text);
    if (role === "assistant") d.dataset.noi18n = "";
    log.append(d);
    scroll();
    return d;
  }
  function note(text) { const d = el("div", "msg system", text); log.append(d); scroll(); return d; }

  // identity (#242): the name and avatar of the agent answering in this window
  function identity() {
    const I = window.Identity;
    if (!I) return;
    const it = I.get(agentPicker ? agentPicker.value : "jarvis");
    $("asst-name").textContent = it.name;
    const box = $("asst-avatar");
    box.innerHTML = "";
    box.append(I.avatarEl(it, 34));
  }
  if (window.Identity) window.Identity.onChange(identity);

  function showState(s) {
    state = s || { ready: false };
    $("asst-shot").hidden = !!state.windows;
    if (state.error) {
      $("asst-title").textContent = "";
      $("asst-meta").textContent = T(state.error);
      $("asst-thumb").hidden = true;
      return;
    }
    if (!state.ready) {
      $("asst-title").textContent = "";
      $("asst-meta").textContent = T(state.windows ? "Fais Ctrl + clic sur la petite sphère depuis la fenêtre à me montrer." : "Clique sur « Capturer l'écran », puis affiche la fenêtre à me montrer : la capture se fait 3 secondes plus tard.");
      $("asst-thumb").hidden = true;
      return;
    }
    $("asst-title").textContent = state.title || state.app || T("Fenêtre");
    const bits = [];
    if (state.textChars) bits.push(T("texte complet") + " : " + state.textChars.toLocaleString(window.LOCALE) + " " + T("caractères") + (state.truncated ? " (" + T("coupé") + ")" : ""));
    if (state.frames) bits.push(state.frames + " " + T("écrans en défilant"));
    if (!bits.length) bits.push(T("capture de la partie visible"));
    $("asst-meta").textContent = bits.join(" · ");
    const th = $("asst-thumb");
    if (state.preview) { th.src = state.preview; th.hidden = false; } else th.hidden = true;
  }

  async function refresh() {
    let s;
    try { s = await (await fetch("/api/assistant/state", { headers: { "X-Jarvis": "1" } })).json(); } catch (_) { return; }
    // a new capture starts a new conversation
    if (s.ready && s.at !== at) {
      if (at) { log.innerHTML = ""; history = []; session = newSession(); hideCard(); note(T("Nouvelle fenêtre capturée.")); }
      at = s.at;
    }
    showState(s);
    if (s.question) ask(s.question);
  }

  // ---- the draft: copy it, or type it in the window after a confirmation card ----
  function draftBox(text) {
    const box = el("div", "asst-draft");
    box.append(el("span", "asst-draft-label", T("Brouillon (modifiable)")));
    const ta = el("textarea");
    ta.value = text;
    ta.rows = Math.min(14, Math.max(4, text.split("\n").length + 1));
    const row = el("div", "row");
    const copy = el("button", "btn-ghost", T("Copier"));
    copy.type = "button";
    copy.addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(ta.value); copy.textContent = T("Copié ✓"); setTimeout(() => { copy.textContent = T("Copier"); }, 1600); }
      catch (_) { ta.select(); document.execCommand("copy"); }
    });
    row.append(copy);
    if (state.windows && state.canType) {
      const type = el("button", "btn-primary small", T("Écrire dans la fenêtre"));
      type.type = "button";
      type.addEventListener("click", () => proposeType(ta.value));
      row.append(type);
    }
    box.append(ta, row);
    log.append(box);
    scroll();
  }

  // A refusal that points at Réglages > Contrôle de l'ordinateur gets a button that opens that section (#263).
  function sayError(msg) {
    const d = say("error", T(msg));
    if (!/Contrôle de l'ordinateur/.test(msg) || !window.openSetup) return d;
    const b = el("button", "btn-ghost small", T("Ouvrir les réglages"));
    b.type = "button";
    b.addEventListener("click", () => {
      window.openSetup("", "pc");
      const nav = document.querySelector('#set-nav [data-sec="pc"]');
      if (nav) nav.click();   // actions.js fills the section when its tab is clicked
    });
    d.append(" ", b);
    return d;
  }

  // Every model of the list out of its limits (#304): a link to Réglages > Intelligence artificielle, in Jarvis's main window.
  function sayOutOfLimits(msg) {
    const d = say("error", T(msg));
    const a = el("a", "", T("Ouvrir les réglages de l'IA"));
    a.href = "#";
    a.style.color = "inherit";
    a.addEventListener("click", (e) => {
      e.preventDefault();
      if (window.openSetup) window.openSetup("", "ia");
      else post("/api/assistant/settings");
    });
    d.append(" ", a);
    return d;
  }

  async function proposeType(text) {
    if (!text.trim()) return;
    const card = await post("/api/assistant/type", { text });
    if (card.error || !card.id) return sayError(card.error || "L'action a échoué.");
    pendingCard = card.id;
    $("asst-card-text").textContent = T("Écrire ce brouillon dans la fenêtre") + " « " + (state.title || state.app || "") + " » ?";
    $("asst-card").hidden = false;
    $("asst-confirm").focus();
  }
  function hideCard() { pendingCard = null; $("asst-card").hidden = true; }
  $("asst-confirm").addEventListener("click", async () => {
    const id = pendingCard;
    hideCard();
    if (!id) return;
    const r = await post("/api/actions/confirm", { id, by: "clic" });
    if (r.error) say("error", T(r.error)); else note(T(r.message || "C'est fait."));
  });
  $("asst-cancel").addEventListener("click", () => { const id = pendingCard; hideCard(); if (id) post("/api/actions/cancel", { id }); });

  // ---- model and agent (#311): the model is kept in reglages.json, the agent for this window only;
  // the skills it wears come with it (GET /api/assistant/options?agentId=) ----
  const H_GET = { headers: { "X-Jarvis": "1" } };
  const agentPicker = window.AgentPicker && $("asst-agent") ? window.AgentPicker({
    app: "assistant",
    onChange: () => { identity(); loadOptions(); },
  }) : null;
  if (agentPicker) $("asst-agent").append(agentPicker.el);
  async function loadOptions() {
    let o;
    const q = agentPicker ? "?agentId=" + encodeURIComponent(agentPicker.value) : "";
    try { o = await (await fetch("/api/assistant/options" + q, H_GET)).json(); } catch (_) { return; }
    const ms = $("asst-model");
    ms.innerHTML = "";
    ms.add(new Option(T("Automatique"), ""));
    for (const m of o.models || []) ms.add(new Option(m.label, m.provider + "|" + m.model));
    ms.value = o.model ? o.model.provider + "|" + o.model.model : "";
  }
  $("asst-model").addEventListener("change", async (e) => {
    const [provider, model] = e.target.value ? e.target.value.split("|") : ["", ""];
    const r = await post("/api/assistant/model", { model: provider ? { provider, model } : null });
    if (r.error) say("error", T(r.error));
  });

  // ---- what the answer brings: casquette worn, reads, tools to confirm, reminders and notes ----
  function warnLine(source) {
    const w = el("p", "pc-warn");
    w.append(el("span", "", "⚠ "), el("span", "", "Proposé après la lecture d'un contenu non fiable : vérifie bien avant de confirmer."));
    if (source) { const sp = el("span", "", " (" + source + ")"); sp.dataset.noi18n = ""; w.append(sp); }
    return w;
  }
  function proposalCard(p) {
    const card = el("div", "msg tool-card");
    const status = el("span", "tool-status");
    const actions = el("div", "tool-actions");
    actions.append(status);
    if (p.local) {
      card.append(el("div", "tool-head", T("Jarvis veut agir sur l'ordinateur")));
      if (p.summary) for (const line of String(p.summary).split(/\r?\n/)) card.append(el("div", "pc-summary", line));
    } else {
      card.append(el("div", "tool-head", T("Action proposée : " + (p.name || p.tool))));
      const dl = el("dl");
      for (const [k, v] of Object.entries(p.args || {})) { dl.append(el("dt", "", k)); const dd = el("dd", "", typeof v === "string" ? v : JSON.stringify(v)); dd.dataset.noi18n = ""; dl.append(dd); }
      card.append(dl);
    }
    if (p.untrusted) card.append(warnLine(p.source));
    card.append(actions);
    log.append(card);
    scroll();
    if (p.error) { card.classList.add("failed"); status.textContent = "✗ " + T(p.error); return; }
    if (p.autoResult) { card.classList.add(p.autoResult.error ? "failed" : "done"); status.textContent = (p.autoResult.error ? "✗ " : "✓ ") + T(p.autoResult.error || p.autoResult.message || "C'est fait."); return; }
    const no = el("button", "link-btn", T("Annuler")); no.type = "button";
    const ok = el("button", "pill-btn primary", T("Confirmer")); ok.type = "button";
    actions.append(no, ok);
    const finish = () => { clearTimeout(expiry); ok.remove(); no.remove(); };
    const expiry = setTimeout(() => { if (!ok.isConnected) return; finish(); card.classList.add("cancelled"); status.textContent = T("Proposition expirée : redemande à Jarvis."); }, p.expiresIn || 300000);
    ok.addEventListener("click", async () => {
      ok.disabled = no.disabled = true;
      status.textContent = T("En cours…");
      const r = p.local ? await post("/api/actions/confirm", { id: p.id, by: "clic" }) : await post("/api/tools/run", { tool: p.tool, args: p.args });
      finish();
      card.classList.add(r.error ? "failed" : "done");
      status.textContent = (r.error ? "✗ " : "✓ ") + T(r.error || r.message || "C'est fait.");
      // an MCP tool returns data: the Assistant answers with it right away
      if (p.kind === "mcp" && !r.error) ask(T("Réponds-moi avec le résultat de l'outil."));
    });
    no.addEventListener("click", () => { finish(); if (p.local) post("/api/actions/cancel", { id: p.id }); card.classList.add("cancelled"); status.textContent = T("Annulé."); });
  }
  async function runAction(a) {
    if (a.type === "reminder") {
      const r = await post("/api/schedule", { kind: "rappel", when: { inMinutes: a.minutes }, text: a.text, source: "dialogue" });
      const at = new Date(Date.now() + a.minutes * 60000).toLocaleTimeString(window.LOCALE || "fr-FR", { hour: "2-digit", minute: "2-digit" });
      note(r.error ? T(r.error) : T("Rappel prévu à " + at + " : " + a.text));
    } else if (a.type === "note") {
      const r = await post("/api/quicknote", { text: a.text });
      note(T(r.error ? "Note non enregistrée : " + r.error : "Noté dans « " + r.title + " » : " + a.text));
    }
  }

  // ---- questions ----
  async function ask(text) {
    text = String(text || "").trim();
    if (!text || busy) return;
    busy = true;
    say("user", text);
    history.push({ role: "user", text });
    const wait = note(T("Je regarde ta fenêtre…"));
    const r = await post("/api/assistant/chat", { history, session, agentId: agentPicker ? agentPicker.value : "" });
    wait.remove();
    busy = false;
    if (r.error) { history.pop(); return r.errorCode === "outOfLimits" ? sayOutOfLimits(r.error) : say("error", T(r.error)); }
    if (r.casquette) note(T("Casquette : " + r.casquette.name));
    for (const x of r.reads || []) note(T("Lu : " + x.label));
    const shown = r.text || (r.draft ? "" : "…");
    if (shown) say("assistant", shown);
    if (r.draft) draftBox(r.draft);
    for (const p of r.proposals || []) proposalCard(p);
    for (const a of r.actions || []) runAction(a);
    if (r.otherActions) note(T("Pour un minuteur ou un pomodoro, demande-le dans la fenêtre principale de Jarvis."));
    // The main window owns connector settings, so the button brings it forward.
    if (r.connect && window.ConnectCard) log.append(window.ConnectCard.build(r.connect, async () => {
      const result = await post("/api/assistant/settings", {});
      if (result && result.error) say("error", T(result.error));
    }, () => ask(text)));
    if (r.connect && window.ConnectCard) scroll();
    // clarifying question (#302): the answer is the next question
    if (r.ask && window.AskCard) { log.append(window.AskCard.build(r.ask, (t) => ask(t))); scroll(); }
    history.push({ role: "assistant", text: (r.text || "") + (r.draft ? "\n[[BROUILLON]]\n" + r.draft + "\n[[/BROUILLON]]" : "") });
  }

  const input = $("asst-input");
  $("asst-form").addEventListener("submit", (e) => { e.preventDefault(); const t = input.value; input.value = ""; input.style.height = ""; ask(t); });
  input.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); $("asst-form").requestSubmit(); } });
  input.addEventListener("input", () => { input.style.height = ""; input.style.height = Math.min(140, input.scrollHeight) + "px"; });

  // voice: one sentence with Chrome's recognition, sent as soon as it is final
  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  if (!SR) $("asst-mic").hidden = true;
  let rec = null;
  $("asst-mic").addEventListener("click", () => {
    if (rec) { rec.stop(); return; }
    rec = new SR();
    rec.lang = window.SPEECH_LOCALE || "fr-FR";
    rec.interimResults = true;
    $("asst-mic").classList.add("on");
    rec.onresult = (e) => {
      let t = "";
      for (let i = 0; i < e.results.length; i++) t += e.results[i][0].transcript;
      input.value = t;
      if (e.results[e.results.length - 1].isFinal) { input.value = ""; ask(t); }
    };
    rec.onend = rec.onerror = () => { rec = null; $("asst-mic").classList.remove("on"); };
    rec.start();
  });

  // macOS and Linux: the whole screen, 3 seconds after the click (time to bring the window to show in front)
  $("asst-shot").addEventListener("click", async () => {
    const b = $("asst-shot");
    b.disabled = true;
    for (let n = 3; n > 0; n--) { $("asst-meta").textContent = T("Capture dans") + " " + n + " s…"; await new Promise((ok) => setTimeout(ok, 1000)); }
    const s = await post("/api/assistant/capture");
    b.disabled = false;
    if (s.error) return showState({ error: s.error, windows: false });
    await refresh();
  });

  $("asst-forget").addEventListener("click", async () => {
    await post("/api/assistant/forget");
    log.innerHTML = ""; history = []; session = newSession(); at = 0; hideCard();
    refresh();
  });
  $("asst-thumb").addEventListener("click", () => {
    if (!state.preview) return;
    const z = el("div", "asst-zoom");
    const img = el("img");
    img.src = state.preview;
    img.alt = "";
    z.append(img);
    z.addEventListener("click", () => z.remove());
    document.body.append(z);
  });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") { const z = document.querySelector(".asst-zoom"); if (z) z.remove(); else if (pendingCard) $("asst-cancel").click(); } });

  // Ctrl + click again brings this window back: read the new capture
  window.addEventListener("focus", () => { refresh(); loadOptions(); });
  identity();
  loadOptions();
  refresh();
  input.focus();
})();
