// Jarvis opens the apps (#313): the server validated [[OUVRIR_APP: app | demande]] and answers openApp
// with its reply; this routes it on the page. app.js calls AppLaunch.handle once per Dialogue reply.
(() => {
  // Réunion opens on the meeting (already resolved by the server), then the request runs in it.
  async function reunion(id, ask) {
    if (window.showView) window.showView("notes");
    if (!id || !window.openMeeting) { if (ask && window.askMeeting) await window.askMeeting(ask); return; }
    if (await window.openMeeting(id) && ask && window.askMeeting) await window.askMeeting(ask);
  }

  async function handle(o) {
    if (!o || !o.app) return;
    const ask = String(o.ask || "");
    if (o.app === "reunion") return reunion(String(o.id || ""), ask);
    // Focus: the form filled from the request starts it when a task was said (focus-ui.js).
    if (o.app === "focus") {
      if (window.openFocus) window.openFocus();
      if (ask && window.WakeWords && window.prefillFocus) window.prefillFocus(window.WakeWords.splitFocus(ask));
      return;
    }
    if (o.app === "assistant" && window.openAssistant) window.openAssistant(ask);
  }

  window.AppLaunch = { handle };
})();
