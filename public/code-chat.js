// The "Conversation" view of a Code session: the same session as the terminal, shown as a chat. The server reads the
// harness's own file; what is sent is typed into its terminal, which keeps running behind.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // what was said stays as it is
  const button = (cls, text, act) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", act); return b; };
  const KEY = "nemos.codeView";

  let session = "", live = false;
  let wanted = localStorage.getItem(KEY) === "chat";
  let shown = false;          // the chat is on screen
  let version = "", drawn = [], commands = null, matches = [], picked = 0, sending = false, choice = false, seq = 0, timer = 0;
  const drafts = new Map();   // session -> what is typed and not sent yet

  // ---- the page ----
  const detail = $("code-detail"), head = detail.querySelector(".code-detail-actions");
  const views = el("div", "code-views");
  views.setAttribute("role", "group");
  views.setAttribute("aria-label", "Affichage de la session");
  const asTerm = button("code-view-tab", "Terminal", () => choose(false));
  const asChat = button("code-view-tab", "Conversation", () => choose(true));
  views.append(asTerm, asChat);
  head.prepend(views);
  const why = el("p", "muted small code-chat-why");
  why.setAttribute("role", "status");
  why.hidden = true;
  const box = el("div", "code-chat");
  box.hidden = true;
  const log = el("div", "code-chat-log");
  log.setAttribute("role", "log");
  log.setAttribute("aria-label", "Conversation");
  log.tabIndex = 0;
  const banner = el("div", "code-chat-choice");
  banner.setAttribute("role", "alert");
  banner.hidden = true;
  const bannerText = el("span", "", "L'outil de code attend un choix dans son terminal.");
  const bannerTool = own("code", "code-chat-choice-tool");
  banner.append(bannerText, bannerTool, button("pill-btn", "Voir le terminal", () => { wanted = false; apply(); window.CodeView.focus(); }));
  const state = el("p", "muted small code-chat-state");
  state.setAttribute("role", "status");
  const menu = el("ul", "code-chat-menu");
  menu.id = "code-chat-menu";
  menu.setAttribute("role", "listbox");
  menu.setAttribute("aria-label", "Commandes disponibles");
  menu.hidden = true;
  const input = el("textarea", "code-chat-input");
  input.rows = 1;
  input.placeholder = "Ton message — « / » pour les commandes";
  input.setAttribute("aria-label", "Ton message");
  input.setAttribute("aria-controls", menu.id);
  const sendBtn = button("pill-btn primary", "Envoyer", send);
  const row = el("div", "code-chat-row");
  row.append(input, sendBtn);
  box.append(log, banner, state, menu, row);
  detail.insertBefore(box, $("code-term"));
  detail.insertBefore(why, box);

  // ---- which view ----
  function choose(chat) {
    wanted = chat;
    localStorage.setItem(KEY, chat ? "chat" : "term");
    why.hidden = true;
    apply();
    if (!chat) window.CodeView.focus();
    else if (shown) input.focus();
  }
  function apply() {
    if (!wanted) set(false);
    asTerm.setAttribute("aria-pressed", String(!shown));
    asChat.setAttribute("aria-pressed", String(shown));
    if (wanted) poll();
  }
  function set(on) {
    shown = on;
    box.hidden = !on;
    detail.classList.toggle("chat", on);
    asTerm.setAttribute("aria-pressed", String(!on));
    asChat.setAttribute("aria-pressed", String(on));
  }

  // ---- what the session file says ----
  async function poll() {
    clearTimeout(timer);
    if (!wanted || !session || $("code").hidden) return;
    const id = session, mine = ++seq;
    let d = null;
    try {
      const r = await fetch("/api/code/chat?session=" + encodeURIComponent(id) + "&version=" + version, { headers: { "X-Nemos": "1" } });
      if (r.ok) d = await r.json();
    } catch (_) {}
    if (mine !== seq || id !== session || !wanted) return;
    if (d && d.available === false) {
      set(false);
      why.textContent = T(d.why);
      why.hidden = false;
      return;
    }
    if (d) {
      if (!shown) {
        const typing = $("code-term").contains(document.activeElement) || document.activeElement === document.body || document.activeElement === asChat;
        set(true);
        log.scrollTop = log.scrollHeight;
        if (typing) input.focus();
      }
      live = !!d.live;
      choice = !!d.choice;
      if (d.items) { version = d.version; draw(d.items); }
      banner.hidden = !choice;
      const pending = [...drawn].reverse().find((x) => x.item.status === "run");
      bannerTool.textContent = choice && pending ? pending.item.name + (pending.item.detail ? " · " + pending.item.detail : "") : "";
      sendBtn.disabled = !live || choice || sending;
      working(d.state);
    }
    timer = setTimeout(poll, 1000);
  }
  function working(now) {
    if (sending) return;
    const text = !live ? T("L'outil de code est arrêté.") : now === "running" ? T("L'outil de code travaille…") : "";
    if (state.dataset.error) return;
    if (state.textContent !== text) state.textContent = text;
  }
  function say(text, error) {
    state.textContent = text || "";
    state.classList.toggle("code-load-error", !!error);
    if (error) state.dataset.error = "1"; else delete state.dataset.error;
  }

  function formatted(text) {
    const d = own("div", "md code-chat-md");
    if (window.answerHtml) d.innerHTML = window.answerHtml(text);
    else { d.textContent = text; d.classList.add("plain"); }
    return d;
  }
  function copy(text) {
    const b = button("link-btn code-chat-copy", "Copier", () => navigator.clipboard.writeText(text).then(() => { b.textContent = T("Copié"); }).catch(() => {}));
    return b;
  }
  const STATUS = { run: ["…", "En cours"], ok: ["✓", "Terminée"], error: ["✕", "Erreur"] };
  function node(item) {
    if (item.kind === "user") { const d = own("div", "code-chat-msg user", item.text); return d; }
    if (item.kind === "assistant") { const d = el("div", "code-chat-msg assistant"); d.append(formatted(item.text), copy(item.text)); return d; }
    if (item.kind === "compact") return el("p", "code-chat-note muted small", "La conversation a été résumée ici.");
    const d = el("div", "code-chat-tool " + item.status);
    const [mark, label] = STATUS[item.status] || STATUS.run;
    const sign = own("span", "code-chat-tool-mark", mark);
    sign.title = T(label);
    sign.setAttribute("aria-label", T(label));
    d.append(sign, own("strong", "", item.name), own("code", "", item.detail || ""));
    if (!item.draft) return d;
    const card = el("div", "code-chat-msg assistant draft");
    card.append(d, formatted(item.draft), copy(item.draft));
    return card;
  }
  // only what changed is drawn again: a selection and the reading position stay
  function draw(items) {
    const bottom = log.scrollHeight - log.scrollTop - log.clientHeight < 60;
    if (!items.length) {
      drawn = [];
      log.replaceChildren(el("p", "code-chat-note muted small", "Aucun message pour l'instant. Si l'outil demande quelque chose au démarrage, réponds-lui dans le terminal."));
      return;
    }
    if (!drawn.length) log.replaceChildren();
    items.forEach((item, i) => {
      const sig = JSON.stringify(item), old = drawn[i];
      if (old && old.sig === sig) return;
      const n = node(item);
      if (old) old.node.replaceWith(n); else log.append(n);
      drawn[i] = { item, sig, node: n };
    });
    for (const x of drawn.splice(items.length)) x.node.remove();
    if (bottom) log.scrollTop = log.scrollHeight;
  }

  // ---- "/": the commands ----
  async function suggest() {
    const typed = /^\/(\S*)$/.exec(input.value);
    if (!typed) { closeMenu(); return; }
    if (!commands) {
      const id = session;
      try {
        const r = await fetch("/api/code/chat/commands?session=" + encodeURIComponent(id), { headers: { "X-Nemos": "1" } });
        const d = await r.json();
        if (id !== session) return;
        commands = d.commands || [];
      } catch (_) { return; }
      return suggest();
    }
    const q = typed[1].toLowerCase();
    const starts = commands.filter((c) => c.name.slice(1).toLowerCase().startsWith(q));
    matches = [...starts, ...commands.filter((c) => !starts.includes(c) && c.name.toLowerCase().includes(q))];
    picked = 0;
    drawMenu();
  }
  function drawMenu() {
    menu.replaceChildren(...matches.map((c, i) => {
      const li = el("li", i === picked ? "on" : "");
      li.id = "code-chat-cmd-" + i;
      li.setAttribute("role", "option");
      li.setAttribute("aria-selected", String(i === picked));
      // a command of the user's or the project's describes itself: not translated
      li.append(own("strong", "", c.name), c.scope ? own("span", "muted", c.about) : el("span", "muted", c.about));
      if (c.scope) li.append(el("em", "muted", c.scope));
      li.addEventListener("pointerdown", (e) => { e.preventDefault(); complete(i); });
      return li;
    }));
    menu.hidden = !matches.length;
    if (matches.length) {
      input.setAttribute("aria-activedescendant", "code-chat-cmd-" + picked);
      menu.children[picked].scrollIntoView({ block: "nearest" });
    } else input.removeAttribute("aria-activedescendant");
  }
  function closeMenu() { matches = []; menu.hidden = true; input.removeAttribute("aria-activedescendant"); }
  function complete(i) {
    input.value = matches[i].name + " ";
    closeMenu();
    grow();
    input.focus();
  }

  // ---- the message ----
  function grow() {
    input.style.height = "auto";
    input.style.height = Math.min(input.scrollHeight + 2, 220) + "px";
  }
  async function send() {
    const text = input.value.trim(), id = session;
    if (!text || sending || !live || choice) return;
    sending = true;
    sendBtn.disabled = true;
    closeMenu();
    say(T("Envoi…"));
    let failed = "";
    try {
      const r = await fetch("/api/code/chat/send", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ id, text }) });
      if (!r.ok) failed = T((await r.json()).error || "Impossible de joindre le moteur de Nemos.");
    } catch (_) { failed = T("Impossible de joindre le moteur de Nemos."); }
    sending = false;
    if (!failed) drafts.delete(id);
    if (id !== session) return;
    if (failed) { say(failed, true); return; }
    say("");
    input.value = "";
    grow();
    log.scrollTop = log.scrollHeight;
    poll();
  }
  input.addEventListener("input", () => { drafts.set(session, input.value); if (state.dataset.error) say(""); grow(); suggest(); });
  input.addEventListener("blur", closeMenu);
  input.addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    if (!menu.hidden) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); picked = (picked + (e.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length; drawMenu(); return; }
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeMenu(); return; }
      // Enter on a command already written in full sends it
      if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey && input.value !== matches[picked].name)) { e.preventDefault(); complete(picked); return; }
    }
    if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); send(); }
  });

  window.CodeChat = {
    // the session shown, or nothing: called each time code.js draws it
    update(s) {
      const id = s ? s.id : "";
      if (id !== session) {
        session = id;
        version = ""; drawn = []; commands = null; choice = false; live = false;
        seq++;
        log.replaceChildren();
        banner.hidden = true;
        why.hidden = true;
        say("");
        input.value = drafts.get(id) || "";
        closeMenu();
        set(false);
        if (id && wanted) { poll(); setTimeout(grow, 0); }
      } else if (id && wanted && !shown) poll();
    },
    // coming back to the Code view
    refresh: poll,
    // the field to write in, while the chat is on screen
    field: () => (shown ? input : null),
    insert(text) {
      input.setRangeText(text, input.selectionStart, input.selectionEnd, "end");
      drafts.set(session, input.value);
      grow();
      input.focus();
    },
  };
  set(false);
})();
