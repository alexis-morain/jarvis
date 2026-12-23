// Settings > Agenda: the linked calendars (name, host and state; never their link) and the add form.
// Relies on globals from app.js: $, loadAgenda.
(() => {
  const H = { "Content-Type": "application/json", "X-Nemos": "1" };
  const PLACEHOLDERS = {
    google: "https://calendar.google.com/calendar/ical/…/basic.ics",
    outlook: "https://outlook.office365.com/owa/calendar/…/calendar.ics",
    nextcloud: "webcal://…/remote.php/dav/public-calendars/…",
    icloud: "webcal://p…-caldav.icloud.com/published/2/…",
    other: "https://…/agenda.ics",
  };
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

  function showKind() {
    const kind = $("agenda-kind").value;
    document.querySelectorAll("[data-agenda-help]").forEach((n) => { n.hidden = n.dataset.agendaHelp !== kind; });
    $("agenda-input").placeholder = PLACEHOLDERS[kind] || PLACEHOLDERS.other;
  }
  $("agenda-kind").addEventListener("change", showKind);
  showKind();

  $("agenda-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const url = $("agenda-input").value.trim();
    if (!url) return;
    msg("Lecture de l'agenda…", true);
    try {
      const r = await call("/api/agenda/calendars", "POST", { name: $("agenda-name").value.trim(), url });
      if (r.ok) {
        $("agenda-input").value = "";
        $("agenda-name").value = "";
        msg(found(r.count), true);
        await loadAgenda();
      } else msg(r.error || "Impossible de lire cet agenda.");
    } catch (_) {
      msg("Impossible de joindre le moteur de Nemos.");
    }
  });

  if (typeof agendaData !== "undefined") window.renderAgendaSettings(agendaData);
})();
