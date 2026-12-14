// "Connecter le MCP" card: the model answered that it needs a service it cannot reach ([[CONNECTER_MCP: nom]], mcp.js):
// a server added but not connected ("off"), or a well-known service with no server at all ("missing", #345).
// One button opens the main window's connector settings, the other sends the request again once it is plugged in.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

  const sentence = (connect) => T(connect.kind === "missing"
    ? "Jarvis n'a pas encore accès à « " + connect.name + " ». Ajoute son serveur MCP dans les réglages, puis reprends ta demande."
    : "Le serveur MCP « " + connect.name + " » n'est pas connecté. Tu peux l'activer ou le tester dans les réglages.");

  // connect: { name, kind }; onOpen() opens the settings, onRetry() (optional) sends the request again
  function build(connect, onOpen, onRetry) {
    const card = el("div", "msg connect-card");
    card.append(el("div", "connect-head", T("Un service manque")), el("div", "connect-msg", sentence(connect)));
    const row = el("div", "connect-actions");
    if (onOpen) {
      const b = el("button", "chip", T(connect.kind === "missing" ? "Ajouter le service" : "Ouvrir les réglages"));
      b.type = "button";
      b.addEventListener("click", onOpen);
      row.append(b);
    }
    if (onRetry) {
      const r = el("button", "chip", T("C'est branché : reprendre ma demande"));
      r.type = "button";
      r.addEventListener("click", () => { r.disabled = true; onRetry(); });
      row.append(r);
    }
    if (row.children.length) card.append(row);
    return card;
  }
  window.ConnectCard = { build, text: sentence };
})();
