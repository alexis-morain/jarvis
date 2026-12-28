// What Nemos keeps (#221), shown the same way in the Dialogue, the Assistant (#493) and a meeting's questions: the
// "Nemos propose de retenir…" cards (Garder / Ignorer) and a small notice for each change (Voir / Annuler).
// Server side: learning.js. window.showLearned (opens the settings) and window.onLearnChange exist in the main window only.
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const post = async (url, body) => {
    try { return await (await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })).json(); }
    catch (_) { return { error: "Nemos ne répond pas. Réessaie dans un instant." }; }
  };
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const button = (cls, text) => { const b = el("button", cls, T(text)); b.type = "button"; return b; };
  const date = (iso) => new Date(iso + "T12:00:00").toLocaleDateString(window.LOCALE || "fr-FR", { dateStyle: "long" });
  const changed = () => { if (window.onLearnChange) window.onLearnChange(); };

  window.MEMORY_CATS = { identite: "Identité", proches: "Proches", travail: "Travail", projets: "Projets", gouts: "Goûts et habitudes", autre: "Autre" };
  // Why a fact was not kept, or a memory not forgotten (#216, #490).
  const REFUSED = {
    full: "Pas retenu, mémoire pleine : ",
    injection: "Pas retenu, ressemble à une consigne : ",
    link: "Pas retenu, adresse web suspecte : ",
    invisible: "Pas retenu, caractères invisibles : ",
    ambiguous: "Pas oublié, plusieurs souvenirs correspondent : ",
    unknown: "Pas oublié, aucun souvenir ne correspond : ",
  };
  window.memoryRefusedText = (m) => m.reason === "disk" ? "Impossible d'enregistrer." : (REFUSED[m.reason] || REFUSED.injection) + m.text;

  // ---- notices: one per change, with "Voir" and "Annuler" ----
  const ACTIONS = {
    memory: { added: "Ajouté : ", updated: "Modifié : ", merged: "Fusionné : ", forgotten: "Oublié : ", archived: "Archivé : " },
    skill: { added: "Savoir-faire ajouté : ", updated: "Savoir-faire modifié : " },
    casquette: { updated: "Skill corrigé : " },
  };
  function box() {
    let b = document.getElementById("learn-notices");
    if (!b) {
      b = el("div");
      b.id = "learn-notices";
      b.setAttribute("role", "status");
      document.body.appendChild(b);
    }
    return b;
  }
  window.notifyLearned = (learned) => {
    if (!learned || !Array.isArray(learned.items) || !learned.items.length) return;
    const n = el("div", "learn-notice");
    n.dataset.noi18n = "";
    const skill = learned.items.find((i) => i.kind === "skill");
    const ul = el("ul");
    for (const i of learned.items.slice(0, 4)) ul.append(el("li", "", T((ACTIONS[i.kind] || ACTIONS.memory)[i.action] + i.text)));
    const row = el("div", "learn-notice-actions");
    if (window.showLearned) {
      const see = button("link-btn", "Voir");
      see.addEventListener("click", () => { close(); window.showLearned(skill && skill.id); });
      row.append(see);
    }
    const undo = button("link-btn", "Annuler");
    undo.addEventListener("click", async () => {
      undo.disabled = true;
      const r = await post("/api/learning/undo", { token: learned.undo });
      row.textContent = r.error ? T(r.error) : T("Annulé.");
      changed();
      clearTimeout(timer); timer = setTimeout(close, 4000);
    });
    row.append(undo);
    n.append(el("strong", "", T(learned.items.every((i) => i.kind === "casquette") ? "Skill corrigé" : learned.items.every((i) => i.kind === "skill") ? "Savoir-faire mis à jour" : "Mémoire mise à jour")), ul, row);
    box().appendChild(n);
    const close = () => n.remove();
    let timer = setTimeout(close, 12000);
    n.addEventListener("mouseenter", () => clearTimeout(timer));
    n.addEventListener("mouseleave", () => { clearTimeout(timer); timer = setTimeout(close, 6000); });
  };

  // ---- proposal cards ----
  const HEADS = {
    correction: "Nemos propose de retenir ta correction",
    review: "Nemos propose de retenir, après relecture de la conversation",
    full: "Mémoire pleine : Nemos propose de faire de la place",
    forget: "Nemos propose d'oublier",
    cleanup: "Nemos propose de faire le ménage dans sa mémoire",
    fix: "Nemos propose de corriger le skill qu'il suivait",
  };
  // The card, not attached: the caller chooses where it goes.
  window.learnCard = (p) => {
    const card = el("div", "msg tool-card learn-card");
    card.dataset.noi18n = "";   // the user's own facts: the interface words are translated here
    const dl = el("dl");
    const line = (k, v) => dl.append(el("dt", "", T(k)), el("dd", "", v));
    for (const f of p.facts || (p.add || []).map((text) => ({ text }))) {
      line("Souvenir", f.text);
      for (const o of f.old || []) line("Remplace", o);
      if (f.cat && f.cat !== "autre") line("Catégorie", T(window.MEMORY_CATS[f.cat] || f.cat));
      if (f.until) line("Jusqu'au", date(f.until));
    }
    for (const f of p.forget || []) line((p.add || []).length ? "Remplace" : "À oublier", f);
    for (const a of p.archive || []) line("À archiver", a);
    if (p.skill) {
      line(p.skill.update ? "Mise à jour du savoir-faire" : "Savoir-faire", p.skill.name + (p.skill.description ? " : " + p.skill.description : ""));
      line("Étapes", p.skill.body);
    }
    if (p.fix) {
      // the steps before and after, what changed marked line by line (#513)
      const lines = (t) => String(t || "").split(/\r?\n/), old = new Set(lines(p.fix.before).map((l) => l.trim())), now = new Set(lines(p.fix.after).map((l) => l.trim()));
      const steps = (text, other, tag) => { const d = el("dd", "learn-steps"); for (const l of lines(text)) d.append(el(l.trim() && !other.has(l.trim()) ? tag : "span", "", l || " ")); return d; };
      line("Skill", p.fix.name);
      dl.append(el("dt", "", T("Avant")), steps(p.fix.before, now, "del"), el("dt", "", T("Après")), steps(p.fix.after, old, "ins"));
    }
    card.append(el("div", "tool-head", T(HEADS[p.reason] || "Nemos propose de retenir")), dl);
    // for one agent, or for all (#499)
    let scope = null;
    if (p.scope !== undefined && Array.isArray(p.agents)) {
      const row = el("label", "learn-scope");
      scope = el("select");
      scope.add(new Option(T("Tous les agents"), ""));
      for (const a of p.agents) scope.add(new Option(a.name, a.id));
      scope.value = p.scope;
      row.append(el("span", "", T("Pour")), scope);
      card.append(row);
    }
    if (p.untrusted) {
      card.append(el("p", "pc-warn", "⚠ " + T("Proposé après la lecture d'un contenu non fiable : vérifie bien avant de confirmer.") + (p.source ? " (" + p.source + ")" : "")));
    }
    const keeps = (p.add || []).length || p.skill;
    const actions = el("div", "tool-actions"), status = el("span", "tool-status");
    const no = button("link-btn", "Ignorer"), ok = button("pill-btn primary", keeps ? "Garder" : "Confirmer");
    actions.append(status, no, ok);
    card.append(actions);
    const decide = async (accept) => {
      ok.disabled = no.disabled = true;
      if (scope) scope.disabled = true;
      const r = await post("/api/learning/decide", { id: p.id, accept, ...(scope ? { agent: scope.value } : {}) });
      ok.remove(); no.remove();
      if (r.error) { card.classList.add("failed"); status.textContent = "✗ " + T(r.error); return; }
      if (!accept) { card.classList.add("cancelled"); status.textContent = T("Ignoré."); return; }
      const why = (r.refused || [])[0];
      if (why && !r.learned) {
        card.classList.add("failed");
        status.textContent = "✗ " + T(why.reason === "full" ? "Mémoire pleine : oublie un souvenir avant d'en ajouter un." : why.reason === "skill" ? "Le skill n'a pas pu être modifié." : why.reason === "disk" ? "Impossible d'enregistrer." : "Refusé : ressemble à une consigne pour l'IA.");
        return;
      }
      card.classList.add("done");
      status.textContent = T(keeps ? "✓ Retenu." : "✓ C'est fait.");
      window.notifyLearned(r.learned);
      changed();
    };
    ok.addEventListener("click", () => decide(true));
    no.addEventListener("click", () => decide(false));
    return card;
  };
  // What an answer (or a review) brings: the cards in the log, the notices in their corner.
  window.showLearning = (reply, log = document.getElementById("log")) => {
    for (const p of (reply && reply.learn) || []) if (p && p.id && log) { log.append(window.learnCard(p)); window.TurnUI.follow(log); }
    for (const l of (reply && reply.learned) || []) window.notifyLearned(l);
  };
})();
