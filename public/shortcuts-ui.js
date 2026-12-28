// Settings > Voix > Keyboard shortcuts: the keys for talking to Nemos and dictating, held or hands-free (#349, #625).
// The keys are recorded here, in the page; the server checks them and writes raccourcis.json, which the desktop host rereads.
(function () {
  const $ = (id) => document.getElementById(id);
  const t = (s) => (window.tr ? window.tr(s) : s);
  const box = $("shortcuts-box");
  if (!box) return;

  // The shortcuts (#625), named as in the first-launch guide. The Assistant's Alt + Windows is gone: Ctrl + click on the sphere opens it.
  const ROWS = [
    { field: "dialog", name: "Parler à Nemos", desc: "Maintiens les touches, parle, relâche : le Dialogue s'ouvre et Nemos te répond.", canBeOff: true },
    { field: "dialogfree", name: "Parler à Nemos en mode mains libres", desc: "Le Dialogue s'ouvre et Nemos t'écoute sans que tu tiennes les touches. Un simple appui l'arrête.", canBeOff: true },
    { field: "talk", name: "Dictée", desc: "Maintiens les touches et parle : le texte s'écrit dans le champ où tu es, dans une autre appli comme dans Nemos (Focus, Assistant, Dialogue, note)." },
    { field: "handsfree", name: "Dictée en mode mains libres", desc: "Dicte en continu dans le champ où tu es, sans tenir les touches. Un simple appui l'arrête.", canBeOff: true },
    { field: "selection", name: "Demander sur le texte sélectionné", desc: "Sélectionne un texte dans une autre appli, puis appuie : l'Assistant te le montre, et tu choisis de le corriger, le traduire, le résumer ou l'expliquer. Rien ne part vers l'IA avant ton choix.", canBeOff: true, outside: true },
  ];
  // Wayland keeps the keys of the other apps to itself: they work in Nemos's window only (#177).
  const IN_NEMOS = {
    talk: "Maintiens les touches et parle : le texte s'écrit dans le champ de Nemos où tu es (Focus, Dialogue, note).",
    handsfree: "Dicte en continu dans le champ de Nemos où tu es, sans tenir les touches. Un simple appui l'arrête.",
  };
  const SHOWN = { Ctrl: "Ctrl", Alt: "Alt", Shift: "Maj", Win: "Windows", Space: "Espace" };
  let state = { shortcuts: {}, defaults: {} };
  let capture = null;

  const label = (s) => (s ? s.split("+").map((k) => (window.macKey && window.macKey(k)) || t(SHOWN[k] || k)).join(" + ") : t("Désactivé"));
  const msg = (text, ok) => { const m = $("shortcuts-msg"); m.className = ok ? "ok-msg" : "warn"; m.textContent = text; };

  function render() {
    box.innerHTML = "";
    const inside = state.available === false;
    for (const r of ROWS) {
      if (inside && r.outside) continue;   // it reads another app: nothing to do in Nemos's window
      const row = document.createElement("div");
      row.style.cssText = "margin: 10px 0";
      const head = document.createElement("div");
      head.className = "row";
      head.style.cssText = "align-items: center; gap: 8px; flex-wrap: wrap";
      const name = document.createElement("strong");
      name.textContent = r.name;
      name.style.minWidth = "8em";
      const key = document.createElement("button");
      key.type = "button";
      key.className = "pill-btn";
      key.dataset.noi18n = "";
      const recording = capture && capture.field === r.field;
      key.textContent = recording ? (capture.seen.length ? label(capture.seen.join("+")) + " …" : t("Appuie sur les touches… (Échap pour annuler)")) : label(state.shortcuts[r.field]);
      key.setAttribute("aria-label", t("Changer le raccourci") + " : " + t(r.name));
      if (recording) key.classList.add("primary");
      key.addEventListener("click", () => (recording ? stop() : start(r.field)));
      head.append(name, key);
      if (state.shortcuts[r.field] !== state.defaults[r.field]) {
        const def = document.createElement("button");
        def.type = "button";
        def.className = "link-btn";
        def.textContent = "Par défaut";
        def.addEventListener("click", () => save(r.field, state.defaults[r.field]));
        head.append(def);
      }
      if (r.canBeOff && state.shortcuts[r.field]) {
        const off = document.createElement("button");
        off.type = "button";
        off.className = "link-btn";
        off.textContent = "Désactiver";
        off.addEventListener("click", () => save(r.field, ""));
        head.append(off);
      }
      const desc = document.createElement("p");
      desc.className = "muted small";
      desc.style.margin = "4px 0 0";
      desc.textContent = (inside && IN_NEMOS[r.field]) || r.desc;
      row.append(head, desc);
      box.append(row);
    }
    for (const fn of listeners) fn();
  }
  // The first-launch guide (welcome.js) shows the same shortcuts and records new keys through this file.
  const listeners = new Set();

  async function load() {
    try {
      state = await (await fetch("/api/shortcuts")).json();
      $("shortcuts-na").hidden = state.available !== false;
      // elsewhere than on Linux, only a plain browser has no keys of its own
      if (window.NEMOS_OS !== "linux") $("shortcuts-na").querySelector("p").textContent = t("Dans un navigateur, ces raccourcis ne marchent que quand cette page est au premier plan. Pour les avoir depuis toutes les applis, ouvre l'application Nemos.");
      render();
    } catch (_) {}
  }

  async function save(field, value) {
    try {
      const r = await fetch("/api/shortcuts", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ [field]: value }) });
      const d = await r.json();
      if (d.error) return msg(d.error, false);
      state.shortcuts = d.shortcuts;
      msg("✓ Raccourci enregistré.", true);
    } catch (_) {
      msg("Impossible d'enregistrer.", false);
    } finally {
      render();
    }
  }

  const pause = (on) => fetch("/api/shortcuts/pause", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ on }) }).catch(() => {});

  function start(field) {
    stop();
    capture = { field, held: new Set(), released: new Set(), seen: [], trigger: "", double: false, bad: false };
    capture.timer = setTimeout(stop, 15000);
    msg("", true);
    pause(true);
    render();
  }

  function stop() {
    if (!capture) return;
    clearTimeout(capture.timer);
    capture = null;
    pause(false);
    render();
  }

  // e.code names the physical key, whatever the keyboard layout: "" for keys to ignore, null for keys not allowed.
  function token(e) {
    const c = e.code || "";
    let m;
    if (/^Control/.test(c)) return "Ctrl";
    if (/^Alt/.test(c)) return "Alt";
    if (/^Shift/.test(c)) return "Shift";
    if (/^(Meta|OS)/.test(c)) return "Win";
    if ((m = c.match(/^Key([A-Z])$/))) return m[1];
    if ((m = c.match(/^Digit([0-9])$/))) return m[1];
    if (/^F([1-9]|1[0-9]|2[0-4])$/.test(c)) return c;
    if (c === "Space") return "Space";
    if (!c || c === "Unidentified") return "";
    return null;
  }

  function finish() {
    const c = capture;
    stop();
    if (c.bad) return msg("Touche non prise en charge : utilise Ctrl, Alt, Maj, Windows, une lettre, un chiffre, Espace ou F1 à F24.", false);
    const keys = c.double ? [...c.seen.filter((k) => k !== c.trigger), c.trigger, c.trigger] : c.seen;
    save(c.field, keys.join("+"));
  }

  window.addEventListener("keydown", (e) => {
    if (!capture) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.code === "Escape" && !capture.held.size) return stop();
    if (e.repeat) return;
    const k = token(e);
    if (k === "") return;
    if (k === null) { capture.bad = true; return; }
    if (capture.held.has(k)) return;
    // the same key pressed again while the others stay down: a double press
    if (capture.released.has(k) && capture.held.size) { capture.double = true; capture.trigger = k; }
    capture.held.add(k);
    if (!capture.seen.includes(k)) capture.seen.push(k);
    render();
  }, true);

  window.addEventListener("keyup", (e) => {
    if (!capture) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const k = token(e);
    if (!k) { if (k === null && !capture.held.size) finish(); return; }
    capture.held.delete(k);
    capture.released.add(k);
    if (!capture.held.size && (capture.seen.length || capture.bad)) finish();
  }, true);

  window.addEventListener("blur", stop);

  // ---------- the shortcuts inside Nemos's window, where the system keeps the keys (Wayland, #177) ----------
  // A browser page cannot see the keyboard of other apps, so these work only while Nemos's window is in front.
  // Same rules as the desktop host (hotkeys.rs) (hold = talk, double press = hands-free, a press stops either),
  // and the same orders, posted to /api/hotkey: app.js gets them through its events exactly as from the desktop host.
  const HOLD_MS = 250, DOUBLE_MS = 450;
  const IS_MOD = (k) => k === "Ctrl" || k === "Alt" || k === "Shift" || k === "Win";
  const L = { down: new Set(), combo: "", holding: false, used: false, lastTap: 0, continuous: false, timer: null };
  let queue = Promise.resolve();
  // in order: dictate-field must reach the page before dictate-start, ptt-start before ptt-stop
  const send = (action) => {
    queue = queue.then(() => fetch("/api/hotkey", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ action }), signal: AbortSignal.timeout(5000) }).catch(() => {}));
  };
  const localOn = () => state.available === false && !!state.shortcuts.talk;
  function parsed(field) {
    const v = state.shortcuts[field];
    if (!v) return null;
    const keys = v.split("+");
    const double = keys.length > 1 && keys[keys.length - 1] === keys[keys.length - 2];
    if (double) keys.pop();
    return { keys, trigger: keys[keys.length - 1], double };
  }
  const sameKeys = (keys) => keys.length === L.down.size && keys.every((k) => L.down.has(k));
  const FIELDS = ["talk", "handsfree", "dialog", "dialogfree"];
  const HOLDS = ["talk", "dialog"];
  const matching = () => FIELDS.find((f) => { const p = parsed(f); return p && sameKeys(p.keys); }) || "";
  const partOfAny = () => FIELDS.some((f) => { const p = parsed(f); return p && [...L.down].every((k) => p.keys.includes(k)); });
  function setContinuous(on) {
    if (L.continuous === on) return;
    L.continuous = on;
    send(on ? "continuous-dictation-on" : "continuous-dictation-off");
  }
  // talk = dictation into the field in front (#347), dialog = talking to Nemos (#349)
  function beginHold(field) {
    L.holding = true;
    if (field === "talk") { send("dictate-field"); send("dictate-start"); } else send("ptt-start");
  }
  function endHold() {
    L.holding = false;
    send("ptt-stop");
  }
  function handsFree(field) {
    if (field === "handsfree") { send("dictate-field"); setContinuous(true); } else send("handsfree-on");
  }
  // The flags of each event say which modifiers are really down: a key released while the window was elsewhere is dropped.
  // On a Mac, keys pressed with ⌘ send no keyup: they go when ⌘ does.
  function resync(e) {
    const flags = { Ctrl: e.ctrlKey, Alt: e.altKey, Shift: e.shiftKey, Win: e.metaKey };
    for (const k of [...L.down]) if (IS_MOD(k) && !flags[k]) L.down.delete(k);
    if (!e.metaKey && window.NEMOS_OS === "mac") for (const k of [...L.down]) if (!IS_MOD(k)) L.down.delete(k);
  }
  function reset() {
    clearTimeout(L.timer);
    if (L.holding) endHold();
    L.down.clear(); L.combo = ""; L.used = false; L.lastTap = 0;
  }
  window.addEventListener("keydown", (e) => {
    if (!localOn() || capture || e.repeat) return;
    const k = token(e) || (e.code ? "#" + e.code : "");
    if (!k) return;
    resync(e);
    if (L.down.has(k)) return;
    L.down.add(k);
    // any key added ends a hold in progress (the user went on to another shortcut)
    clearTimeout(L.timer);
    if (L.holding) endHold();
    L.combo = matching();
    if (!L.combo) { if (!partOfAny()) { L.used = true; L.lastTap = 0; } return; }
    L.used = false;
    // a new press of the dictation keys ends continuous dictation: neither a hold nor a tap
    const dictKeys = (f) => { const p = parsed(f); return !!p && sameKeys(p.keys); };
    if (L.continuous && (dictKeys("talk") || dictKeys("handsfree"))) { setContinuous(false); L.used = true; return; }
    const hold = HOLDS.find((f) => dictKeys(f));
    if (hold) L.timer = setTimeout(() => { if (!L.used && dictKeys(hold)) beginHold(hold); }, HOLD_MS);
  }, true);
  window.addEventListener("keyup", (e) => {
    if (!localOn() || capture) return;
    const k = token(e) || (e.code ? "#" + e.code : "");
    if (!L.down.has(k)) { resync(e); return; }
    const pressed = L.combo, wasHold = L.holding;
    clearTimeout(L.timer);
    L.down.delete(k);
    L.combo = "";
    if (wasHold) endHold();
    if (L.used || wasHold || !pressed) {
      L.lastTap = 0;
      resync(e);
      if (!L.down.size) L.used = false;
      return;
    }
    const pressedKeys = parsed(pressed).keys;
    const same = (f) => { const p = parsed(f); return !!p && p.keys.length === pressedKeys.length && p.keys.every((x) => pressedKeys.includes(x)); };
    const tapField = ["handsfree", "dialogfree"].find(same) || "";
    // a short press of the dictation or talking keys stops hands-free listening on the page
    if (HOLDS.includes(pressed) || tapField) send("ctrlwin-tap");
    const now = Date.now(), tap = tapField && parsed(tapField);
    if (tap && !tap.double) { L.lastTap = 0; handsFree(tapField); }
    else if (tap && k === tap.trigger && L.down.size === tap.keys.length - 1) {
      if (now - L.lastTap < DOUBLE_MS) { L.lastTap = 0; handsFree(tapField); } else L.lastTap = now;
    } else L.lastTap = 0;
    resync(e);
    if (!L.down.size) L.used = false;
  }, true);
  window.addEventListener("blur", reset);

  // Loaded when Settings > Voix is shown, so a change made by hand in the file shows up.
  const sec = box.closest(".set-sec");
  if (sec) new MutationObserver(() => { if (!sec.hidden) load(); else stop(); }).observe(sec, { attributes: true, attributeFilter: ["hidden"] });
  load();
  window.ShortcutsUi = {
    ROWS, label, load,
    state: () => state,
    recording: () => (capture ? { field: capture.field, seen: capture.seen.slice() } : null),
    record: start, cancel: stop, pause,
    subscribe(fn) { listeners.add(fn); return () => listeners.delete(fn); },
  };
})();
