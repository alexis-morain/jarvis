// Agent picker (#311): the one component every app uses to choose who answers.
// A native <select> dressed by rich-select.js; an avatar is put back beside the name after each render,
// because rich-select rebuilds its button and items from the select alone.
// Jarvis is the default everywhere; the last choice is remembered per app in localStorage.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  // "dialogue" was Jarvis's id before #309: a saved choice under that name still means Jarvis
  const canonical = (id) => (!id || id === "dialogue" ? "jarvis" : id);

  async function fetchAgents() {
    try {
      const d = await (await fetch("/api/agents", { headers: { "X-Jarvis": "1" } })).json();
      return Array.isArray(d.all) ? d.all : [];
    } catch (_) { return []; }
  }

  window.AgentPicker = function ({ app = "app", onChange } = {}) {
    const key = "jarvis.agent." + app;
    const select = document.createElement("select");
    select.setAttribute("aria-label", T("Agent"));
    // Agent names are the user's own words: never machine-translated
    select.dataset.noi18n = "";
    const box = document.createElement("span");
    box.className = "agent-picker";
    box.append(select);

    let agents = [];
    let wanted = "";   // a set() before the agent list arrives: applied by the next fill()

    function avatarOf(id, size) {
      const a = agents.find((x) => x.id === id);
      if (window.Identity) return window.Identity.avatarEl(a || { id, name: id }, size);
      const s = document.createElement("span");
      s.className = "avatar";
      s.textContent = ((a && a.name) || id || "?").slice(0, 1).toUpperCase();
      return s;
    }

    function dress() {
      const c = select.closest(".rich-select-container");
      if (!c) return;
      const btn = c.querySelector(".rich-select-label");
      if (btn && !btn.querySelector(".avatar")) btn.prepend(avatarOf(select.value, 18));
      for (const it of c.querySelectorAll(".rich-select-item")) {
        if (!it.querySelector(".avatar")) it.prepend(avatarOf(it.dataset.value, 20));
      }
    }

    function fill() {
      const keep = canonical(wanted || localStorage.getItem(key));
      wanted = "";
      select.innerHTML = "";
      for (const a of agents) {
        if (a.enabled === false) continue;
        select.add(new Option(a.name, a.id));
      }
      if (!select.options.length) select.add(new Option("Jarvis", "jarvis"));
      select.value = [...select.options].some((o) => o.value === keep) ? keep : select.options[0].value;
      if (window.richSelect) window.richSelect(select);
      dress();
    }

    // The open dropdown is moved to <body> by rich-select: watch it wherever it is
    const obs = new MutationObserver(() => dress());
    function watch() {
      const c = select.closest(".rich-select-container");
      if (!c) return;
      obs.disconnect();
      obs.observe(c, { childList: true, subtree: true });
    }

    // rich-select.js enhances every select at DOMContentLoaded, after the scripts that create a picker:
    // wait for it, so the button exists before it is dressed
    function whenReady() {
      return new Promise((ok) => {
        if (window.richSelect && document.readyState !== "loading") return ok();
        document.addEventListener("DOMContentLoaded", () => ok());
      });
    }

    async function load() {
      agents = await fetchAgents();
      if (!agents.length) agents = [{ id: "jarvis", name: "Jarvis", avatar: "g:jarvis" }];
      await whenReady();
      fill();
      watch();
    }
    if (window.Identity) window.Identity.onChange(() => load());

    select.addEventListener("change", () => {
      localStorage.setItem(key, canonical(select.value));
      if (onChange) onChange(canonical(select.value));
    });

    load();
    return {
      el: box,
      get value() { return canonical(select.value); },
      set(id) {
        const v = canonical(id);
        if (![...select.options].some((o) => o.value === v)) { wanted = v; return; }
        select.value = v;
      },
      refresh: load,
    };
  };
})();
