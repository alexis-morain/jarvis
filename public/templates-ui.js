(() => {
  const $ = (id) => document.getElementById(id);
  let openId = "";

  function item(t) {
    const d = document.createElement("details");
    d.className = "tpl-item";
    if (t.id === openId) d.open = true;
    const sum = document.createElement("summary");
    const name = document.createElement("span");
    // the user's own template keeps the name they gave it (i18n.js and platform.js leave .tpl-name alone); Nemos's are translated
    if (!t.builtin) name.className = "tpl-name";
    name.textContent = t.name;
    const tag = document.createElement("span");
    tag.className = "tpl-tag";
    tag.textContent = t.builtin ? (t.modified ? "modèle de Nemos, modifié" : "modèle de Nemos") : "ton modèle";
    sum.append(name, tag);
    const nameIn = document.createElement("input");
    nameIn.type = "text"; nameIn.value = t.name; nameIn.maxLength = 80; nameIn.setAttribute("aria-label", "Nom du modèle");
    const plan = document.createElement("textarea");
    plan.value = t.plan; plan.setAttribute("aria-label", "Plan du modèle");
    const actions = document.createElement("div");
    actions.className = "tpl-actions";
    const msg = document.createElement("span");
    msg.className = "ok-msg";
    const save = document.createElement("button");
    save.type = "button"; save.className = "pill-btn primary"; save.textContent = "Enregistrer";
    save.addEventListener("click", async () => {
      const r = await send("PUT", "/api/summary/templates", { id: t.id, name: nameIn.value, plan: plan.value });
      if (r.error) { msg.className = "warn"; msg.textContent = r.error; return; }
      openId = r.id;
      render(r.templates);
      $("tpl-msg").textContent = "✓ Modèle enregistré.";
    });
    actions.append(msg);
    if (t.builtin && t.modified || !t.builtin) {
      const del = document.createElement("button");
      del.type = "button"; del.className = "link-btn danger-link";
      del.textContent = t.builtin ? "Rétablir l'original" : "Supprimer";
      del.addEventListener("click", async () => {
        if (!t.builtin && del.dataset.armed !== "1") { del.dataset.armed = "1"; del.textContent = "Confirmer la suppression"; return; }
        const r = await send("DELETE", "/api/summary/templates/" + encodeURIComponent(t.id));
        openId = t.builtin ? t.id : "";
        render(r.templates || []);
      });
      actions.append(del);
    }
    actions.append(save);
    d.append(sum, nameIn, plan, actions);
    d.addEventListener("toggle", () => { if (d.open) openId = t.id; });
    return d;
  }

  function render(list) {
    const box = $("tpl-list");
    box.innerHTML = "";
    for (const t of list) box.append(item(t));
  }

  async function send(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }

  window.loadTemplates = async () => {
    $("tpl-msg").textContent = "";
    try { render(await (await fetch("/api/summary/templates")).json()); } catch (_) {}
  };

  $("tpl-add").addEventListener("click", () => {
    const t = { id: "", name: "Nouveau modèle", plan: "## Résumé\n## Points clés\n## Prochaines étapes\n(une puce par action : **qui** — quoi — échéance)", builtin: false, modified: false };
    const el = item(t);
    el.open = true;
    $("tpl-list").append(el);
    el.querySelector("input").select();
  });
})();
