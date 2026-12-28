// A Code session shown as a conversation, in the interface chosen in code-interface.js: the same session as the
// terminal. The server reads the harness's own file; what is sent is typed into its terminal, which keeps running
// behind, and the menus it shows there become buttons (code-menu-screen.js).
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };   // what was said stays as it is
  const button = (cls, text, act) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", act); return b; };
  const SVG = (d) => { const s = el("span", "code-tool-icon"); s.setAttribute("aria-hidden", "true"); s.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">' + d + "</svg>"; return s; };

  let session = "", live = false;
  let look = window.CodeInterface.get();
  let peek = false;           // a look at the terminal, without changing the interface
  let folder = "";
  const chat = () => look !== "terminal" && !peek;
  let shown = false;          // the chat is on screen
  let version = "", drawn = [], commands = null, matches = [], picked = 0, sending = false, choice = false, answered = 0, seq = 0, timer = 0;
  let waiting = null;         // the message just sent, until the harness writes it in its file
  const unfolded = new Map(); // what the user opened or closed: it stays so when the item is drawn again
  const drafts = new Map();   // session -> what is typed and not sent yet

  // ---- the page ----
  const detail = $("code-detail"), head = detail.querySelector(".code-detail-actions");
  const peekBtn = button("pill-btn code-peek", "Terminal", () => {
    peek = !peek;
    why.hidden = true;
    apply();
    if (peek) window.CodeView.focus(); else if (shown) input.focus();
  });
  head.prepend(peekBtn);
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
  const bannerText = el("strong", "", "L'outil de code attend ta réponse.");
  const bannerAsk = own("pre", "code-chat-ask"), bannerAnswers = el("div", "code-chat-answers");
  const toTerminal = button("link-btn", "Répondre dans le terminal", () => { peek = true; apply(); window.CodeView.focus(); });
  banner.append(bannerText, bannerAsk, bannerAnswers, toTerminal);
  const state = el("p", "muted small code-chat-state");
  state.setAttribute("role", "status");
  const menu = el("ul", "code-chat-menu");
  menu.id = "code-chat-menu";
  menu.setAttribute("role", "listbox");
  menu.setAttribute("aria-label", "Commandes disponibles");
  menu.hidden = true;
  const input = el("textarea", "code-chat-input");
  input.rows = 1;
  input.placeholder = "Ton message, ou « / » pour les commandes";
  input.setAttribute("aria-label", "Ton message");
  input.setAttribute("aria-controls", menu.id);
  const sendBtn = button("pill-btn primary", "Envoyer", send);
  const composer = el("div", "code-chat-composer");
  const foot = detail.querySelector(".code-foot");
  composer.append(menu, input);
  composer.addEventListener("click", (e) => { if (e.target === composer || e.target === foot) input.focus(); });
  box.append(log, banner, state, composer);
  detail.insertBefore(box, $("code-term"));
  detail.insertBefore(why, box);

  // ---- which view ----
  function apply() {
    if (!chat()) set(false);
    else if (session) { set(true); poll(); }
    buttons();
  }
  function set(on) {
    shown = on;
    box.hidden = !on;
    detail.classList.toggle("chat", on);
    detail.dataset.look = look;
    // one set of buttons: under the terminal, or in the message's frame
    if (on) { if (foot.parentElement !== composer) { composer.append(foot); foot.append(sendBtn); } }
    else if (foot.parentElement !== detail) { sendBtn.remove(); detail.append(foot); }
  }
  function buttons() {
    peekBtn.hidden = look === "terminal";
    peekBtn.textContent = T(peek ? "Revenir à la conversation" : "Terminal");
    peekBtn.title = peek ? "" : T("Voir le terminal de cette session");
  }
  window.CodeInterface.onChange((id) => {
    if (id === look) return;
    look = id;
    peek = false;
    why.hidden = true;
    forget();
    apply();
    if (session && !chat()) window.CodeView.focus();
  });
  // everything is drawn again from the next answer
  function forget() {
    version = ""; drawn = [];
    log.replaceChildren();
  }

  // ---- what the session file says ----
  async function poll() {
    clearTimeout(timer);
    if (!chat() || !session || $("code").hidden) return;
    const id = session, mine = ++seq;
    let d = null;
    try {
      const r = await fetch("/api/code/chat?session=" + encodeURIComponent(id) + "&version=" + version, { headers: { "X-Nemos": "1" } });
      if (r.ok) d = await r.json();
    } catch (_) {}
    if (mine !== seq || id !== session || !chat()) return;
    if (d && d.available === false) {
      set(false);
      why.textContent = T(d.why);
      why.hidden = false;
      peekBtn.hidden = true;
      return;
    }
    if (d) {
      if (!shown) set(true);
      live = !!d.live;
      // the harness's file says it a few seconds after the screen
      choice = !!d.choice && !window.CodeMenuScreen.closed(window.CodeView.screen());
      if (d.items) { version = d.version; draw(d.items); }
      echo(d.state);
      ask();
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
    state.classList.toggle("busy", live && now === "running");
  }
  function say(text, error) {
    state.textContent = text || "";
    state.classList.toggle("code-load-error", !!error);
    state.classList.remove("busy");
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

  // ---- the harness's menu, as buttons ----
  let menuShown = "";
  function ask() {
    const m = choice ? window.CodeMenuScreen.read(window.CodeView.screen()) : null;
    const pending = drawn.flatMap((x) => x.block.items).filter((x) => x.status === "run").pop();
    const sig = choice ? JSON.stringify([m, pending && pending.id]) : "";
    // a key was just pressed: the same menu is not offered twice in a row
    if (sig === menuShown && !(answered && Date.now() - answered > 3000)) return;
    const back = banner.contains(document.activeElement), bottom = atBottom();
    menuShown = sig;
    answered = 0;
    banner.hidden = !choice;
    bannerAnswers.replaceChildren();
    if (!choice) { if (back) input.focus(); return; }
    bannerAsk.textContent = m && m.text ? m.text : pending ? pending.name + (pending.detail ? " · " + pending.detail : "") : "";
    bannerAsk.hidden = !bannerAsk.textContent;
    bannerAnswers.append(...(m ? m.answers : []).map((a) => {
      const b = button("code-chat-answer", "", () => answer(a, m));
      if (a.key) b.append(own("kbd", "", a.key));
      b.append(own("span", "", a.label));
      if (a.about) b.append(own("small", "muted", a.about));
      return b;
    }));
    // the banner takes its room from the conversation: the last lines stay in view
    if (bottom) log.scrollTop = log.scrollHeight;
  }
  function answer(a, m) {
    // the screen may have moved on since it was drawn: the key would answer another question
    const now = window.CodeMenuScreen.read(window.CodeView.screen());
    if (!now || JSON.stringify(now) !== JSON.stringify(m)) { menuShown = ""; ask(); return; }
    for (const b of bannerAnswers.children) b.disabled = true;
    answered = Date.now();
    if (a.key) window.CodeView.press(a.key); else walk(m.answers.indexOf(a), m, session);
    input.focus();
  }
  // a list without numbers: the arrows, then Enter once the screen shows the cursor on this answer
  async function walk(to, m, id) {
    const steps = to - m.cursor;
    if (steps) window.CodeView.press((steps > 0 ? "\x1b[B" : "\x1b[A").repeat(Math.abs(steps)));
    for (let i = 0; i < 40 && id === session; i++) {
      const now = window.CodeMenuScreen.read(window.CodeView.screen());
      if (now && now.cursor === to && now.answers[to].label === m.answers[to].label) { answered = Date.now(); window.CodeView.press("\r"); return; }
      await new Promise((done) => setTimeout(done, 50));
    }
  }

  // ---- the items ----
  const STATUS = { run: ["…", "En cours"], ok: ["✓", "Terminée"], error: ["✕", "Erreur"] };
  const ICONS = [
    [/^(bash|shell|exec|local_shell)/i, '<path d="m5 8 4 4-4 4"/><path d="M12 16h7"/>'],
    [/^(edit|write|multiedit|notebookedit|apply_patch)/i, '<path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>'],
    [/^(read|notebookread)/i, '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>'],
    [/^(grep|glob|ls|toolsearch)/i, '<circle cx="11" cy="11" r="6"/><path d="m20 20-4.5-4.5"/>'],
    [/^web/i, '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>'],
  ];
  const iconOf = (name) => SVG((ICONS.find(([re]) => re.test(name)) || [0, '<circle cx="12" cy="12" r="3"/>'])[1]);
  // a path of the session's folder is shown from that folder
  const near = (text) => (folder && text.startsWith(folder) && /[\\/]/.test(text[folder.length] || "") ? text.slice(folder.length + 1) : text);

  function fold(key, open, cls) {
    const d = el("details", cls);
    d.open = unfolded.has(key) ? unfolded.get(key) : open;
    // "toggle" also comes from the line above: only a change is the user's
    let was = d.open;
    d.addEventListener("toggle", () => { if (d.open !== was) { was = d.open; unfolded.set(key, was); } });
    return d;
  }
  function changed(change) {
    const a = change.old ? change.old.split("\n") : [], b = change.new ? change.new.split("\n") : [];
    let from = 0, end = 0;
    while (from < a.length && from < b.length && a[from] === b[from]) from++;
    while (end < a.length - from && end < b.length - from && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
    const pre = own("pre", "code-tool-change");
    pre.dir = "ltr";
    const line = (cls, sign, text) => pre.append(el("span", cls, sign + " " + text + "\n"));
    a.slice(0, from).forEach((t) => line("", " ", t));
    a.slice(from, a.length - end).forEach((t) => line("del", "−", t));
    b.slice(from, b.length - end).forEach((t) => line("add", "+", t));
    a.slice(a.length - end).forEach((t) => line("", " ", t));
    return pre;
  }
  function tool(item) {
    const [mark, label] = STATUS[item.status] || STATUS.run, full = item.input || item.output || item.change;
    const d = full ? fold("tool " + item.id, look === "atelier" && !!item.change, "code-tool " + item.status) : el("div", "code-tool " + item.status);
    const line = full ? el("summary", "code-tool-line") : el("div", "code-tool-line");
    const sign = own("span", "code-tool-mark", mark);
    sign.title = T(label);
    sign.setAttribute("role", "img");
    sign.setAttribute("aria-label", T(label));
    line.append(iconOf(item.name), own("strong", "", item.name), own("code", "", near(item.detail || "")), sign);
    d.append(line);
    if (item.input) { const p = own("pre", "", item.input); p.dir = "ltr"; d.append(p); }
    if (item.change) d.append(changed(item.change));
    // the answer to a change only says that it is done
    if (item.output && !(item.change && item.status === "ok")) { const p = own("pre", "code-tool-output", item.output); p.dir = "ltr"; d.append(p); }
    return d;
  }
  function group(items) {
    if (items.length === 1) return tool(items[0]);
    const d = fold("group " + items[0].id, false, "code-tools"), line = el("summary", "code-tool-line");
    const running = items.find((x) => x.status === "run"), names = [...new Set(items.map((x) => x.name))];
    line.append(own("strong", "", T("{n} actions").replace("{n}", items.length)));
    line.append(own("code", "", running ? running.name + " · " + near(running.detail || "") : names.join(", ")));
    d.append(line, ...items.map(tool));
    return d;
  }
  function node(block) {
    const item = block.items[0];
    if (block.kind === "tools") return group(block.items);
    if (item.kind === "user") return own("div", "code-chat-msg user", item.text);
    if (item.kind === "assistant") { const d = el("div", "code-chat-msg assistant"); d.append(formatted(item.text), copy(item.text)); return d; }
    if (item.kind === "compact") return el("p", "code-chat-note muted small", "La conversation a été résumée ici.");
    if (!item.draft) return tool(item);
    const card = el("div", "code-chat-msg assistant draft");
    card.append(tool(item), formatted(item.draft), copy(item.draft));
    return card;
  }
  // "Claire" folds the actions that follow each other into one line
  function blocksOf(items) {
    const out = [];
    for (const item of items) {
      const last = out[out.length - 1], simple = look === "claire" && item.kind === "tool" && !item.draft;
      if (simple && last && last.kind === "tools") last.items.push(item);
      else out.push({ kind: simple ? "tools" : item.kind, items: [item] });
    }
    return out;
  }
  // The message just sent shows at once: the harness writes it in its file a moment later, or after its current turn.
  const asked = (items) => items.filter((x) => x.kind === "user").length;
  function echo(now) {
    if (!waiting) return;
    const items = drawn.flatMap((x) => x.block.items), last = items.filter((x) => x.kind === "user").pop();
    const written = asked(items) > waiting.before || (last && last.text !== waiting.last);
    if (written || choice || (now !== "running" && Date.now() - waiting.at > 6000)) { waiting.node.remove(); waiting = null; }
    else if (log.lastElementChild !== waiting.node) log.append(waiting.node);
  }
  const atBottom = () => log.scrollHeight - log.scrollTop - log.clientHeight < 60;
  // only what changed is drawn again: a selection and the reading position stay
  function draw(items) {
    const bottom = atBottom();
    if (!items.length) {
      drawn = [];
      log.replaceChildren(el("p", "code-chat-empty", "Que veux-tu faire dans ce projet ?"));
      return;
    }
    if (!drawn.length) log.replaceChildren();
    const blocks = blocksOf(items);
    blocks.forEach((block, i) => {
      const sig = JSON.stringify(block), old = drawn[i];
      if (old && old.sig === sig) return;
      const n = node(block);
      if (!old) { const end = drawn[i - 1]; if (end) end.node.after(n); else log.prepend(n); }
      else {
        const focused = old.node.contains(document.activeElement);
        old.node.replaceWith(n);
        if (focused) (n.querySelector("summary, button") || log).focus({ preventScroll: true });
      }
      drawn[i] = { block, sig, node: n };
    });
    for (const x of drawn.splice(blocks.length)) x.node.remove();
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
    const users = drawn.flatMap((x) => x.block.items).filter((x) => x.kind === "user");
    if (waiting) waiting.node.remove();
    waiting = { node: own("div", "code-chat-msg user sent", text), before: users.length, last: users.length ? users[users.length - 1].text : "", at: Date.now() };
    const empty = log.querySelector(".code-chat-empty");
    if (empty) empty.remove();
    log.append(waiting.node);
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
      folder = s ? String(s.path || "").replace(/[\\/]+$/, "") : "";
      if (id !== session) {
        session = id;
        commands = null; choice = false; live = false; waiting = null; peek = false; answered = 0; menuShown = "";
        unfolded.clear();
        seq++;
        forget();
        banner.hidden = true;
        why.hidden = true;
        say("");
        input.value = drafts.get(id) || "";
        closeMenu();
        set(false);
        apply();
        if (shown) setTimeout(grow, 0);
      } else if (id && chat() && !shown && why.hidden) poll();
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
  buttons();
})();
