// The home (Réunions, "Aujourd'hui") leads to what shapes Nemos's answers: three plain bands, each to its settings.
(() => {
  const home = document.getElementById("notes-home");
  if (!home) return;
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const box = el("div", "home-bands");
  for (const [section, name, text, label, anchor] of [
    ["profil", "Mémoire", "Ce que Nemos a retenu de toi, et ce qu'il doit oublier.", "Voir la mémoire", "memory-budget"],
    ["connecteurs", "Connecteurs", "Branche tes services une fois : Notion, e-mail, Slack…", "Voir les connecteurs"],
    ["skills", "Skills", "Les expertises que Nemos et tes agents prennent au besoin.", "Voir les skills"],
  ]) {
    const band = el("div", "home-band"), words = el("div"), go = el("button", "pill-btn", label);
    words.append(el("strong", "", name), el("p", "muted small", text));
    go.type = "button";
    go.addEventListener("click", () => {
      window.openSetup("", section);
      const at = anchor && document.getElementById(anchor);
      if (at) at.scrollIntoView({ block: "center" });
    });
    band.append(words, go);
    box.append(band);
  }
  home.append(box);
})();
