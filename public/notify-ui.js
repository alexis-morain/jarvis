// Phone notifications on ntfy (#524, after #222): Settings > Notifications, backed by notify.js on the server.
// Receive only. Server, topic and optional token live in MES_CLES.txt and are never shown here in full.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Jarvis ne répond pas. Réessaie dans un instant." }; }
  }
  const EVENTS = [["summary", "ntfy-ev-summary"], ["command", "ntfy-ev-command"], ["card", "ntfy-ev-card"]];
  let data = { ntfy: {}, events: {} };
  const events = () => ({ summary: $("ntfy-ev-summary").checked, command: $("ntfy-ev-command").checked, card: $("ntfy-ev-card").checked });
  function msg(text, warn) { const m = $("ntfy-msg"); m.className = warn ? "warn" : "ok-msg"; m.textContent = text || ""; }
  function render() {
    const n = data.ntfy || {};
    $("ntfy-state").textContent = n.configured ? T("Réglé : topic " + n.topicHint + " sur " + n.server + (n.hasToken ? ", avec jeton" : "")) : T("Pas encore réglé.");
    if (document.activeElement !== $("ntfy-server")) $("ntfy-server").value = n.server || "https://ntfy.sh";
    $("ntfy-topic").placeholder = n.configured ? T("Laisser vide pour garder le topic actuel") : "jarvis-…";
    $("ntfy-token").placeholder = n.hasToken ? T("Laisser vide pour garder le jeton, « - » pour le retirer") : "tk_…";
    $("ntfy-test").hidden = $("ntfy-remove").hidden = !n.configured;
    for (const [k, id] of EVENTS) $(id).checked = !!(data.events && data.events[k]);
  }
  async function load() {
    const d = await api("GET", "/api/notify");
    if (!d || d.error) return;
    data = { ntfy: d.ntfy || {}, events: d.events || {} };
    render();
  }
  $("ntfy-gen").addEventListener("click", async () => {
    const r = await api("GET", "/api/notify/ntfy/topic");
    if (r.topic) { $("ntfy-topic").type = "text"; $("ntfy-topic").value = r.topic; msg(T("Abonne-toi à ce topic dans l'appli ntfy, puis Enregistrer.")); }
  });
  $("ntfy-save").addEventListener("click", async () => {
    msg("");
    const r = await api("PUT", "/api/notify/ntfy", { server: $("ntfy-server").value, topic: $("ntfy-topic").value, token: $("ntfy-token").value });
    if (r.error) { msg(T(r.error), true); return; }
    $("ntfy-topic").value = ""; $("ntfy-topic").type = "password"; $("ntfy-token").value = "";
    data = { ntfy: r.ntfy || {}, events: r.events || data.events };
    render();
    msg("✓ Enregistré");
  });
  $("ntfy-test").addEventListener("click", async () => {
    msg(T("Envoi…"));
    const r = await api("POST", "/api/notify/ntfy/test");
    if (r.error) msg(T(r.error), true); else msg(T("✓ Envoyé : regarde ton téléphone."));
  });
  $("ntfy-remove").addEventListener("click", async () => {
    const r = await api("DELETE", "/api/notify/ntfy");
    if (!r.error) { data = { ntfy: r.ntfy || {}, events: r.events || data.events }; render(); msg(""); }
  });
  for (const [k, id] of EVENTS) {
    $(id).addEventListener("change", async () => {
      const r = await api("PUT", "/api/notify/settings", { events: events() });
      if (r.error) { msg(T(r.error), true); data.events = { ...data.events, [k]: !$(id).checked }; render(); return; }
      data.events = r.events || events();
    });
  }
  window.loadNotify = load;
  load();
})();
