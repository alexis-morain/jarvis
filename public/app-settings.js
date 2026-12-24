// Settings > Réglages d'app: each app's settings in place, one sub-entry per app. The same panel moves into the
// #app-settings window when the settings are opened from an app, so its ids exist once.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  // `inspired`: only projects the repository's issues, discussions or README name; [name, address, file of /logos]; without a file, its initial.
  const APPS = [
    { id: "reunion", name: "Réunion", text: "Enregistre tes réunions et retrouve la transcription et des notes claires.", inspired: [
      ["Granola", "https://www.granola.ai", "inspired/granola.png"], ["Meetily", "https://github.com/Zackriya-Solutions/meetily", "inspired/meetily.png"], ["anarlog", "https://github.com/fastrepl/anarlog", "inspired/anarlog.png"],
      ["Fathom", "https://www.fathom.ai", "inspired/fathom.png"], ["Jamie", "https://www.meetjamie.ai", "inspired/jamie.png"]] },
    { id: "dialogue", name: "Dialogue", text: "Parle à Nemos ou écris-lui : il répond et agit pour toi.", inspired: [
      ["Hermes Agent", "https://github.com/NousResearch/hermes-agent", "inspired/hermes.png"], ["Open WebUI", "https://github.com/open-webui/open-webui", "inspired/open-webui.png"],
      ["Williams", "https://github.com/nyawuwe/williams", "inspired/williams.png"], ["OpenBot", "https://github.com/CopilotKit/OpenBot", "inspired/openbot.png"]] },
    { id: "code", name: "Code", text: "Discute avec ton outil de code (Claude Code, Codex, OpenCode…) dans tes dossiers, sans quitter Nemos.", inspired: [
      ["Claude Code", "https://claude.com/claude-code", "claude.svg"], ["OpenCode", "https://github.com/anomalyco/opencode", "inspired/opencode.svg"]] },
    { id: "focus", name: "Focus", text: "Découpe une tâche en étapes et reste concentré, minuteur compris.", inspired: [] },
    { id: "assistant", name: "Assistant", text: "Montre-lui ta fenêtre pour rédiger un brouillon.", inspired: [
      ["Skydive", "https://community.openai.com/t/meet-skydive-use-your-computer-at-the-speed-of-thought/1431315"],
      ["Freefall", "https://github.com/walidboulanouar/freefall", "inspired/freefall.svg"], ["Opensky", "https://github.com/saadkamal/opensky", "inspired/opensky.svg"]] },
    { id: "dictee", name: "Dictée", text: "Tiens Ctrl + Win dans une autre appli : Nemos écrit et nettoie ce que tu dictes.", inspired: [
      ["Wispr Flow", "https://wisprflow.ai", "inspired/wispr.png"], ["Handy", "https://github.com/cjpais/Handy", "inspired/handy.png"], ["OpenWhispr", "https://github.com/OpenWhispr/openwhispr", "inspired/openwhispr.svg"]] },
  ];
  const appOf = (id) => APPS.find((a) => a.id === id) || APPS[0];
  // The Assistant (#251): the desktop host captures the window used before Nemos and opens the Assistant's window;
  // in a plain browser a popup, where the user captures the screen. question: words said after its name (#247).
  window.openAssistant = async (question) => {
    const r = await fetch("/api/assistant/open", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ question: question || "" }) }).then((x) => x.json()).catch(() => ({}));
    if (r.error) alert(r.error);
    else if (r.popup) window.open("/assistant.html", "nemos-assistant", "popup,width=440,height=640");
  };

  const panel = $("app-panel"), modal = $("app-settings"), modalBox = modal.querySelector(".modal-box");
  const section = document.querySelector('.set-sec[data-sec="apps"]'), title = $("app-sec-title"), lead = $("app-sec-lead"), sub = $("set-app-sub");
  let current = appOf(localStorage.getItem("nemos.setupApp")).id;

  // The Code app's settings are code.js's window: its content is borrowed while they show here.
  const codeModal = $("code-settings"), codeBox = codeModal.querySelector(".modal-box");
  const codeParts = [...codeBox.children].filter((c) => !c.matches(".modal-x, h2"));
  const codeSaved = el("p", "ok-msg");
  codeSaved.setAttribute("role", "status");
  function returnCode() {
    if (codeParts[0].parentElement !== codeBox) codeBox.append(...codeParts);
  }
  let saving = false;
  $("code-settings-save").addEventListener("click", () => { saving = true; codeSaved.textContent = ""; });
  // code.js closes its window once saved: in place, that is the only sign of success
  new MutationObserver(() => {
    if (saving && codeModal.hidden && $("app-code").contains($("code-settings-save"))) codeSaved.textContent = T("✓ Enregistré.");
    if (codeModal.hidden) saving = false;
  }).observe(codeModal, { attributes: true, attributeFilter: ["hidden"] });

  function inspired(app) {
    const box = $("app-inspired");
    box.replaceChildren();
    if (!app.inspired.length) return;
    const ul = el("ul", "inspired-list");
    for (const [name, url, logo] of app.inspired) {
      const a = el("a");
      a.href = url; a.target = "_blank"; a.rel = "noopener"; a.dataset.noi18n = ""; a.setAttribute("aria-label", name);
      let mark;
      if (logo) { mark = el("img", "inspired-mark"); mark.src = "/logos/" + logo; mark.alt = ""; }
      else { mark = el("span", "inspired-mark", name[0].toUpperCase()); mark.setAttribute("aria-hidden", "true"); }
      const tip = el("span", "inspired-name", name);   // shown on hover and on keyboard focus
      tip.setAttribute("aria-hidden", "true");
      a.append(mark, tip);
      const li = el("li");
      li.append(a);
      ul.append(li);
    }
    box.append(el("h4", "", "Inspiré de"), ul);
  }

  function fill(id) {
    const app = appOf(id), ChainUi = window.ChainUi;
    returnCode();
    codeSaved.textContent = "";
    window.MeetingSend.show(id === "reunion");
    window.MeetingConsent.show(id === "reunion");
    $("app-focus").hidden = id !== "focus";
    $("app-syntheses").hidden = id !== "reunion";
    $("app-harnais").hidden = id !== "code";
    if (id === "reunion") window.loadTemplates();
    // a fresh holder each time: a slower, earlier fill then writes into a detached one
    const extras = el("div"), editor = el("div");
    $("app-extras").replaceChildren(extras);
    $("app-model-editor").replaceChildren(editor);
    $("app-code").replaceChildren();
    if (id === "assistant") {
      const open = el("button", "pill-btn", "Ouvrir l'Assistant");
      open.type = "button";
      open.addEventListener("click", () => window.openAssistant());
      extras.append(open);
    }
    if (id === "reunion" || id === "assistant") {
      const x = el("div");
      extras.append(x);
      ChainUi.mountAppExtras(x, id);
    }
    if (id === "code") {
      $("app-code").append(...codeParts, codeSaved);
      window.openCodeSettings();
      codeModal.hidden = true;
      window.loadHarnais();
    } else ChainUi.mountAppPrompts(editor, id);
    inspired(app);
  }

  const mark = () => { for (const b of sub.children) b.classList.toggle("on", b.dataset.app === current); };
  function pick(id) {
    current = appOf(id).id;
    localStorage.setItem("nemos.setupApp", current);
  }
  // called by showSetupSection (app.js) when the section shows
  function show() {
    unfold(true);
    const app = appOf(current);
    title.textContent = T(app.name);
    lead.textContent = T(app.text);
    section.append(panel);
    window.docsLink("docs-setup", current);
    mark();
    fill(current);
  }
  // the list of the apps opens with the section; a second click on it folds the list
  const fold = document.querySelector('#set-nav [data-sec="apps"]');
  function unfold(open) { sub.hidden = !open; fold.setAttribute("aria-expanded", String(open)); }
  fold.addEventListener("click", (e) => { if (!section.hidden) { e.stopPropagation(); unfold(sub.hidden); } });
  window.AppSettings = { pick, show };

  for (const c of APPS) {
    const b = el("button", "", c.name);
    b.type = "button";
    b.dataset.app = c.id;
    b.addEventListener("click", () => { pick(c.id); window.openSetup("", "apps"); });
    sub.append(b);
  }
  // leaving the section or the settings gives the Code window its content back
  new MutationObserver(() => { if (section.hidden) { returnCode(); for (const b of sub.children) b.classList.remove("on"); } }).observe(section, { attributes: true, attributeFilter: ["hidden"] });
  new MutationObserver(() => { if ($("setup").hidden) returnCode(); }).observe($("setup"), { attributes: true, attributeFilter: ["hidden"] });

  // opened from an app: the same settings, in their own window
  window.openAppSettings = (id) => {
    $("setup").hidden = true;   // one window at a time
    returnCode();
    modalBox.append(panel);
    modal.hidden = false;
    window.docsLink("docs-app", id);
    $("app-settings-title").textContent = id === "reunion" ? T("Réglages de l'app Réunions") : T("Réglages de l'app") + " · " + T(appOf(id).name);
    fill(id);
  };
  $("app-settings-x").addEventListener("click", () => { modal.hidden = true; });
  modal.addEventListener("click", (e) => { if (e.target === modal) modal.hidden = true; });
})();
