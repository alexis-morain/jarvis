// Casquettes (#302): the list and the form in the Agents window. A casquette is an expertise (SEO, marketing lead…)
// that Jarvis, the Assistant or an added agent wears when a request calls for it; the server keeps them (casquettes.js).
(() => {
  const $ = (id) => document.getElementById(id);
  if (!$("casq-block")) return;
  const T = (s) => (window.tr ? window.tr(s) : s);
  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Jarvis." }; }
  }
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const btn = (cls, text) => { const b = el("button", cls, text); b.type = "button"; return b; };

  let items = [];
  let agents = { builtin: [], agents: [], models: [] };
  let editing = null;   // the casquette being edited, or {} for a new one

  // the agents that talk with someone: Jarvis, the Assistant and the added ones
  const wearers = () => [
    ...agents.builtin.map((b) => ({ id: b.id, name: b.name })),
    ...agents.agents.map((a) => ({ id: a.id, name: a.name })),
  ];
  const nameOf = (id) => (wearers().find((w) => w.id === id) || {}).name || id;

  async function load() {
    const [c, a] = await Promise.all([api("GET", "/api/casquettes"), api("GET", "/api/agents")]);
    if (!c.error) items = c.items || [];
    if (!a.error) agents = a;
    render();
  }
  window.refreshCasquettes = load;

  function render() {
    const ul = $("casq-list");
    ul.innerHTML = "";
    if (!items.length) { ul.append(el("li", "muted small", "Aucune casquette pour l'instant.")); return; }
    for (const c of items) {
      const li = el("li", "tool-item");
      const info = el("div");
      info.style.minWidth = "0";
      const name = el("strong");
      if (c.icon) name.append(own("span", "", c.icon + " "));
      name.append(own("span", "", c.name));
      info.append(name);
      if (c.about) info.append(own("div", "muted small", c.about));
      const meta = el("div", "muted small");
      meta.append(el("span", "", "Portée par"), " : ");
      if (c.agents && c.agents.length) meta.append(own("span", "", c.agents.map(nameOf).join(", ")));
      else meta.append(el("span", "", "tous les agents"));
      if (c.model) { meta.append(" · "); meta.append(own("span", "", c.model.model || c.model.provider)); }
      info.append(meta);
      const btns = el("div", "row");
      btns.style.flexWrap = "wrap";
      btns.style.justifyContent = "flex-end";
      const edit = btn("link-btn", "Modifier");
      edit.addEventListener("click", () => showForm(c));
      const del = btn("link-btn", "Supprimer");
      del.addEventListener("click", async () => {
        if (!confirm(T("Supprimer cette casquette ?"))) return;
        const r = await api("DELETE", "/api/casquettes/" + encodeURIComponent(c.id));
        if (r.error) $("casq-msg").textContent = T(r.error); else { items = r.items; render(); }
      });
      btns.append(edit, del);
      li.append(info, btns);
      ul.append(li);
    }
  }

  function showForm(c) {
    editing = c || {};
    $("agents-list-view").hidden = true;
    $("casq-form").hidden = false;
    $("cq-icon").value = editing.icon || "";
    $("cq-name").value = editing.name || "";
    $("cq-about").value = editing.about || "";
    $("cq-consigne").value = editing.consigne || "";
    $("cq-msg").textContent = "";
    const sel = $("cq-model");
    sel.innerHTML = "";
    sel.append(new Option(T("Le modèle de l'agent qui la porte"), ""));
    for (const m of agents.models || []) { const o = new Option(m.label, m.provider + "|" + m.model); o.dataset.noi18n = ""; sel.append(o); }
    sel.value = editing.model ? editing.model.provider + "|" + (editing.model.model || "") : "";
    const box = $("cq-agents");
    box.innerHTML = "";
    const chosen = editing.agents || [];
    for (const w of wearers()) {
      const row = el("label", "check-row");
      const cb = el("input");
      cb.type = "checkbox";
      cb.value = w.id;
      cb.checked = chosen.includes(w.id);
      row.append(cb, " ", own("span", "", w.name));
      box.append(row);
    }
    $("cq-name").focus();
  }
  function hideForm() { editing = null; $("casq-form").hidden = true; $("agents-list-view").hidden = false; }

  $("casq-new").addEventListener("click", () => showForm(null));
  $("cq-cancel").addEventListener("click", hideForm);
  $("casq-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const [provider, model] = $("cq-model").value ? $("cq-model").value.split("|") : ["", ""];
    const body = {
      icon: $("cq-icon").value, name: $("cq-name").value, about: $("cq-about").value, consigne: $("cq-consigne").value,
      model: provider ? { provider, model } : null,
      agents: [...$("cq-agents").querySelectorAll("input:checked")].map((x) => x.value),
    };
    const r = editing && editing.id ? await api("PUT", "/api/casquettes/" + encodeURIComponent(editing.id), body) : await api("POST", "/api/casquettes", body);
    if (r.error) { $("cq-msg").textContent = T(r.error); return; }
    items = r.items;
    hideForm();
    render();
  });

  // agents-ui.js shows the list view when the window opens: the casquettes are reloaded then, and the form closed
  new MutationObserver(() => {
    if ($("agents-list-view").hidden || $("agents").hidden) return;
    $("casq-form").hidden = true;
    $("casq-msg").textContent = "";
    load();
  }).observe($("agents-list-view"), { attributes: true, attributeFilter: ["hidden"] });
  new MutationObserver(() => { if (!$("agents").hidden && !$("agents-list-view").hidden) load(); else if ($("agents").hidden) $("casq-form").hidden = true; })
    .observe($("agents"), { attributes: true, attributeFilter: ["hidden"] });
})();
