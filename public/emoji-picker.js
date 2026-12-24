// The icon of a skill or of an agent: a click on the field opens a small panel of emojis. The field stays an
// input, so the forms read and write its value as before.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const EMOJIS = ("🤖 🎩 💼 📈 📊 💰 🧾 🏦 🛒 📦 🏷️ 📣 ✍️ 📝 📰 📚 📖 🎓 🏫 🧠 💡 🔍 🧭 🗺️ 🌍 🌐 💬 🗣️ ✉️ 📞 📅 ⏰ ✅ 📌 📎 🗂️ 📁 🔧 🛠️ ⚙️ 💻 🖥️ 📱 🧑‍💻 🐛 🧪 🔬 🚀 🔒 🛡️ ⚖️ 🏛️ 🎨 🖌️ 📐 📷 🎬 🎵 🎮 🎲 🧩 ⚽ 🏃 🧘 ❤️ 🩺 💊 🍳 🍎 🌱 🌳 🐱 🐶 🦉 🦊 🐝 ✈️ 🚗 🏠 👶 👥 🤝 🎯 🏆 ⭐ 🔥 ⚡ 🎁 🎉").split(" ")
    // a joined emoji is longer than what the server keeps
    .filter((e) => [...e].length <= 2);
  let panel = null, field = null;

  function close(focus) {
    if (!panel) return;
    const f = field;
    panel.remove();
    f.setAttribute("aria-expanded", "false");
    panel = field = null;
    if (focus) f.focus();
  }

  function pick(value) {
    field.value = value;
    field.dispatchEvent(new Event("input", { bubbles: true }));
    close(true);
  }

  function open(input) {
    close();
    field = input;
    panel = document.createElement("div");
    panel.className = "emoji-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", T("Choisir un emoji"));
    const grid = document.createElement("div");
    grid.className = "emoji-grid";
    grid.dataset.noi18n = "";
    for (const e of EMOJIS) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = e;
      b.setAttribute("aria-pressed", String(e === input.value));
      b.addEventListener("click", () => pick(e));
      grid.append(b);
    }
    const none = document.createElement("button");
    none.type = "button";
    none.className = "link-btn";
    none.textContent = T("Sans icône");
    none.addEventListener("click", () => pick(""));
    panel.append(grid, none);
    input.after(panel);
    input.setAttribute("aria-expanded", "true");
    (grid.querySelector('[aria-pressed="true"]') || grid.firstChild).focus();
    panel.addEventListener("keydown", (e) => {
      const at = [...grid.children].indexOf(document.activeElement);
      const columns = getComputedStyle(grid).gridTemplateColumns.split(" ").length;
      const side = getComputedStyle(grid).direction === "rtl" ? -1 : 1;
      const step = { ArrowRight: side, ArrowLeft: -side, ArrowDown: columns, ArrowUp: -columns }[e.key];
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(true); }
      else if (step && at >= 0) { e.preventDefault(); const to = grid.children[at + step]; if (to) to.focus(); }
    });
  }

  for (const input of document.querySelectorAll("input.ag-icon")) {
    input.readOnly = true;
    input.setAttribute("role", "button");
    input.setAttribute("aria-haspopup", "dialog");
    input.setAttribute("aria-expanded", "false");
    input.addEventListener("click", () => (field === input ? close() : open(input)));
    input.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); open(input); } });
  }
  document.addEventListener("pointerdown", (e) => { if (panel && e.target !== field && !panel.contains(e.target)) close(); });
  document.addEventListener("focusin", (e) => { if (panel && e.target !== field && !panel.contains(e.target)) close(); });
})();
