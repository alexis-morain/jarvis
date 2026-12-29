// Talking to Nemos while only the small sphere shows (bubble.html). The desktop host says what the keys did
// (voiceEvent), this page listens, asks the Assistant's chat about the window in front, reads the answer and
// shows it under the sphere. Its window never takes the focus: the user's app keeps it, so Nemos acts there.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const H = { "Content-Type": "application/json", "X-Nemos": "1" };
  const post = (url, body) => fetch(url, { method: "POST", headers: H, body: JSON.stringify(body || {}) }).then((r) => r.json()).catch(() => ({ error: "Nemos ne répond pas : relance-le depuis le menu Démarrer." }));
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

  const card = $("voice"), heard = $("voice-heard"), state = $("voice-state"), log = $("voice-log");
  const sphere = () => window.bubbleSphere;
  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  const SPHERE = 61, WIDTH = 380;
  const PAUSE = 1300, LAST_WORDS = 3500, SILENCE = 900, NOTHING = 20000, LONGEST = 120000, RATE = 16000;
  const STAY = 8000, STAY_LINK = 25000, FORGET = 10 * 60000;

  // `turn` changes whenever what is going on is dropped: late answers are then ignored
  let active = false, handsFree = false, holding = false, asking = false, turn = 0;
  let ear = null, back = 0, spin = 0, seen = null, failures = 0;
  let history = [], session = "", lastUse = 0;
  // the cards waiting on screen, and the one a "oui" would answer: only the last answer's
  const waiting = new Set();
  let spokenYes = null;

  // ---------- the window ----------
  let asked = "";
  function fit() {
    const size = active ? { w: WIDTH, h: SPHERE + 8 + Math.ceil(card.getBoundingClientRect().height) } : { w: 0, h: 0 };
    if (size.w + "x" + size.h === asked) return;
    asked = size.w + "x" + size.h;
    post("/api/bubble", { action: "voice", ...size });
  }
  if (window.ResizeObserver) new ResizeObserver(() => { if (active) fit(); }).observe(card);

  function show(mode, text) {
    const s = sphere();
    s.setMode(mode);
    clearInterval(spin);
    if (mode === "thinking" && !s.still.matches) spin = setInterval(() => { s.rotY += 0.06; s.dirty = true; }, 40);
    state.textContent = text ? T(text) : "";
    state.hidden = !text;
  }

  function begin() {
    clearTimeout(back);
    if (Date.now() - lastUse > FORGET) { history = []; session = ""; log.textContent = ""; }
    lastUse = Date.now();
    if (!session) {
      const d = new Date(), p = (n) => String(n).padStart(2, "0");
      session = `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}-${Math.random().toString(36).slice(2, 6)}`;
    }
    if (!active) { heard.textContent = ""; log.textContent = ""; }
    active = true;
    document.body.classList.add("voice");
    card.hidden = false;
    fit();
  }

  // byUser: the cross, the sphere or a shortcut. A mission still running then stops too.
  function end(byUser) {
    if (!active) return;
    if (byUser && asking) post("/api/actions/stop", { source: "page" });
    for (const p of waiting) if (p.local && p.id) post("/api/actions/cancel", { id: p.id });
    waiting.clear();
    spokenYes = null;
    turn++;
    active = handsFree = holding = asking = false;
    dropEar();
    hush();
    clearTimeout(back);
    show("idle", "");
    document.body.classList.remove("voice");
    card.hidden = true;
    fit();
  }

  // the answer of a single question stays a moment, then the sphere goes home
  function settle() {
    clearTimeout(back);
    if (!active || handsFree || holding || asking || ear || waiting.size) return;
    const read = !voiceOn() || log.querySelector("a, .voice-draft");
    back = setTimeout(() => (card.matches(":hover") ? settle() : end(false)), read ? STAY_LINK : STAY);
  }

  // ---------- listening: one ear for one question ----------
  // hold: until stop(). Otherwise until the first pause. Either way done(text) comes once; cancel() keeps it silent.
  function listen(hold) {
    dropEar();
    const mine = turn;
    let over = false, stopIt = () => {}, closeIt = () => {}, early = false;
    const me = {
      hold,
      stop() { early = true; stopIt(); },
      cancel() { over = true; closeIt(); },
    };
    ear = me;
    const alive = () => !over && ear === me && mine === turn;
    const io = {
      alive,
      // stop() may come before the microphone is open: the backend asks once it is
      on(stop, close) { stopIt = stop; closeIt = close; if (over) close(); else if (early) stop(); },
      words(text) { if (!alive()) return; heard.textContent = text; if (text) sphere().kick(0.5); },
      done(text) { if (!alive()) return; over = true; ear = null; closeIt(); onPhrase(String(text || "").trim()); },
      fail(message) { if (!alive()) return; over = true; ear = null; closeIt(); onDeaf(message); },
    };
    if (!asking) show("listening", hold ? "Je t'écoute… (relâche pour envoyer)" : "Je t'écoute… (Ctrl + Espace pour arrêter)");
    open(io, hold).catch((e) => io.fail(micMessage(e)));
  }
  function dropEar() { if (ear) ear.cancel(); ear = null; }

  const micMessage = (e) => {
    const name = e && e.name;
    if (name === "NotAllowedError" || name === "SecurityError") return "Micro refusé : autorise-le dans les réglages de confidentialité de ton système.";
    if (name === "NotFoundError" || name === "OverconstrainedError") return "Aucun micro détecté. Branches-en un, puis réessaie.";
    return "Le micro ne répond pas. Réessaie dans un instant.";
  };

  // live transcription when it is set up for the Assistant, else the dictation engine
  async function choice() {
    const [o, ai] = await Promise.all([
      fetch("/api/assistant/options", { headers: { "X-Nemos": "1" } }).then((r) => r.json()),
      fetch("/api/ai").then((r) => r.json()),
    ]);
    const first = ((ai.chains || {}).dictation || []).find((x) => x.ready !== false);
    const engine = first ? first.provider : "chrome";
    if (engine === "windows" || engine === "apple") await systemSpeech();
    return (known = { live: !!o.live, engine });
  }
  // Asked beforehand: the user talks as soon as the keys are down, and the first words were lost meanwhile (#726).
  // Asked again behind each question, for the next one.
  let known = null;
  // Loaded once: a second copy, asked at the same moment, would forget the session of the first (#846).
  let speechLoad = null;
  const systemSpeech = () => window.NemosSpeech ? Promise.resolve() : speechLoad || (speechLoad = new Promise((ok, ko) => {
    const s = el("script");
    s.src = "/native-speech.js"; s.onload = ok; s.onerror = (e) => { speechLoad = null; ko(e); };
    document.head.append(s);
  }));

  // As native-speech.js's place(), which this page loads only for those who chose the system's engine.
  async function voicePlace() {
    if (!/Mac/i.test(navigator.platform)) return "free";
    try {
      const r = await fetch("/api/native-speech/here?language=" + encodeURIComponent(window.SPEECH_LOCALE || "fr-FR"), { signal: AbortSignal.timeout(3000) });
      const { here } = await r.json();
      return !r.ok || typeof here !== "boolean" ? "unknown" : here ? "here" : "free";
    } catch (_) { return "unknown"; }
  }

  async function open(io, hold) {
    const asked = choice().catch(() => known || { live: false, engine: "chrome" });
    const { live, engine } = known || await asked;
    if (!io.alive()) return;
    if (live && await openLive(io, hold)) return;
    if (engine === "windows" || engine === "apple") return openSystem(io, hold);
    // what this page knew may be old: nothing else opens before the server has said the voice may leave (#846)
    const place = await voicePlace();
    if (!io.alive()) return;
    if (place === "here") return openSystem(io, hold);
    if (place === "unknown") return io.fail("Le serveur de Nemos ne répond pas.");
    if (engine === "chrome" && SR) return openBrowser(io, hold);
    return openClip(io, hold);
  }

  // the microphone as 16 kHz mono samples
  async function mic(onSamples) {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } });
    const ctx = new AudioContext();
    if (ctx.state !== "running") ctx.resume().catch(() => {});
    const src = ctx.createMediaStreamSource(stream), node = ctx.createScriptProcessor(4096, 1, 1), ratio = ctx.sampleRate / RATE;
    node.onaudioprocess = (e) => {
      const f = e.inputBuffer.getChannelData(0), out = new Int16Array(Math.floor(f.length / ratio));
      let peak = 0;
      for (let i = 0; i < out.length; i++) {
        const a = Math.floor(i * ratio), b = Math.max(a + 1, Math.floor((i + 1) * ratio));
        let sum = 0;
        for (let j = a; j < b; j++) sum += f[j] || 0;
        const v = Math.max(-1, Math.min(1, sum / (b - a)));
        if (Math.abs(v) > peak) peak = Math.abs(v);
        out[i] = v * 0x7fff;
      }
      if (peak > 0.05) sphere().kick(Math.min(1, peak * 3));
      onSamples(out, peak);
    };
    src.connect(node);
    node.connect(ctx.destination);
    let shut = false;
    return () => {
      if (shut) return;
      shut = true;
      node.onaudioprocess = null;
      try { node.disconnect(); src.disconnect(); ctx.close(); } catch (_) {}
      stream.getTracks().forEach((t) => t.stop());
    };
  }

  // words as they are spoken (/api/live/*). false when it cannot start.
  async function openLive(io, hold) {
    let id = "", said = [], interim = "", stopped = false, pause = 0, cap = 0, chain = Promise.resolve();
    const queue = [], quit = new AbortController();
    const send = (pcm) => { chain = chain.then(() => fetch("/api/live/audio?id=" + encodeURIComponent(id), { method: "POST", headers: { "X-Nemos": "1" }, body: pcm.buffer })).catch(() => {}); };
    const tell = () => { chain = chain.then(() => post("/api/live/stop?id=" + encodeURIComponent(id))); };
    const close = await mic((pcm) => { if (stopped) return; if (id) send(pcm); else queue.push(pcm); });
    let r = null;
    try { r = await fetch("/api/live/start", { method: "POST", headers: H, signal: quit.signal, body: JSON.stringify({ language: window.SPEECH_LOCALE || "" }) }); } catch (_) {}
    if (!r || !r.ok || !r.body) { close(); return false; }
    const all = () => [...said, interim].filter(Boolean).join(" ");
    const shut = () => {
      clearTimeout(pause); clearTimeout(cap);
      close();
      if (id) tell();
      id = "";
      quit.abort();
    };
    function stop() {
      if (stopped) return;
      stopped = true;
      clearTimeout(pause);
      close();
      if (id) tell();
      cap = setTimeout(() => io.done(all()), LAST_WORDS);
    }
    function on(e) {
      if (e.type === "start") {
        id = e.id;
        queue.splice(0).forEach(send);
        if (stopped) tell();
      } else if (e.type === "interim") { interim = e.text || ""; clearTimeout(pause); io.words(all()); }
      else if (e.type === "text") {
        if (e.text) said.push(e.text);
        interim = "";
        io.words(all());
        if (stopped) return io.done(all());
        clearTimeout(pause);
        if (!hold && said.length) pause = setTimeout(stop, PAUSE);
      } else if (e.type === "end") {
        if (e.error && !all()) io.fail(e.error); else io.done(all());
      }
    }
    io.on(stop, shut);
    (async () => {
      const reader = r.body.getReader(), dec = new TextDecoder();
      let buf = "";
      try {
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          buf += dec.decode(value, { stream: true });
          let i;
          while ((i = buf.indexOf("\n\n")) >= 0) {
            const line = buf.slice(0, i);
            buf = buf.slice(i + 2);
            if (line.startsWith("data: ")) { try { on(JSON.parse(line.slice(6))); } catch (_) {} }
          }
        }
      } catch (_) {}
      io.done(all());
    })();
    return true;
  }

  // the recognition of Windows or macOS (native-speech.js, loaded only for those who chose it)
  async function openSystem(io, hold) {
    await systemSpeech();
    let id = "", interim = "", off = () => {};
    const said = [];
    const all = () => [...said, interim].filter(Boolean).join(" ");
    off = window.NemosSpeech.subscribe((e) => {
      if (!id || e.id !== id) return;
      if (e.type === "interim") { interim = e.text || ""; io.words(all()); }
      if (e.type === "final" && String(e.text || "").trim()) {
        said.push(String(e.text).trim());
        interim = "";
        io.words(all());
        if (!hold) io.done(all());
      }
      if (e.type === "stopped") io.done(all());
      if (e.type === "error") io.fail(window.NemosSpeech.message(e.code));
    });
    const r = await window.NemosSpeech.start(hold ? "dictation" : "handsfree");
    if (r.error) {
      off();
      // the voice had to stay on this Mac (#846): say it, and send nothing to the models of the list
      return window.NemosSpeech.staysHere() ? io.fail(window.NemosSpeech.message(r.code)) : openClip(io, hold);
    }
    id = r.id;
    io.on(() => { window.NemosSpeech.stop(id); setTimeout(() => io.done(all()), 2000); }, () => { off(); window.NemosSpeech.stop(id); });
  }

  // the webview's own recognition
  function openBrowser(io, hold) {
    const said = [];
    let interim = "", stopped = false, r = null;
    const all = () => [...said, interim].filter(Boolean).join(" ");
    const start = () => {
      r = new SR();
      r.lang = window.SPEECH_LOCALE || "fr-FR";
      r.continuous = hold;
      r.interimResults = true;
      r.onresult = (e) => {
        interim = "";
        for (let i = e.resultIndex; i < e.results.length; i++) {
          const t = e.results[i][0].transcript.trim();
          if (e.results[i].isFinal) said.push(t); else interim += t;
        }
        io.words(all());
      };
      r.onerror = (e) => {
        if (e.error === "not-allowed" || e.error === "service-not-allowed") io.fail(micMessage({ name: "NotAllowedError" }));
        else if (e.error === "audio-capture") io.fail(micMessage({ name: "NotFoundError" }));
        // service unreachable: the next engines of the list, through the server
        else if (e.error === "network") { r.onend = null; openClip(io, hold).catch((x) => io.fail(micMessage(x))); }
      };
      r.onend = () => {
        // while the keys are held, a pause must not end the question
        if (hold && !stopped && io.alive()) {
          // asked again: the setting may have been turned on since; what was said so far is kept
          return voicePlace().then((place) => { if (place === "free" && !stopped && io.alive()) start(); else io.done(all()); });
        }
        io.done(all());
      };
      r.start();
    };
    start();
    io.on(() => { stopped = true; try { r.stop(); } catch (_) { io.done(all()); } }, () => { r.onend = r.onresult = r.onerror = null; try { r.abort(); } catch (_) {} });
  }

  // a clip sent to the dictation engine, on release or at the pause
  async function openClip(io, hold) {
    const chunks = [], began = Date.now();
    let voiced = 0, stopped = false, close = () => {};
    async function stop() {
      if (stopped) return;
      stopped = true;
      close();
      const n = chunks.reduce((a, c) => a + c.length, 0);
      // silence is not sent: engines invent sentences from it
      if (!voiced || n < RATE * 0.4) return io.done("");
      show("thinking", "Je transcris…");
      let r = {};
      try { r = await (await fetch("/api/stt/clip", { method: "POST", headers: { "Content-Type": "audio/wav" }, body: wav(chunks, n) })).json(); }
      catch (_) { r = { error: "Le serveur de Nemos ne répond pas." }; }
      if (r.error) io.fail(r.error); else io.done(r.text);
    }
    close = await mic((pcm, peak) => {
      if (stopped) return;
      chunks.push(pcm);
      const now = Date.now();
      if (peak >= 0.02) voiced = now;
      if (now - began > LONGEST || (!hold && (voiced ? now - voiced > SILENCE : now - began > NOTHING))) stop();
    });
    io.on(stop, () => { stopped = true; close(); });
  }

  function wav(chunks, n) {
    const v = new DataView(new ArrayBuffer(44 + n * 2));
    const str = (o, t) => { for (let i = 0; i < t.length; i++) v.setUint8(o + i, t.charCodeAt(i)); };
    str(0, "RIFF"); v.setUint32(4, 36 + n * 2, true); str(8, "WAVE"); str(12, "fmt ");
    v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 1, true);
    v.setUint32(24, RATE, true); v.setUint32(28, RATE * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true);
    str(36, "data"); v.setUint32(40, n * 2, true);
    let o = 44;
    for (const c of chunks) for (const s of c) { v.setInt16(o, s, true); o += 2; }
    return new Blob([v.buffer], { type: "audio/wav" });
  }

  function onDeaf(message) {
    holding = false;
    show("idle", "");
    note("error", message);
    // one hiccup is retried in hands-free; twice in a row ends it
    if (handsFree && ++failures < 2) return void setTimeout(() => { if (handsFree && !ear && !asking) listen(false); }, 1500);
    handsFree = false;
    settle();
  }

  function onPhrase(text) {
    holding = false;
    failures = 0;
    heard.textContent = text;
    const words = window.VoiceWords;
    if (text && (words.isStop(text) || /^(arr[eê]te tout|stop tout|(stop|arr[eê]te) nemos)$/i.test(text.replace(/[.!]+$/, "")))) {
      post("/api/actions/stop", { source: "voix" });
      return end(false);
    }
    if (asking) return show("thinking", "Je réfléchis…");   // only "stop" counts while Nemos works
    // a short breath: a recognition that ends at once must not spin
    if (!text) return void setTimeout(() => { if (!holding) next(); }, 300);
    lastUse = Date.now();
    if (spokenYes && words.isYes(text)) return void sayYes(text);
    spokenYes = null;
    ask(text);
  }

  // what follows an answer: the next turn in hands-free, else home
  function next() {
    if (!active || ear) return;   // the user is already talking again
    if (handsFree) { if (!asking) listen(false); return; }
    show("idle", "");
    settle();
  }

  // Same rule as the Dialogue: "oui" is enough for a simple action, a sensitive one needs "je confirme".
  async function sayYes(text) {
    const c = spokenYes;
    if (c.sensitive && !/\bconfirme\b/i.test(text)) {
      note("system", "Action sensible : dis « je confirme » ou clique sur Confirmer.");
      await speak(T("Action sensible : dis « je confirme » ou clique sur Confirmer."));
      return next();
    }
    spokenYes = null;
    await c.confirm("voix");
    next();
  }

  // ---------- the question ----------
  function note(kind, text) {
    const d = el("div", "msg " + kind, T(text));
    d.dataset.noi18n = "";
    log.append(d);
    log.scrollTop = log.scrollHeight;
    return d;
  }

  // web addresses are clickable and always shown in full: the user sees where a link goes
  function linked(box, text) {
    const re = /\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)|https?:\/\/[^\s<>"«»)\]]+/g;
    let at = 0, m;
    while ((m = re.exec(text))) {
      const url = m[2] || m[0].replace(/[.,;:!?]+$/, "");
      box.append(text.slice(at, m.index) + (m[1] ? m[1] + " : " : ""));
      const a = el("a", "", url);
      a.href = url;
      a.target = "_blank";
      a.rel = "noreferrer";
      box.append(a);
      at = m.index + (m[2] ? m[0].length : url.length);
      re.lastIndex = at;
    }
    box.append(text.slice(at));
  }

  async function ask(text) {
    const mine = ++turn;
    asking = true;
    clearTimeout(back);
    heard.textContent = text;
    spokenYes = null;
    // a card still waiting stays on screen
    for (const c of [...log.children]) if (!c.matches(".tool-card:not(.done):not(.failed):not(.cancelled)")) c.remove();
    show("thinking", "Je réfléchis…");
    history.push({ role: "user", text });
    // the window in front goes with the question; without an answer from the host, it goes without
    await new Promise((ok) => { seen = ok; post("/api/bubble", { action: "look" }); setTimeout(ok, 8000); });
    if (mine !== turn) return;
    let r;
    try {
      r = await (await fetch("/api/assistant/chat", { method: "POST", headers: H, signal: AbortSignal.timeout(240000), body: JSON.stringify({ history, session, turn: "", voice: true }) })).json();
    } catch (_) { r = { error: "Nemos n'a pas reçu de réponse de l'IA. Réessaie dans un instant." }; }
    if (mine !== turn) return;
    asking = false;
    lastUse = Date.now();
    if (r.error) {
      history.pop();
      note("error", r.error);
      await speak(r.error);
      return mine === turn ? next() : undefined;
    }
    if (r.mood) sphere().setMood(r.mood);
    const answer = window.Cites.unspoken(r.text || "", r.cites);
    history.push({ role: "assistant", text: (r.text || "") + (r.draft ? "\n[[BROUILLON]]\n" + r.draft + "\n[[/BROUILLON]]" : "") });
    if (answer) {
      const b = el("div", "msg assistant");
      b.dataset.noi18n = "";
      linked(b, answer);
      log.append(b);
    }
    if (r.draft) draft(window.Cites.unspoken(r.draft, r.cites));
    propose(r.proposals || []);
    for (const m of r.memorized || []) note("memo", "Retenu : " + m);
    for (const m of r.forgotten || []) note("memo", "Oublié : " + m);
    for (const m of r.memoryRefused || []) note("memo", window.memoryRefusedText ? window.memoryRefusedText(m) : String(m));
    if (r.ask && window.AskCard) { log.append(window.AskCard.build(r.ask, (t) => { dropEar(); hush(); onPhrase(t); })); }
    if (r.connect) {
      const b = el("button", "pill-btn", T("Ouvrir Nemos pour brancher ce service"));
      b.type = "button";
      b.dataset.noi18n = "";
      b.addEventListener("click", () => { post("/api/assistant/settings"); });
      log.append(b);
    }
    log.scrollTop = 0;
    await speak(answer.replace(/https?:\/\/\S+/g, T("le lien")));
    if (mine === turn) next();
  }

  function draft(text) {
    const box = el("div", "voice-draft");
    box.dataset.noi18n = "";
    box.append(el("small", "muted", T("Brouillon")), el("div", "voice-draft-text", text));
    const b = el("button", "pill-btn", T("Écrire dans la fenêtre"));
    b.type = "button";
    b.addEventListener("click", async () => {
      clearTimeout(back);
      const c = await post("/api/assistant/type", { text });
      if (c.error || !c.id) note("error", c.error || "L'action a échoué.");
      else propose([c]);
    });
    box.append(b);
    log.append(box);
  }

  // the Assistant's confirmation cards, under the sphere
  function propose(list) {
    let pending = 0;
    for (const p of list) {
      const open = !p.error && !p.autoResult;
      let card = null;
      card = window.showProposal(p, {
        log,
        followUp: (c) => { if (active) ask(T(c.kind === "main" ? "C'est fait, continue." : c.kind === "guide" ? "C'est cliqué, montre-moi la suite." : "Réponds-moi avec le résultat de l'outil.")); },
        onFinish: () => {
          waiting.delete(p);
          if (card && spokenYes && spokenYes.confirm === card.confirm) spokenYes = null;
          setTimeout(settle, 0);
        },
      });
      if (!open || !card) continue;
      waiting.add(p);
      if (p.autoStart) continue;   // a guide starts by itself
      pending++;
      // a tool proposed after outside content, or typing and other sensitive gestures: see sayYes
      spokenYes = p.local ? { confirm: card.confirm, sensitive: !!(p.sensitive || p.untrusted) }
        : p.untrusted ? null : { confirm: card.confirm, sensitive: false };
    }
    // a "oui" never picks one card among several
    if (pending > 1) spokenYes = null;
  }

  // ---------- the voice ----------
  const voiceOn = () => localStorage.getItem("nemos.speak") !== "0";
  let audio = null, endSpeech = null, speech = 0;
  function hush() {
    speech++;
    if (audio) { try { audio.pause(); } catch (_) {} }
    try { speechSynthesis.cancel(); } catch (_) {}
    if (endSpeech) endSpeech();
  }
  // The "Pour te parler" list through the server, else the system voice, as in the main window.
  async function speak(text) {
    // never over the user's own words: the microphone would hear it
    if (!text || !voiceOn() || holding) return;
    hush();
    const mine = speech;
    show("speaking", "");
    let r = null;
    try { r = await fetch("/api/tts", { method: "POST", headers: H, body: JSON.stringify({ text, language: window.SPEECH_LOCALE }), signal: AbortSignal.timeout(60000) }); } catch (_) {}
    if (mine !== speech) return;
    if (r && (r.headers.get("content-type") || "").startsWith("audio/")) {
      const url = URL.createObjectURL(await r.blob());
      if (mine !== speech) return URL.revokeObjectURL(url);
      const played = await new Promise((ok) => {
        audio = new Audio(url);
        const pulse = setInterval(() => sphere().kick(0.8), 250);
        endSpeech = () => { clearInterval(pulse); endSpeech = null; ok(true); };
        audio.onended = () => endSpeech && endSpeech();
        const no = () => { clearInterval(pulse); endSpeech = null; ok(false); };
        audio.onerror = no;
        audio.play().catch(no);
      });
      URL.revokeObjectURL(url);
      if (played || mine !== speech) return;
    }
    await new Promise((ok) => {
      const u = new SpeechSynthesisUtterance(text);
      u.lang = window.SPEECH_LOCALE || "fr-FR";
      const chosen = speechSynthesis.getVoices().find((v) => v.name === localStorage.getItem("nemos.voice"));
      if (chosen) u.voice = chosen;
      u.rate = 1.05;
      // some engines never report the end
      const safety = setTimeout(() => endSpeech && endSpeech(), 4000 + text.length * 90);
      endSpeech = () => { clearTimeout(safety); endSpeech = null; ok(); };
      u.onboundary = () => sphere().kick(0.8);
      u.onend = u.onerror = () => endSpeech && endSpeech();
      speechSynthesis.speak(u);
    });
  }

  // ---------- what the host says ----------
  window.voiceEvent = (name) => {
    if (name === "ptt") {
      begin();
      handsFree = false;
      holding = true;
      hush();
      listen(true);
    } else if (name === "release") {
      if (holding && ear) ear.stop();
    } else if (name === "handsfree") {
      begin();
      handsFree = true;
      holding = false;
      hush();
      if (!asking) listen(false);
    } else if (name === "tap") {
      if (handsFree || (active && !holding)) end(true);
    } else if (name === "seen") {
      if (seen) seen();
    } else if (name === "stop") {
      end(false);
    }
  };
  choice().catch(() => {});   // Nemos still starting: the first question asks
  window.voiceActive = () => active;
  window.voiceEnd = () => end(true);
  $("voice-x").addEventListener("click", () => end(true));
})();
