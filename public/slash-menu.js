// "/" in the Dialogue: the savoir-faire, to start a message with one ("/compte-rendu …"). The server opens it before
// the model answers (skills_store::called), so a name typed in full works without this menu.
(() => {
  // The ones whose name starts with what is typed, then those that only contain it.
  function find(skills, text) {
    const typed = /^\/([^\s/]*)$/.exec(text);
    if (!typed) return [];
    const plain = (s) => String(s || "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    const q = plain(typed[1]);
    const usable = skills.filter((s) => !s.blocked);
    const starts = usable.filter((s) => s.id.startsWith(q));
    return [...starts, ...usable.filter((s) => !starts.includes(s) && (s.id + " " + plain(s.name)).includes(q))];
  }
  window.SlashMenu = { find };
  const input = document.getElementById("text-input");
  if (!input) return;

  const menu = document.createElement("ul");
  menu.id = "slash-menu";
  menu.className = "code-chat-menu slash-menu";
  menu.setAttribute("role", "listbox");
  menu.setAttribute("aria-label", (window.tr || ((s) => s))("Savoir-faire"));
  menu.hidden = true;
  input.closest(".composer-wrap").append(menu);
  input.setAttribute("aria-controls", menu.id);

  let matches = [], picked = 0, skills = null;
  const typed = () => input.value.trim();
  function close() { matches = []; menu.hidden = true; input.removeAttribute("aria-activedescendant"); }
  function draw() {
    menu.replaceChildren(...matches.map((s, i) => {
      const li = document.createElement("li"), name = document.createElement("strong"), about = document.createElement("span");
      li.id = "slash-" + i;
      li.className = i === picked ? "on" : "";
      li.setAttribute("role", "option");
      li.setAttribute("aria-selected", String(i === picked));
      li.dataset.noi18n = "";
      name.textContent = "/" + s.id;
      about.className = "muted";
      about.textContent = s.description || s.name;
      li.append(name, about);
      li.addEventListener("pointerdown", (e) => { e.preventDefault(); choose(i); });
      return li;
    }));
    menu.hidden = !matches.length;
    if (!matches.length) { input.removeAttribute("aria-activedescendant"); return; }
    input.setAttribute("aria-activedescendant", "slash-" + picked);
    menu.children[picked].scrollIntoView({ block: "nearest" });
  }
  function choose(i) {
    const name = "/" + matches[i].id;
    close();
    input.value = name;
    input.focus();
    document.execCommand("insertText", false, " ");   // a space set through `value` would be trimmed
    close();
  }
  async function suggest() {
    if (!typed().startsWith("/")) { skills = null; close(); return; }
    // read once per "/": a savoir-faire made since then is in the list
    if (!skills) {
      const mine = skills = [];
      try {
        const r = await fetch("/api/skills", { headers: { "X-Nemos": "1" } });
        const items = (await r.json()).items || [];
        if (skills !== mine) return;
        skills = items;
      } catch (_) { skills = null; return; }
    }
    if (!typed().startsWith("/")) return;
    matches = input.value.length > typed().length && /\s$/.test(input.value) ? [] : find(skills, typed());
    picked = 0;
    draw();
  }
  input.addEventListener("input", suggest);
  input.addEventListener("blur", close);
  // before the box's own Enter, which sends
  input.parentElement.addEventListener("keydown", (e) => {
    if (menu.hidden || e.isComposing || e.target !== input) return;
    const stop = () => { e.preventDefault(); e.stopPropagation(); };
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { stop(); picked = (picked + (e.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length; draw(); }
    else if (e.key === "Escape") { stop(); close(); }
    else if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey && typed() !== "/" + matches[picked].id)) { stop(); choose(picked); }
  }, true);
})();
