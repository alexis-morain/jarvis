// The interface of the App Code: how a session is shown. Three conversations (code-chat.js) and the harness's own
// terminal. Chosen from the session, the arrival screen or the settings, and kept in this page's storage like the theme.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const KEY = "nemos.codeInterface";
  const LIST = [
    { id: "claire", name: "Claire", about: "Une page aérée, les actions repliées sous chaque réponse. Proche de Claude Desktop." },
    { id: "atelier", name: "Atelier", about: "Chaque action dans son cadre, les fichiers modifiés déjà ouverts. Proche d'OpenChamber." },
    { id: "compacte", name: "Compacte", about: "Un fil serré, une ligne par action, pour en voir plus d'un coup. Proche de T3 Code." },
    { id: "terminal", name: "Terminal", about: "L'affichage d'origine de l'outil de code." },
  ];
  const valid = (id) => LIST.some((x) => x.id === id);
  // before this choice existed, "nemos.codeView" was only written by a click on "Terminal" or "Conversation"
  const get = () => {
    const id = localStorage.getItem(KEY);
    return valid(id) ? id : localStorage.getItem("nemos.codeView") === "term" ? "terminal" : "claire";
  };
  const nameOf = (id) => LIST.find((x) => x.id === id).name;

  const watchers = [];
  const tell = () => { for (const f of watchers) f(get()); };
  function set(id) {
    if (!valid(id) || id === get()) return;
    localStorage.setItem(KEY, id);
    tell();
  }
  // the choice made in another window
  addEventListener("storage", (e) => { if (e.key === null || e.key === KEY) tell(); });

  // the cards to choose from: one radio each, so the arrow keys work; `group` names them apart
  function picker(group) {
    const box = el("div", "code-look-list");
    box.setAttribute("role", "radiogroup");
    box.setAttribute("aria-label", "Interface de l'app Code");
    for (const x of LIST) {
      const card = el("label", "code-look"), radio = el("input"), text = el("span", "code-look-text"), picture = el("span", "code-look-picture " + x.id);
      radio.type = "radio"; radio.name = group; radio.value = x.id;
      radio.addEventListener("change", () => set(x.id));
      picture.setAttribute("aria-hidden", "true");
      picture.append(...Array.from({ length: 5 }, () => el("i")));
      text.append(el("strong", "", x.name), el("span", "muted small", x.about));
      card.append(radio, picture, text);
      box.append(card);
    }
    const show = () => { for (const r of box.querySelectorAll("input")) r.checked = r.value === get(); };
    show();
    watchers.push(show);
    return box;
  }

  // a button that says the current interface and opens the cards
  function menu(group) {
    const d = el("details", "code-more code-look-menu"), s = el("summary", "pill-btn"), current = el("span"), list = el("div", "code-more-list");
    s.append(el("span", "", "Interface"), current);
    list.append(picker(group));
    d.append(s, list);
    const show = () => { current.textContent = T(nameOf(get())); };
    show();
    watchers.push(show);
    document.addEventListener("click", (e) => { if (!d.contains(e.target)) d.open = false; });
    document.addEventListener("keydown", (e) => { if (e.key === "Escape" && d.open) { e.stopPropagation(); d.open = false; s.focus(); } }, true);
    return d;
  }

  document.querySelector("#code-detail .code-detail-actions").prepend(menu("code-look-session"));
  $("code-start-look").append(menu("code-look-start"));
  $("code-look-settings").append(picker("code-look-settings"));

  window.CodeInterface = { get, onChange: (f) => watchers.push(f) };
})();
