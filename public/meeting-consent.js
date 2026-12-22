// "Prévenir les participants": while a note records, a line offers the message to paste in the call's chat.
// The text and whether to offer it live in reglages.json (meetingConsent), set in the Réunions app's settings.
(() => {
  const DEFAULT = "Pour information, je prends des notes de cette réunion avec Jarvis, qui transcrit ce qui se dit. Dites-moi si vous préférez que je ne le fasse pas.";
  const t = (s) => (window.tr ? window.tr(s) : s);
  const $ = (id) => document.getElementById(id);
  let conf = { text: "", hide: false };
  let noteId = "", recording = false;
  const done = new Set();   // notes where the line was used or closed
  const message = () => conf.text || t(DEFAULT);
  const put = (patch) => fetch("/api/settings", {
    method: "PUT", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ meetingConsent: { ...conf, ...patch } }), signal: AbortSignal.timeout(10000),
  }).then((r) => r.json()).then((s) => { conf = s.meetingConsent || conf; return true; }).catch(() => false);

  function render() {
    $("consent-line").hidden = conf.hide || !recording || !noteId || done.has(noteId);
  }
  function update(id, mine) {
    noteId = id || "";
    recording = !!mine;
    render();
  }
  fetch("/api/settings", { signal: AbortSignal.timeout(10000) }).then((r) => r.json())
    .then((s) => { if (s.meetingConsent) conf = s.meetingConsent; render(); }).catch(() => {});

  $("consent-copy").addEventListener("click", async () => {
    const b = $("consent-copy");
    try {
      await navigator.clipboard.writeText(message());
      b.textContent = "✓ Copié";
      const id = noteId;
      setTimeout(() => { done.add(id); b.textContent = "Copier le message"; render(); }, 2000);
    } catch (_) { b.textContent = "Copie impossible."; }
  });
  $("consent-x").addEventListener("click", () => { done.add(noteId); render(); });
  $("consent-never").addEventListener("click", async () => {
    conf.hide = true;
    render();
    await put({ hide: true });
  });

  // Settings > Réunions app
  async function show(on) {
    const root = $("meeting-consent");
    root.hidden = !on;
    root.innerHTML = "";
    if (!on) return;
    try { const s = await (await fetch("/api/settings", { signal: AbortSignal.timeout(10000) })).json(); if (s.meetingConsent) conf = s.meetingConsent; } catch (_) {}
    const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
    const body = el("textarea");
    body.rows = 3; body.maxLength = 1000; body.value = message(); body.setAttribute("data-noi18n", "");
    body.setAttribute("aria-label", t("Message aux participants"));
    const offer = el("input");
    offer.type = "checkbox"; offer.checked = !conf.hide;
    const offerRow = el("label", "check-row");
    offerRow.append(offer, " ", el("span", "", "Le proposer quand j'enregistre une réunion"));
    const msg = el("span", "ok-msg");
    msg.setAttribute("role", "status");
    const say = (ok) => { msg.className = ok ? "ok-msg" : "warn"; msg.textContent = ok ? "✓ Enregistré" : "Impossible de joindre le moteur de Jarvis."; };
    const save = el("button", "pill-btn primary", "Enregistrer");
    save.type = "button";
    save.addEventListener("click", async () => {
      const text = body.value.trim();
      say(await put({ text: text === t(DEFAULT) ? "" : text, hide: !offer.checked }));
      render();
    });
    const reset = el("button", "link-btn", "Revenir au texte de Jarvis");
    reset.type = "button";
    reset.addEventListener("click", async () => { say(await put({ text: "" })); body.value = message(); });
    const foot = el("div", "svc-foot");
    foot.append(save, reset, msg);
    root.append(el("h3", "", "Prévenir les participants"),
      el("p", "muted small", "Le message à coller dans le chat de la visio quand tu enregistres une réunion. Demande l'accord des participants avant d'enregistrer."),
      body, offerRow, foot);
  }

  window.MeetingConsent = { update, show };
})();
