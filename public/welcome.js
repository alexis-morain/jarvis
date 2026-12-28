// Guided first launch, up to nine steps: language, the other AI tools of this computer (harnais-ui.js; only when there are some), one model list per kind of AI (LLM, transcription, speech, Live: chain-ui.js),
// the calendar (agenda-ui.js; it can be skipped), the permissions (microphone, computer control) and the four keyboard shortcuts to try.
// Shown once, on a fresh install (no key yet), and only its last button closes it: the settings it goes through are needed (#731).
// It can be replayed from Settings > General, where it has its × back.
// Texts are written in French like the rest of the page: i18n.js translates them.
(function () {
  const $ = (id) => document.getElementById(id);
  const box = $("welcome");
  if (!box) return;
  const ALL = ["lang", "harnais", "chat", "transcription", "tts", "live", "agenda", "perm", "keys"];
  // Live has its own list only with an engine that knows it (#625); without one the step is skipped
  const optional = { harnais: false, live: false };
  let steps = [];
  const sortSteps = () => { steps = ALL.filter((s) => optional[s] !== false); };
  sortSteps();
  let current = "";
  const mounts = {};
  const ready = { harnais: false, chat: false, transcription: false, tts: false, live: false };
  const store = (v) => localStorage.setItem("nemos.welcome", v);
  const REPLAY = "nemos.welcomeReplay";   // kept: changing the language reloads the page
  const OS = /Win/i.test(navigator.platform) ? "win" : /Mac/i.test(navigator.platform) ? "mac" : "linux";
  const t = (s) => (window.tr ? window.tr(s) : s);
  let micStream = null, micTimer = null, audioCtx = null;

  // ---------- navigation ----------
  // Steps saved by an older guide lead to the step that took their place.
  const OLD = { key: "chat", ai: "chat", try: "chat", voice: "transcription", mic: "perm" };
  function show(step) {
    step = OLD[step] || step;
    if (!steps.includes(step)) step = "lang";
    current = step;
    store(step);
    $("wel-x").hidden = localStorage.getItem(REPLAY) !== "1";
    box.hidden = false;
    document.documentElement.classList.add("welcoming");   // the update chip waits until the guide is closed
    for (const s of box.querySelectorAll(".wel-step")) s.hidden = s.dataset.step !== step;
    const i = steps.indexOf(step);
    const dots = box.querySelector(".wel-dots");
    dots.replaceChildren(...steps.map((_, k) => { const li = document.createElement("li"); if (k <= i) li.className = "on"; return li; }));
    const title = $("wel-title-" + step);
    box.querySelector(".wel-box").setAttribute("aria-labelledby", title.id);
    $("wel-count").textContent = `Étape ${i + 1}/${steps.length}`;
    title.focus({ preventScroll: true });   // the button that led here is gone
    if (step !== "perm") stopMic();
    keysActive(step === "keys");
    if (step === "harnais") {
      if (!mounts.harnais) mounts.harnais = { ...window.HarnaisStep($("wel-harnais"), (ok) => { ready.harnais = ok; foot(); }), stop() {} };
      foot();
    } else if (step in ready) {
      const sec = box.querySelector(`.wel-step[data-step="${step}"]`);
      if (!mounts[step]) mounts[step] = ChainUi.mount(sec.querySelector(".wel-ai"), { view: step, welcome: true, onChange: onAi });
      else mounts[step].refresh();
      foot();
    }
    if (step === "agenda") { if (!mounts.agenda) { window.AgendaForm($("wel-agenda"), foot); mounts.agenda = { stop() {} }; } foot(); }
    if (step === "perm") loadPc();
    if (step === "keys") drawKeys();
  }
  function addStep(step) {
    if (steps.includes(step)) return;
    optional[step] = true;
    sortSteps();
    const n = { 8: "Huit petites étapes et Nemos est prêt à te répondre.", 9: "Neuf petites étapes et Nemos est prêt à te répondre." }[steps.length];
    if (n) $("wel-lead-lang").textContent = t(n);
    if (current) show(current);
  }
  // "Continuer" once the use has a model that answers; "Plus tard" otherwise
  function onAi(s) {
    ready.chat = s.chat; ready.transcription = s.transcription; ready.tts = s.tts; ready.live = s.live;
    if (s.hasLive) addStep("live");
    foot();
  }
  function foot() {
    const sec = box.querySelector(`.wel-step[data-step="${current}"]`);
    if (!sec || !(current in ready || current === "agenda")) return;
    const ok = current === "agenda" ? agendaData.configured : ready[current];
    sec.querySelector("[data-continue]").hidden = !ok;
    sec.querySelector("[data-later]").hidden = ok;
  }
  function close() {
    stopMic();
    keysActive(false);
    for (const m of Object.values(mounts)) m.stop();
    // #585: the guide is enough; the AI settings no longer pop up on their own at the next launch
    localStorage.setItem("nemos.tried", "1");
    store("done");
    localStorage.removeItem(REPLAY);
    box.hidden = true;
    document.documentElement.classList.remove("welcoming");
    document.dispatchEvent(new Event("nemos:welcome-closed"));   // tutorial.js shows its cards next
  }
  box.addEventListener("click", (e) => {
    if (e.target.closest("[data-next]")) show(steps[steps.indexOf(current) + 1] || current);
    else if (e.target.closest("[data-back]")) show(steps[Math.max(0, steps.indexOf(current) - 1)]);
  });
  $("wel-x").addEventListener("click", close);
  $("wel-finish").addEventListener("click", close);
  if ($("welcome-again")) $("welcome-again").addEventListener("click", () => { $("setup").hidden = true; localStorage.setItem(REPLAY, "1"); findTools(); show("lang"); });
  for (const c of box.querySelectorAll("[data-caps]")) c.append(ChainUi.capsHead(ChainUi.USE_CAPS[c.dataset.caps]));

  // ---------- 1. language ----------
  const sel = $("wel-lang");
  for (const code of Object.keys(LANGS)) {
    const o = document.createElement("option");
    o.value = code;
    o.textContent = LANGS[code].name;
    sel.appendChild(o);
  }
  sel.value = LANG;
  async function setLanguage(l) {
    if (!Object.prototype.hasOwnProperty.call(LANGS, l) || l === LANG) return;
    try { await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ language: l }) }); } catch (_) {}
    localStorage.setItem("nemos.lang", l);
    localStorage.removeItem("nemos.voice");
    location.reload();
  }
  sel.addEventListener("change", () => setLanguage(sel.value));
  function browserLanguage() {
    for (const l of navigator.languages || [navigator.language || ""]) {
      const code = String(l).slice(0, 2).toLowerCase();
      if (Object.prototype.hasOwnProperty.call(LANGS, code)) return code;
    }
    return null;
  }

  // ---------- 6. permissions: microphone ----------
  function micHelp(err) {
    const name = err && err.name;
    if (name === "NotFoundError" || name === "OverconstrainedError") return "Aucun micro détecté. Branches-en un, puis réessaie.";
    if (name === "NotReadableError" || name === "AbortError") return "Ton micro est déjà utilisé par une autre application (Zoom, Teams…). Ferme-la, puis réessaie.";
    if (OS === "mac") return "Micro refusé. Ouvre Réglages Système > Confidentialité et sécurité > Micro, autorise Nemos, puis réessaie.";
    if (OS === "win") return "Micro refusé. Ouvre Paramètres > Confidentialité et sécurité > Microphone, autorise les applications de bureau, puis réessaie.";
    return "Micro refusé. Autorise le micro pour Nemos dans les réglages de confidentialité de ton système, puis réessaie.";
  }
  function stopMic() {
    clearInterval(micTimer);
    micTimer = null;
    if (micStream) { micStream.getTracks().forEach((t) => t.stop()); micStream = null; }
    if (audioCtx) { audioCtx.close().catch(() => {}); audioCtx = null; }
    $("wel-meter-bar").style.width = "0";
    $("wel-mic").setAttribute("aria-checked", "false");
  }
  $("wel-mic").addEventListener("click", async () => {
    const msg = $("wel-mic-msg"), boxEl = $("wel-mic-box"), sw = $("wel-mic");
    if (sw.getAttribute("aria-checked") === "true") { stopMic(); boxEl.hidden = true; return; }
    stopMic();
    boxEl.hidden = false;
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) { msg.className = "warn small"; msg.textContent = micHelp(null); return; }
    msg.className = "muted small";
    msg.textContent = "Clique sur « Autoriser » si on te le demande.";
    try {
      micStream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch (err) {
      msg.className = "warn small";
      msg.textContent = micHelp(err);
      return;
    }
    sw.setAttribute("aria-checked", "true");
    msg.className = "muted small";
    msg.textContent = "Dis quelque chose : la barre doit bouger.";
    audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const an = audioCtx.createAnalyser();
    an.fftSize = 512;
    audioCtx.createMediaStreamSource(micStream).connect(an);
    const data = new Uint8Array(an.fftSize);
    let heard = false;
    const started = Date.now();
    micTimer = setInterval(() => {
      an.getByteTimeDomainData(data);
      let peak = 0;
      for (const v of data) peak = Math.max(peak, Math.abs(v - 128));
      $("wel-meter-bar").style.width = Math.min(100, peak * 1.6) + "%";
      if (peak > 18 && !heard) { heard = true; msg.className = "ok-msg small"; msg.textContent = "✓ Je t'entends bien."; }
      // the permission stays; only the level meter stops
      if (Date.now() - started > 15000) {
        if (!heard) { msg.className = "warn small"; msg.textContent = "Je n'entends rien. Vérifie que le bon micro est choisi et qu'il n'est pas coupé, puis réessaie."; }
        clearInterval(micTimer); micTimer = null;
        if (micStream) { micStream.getTracks().forEach((t) => t.stop()); micStream = null; }
        $("wel-meter-bar").style.width = "0";
      }
    }, 80);
  });

  // ---------- 6. permissions: computer control, the four modes of Settings > Contrôle de l'ordinateur ----------
  // Same modes and wording as actions.js (MODES)
  const MODES = [
    ["ask", "Demander à chaque fois", "Chaque action t'est proposée avant de partir (les lectures et recherches exceptées)."],
    ["edits", "Accepter les modifications de fichiers", "Ce qui crée ou modifie des fichiers dans les dossiers autorisés part tout de suite ; le reste est demandé."],
    ["smart", "Intelligent : demander pour les actions risquées", "Tout part tout de suite, sauf ce qui supprime, envoie, paie, publie ou connecte, va sur internet, installe, touche au système ou sort des dossiers autorisés."],
    ["auto", "Autonome : tout autoriser", "Rien n'est demandé, même après avoir lu une page ou une fenêtre. À réserver aux tâches que tu surveilles."],
  ];
  const modeSel = $("wel-pc-mode");
  for (const [v, label] of MODES) modeSel.add(new Option(label, v));
  let pc = null;
  async function pcApi(method, body) {
    try {
      const r = await fetch("/api/actions", { method, headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }
  function drawPc() {
    const on = !!(pc && pc.enabled), mode = (pc && pc.approval) || "ask";
    $("wel-pc").setAttribute("aria-checked", String(on));
    $("wel-pc-box").hidden = !on;
    // full access is only turned on from the settings, behind its warning
    if (mode === "full" && !modeSel.querySelector('[value="full"]')) modeSel.add(new Option("Accès complet : ne plus rien demander", "full"));
    modeSel.value = mode;
    const d = $("wel-pc-desc");
    d.textContent = mode === "full" ? "Actions, commandes, fichiers et services connectés : tout part tout de suite." : (MODES.find((m) => m[0] === mode) || MODES[0])[2];
    d.className = mode === "auto" ? "warn small" : "muted small";
  }
  async function loadPc() {
    const r = await pcApi("GET");
    $("wel-pc-row").hidden = !!r.error;
    if (!r.error) { pc = r; drawPc(); }
  }
  async function savePc(patch) {
    const r = await pcApi("PUT", patch);
    const m = $("wel-pc-msg");
    m.hidden = !r.error;
    if (r.error) { m.textContent = r.error; return; }
    pc = r;
    drawPc();
  }
  $("wel-pc").addEventListener("click", () => savePc(pc && pc.enabled ? { enabled: false } : { enabled: true, approval: (pc && pc.approval) || "ask" }));
  modeSel.addEventListener("change", () => savePc({ approval: modeSel.value }));

  // ---------- 7. keyboard shortcuts ----------
  // While this step is shown, the desktop host lets the keys through (as when recording one in the settings),
  // so the page sees them and can tell whether they were pressed.
  const EXAMPLES = {
    dialog: "« Quel temps fera-t-il demain ? » → Nemos te répond.",
    dialogfree: "Nemos reste à l'écoute.",
    talk: "Bonjour Léa, je te confirme notre rendez-vous de jeudi.",
    handsfree: "Le texte s'écrit phrase par phrase.",
  };
  const DESC = {
    dialog: "Nemos t'écoute, puis te répond quand tu relâches.",
    dialogfree: "Tu parles à Nemos sans tenir les touches. Un simple appui l'arrête.",
    talk: "Le texte s'écrit là où est ton curseur, dans un mail, un document ou Nemos.",
    handsfree: "Tu dictes sans tenir les touches. Un simple appui l'arrête.",
  };
  let openKey = "dialog", tried = {}, keysOn = false, unsub = null, wasRecording = false;
  const SU = () => window.ShortcutsUi;
  function keysActive(on) {
    if (on === keysOn || !SU()) return;
    keysOn = on;
    SU().pause(on);
    if (on) { SU().load(); unsub = SU().subscribe(() => { const rec = !!SU().recording(); if (wasRecording && !rec) SU().pause(true); wasRecording = rec; drawKeys(); }); }
    else { SU().cancel(); if (unsub) unsub(); unsub = null; down.clear(); }
  }
  // Same key names as shortcuts-ui.js (e.code, whatever the keyboard layout)
  function token(e) {
    const c = e.code || "";
    let m;
    if (/^Control/.test(c)) return "Ctrl";
    if (/^Alt/.test(c)) return "Alt";
    if (/^Shift/.test(c)) return "Shift";
    if (/^(Meta|OS)/.test(c)) return "Win";
    if ((m = c.match(/^Key([A-Z])$/))) return m[1];
    if ((m = c.match(/^Digit([0-9])$/))) return m[1];
    if (c === "Space") return "Space";
    return c;
  }
  const down = new Set();
  let taps = 0, lastTap = 0;
  function pressed(keys) {
    const v = SU() && SU().state().shortcuts[openKey];
    if (!v) return false;
    const want = v.split("+");
    const double = want.length > 1 && want[want.length - 1] === want[want.length - 2];
    const set = [...new Set(want)];
    if (!(set.length === keys.size && set.every((k) => keys.has(k)))) return false;
    if (!double) return true;
    // a double press: the last key twice while the others stay down
    const now = Date.now();
    taps = now - lastTap < 600 ? taps + 1 : 1;
    lastTap = now;
    return taps >= 2;
  }
  window.addEventListener("keydown", (e) => {
    if (!keysOn || box.hidden || current !== "keys" || (SU() && SU().recording())) return;
    if (e.repeat) return;
    const k = token(e);
    if (k === "Escape" || k === "Tab" || k === "Enter") return;
    // Space alone still presses the focused button
    if (k === "Space" && !e.ctrlKey && !e.altKey && !e.metaKey) return;
    e.preventDefault();
    down.add(k);
    if (pressed(down) && !tried[openKey]) { tried[openKey] = true; drawKeys(); }
  }, true);
  window.addEventListener("keyup", (e) => { down.delete(token(e)); if (!e.ctrlKey && !e.altKey && !e.metaKey && !e.shiftKey) down.clear(); }, true);
  window.addEventListener("blur", () => down.clear());   // the Windows key may take the focus away

  const kbds = (combo) => {
    const span = document.createElement("span");
    span.className = "wel-kbds";
    span.dataset.noi18n = "";
    const parts = combo ? SU().label(combo).split(" + ") : [t("Désactivé")];
    parts.forEach((p, i) => { if (i) span.append("+"); const k = document.createElement("kbd"); k.textContent = p; span.append(k); });
    return span;
  };
  function drawKeys() {
    const ul = $("wel-keys");
    if (!ul || !SU()) return;
    const st = SU().state(), rec = SU().recording();
    const focus = document.activeElement && ul.contains(document.activeElement) ? document.activeElement.dataset.key || "" : "";
    $("wel-keys-lead").textContent = t(st.available === false && window.NEMOS_OS !== "linux" ? "Essaie-les ici : maintiens les touches, parle, relâche. Dans un navigateur, ils ne marchent que quand cette page est au premier plan." : st.available === false ? "Essaie-les ici : maintiens les touches, parle, relâche. Sous Wayland, ils ne marchent que dans la fenêtre de Nemos." : "Essaie-les ici : maintiens les touches, parle, relâche. Ils marchent depuis n'importe quelle application.");
    ul.replaceChildren();
    SU().ROWS.filter((r) => DESC[r.field]).forEach((r, i) => {
      const li = document.createElement("li");
      const open = r.field === openKey;
      const head = document.createElement("button");
      head.type = "button";
      head.className = "wel-k-head";
      head.dataset.key = r.field;
      head.setAttribute("aria-expanded", String(open));
      const name = document.createElement("strong");
      name.textContent = r.name;
      head.append(name);
      if (tried[r.field]) { const ok = document.createElement("span"); ok.className = "ok-msg"; ok.textContent = "✓ Essayé"; head.append(ok); }
      if (!open) head.append(kbds(st.shortcuts[r.field]));
      head.addEventListener("click", () => { openKey = r.field; down.clear(); taps = 0; if (SU().recording()) SU().cancel(); drawKeys(); });
      li.append(head);
      if (open) {
        const body = document.createElement("div");
        body.className = "wel-k-body";
        const d = document.createElement("p");
        d.className = "muted small";
        d.textContent = DESC[r.field];
        const tryBox = document.createElement("div");
        tryBox.className = "wel-k-try";
        const p = document.createElement("p");
        const recording = rec && rec.field === r.field;
        p.textContent = recording ? "Appuie sur les nouvelles touches (Échap pour annuler)" : tried[r.field] ? "✓ Bien joué !" : "À toi : appuie sur";
        tryBox.append(p, recording ? (rec.seen.length ? kbds(rec.seen.join("+")) : document.createTextNode("…")) : kbds(st.shortcuts[r.field]));
        if (tried[r.field] && !recording) { const res = document.createElement("p"); res.className = "wel-k-res"; res.textContent = EXAMPLES[r.field]; tryBox.append(res); }
        const act = document.createElement("div");
        act.className = "wel-k-act";
        const change = document.createElement("button");
        change.type = "button";
        change.className = "link-btn";
        change.dataset.key = "change-" + r.field;
        change.textContent = recording ? "Annuler" : "Changer les touches";
        change.addEventListener("click", () => { if (recording) SU().cancel(); else { tried[r.field] = false; SU().record(r.field); } });
        act.append(change);
        const next = SU().ROWS[i + 1];
        if (tried[r.field] && next) {
          const go = document.createElement("button");
          go.type = "button";
          go.className = "link-btn";
          go.dataset.key = "next-" + r.field;
          go.textContent = "Raccourci suivant →";
          go.addEventListener("click", () => { openKey = next.field; down.clear(); drawKeys(); const h = ul.querySelector(`[data-key="${next.field}"]`); if (h) h.focus(); });
          act.append(go);
        }
        body.append(d, tryBox, act);
        li.append(body);
      }
      ul.append(li);
    });
    if (focus) { const f = ul.querySelector(`[data-key="${focus}"]`); if (f) f.focus(); }
  }

  // ---------- start ----------
  async function findTools() {
    try {
      const r = await (await fetch("/api/harnais", { headers: { "X-Nemos": "1" } })).json();
      if (r.tools && r.tools.length) addStep("harnais");
    } catch (_) {}
  }
  async function start() {
    const state = localStorage.getItem("nemos.welcome");
    if (state === "done") return;
    let isReady = true;
    try { const s = await (await fetch("/api/status")).json(); isReady = s.ready !== undefined ? s.ready : s.hasKey; } catch (_) { return; }
    // already set up (an update, or a reinstall that kept the key): no tour
    if (isReady && !state) { store("done"); return; }
    // /api/ai can take seconds (CLI detection): open the guide first, add the Live step when it answers
    $("wel-lead-lang").textContent = t("Sept petites étapes et Nemos est prêt à te répondre.");
    fetch("/api/ai").then((r) => r.json()).then((ai) => {
      if (ai.chains && Array.isArray(ai.chains.live)) addStep("live");
    }).catch(() => {});
    const tools = findTools();
    if (!state) {
      store("lang");
      const l = browserLanguage();
      if (l && l !== LANG) return setLanguage(l);   // reloads, then the tour starts in that language
    }
    if (state === "harnais") await tools;   // left on that step: it exists once the tools are known
    show(state || "lang");
  }
  start();
})();
