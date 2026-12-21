// The host calls showPanel(state) again and again: the page may not be loaded the first time.
(() => {
  const $ = (id) => document.getElementById(id);
  const post = (path, body) => fetch(path, {
    method: "POST", headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: JSON.stringify(body || {}),
  }).catch(() => {});
  const act = (action) => post("/api/bubble", { action });

  let state = null;
  const clock = (ms) => {
    const s = Math.max(0, Math.round(ms / 1000)), two = (n) => String(n).padStart(2, "0");
    return (s >= 3600 ? Math.floor(s / 3600) + ":" + two(Math.floor(s / 60) % 60) : Math.floor(s / 60)) + ":" + two(s % 60);
  };

  // the circle, and what to do under it: above when there is no room, inside a very tall control
  function guide({ x, y, w, h, text }) {
    const k = window.devicePixelRatio, pad = 8, ring = $("ring").style, label = $("label");
    [x, y, w, h] = [x / k, y / k, w / k, h / k];
    Object.assign(ring, { left: x - pad + "px", top: y - pad + "px", width: w + 2 * pad + "px", height: h + 2 * pad + "px" });
    label.textContent = text;
    let top = y + h + 2 * pad;
    if (top + label.offsetHeight > innerHeight) top = y - 2 * pad - label.offsetHeight;
    if (top < 0) top = Math.max(0, y + pad);
    label.style.top = top + "px";
    label.style.left = Math.max(0, Math.min(x - pad, innerWidth - label.offsetWidth)) + "px";
  }

  // the sphere near the text cursor while dictating
  let sphere = null, turning = 0;
  function caret({ state, level, text }) {
    if (!sphere) sphere = new window.JarvisSphere($("ball"), 90);
    const busy = state === "transcribing" ? "thinking" : "listening";
    if (sphere.mode !== busy) sphere.setMode(busy);
    sphere.volT = Math.max(level, sphere.volT * 0.8);
    sphere.dirty = true;
    $("caret").className = state;
    const label = $("caret").querySelector("span");
    if (label.textContent !== text) label.textContent = text;
    if (!turning) turning = setInterval(() => { if (!sphere.still.matches) { sphere.rotY += 0.045; sphere.dirty = true; } }, 40);
  }

  function tick() {
    if (!state || !state.endsAt) return;
    const left = state.endsAt - Date.now();
    $("clock").textContent = clock(left);
    $("left").textContent = clock(left) + state.texts.left;
    $("bar").firstElementChild.style.width = Math.min(100, Math.max(0, 100 * (1 - left / (state.endsAt - state.startedAt)))) + "%";
  }

  window.showPanel = (s) => {
    state = s;
    for (const id of ["guide", "caret", "timer", "reminder"]) $(id).hidden = id !== s.kind;
    if (s.kind === "guide") return guide(s);
    if (s.kind === "caret") return caret(s);
    const t = s.texts;
    if (s.kind === "timer") {
      $("head").textContent = $("stop").classList.contains("armed") ? t.again : t.head;
      $("step").textContent = $("step").title = t.step;
      $("done").title = t.done; $("stop").title = t.stop;
      $("done").hidden = s.current < 0;
    } else {
      for (const id of ["intro", "task", "current", "back", "need", "note"]) $(id).textContent = t[id];
      if (document.activeElement === document.body) $("back").focus();
    }
    tick();
  };
  setInterval(tick, 1000);

  $("done").addEventListener("click", () => post("/api/focus/step", { index: state.current, done: true }));
  // a second click within 3 s ends the session
  $("stop").addEventListener("click", () => {
    if ($("stop").classList.contains("armed")) return post("/api/focus/stop");
    $("stop").classList.add("armed");
    $("head").textContent = state.texts.again;
    setTimeout(() => $("stop").classList.remove("armed"), 3000);
  });
  $("step").addEventListener("click", () => act("open"));
  $("timer").addEventListener("pointerdown", (e) => { if (e.button === 0 && !e.target.closest("button")) act("focus-drag"); });
  $("caret").addEventListener("click", () => act("caret-click"));
  $("back").addEventListener("click", () => act("focus-back"));
  $("need").addEventListener("click", () => act("focus-snooze"));
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && state && state.kind === "reminder") act("focus-back"); });
  document.addEventListener("contextmenu", (e) => e.preventDefault());
})();
