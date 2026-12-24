// The open-book links to the online documentation (nemos-suite/docs): the left bar opens its home, the settings the page of the section shown.
// Plain links: platform.js opens them in the default browser. The documentation exists in French (/fr/) and in English (every other language).
(() => {
  const PAGES = {
    // the apps, by their id in app-settings.js
    reunion: "meetings/record/", dialogue: "chat/talk/", code: "code/sessions/", focus: "focus/stay-focused/", assistant: "computer/assistant/", dictee: "dictation/dictate/",
    // the other sections of the settings, by data-sec; one without a page opens the home
    profil: "chat/memory/", voix: "help/shortcuts/", agenda: "meetings/calendar/", fournisseurs: "start/choose-your-ai/", ia: "models/lists/", skills: "agents/skills/",
    connecteurs: "services/connect/", donnees: "data/where-your-data-goes/", studios: "computer/studios/", pc: "computer/permissions/",
  };
  window.docsLink = (id, page) => { document.getElementById(id).href = "https://docs.nemos-suite.com/" + (LANG === "fr" ? "fr/" : "") + (PAGES[page] || ""); };
  for (const id of ["docs-left", "docs-setup", "docs-app"]) window.docsLink(id);
})();
