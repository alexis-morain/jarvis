// Calendars: the list of Settings > Agenda (name, host and state; never a link nor a password), and the form that
// links one, shared by the settings and the first launch (welcome.js).
// Relies on globals from app.js: $, loadAgenda, agendaData.
(() => {
  const H = { "Content-Type": "application/json", "X-Nemos": "1" };
  // Two ways in: a secret link to copy (no login), or an account read with an app password (login). Reading only, both.
  const PROVIDERS = [
    { id: "google", name: "Google", hint: "https://calendar.google.com/calendar/ical/…/basic.ics", help: [
      ["Ouvre", "https://calendar.google.com/calendar/r/settings", "les paramètres de Google Agenda"],
      ["À gauche, sous « Paramètres de mes agendas », clique sur ton agenda."],
      ["Descends jusqu'à « Intégrer l'agenda » et copie l'adresse secrète au format iCal."]] },
    { id: "outlook", name: "Outlook", hint: "https://outlook.office365.com/owa/calendar/…/calendar.ics", help: [
      ["Dans Outlook sur le web, ouvre Paramètres > Calendrier > Calendriers partagés."],
      ["Sous « Publier un calendrier », choisis ton calendrier et « Peut afficher tous les détails », puis « Publier »."],
      ["Copie le lien ICS. Si « Publier un calendrier » n'apparaît pas, l'administrateur de ton entreprise l'a désactivé."]] },
    { id: "yahoo", name: "Yahoo", login: "Ton adresse Yahoo", help: [
      ["Ouvre", "https://login.yahoo.com/account/security", "la sécurité de ton compte Yahoo"],
      ["Choisis « Générer un mot de passe d'application », nomme-le Nemos et copie-le."]] },
    { id: "icloud", name: "iCloud", login: "Ton adresse Apple", help: [
      ["Ouvre", "https://account.apple.com", "ton compte Apple"],
      ["Dans « Mots de passe pour applications », crée un mot de passe pour Nemos et copie-le."]] },
    { id: "nextcloud", name: "Nextcloud", login: "Ton identifiant", server: true, help: [
      ["Dans Nextcloud, ouvre Paramètres > Sécurité, crée un mot de passe d'application et copie-le."],
      ["Un autre serveur CalDAV marche aussi : mets son adresse."]] },
    { id: "other", name: "Autre", hint: "https://…/agenda.ics", help: [["Tout agenda qui donne un lien iCal (.ics) fonctionne : copie ce lien."]] },
  ];
  const msg = (t, ok) => { $("agenda-msg").textContent = t; $("agenda-msg").className = ok ? "muted" : "warn"; };
  const found = (n) => `Lien vérifié : ${n} rendez-vous trouvés.`;

  function node(tag, cls, text) {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  }

  async function call(url, method, body) {
    const r = await fetch(url, { method, headers: H, body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(30000) });
    return r.json().catch(() => ({}));
  }

  function row(c) {
    const li = node("li", "agenda-item");
    const name = node("strong", "", c.name);
    name.setAttribute("data-noi18n", "");
    const host = node("span", "muted", c.host);
    host.setAttribute("data-noi18n", "");
    const state = node("span", c.error ? "warn" : "muted");
    if (c.error) state.append(node("span", "", "Illisible pour l'instant :"), " ", node("span", "", c.error));
    else if (c.updatedAt) state.textContent = `${c.count} rendez-vous`;
    const test = node("button", "link-btn", "Tester");
    test.type = "button";
    test.addEventListener("click", async () => {
      test.disabled = true;
      msg("Test en cours…", true);
      try {
        const r = await call(`/api/agenda/calendars/${encodeURIComponent(c.id)}/test`, "POST", {});
        msg(r.ok ? found(r.count) : r.error || "Impossible de lire cet agenda.", r.ok);
      } catch (_) { msg("Impossible de joindre le moteur de Nemos."); }
      test.disabled = false;
      await loadAgenda();
    });
    const remove = node("button", "link-btn danger-link", "Retirer");
    remove.type = "button";
    remove.addEventListener("click", async () => {
      if (!confirm("Retirer cet agenda de Nemos ?")) return;
      await call(`/api/agenda/calendars/${encodeURIComponent(c.id)}`, "DELETE").catch(() => {});
      await loadAgenda();
    });
    li.append(name, " ", host, " ", state, " ", test, " ", remove);
    return li;
  }

  window.renderAgendaSettings = (data) => {
    const list = (data && data.calendars) || [];
    $("agenda-state").textContent = list.length
      ? `Agenda relié : ${data.events.length} rendez-vous sur les 15 prochains jours. Nemos peut répondre à tes questions sur ton agenda.`
      : "Aucun agenda relié pour l'instant.";
    $("agenda-list").replaceChildren(...list.map(row));
  };

  // The form: pick a provider, follow its steps, paste. `onAdded` runs once the calendar could be read.
  window.AgendaForm = (box, onAdded) => {
    const uid = box.id || "agenda";
    const kinds = node("div", "agenda-kinds"), steps = node("ol", "agenda-steps"), form = node("form", "agenda-form"), note = node("p", "muted small"), state = node("p", "muted");
    kinds.setAttribute("role", "group");
    kinds.setAttribute("aria-label", "Ton agenda");
    state.setAttribute("role", "status");
    form.autocomplete = "off";
    let chosen = PROVIDERS[0], fields = {};
    const say = (text, ok) => { state.textContent = text; state.className = ok ? "muted" : "warn"; };
    function field(key, label, type, hint) {
      const wrap = node("div", "agenda-field"), l = node("label", "", label), i = node("input");
      i.id = uid + "-" + key; l.htmlFor = i.id;
      i.type = type; i.autocomplete = type === "password" ? "new-password" : "off"; i.spellcheck = false;
      if (hint) i.placeholder = hint;
      fields[key] = i;
      wrap.append(l, i);
      return wrap;
    }
    function choose(p) {
      chosen = p; fields = {};
      for (const b of kinds.children) b.setAttribute("aria-pressed", String(b.dataset.kind === p.id));
      steps.replaceChildren(...p.help.map(([text, url, link]) => {
        const li = node("li");
        li.append(node("span", "", text));
        if (url) { const a = node("a", "", link); a.href = url; a.target = "_blank"; a.rel = "noopener"; li.append(" ", a); }
        return li;
      }));
      const go = node("button", "btn-primary", "Relier"), list = [];
      go.type = "submit";
      if (p.server) list.push(field("url", "Adresse du serveur", "text", "https://cloud.exemple.fr"));
      if (p.login) list.push(field("user", p.login, "text", ""), field("password", "Mot de passe d'application", "password", ""));
      else list.push(field("url", "Colle l'adresse ici", "password", p.hint));
      form.replaceChildren(...list, go);
      note.textContent = p.login ? "Ce n'est pas le mot de passe de ton compte. Il reste sur ton ordinateur. Nemos lit ton agenda, il ne le modifie pas."
        : "Elle reste sur ton ordinateur. Nemos lit ton agenda, il ne le modifie pas.";
      say("", true);
    }
    for (const p of PROVIDERS) {
      const b = node("button", "btn-ghost small");
      b.type = "button"; b.dataset.kind = p.id;
      b.textContent = p.name;
      if (p.id !== "other") b.dataset.noi18n = "";
      b.addEventListener("click", () => choose(p));
      kinds.append(b);
    }
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      const v = (k) => (fields[k] ? fields[k].value.trim() : "");
      const empty = Object.values(fields).find((i) => !i.value.trim());
      if (empty) { empty.focus(); return; }
      const go = form.querySelector("button");
      go.disabled = true;
      say("Lecture de l'agenda…", true);
      try {
        const r = await call("/api/agenda/calendars", "POST", chosen.login ? { name: "", kind: chosen.id, url: v("url"), user: v("user"), password: v("password") } : { name: "", url: v("url") });
        if (r.ok) {
          for (const i of Object.values(fields)) i.value = "";
          say(`Agenda relié : ${r.count} rendez-vous trouvés.`, true);
          await loadAgenda();
          if (onAdded) onAdded();
        } else say(r.error || "Impossible de lire cet agenda.");
      } catch (_) {
        say("Impossible de joindre le moteur de Nemos.");
      }
      go.disabled = false;
    });
    box.replaceChildren(kinds, steps, form, note, state);
    choose(chosen);
  };
  window.AgendaForm($("agenda-add"));

  if (typeof agendaData !== "undefined") window.renderAgendaSettings(agendaData);
})();
