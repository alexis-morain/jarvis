// The small call window (call.html), for a call or a meeting of the calendar: « take notes » starts a note and its recording, then opens Nemos on it;
// at the end of the call, « stop » ends the recording. The host closes the window (calls.rs, #642).
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const q = new URLSearchParams(location.search);
  const end = q.get("kind") === "end";
  const app = q.get("app") || "", eventId = q.get("event") || "";   // the title of the meeting stands for the app
  const host = (action) => fetch("/api/bubble", {
    method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify({ action }),
  }).catch(() => {});
  const post = async (url, body) => (await fetch(url, {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body || {}),
  })).json();

  $("title").textContent = T(end ? "Appel terminé" : eventId ? "Ta réunion commence" : "Appel détecté");
  $("app").textContent = app;
  $("yes").textContent = T(end ? "Arrêter l'enregistrement" : "Prendre des notes");
  $("no").textContent = T(end ? "Continuer" : "Pas maintenant");
  $("no").addEventListener("click", () => host("call-close"));
  // left alone, the offer goes away; the recording, if any, goes on
  setTimeout(() => host("call-close"), 60000);

  // The note just created: without it (the notes folder refuses writes…) nothing is recorded, the reason is shown.
  const created = (r) => {
    if (!r || r.error || !r.id) throw new Error((r && r.error) || "Impossible d'enregistrer.");
    return r.id;
  };

  // The calendar event under way names the note and links it, as « Démarrer » does in Réunions.
  async function noteForNow() {
    let ev = null;
    try {
      const a = await (await fetch("/api/agenda")).json();
      const now = Date.now();
      ev = (a.events || []).find((e) => eventId && e.id === eventId) || (a.events || []).find((e) => !e.allDay && Date.parse(e.start) - 10 * 60000 <= now && now < Date.parse(e.end)) || null;
    } catch (_) {}
    if (ev) {
      try {
        const known = ((await (await fetch("/api/meetings")).json()) || []).find((n) => n.eventId === ev.id);
        if (known) return known.id;
      } catch (_) {}
      return created(await post("/api/meeting/new", { title: ev.title, eventId: ev.id, attendees: ev.attendees, eventStart: ev.start, eventEnd: ev.end, meetLink: ev.link || "" }));
    }
    return created(await post("/api/meeting/new", { title: eventId ? app : T("Appel") + " " + app }));
  }

  $("yes").addEventListener("click", async () => {
    $("yes").disabled = true;
    $("msg").textContent = "";
    try {
      if (end) {
        await fetch("/api/meeting/stop", { method: "POST" });
        return host("call-close");
      }
      const id = await noteForNow();
      const r = await post("/api/meeting/start", { id });
      if (r.error) throw new Error(r.error);
      localStorage.setItem("nemos.openNote", id);
      localStorage.setItem("nemos.view", "notes");
      host("call-notes");
    } catch (e) {
      $("msg").textContent = T(e instanceof TypeError || !e ? "Impossible de joindre le moteur de Nemos." : e.message);
      $("yes").disabled = false;
    }
  });
})();
