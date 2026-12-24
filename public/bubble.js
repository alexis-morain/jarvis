// The small sphere's page: a click opens Nemos, Ctrl + click the Assistant, dragging moves it, right click its menu.
// While it listens or answers (voice.js), a click ends the exchange instead.
(() => {
  const canvas = document.getElementById("sphere");
  const sphere = new window.NemosSphere(canvas, 220);
  window.bubbleSphere = sphere;
  const send = (action) => fetch("/api/bubble", {
    method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ action }),
  }).catch(() => {});

  let from = null;
  canvas.addEventListener("pointerdown", (e) => { if (e.button === 0) from = [e.screenX, e.screenY]; });
  canvas.addEventListener("pointermove", (e) => {
    // while it listens, it stays where it is: its place is not the user's choice then
    if (!from || window.voiceActive() || Math.hypot(e.screenX - from[0], e.screenY - from[1]) <= 4) return;
    from = null;   // the system moves the window from here on
    send("drag");
  });
  canvas.addEventListener("pointerup", (e) => {
    if (!from || e.button !== 0) return;
    from = null;
    if (window.voiceActive()) return window.voiceEnd();
    send(e.ctrlKey ? "assistant" : "open");
  });
  document.addEventListener("contextmenu", (e) => { e.preventDefault(); send("menu"); });

  // called by the host: continuous dictation (green ring), meeting being recorded (the sphere turns)
  let turning = 0;
  window.setBubble = (dictating, recording) => {
    document.body.classList.toggle("dictating", dictating);
    const on = (dictating || recording) && !sphere.still.matches;
    if (on && !turning) turning = setInterval(() => { sphere.rotY += 0.045; sphere.dirty = true; }, 40);
    if (!on) { clearInterval(turning); turning = 0; }
  };
})();
