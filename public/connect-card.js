// "Connecter le MCP" card: the model answered that it needs a service whose MCP server is added but not
// connected ([[CONNECTER_MCP: nom]], mcp.js). The button opens the main window's connector settings.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

  const sentence = (connect) => T("Le serveur MCP « " + connect.name + " » n'est pas connecté. Tu peux l'activer ou le tester dans les réglages.");

  // connect: { name }; onOpen() is called when the button is clicked
  function build(connect, onOpen) {
    const card = el("div", "msg connect-card");
    card.append(el("div", "connect-head", T("Un service manque")), el("div", "connect-msg", sentence(connect)));
    if (onOpen) {
      const b = el("button", "chip", T("Ouvrir les réglages"));
      b.type = "button";
      b.addEventListener("click", onOpen);
      card.append(b);
    }
    return card;
  }
  window.ConnectCard = { build, text: sentence };
})();
