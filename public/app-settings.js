// Settings > Apps: each app's own AI settings (its models and its prompt), in the window that follows them.
// The Assistant and the dictation have no tab of their own: this is where they are found, the Assistant with a button to open it.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const APPS = [
    { id: "reunion", name: "Réunion", text: "Enregistre tes réunions et retrouve la transcription et des notes claires." },
    { id: "dialogue", name: "Dialogue", text: "Parle à Nemos ou écris-lui : il répond et agit pour toi." },
    { id: "code", name: "Code", text: "Discute avec ton outil de code (Claude Code, Codex, OpenCode…) dans tes dossiers, sans quitter Nemos." },
    { id: "focus", name: "Focus", text: "Découpe une tâche en étapes et reste concentré, minuteur compris." },
    { id: "assistant", name: "Assistant", text: "Montre-lui ta fenêtre pour rédiger un brouillon." },
    { id: "dictee", name: "Dictée", text: "Tiens Ctrl + Win dans une autre appli : Nemos écrit et nettoie ce que tu dictes." },
  ];
  // The Assistant (#251): the desktop host captures the window used before Nemos and opens the Assistant's window;
  // in a plain browser a popup, where the user captures the screen. question: words said after its name (#247).
  window.openAssistant = async (question) => {
    const r = await fetch("/api/assistant/open", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ question: question || "" }) }).then((x) => x.json()).catch(() => ({}));
    if (r.error) alert(r.error);
    else if (r.popup) window.open("/assistant.html", "nemos-assistant", "popup,width=440,height=640");
  };
  window.openAppSettings = async (id) => {
    $("setup").hidden = true;   // one window at a time
    $("app-settings").hidden = false;
    $("app-settings-title").textContent = id === "reunion" ? T("Réglages de l'app Réunions") : T("Réglages IA de l'app") + " · " + T(APPS.find((a) => a.id === id).name);
    window.MeetingSend.show(id === "reunion");
    window.MeetingConsent.show(id === "reunion");
    await window.ChainUi.mountAppPrompts($("app-model-editor"), id);
  };
  $("app-settings-x").addEventListener("click", () => { $("app-settings").hidden = true; });
  $("app-settings").addEventListener("click", (e) => { if (e.target === $("app-settings")) $("app-settings").hidden = true; });

  for (const c of APPS) {
    const li = document.createElement("li"), info = document.createElement("div"), name = document.createElement("strong"), text = document.createElement("div"), acts = document.createElement("div");
    li.className = "tool-item";
    name.textContent = T(c.name);
    text.className = "muted small";
    text.textContent = T(c.text);
    info.append(name, text);
    acts.className = "row";
    const act = (label, fn) => { const b = document.createElement("button"); b.type = "button"; b.className = "link-btn"; b.textContent = label; b.setAttribute("aria-label", T(label) + " : " + T(c.name)); b.addEventListener("click", fn); acts.append(b); };
    if (c.id === "assistant") act("Ouvrir", () => window.openAssistant());
    act("Régler", () => { if (c.id !== "code") return window.openAppSettings(c.id); $("setup").hidden = true; window.openCodeSettings(); });
    li.append(info, acts);
    $("apps-list").append(li);
  }
})();
