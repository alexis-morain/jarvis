// The Assistant's window (#251): a small chat about the window captured by Ctrl + click on the sphere (Nemos.exe,
// installer/Assistant.cs). The capture lives on the server (window-context.js); this page asks questions, shows the
// draft between [[BROUILLON]] tags, copies it, or has it typed in the window through computer control, once confirmed.
(function () {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const H = { "Content-Type": "application/json", "X-Nemos": "1" };
  const post = (url, body) => fetch(url, { method: "POST", headers: H, body: JSON.stringify(body || {}) }).then((r) => r.json()).catch(() => ({ error: "Nemos ne répond pas : relance-le depuis le menu Démarrer." }));
  const log = $("asst-log");
  let history = [], session = newSession(), at = 0, busy = false, state = { ready: false }, pendingCard = null;

  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
  function scroll(force) { window.TurnUI.follow(log, force); }
  // one Dialogue history entry per conversation with the Assistant (a new capture or "forget" starts another)
  function newSession() {
    const d = new Date(), p = (n) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}-${Math.random().toString(36).slice(2, 6)}`;
  }
  function say(role, text) {
    const d = el("div", "msg " + role, text);
    if (role === "assistant") d.dataset.noi18n = "";
    if (role === "assistant" || role === "user") { d.classList.add("md"); d.innerHTML = answerHtml(text); }
    log.append(d);
    scroll(role === "user");
    return d;
  }
  function note(text) { const d = el("div", "msg system", text); log.append(d); scroll(); return d; }
  // A cited meeting (#645) opens in the main window: localStorage says which, the server brings that window forward.
  async function openCite(id, t) {
    try { localStorage.setItem("nemos.openCite", JSON.stringify({ id, t })); } catch (_) { return; }
    const r = await post("/api/assistant/dialogue", {});
    if (r.error) say("error", T(r.error));
    // no desktop host, no event from the server: the other window hears the storage
    else if (r.popup) try { localStorage.setItem("nemos.openCiteNow", String(Date.now())); } catch (_) {}
  }

  // identity (#242): the name and avatar of the agent answering in this window
  function identity() {
    const I = window.Identity;
    if (!I) return;
    const it = I.get(agentPicker ? agentPicker.value : "nemos");
    $("asst-name").textContent = it.name;
    const box = $("asst-avatar");
    box.innerHTML = "";
    box.append(I.avatarEl(it, 34));
  }
  if (window.Identity) window.Identity.onChange(identity);
  // an example fills the field, the user sends it
  for (const b of document.querySelectorAll("#asst-empty button")) b.addEventListener("click", () => { $("asst-input").value = b.textContent; $("asst-input").dispatchEvent(new Event("input")); $("asst-input").focus(); });

  // the text selected in another app (#739): a ready request leaves at once, the text is already on screen
  for (const b of document.querySelectorAll("#asst-sel button")) b.addEventListener("click", () => { if (!busy) ask(T(b.dataset.ask)); });

  function showState(s) {
    state = s || { ready: false };
    const selected = !!state.ready && !state.error && state.selection;
    $("asst-sel").hidden = !selected;
    $("asst-sel-text").textContent = selected || "";
    for (const e of document.querySelectorAll("#asst-empty button, #asst-empty small")) e.hidden = !!selected;
    $("asst-shot").hidden = !!state.windows;
    if (state.error) {
      $("asst-ctx").hidden = false;
      $("asst-title").textContent = $("asst-hint").textContent = "";
      $("asst-meta").textContent = T(state.error);
      $("asst-thumb").hidden = true;
      return;
    }
    $("asst-ctx").hidden = !state.ready && !!state.windows;   // on Mac and Linux it holds the capture button
    $("asst-hint").textContent = T(selected ? "Choisis une demande, ou écris ta question. Rien n'est encore parti vers l'IA." : state.ready ? "Pose ta question sur cette fenêtre." : state.windows ? "Fais Ctrl + clic sur la petite sphère depuis la fenêtre à me montrer." : "Clique sur « Capturer l'écran », puis affiche la fenêtre à me montrer : la capture se fait 3 secondes plus tard.");
    if (!state.ready) {
      $("asst-title").textContent = $("asst-meta").textContent = "";
      $("asst-thumb").hidden = true;
      return;
    }
    $("asst-title").textContent = state.title || state.app || T("Fenêtre");
    const bits = [];
    if (state.textChars) bits.push(T(selected ? "texte sélectionné" : "texte complet") + " : " + state.textChars.toLocaleString(window.LOCALE) + " " + T("caractères") + (state.truncated ? " (" + T("coupé") + ")" : ""));
    if (state.frames) bits.push(state.frames + " " + T("écrans en défilant"));
    if (!bits.length) bits.push(T("capture de la partie visible"));
    $("asst-meta").textContent = bits.join(" · ");
    const th = $("asst-thumb");
    if (state.preview) { th.src = state.preview; th.hidden = false; } else th.hidden = true;
  }

  async function refresh() {
    let s;
    try { s = await (await fetch("/api/assistant/state", { headers: { "X-Nemos": "1" } })).json(); } catch (_) { return; }
    // a new capture starts a new conversation
    if (s.ready && s.at !== at) {
      if (at) { log.innerHTML = ""; history = []; session = newSession(); hideCard(); note(T(s.selection ? "Nouveau texte sélectionné." : "Nouvelle fenêtre capturée.")); }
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
    if (state.windows && state.canType && (!window.Studios || window.Studios.on("pc"))) {
      const type = el("button", "btn-primary small", T("Écrire dans la fenêtre"));
      type.type = "button";
      type.addEventListener("click", () => proposeType(ta.value));
      row.append(type);
    }
    box.append(ta, row);
    log.append(box);
    scroll();
  }

  // A refusal that points at Réglages > Créateurs et plugins > Contrôle de l'ordinateur gets a button that opens that section (#263).
  function sayError(msg) {
    const d = say("error", T(msg));
    if (!/Contrôle de l'ordinateur/.test(msg) || !window.openSetup) return d;
    const b = el("button", "btn-ghost small", T("Ouvrir les réglages"));
    b.type = "button";
    b.addEventListener("click", () => {
      window.openSetup("", "pc");
    });
    d.append(" ", b);
    return d;
  }

  // Every model of the list out of its limits (#304): a link to Réglages > Usage des modèles, in Nemos's main window.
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
  const H_GET = { headers: { "X-Nemos": "1" } };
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
    // the list of Réglages > IA, its head selected: that is the model answering (no "Automatique", #445)
    for (const m of o.models || []) ms.add(new Option(window.AiSetup.optionText(m), m.provider + "|" + m.model));
    if (o.model) ms.value = o.model.provider + "|" + o.model.model;
    liveOn = !!o.live && !!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia);
    if (liveOn) $("asst-mic").hidden = false;
  }
  $("asst-model").addEventListener("change", async (e) => {
    const [provider, model] = e.target.value.split("|");
    const r = await post("/api/assistant/model", { model: { provider, model } });
    if (r.error) say("error", T(r.error));
  });

  // ---- what the answer brings: casquette worn, reads, tools to confirm, memories ----
  // the confirmation cards are drawn by proposal-card.js, shared with the Dialogue (#340)
  // ---- questions ----
  async function ask(text) {
    text = String(text || "").trim();
    if (!text) return;
    if (busy) { keep(text); return; }
    busy = true;
    const mine = say("user", text);
    history.push({ role: "user", text });
    const wait = note(T(state.selection ? "Je lis ton texte…" : "Je regarde ta fenêtre…"));
    const turn = window.TurnUI.listen((step) => { wait.textContent = T(step); });   // each step as it starts (#520)
    let r;
    // a mission (#529) may take up to 2 minutes of actions plus the model's answers: wait longer than the Dialogue
    const stop = AbortSignal.timeout(20 * 60000);
    try { r = await (await fetch("/api/assistant/chat", { method: "POST", headers: H, signal: stop, body: JSON.stringify({ history, session, turn: turn.id, agentId: agentPicker ? agentPicker.value : "" }) })).json(); }
    catch (_) { r = { error: stop.aborted ? window.TurnUI.noAnswer(turn) : "Nemos ne répond pas : relance-le depuis le menu Démarrer." }; }
    turn.close();
    wait.remove();
    busy = false;
    if (r.error) {
      history.pop();
      const d = r.errorCode === "outOfLimits" ? sayOutOfLimits(r.error) : say("error", T(r.error));
      // nothing typed is lost (#519): asked again in one click, and back in the box after a reload
      try { localStorage.setItem(FAILED, text); } catch (_) {}
      d.append(" ", window.TurnUI.linkBtn("Réessayer", () => { if (busy) return; d.remove(); mine.remove(); ask(text); }));
      return d;
    }
    try { localStorage.removeItem(FAILED); } catch (_) {}
    for (const d of r.delegations || []) if (d.error) note(T("Agent indisponible : " + d.name));
    const steps = window.TurnUI.stepsBox(r);
    if (steps) log.append(steps);
    const shown = r.text || (r.draft ? "" : "…");
    const bubble = shown ? say("assistant", shown) : null;
    if (bubble) window.Cites.link(bubble, r.cites, openCite);
    if (bubble && r.sent) { const acts = el("div", "msg-acts"); acts.append(window.TurnUI.sentLink(r.sent)); bubble.append(acts); }
    if (r.draft) draftBox(window.Cites.unspoken(r.draft, r.cites));
    for (const p of r.proposals || []) window.showProposal(p, { log, followUp: (c) => ask(T(c.kind === "main" ? "C'est fait, continue." : c.kind === "guide" ? "C'est cliqué, montre-moi la suite." : c.kind === "acces" ? "C'est autorisé, continue." : "Réponds-moi avec le résultat de l'outil.")) });
    // what it keeps (#493): the window is outside content, so a memory is always a card
    for (const m of r.memorized || []) note(T("Retenu : " + m));
    for (const m of r.forgotten || []) note(T("Oublié : " + m));
    for (const m of r.memoryRefused || []) note(T(window.memoryRefusedText(m)));
    window.showLearning(r, log);
    if (r.otherActions) note(T("Pour un minuteur ou un pomodoro, demande-le dans la fenêtre principale de Nemos."));
    // The main window owns connector settings, so the button brings it forward.
    if (r.connect && window.ConnectCard) log.append(window.ConnectCard.build(r.connect, async () => {
      const result = await post("/api/assistant/settings", {});
      if (result && result.error) say("error", T(result.error));
    }, () => ask(text)));
    if (r.connect && window.ConnectCard) scroll();
    // clarifying question (#302): the answer is the next question
    if (r.ask && window.AskCard) { log.append(window.AskCard.build(r.ask, (t) => ask(t))); scroll(); }
    history.push({ role: "assistant", text: (r.text || "") + (r.draft ? "\n[[BROUILLON]]\n" + r.draft + "\n[[/BROUILLON]]" : ""), cites: r.cites });
  }

  const input = $("asst-input");
  // the text waits in the box while Nemos answers, and survives a reload (#519)
  const DRAFT = "nemos.assistantDraft", FAILED = "nemos.assistantFailed";
  const saveDraft = () => { try { if (input.value.trim()) localStorage.setItem(DRAFT, input.value); else localStorage.removeItem(DRAFT); } catch (_) {} };
  function keep(text) {
    if (!input.value.trim()) { input.value = text; saveDraft(); }
    if (waiting && waiting.isConnected) return;
    waiting = note(T("Nemos réfléchit encore : ton texte reste ici, envoie-le dès qu'il a répondu."));
    setTimeout(() => { if (waiting) waiting.remove(); }, 5000);
  }
  let waiting = null;
  try { input.value = localStorage.getItem(DRAFT) || localStorage.getItem(FAILED) || ""; localStorage.removeItem(FAILED); } catch (_) {}
  $("asst-form").addEventListener("submit", (e) => { e.preventDefault(); const t = input.value; if (busy) return keep(t); input.value = ""; saveDraft(); ask(t); });
  input.addEventListener("input", saveDraft);

  // ---- live (#625): with Réglages > Usage des modèles > Live > « L'Assistant », the words are written in the box while
  // the user speaks, by the first model of the Live list (the engine moves to the next one if it fails). The question
  // leaves after a pause, or on a second click on the microphone. ----
  let liveOn = false, talk = null, starting = false;
  const RATE = 16000, PAUSE = 1300, LAST_WORDS = 3500;
  async function startLive() {
    let mic;
    try { mic = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true } }); } catch (_) { return false; }
    const quit = new AbortController();
    let r = null;
    try { r = await fetch("/api/live/start", { method: "POST", headers: H, signal: quit.signal, body: JSON.stringify({ language: window.SPEECH_LOCALE || "" }) }); } catch (_) {}
    if (!r || !r.ok || !r.body) { mic.getTracks().forEach((t) => t.stop()); return false; }
    const button = $("asst-mic");
    button.classList.add("on");
    const ctx = new AudioContext();
    const src = ctx.createMediaStreamSource(mic);
    const node = ctx.createScriptProcessor(4096, 1, 1);
    const ratio = ctx.sampleRate / RATE;
    let id = "", said = [], interim = "", stopped = false, done = false, error = "", pause = null, cap = null;
    const show = () => { input.value = [...said, interim].filter(Boolean).join(" "); input.dispatchEvent(new Event("input")); };
    node.onaudioprocess = (e) => {
      if (stopped || !id) return;
      // the microphone's rate down to 16 kHz, each sample the mean of the ones it covers
      const f = e.inputBuffer.getChannelData(0), n = Math.floor(f.length / ratio), pcm = new Int16Array(n);
      for (let i = 0; i < n; i++) {
        const a = Math.floor(i * ratio), b = Math.max(a + 1, Math.floor((i + 1) * ratio));
        let sum = 0;
        for (let j = a; j < b; j++) sum += f[j] || 0;
        pcm[i] = Math.max(-1, Math.min(1, sum / (b - a))) * 0x7fff;
      }
      fetch("/api/live/audio?id=" + encodeURIComponent(id), { method: "POST", headers: { "X-Nemos": "1" }, body: pcm.buffer })
        .then((x) => { if (x.status === 410) finish(); }).catch(() => {});
    };
    src.connect(node);
    node.connect(ctx.destination);
    function stop() {
      if (stopped) return;
      stopped = true;
      clearTimeout(pause);
      if (id) post("/api/live/stop?id=" + encodeURIComponent(id));
      // the last words come within a few seconds; what is written goes then
      if (!interim) return finish();
      cap = setTimeout(finish, LAST_WORDS);
    }
    function finish() {
      if (done) return;
      done = true;
      clearTimeout(pause); clearTimeout(cap);
      if (!stopped && id) post("/api/live/stop?id=" + encodeURIComponent(id));
      stopped = true;
      try { node.disconnect(); src.disconnect(); ctx.close(); } catch (_) {}
      mic.getTracks().forEach((t) => t.stop());
      quit.abort();
      button.classList.remove("on");
      talk = null;
      const text = [...said, interim].filter(Boolean).join(" ").trim();
      // a failure keeps the words in the box, to send or correct
      if (error) { input.value = text; saveDraft(); note(T(error)); return; }
      input.value = ""; saveDraft();
      if (text) ask(text);
    }
    function onEvent(e) {
      if (e.type === "start") id = e.id;
      else if (e.type === "interim") { interim = e.text || ""; clearTimeout(pause); show(); }
      else if (e.type === "text") {
        if (e.text) said.push(e.text);
        interim = ""; show();
        if (stopped) return finish();
        clearTimeout(pause);
        pause = setTimeout(stop, PAUSE);
      } else if (e.type === "end") { error = e.error || "Le service de transcription en direct ne répond pas pour le moment. Vérifie ta connexion Internet."; finish(); }
    }
    talk = { stop };
    (async () => {
      const reader = r.body.getReader(), dec = new TextDecoder();
      let buf = "";
      try {
        for (;;) {
          const { value, done: end } = await reader.read();
          if (end) break;
          buf += dec.decode(value, { stream: true });
          let i;
          while ((i = buf.indexOf("\n\n")) >= 0) {
            const line = buf.slice(0, i);
            buf = buf.slice(i + 2);
            if (line.startsWith("data: ")) { try { onEvent(JSON.parse(line.slice(6))); } catch (_) {} }
          }
        }
      } catch (_) {}
      finish();
    })();
    return true;
  }

  // Voice input uses the same native recognition session as dictation and hands-free mode when available.
  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  if (!SR && !window.NemosSpeech) $("asst-mic").hidden = true;
  let rec = null, nativeId = "", nativeUnsubscribe = null, forceChrome = false;
  $("asst-mic").addEventListener("click", async () => {
    if (talk) { talk.stop(); return; }
    if (nativeId) { window.NemosSpeech.stop(nativeId); return; }
    // the live first when it is switched on; it falls back to the usual recognition when it cannot start
    if (starting) return;
    if (liveOn && !rec) {
      starting = true;
      const on = await startLive().catch(() => false).finally(() => { starting = false; });
      if (on) return;
    }
    const provider = forceChrome || !window.NemosSpeech ? "chrome" : await window.NemosSpeech.engine();
    forceChrome = false;
    if (["windows", "apple"].includes(provider)) {
      const button = $("asst-mic");
      button.classList.add("on");
      nativeUnsubscribe = window.NemosSpeech.subscribe((event) => {
        if (!nativeId || event.id !== nativeId) return;
        if (event.type === "interim") input.value = event.text || "";
        if (event.type === "final" && String(event.text || "").trim()) {
          const text = String(event.text).trim();
          input.value = ""; saveDraft();
          window.NemosSpeech.stop(nativeId);
          if (nativeUnsubscribe) nativeUnsubscribe();
          nativeUnsubscribe = null; nativeId = ""; button.classList.remove("on");
          ask(text);
        }
        if (event.type === "error" || event.type === "stopped") {
          if (nativeUnsubscribe) nativeUnsubscribe();
          nativeUnsubscribe = null; nativeId = ""; input.value = "";
          button.classList.remove("on");
          if (event.type === "error") {
            if (SR && !window.NemosSpeech.staysHere()) { forceChrome = true; button.click(); }
            else $("asst-meta").textContent = T(window.NemosSpeech.message(event.code));
          }
        }
      });
      const result = await window.NemosSpeech.start("assistant").catch(() => ({ error: "nativeSpeechUnavailable", code: "nativeSpeechUnavailable" }));
      if (result.error) {
        if (nativeUnsubscribe) nativeUnsubscribe();
        nativeUnsubscribe = null; button.classList.remove("on");
        // straight to the browser's: asking the list again would give the same engine, without end
        if (SR && !window.NemosSpeech.staysHere()) { forceChrome = true; return $("asst-mic").click(); }
        $("asst-meta").textContent = T(window.NemosSpeech.message(result.code));
        return;
      }
      nativeId = result.id;
      return;
    }
    if (!SR) return;
    if (rec) { rec.stop(); return; }
    // on a Mac the voice may have to stay there, even when the list could not be read (#846)
    const place = window.NemosSpeech ? await window.NemosSpeech.place() : window.NEMOS_OS === "mac" ? "unknown" : "free";
    if (rec) return;
    if (place !== "free") {
      $("asst-meta").textContent = T(place === "here" ? window.NemosSpeech.message("nativeSpeechUnavailable") : "Le serveur de Nemos ne répond pas.");
      return;
    }
    rec = new SR();
    rec.lang = window.SPEECH_LOCALE || "fr-FR";
    rec.interimResults = true;
    $("asst-mic").classList.add("on");
    rec.onresult = (e) => {
      let t = "";
      for (let i = 0; i < e.results.length; i++) t += e.results[i][0].transcript;
      input.value = t;
      if (e.results[e.results.length - 1].isFinal) { input.value = ""; saveDraft(); ask(t); }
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
  // Double Escape stops a running mission (#529): on Windows Nemos.exe also sees it from any window; this covers
  // the page on the other systems and when Nemos.exe is not running.
  let lastEsc = 0;
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      const now = Date.now();
      if (now - lastEsc < 600 && busy) { lastEsc = 0; post("/api/actions/stop", { source: "echap" }); return; }
      lastEsc = now;
      const z = document.querySelector(".asst-zoom"); if (z) z.remove(); else if (pendingCard) $("asst-cancel").click();
    }
  });

  // "Réduire" in the Dialogue (#442): the conversation shown there, with what was written meanwhile, comes back here —
  // even another session the user opened in the Dialogue: the small window is the same Nemos, reduced.
  async function takeHandoff() {
    let id = "";
    try { id = localStorage.getItem("nemos.assistantHandoff") || ""; localStorage.removeItem("nemos.assistantHandoff"); } catch (_) {}
    if (!id) return;
    let messages = [];
    try {
      const r = await fetch("/api/sessions/" + encodeURIComponent(id));
      if (r.ok) messages = ((await r.json()).messages || []).filter((m) => (m.role === "user" || m.role === "assistant") && m.text);
    } catch (_) { return; }
    session = id;
    history = messages.map((m) => ({ role: m.role, text: m.text, cites: m.cites }));
    log.innerHTML = "";
    hideCard();
    for (const m of history) window.Cites.link(say(m.role, m.text), m.cites, openCite);
  }

  // Ctrl + click again, or "Réduire", brings this window back: the conversation handed over, then the new capture
  window.addEventListener("focus", async () => { await takeHandoff(); refresh(); loadOptions(); });

  // "Agrandir" (#340): the Dialogue takes over this conversation, the small window steps aside.
  // The session id in localStorage is all the main window needs: it loads the same conversation.
  $("asst-expand").addEventListener("click", async () => {
    try { localStorage.setItem("nemos.currentId", session); } catch (_) {}   // session is the id itself (#442)
    const r = await post("/api/assistant/dialogue", { session });
    if (r.error) return note(T(r.error));
    // no Nemos.exe (macOS, Linux): the page opens the Dialogue itself
    if (r.popup) window.open("/index.html", "_blank");
  });

  identity();
  loadOptions();
  takeHandoff().then(refresh);
  input.focus();
})();
