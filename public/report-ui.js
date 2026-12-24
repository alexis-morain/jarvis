// "Signaler un résultat décevant" (#755): the flag at the top of the Dialogue, Réunions, Focus and Code. Sends the user's
// message with the conversation on screen, shown first exactly as it leaves (the server hides the keys and cuts it).
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const modal = $("report"), form = $("report-form"), join = $("report-join"), text = $("report-text");
  let app = "", asked = 0;

  // One reader per app -> the text of what is on screen, "" when nothing is open.
  const READ = {
    dialog: () => window.DialogView.messages().map((m) => `${m.role === "user" ? "Moi" : "Nemos"}${m.via ? ` (${m.via})` : ""}${m.did ? " [action effectuée]" : ""} : ${m.text}`).join("\n\n"),
    notes: () => {
      const note = window.openNoteText(), models = window.openNoteModels().join(", ");
      return note && models ? `Transcription : ${models}\n\n${note}` : note;
    },
    focus: () => {
      const f = window.FocusView.shown();
      return f ? [`Tâche : ${f.task}`, ...(f.steps || []).map((s) => `${s.done ? "[x]" : "[ ]"} ${s.text}`), f.summary || ""].filter(Boolean).join("\n") : "";
    },
    code: async () => {
      const id = window.CodeView.current();
      if (!id) return "";
      const r = await fetch("/api/code/chat?session=" + encodeURIComponent(id) + "&version=", { headers: { "X-Nemos": "1" }, signal: AbortSignal.timeout(10000) });
      const NAME = { user: "Moi", assistant: "Outil de code" };
      return ((r.ok && (await r.json()).items) || []).map((i) => (i.kind === "tool" ? `[${i.name}] ${i.detail || ""}` : i.text ? `${NAME[i.kind] || i.kind} : ${i.text}` : "")).filter(Boolean).join("\n\n");
    },
  };
  const NAMES = { dialog: "Dialogue", notes: "Réunions", focus: "Focus", code: "Code" };

  const say = (t, error) => { $("report-status").textContent = T(t); $("report-status").classList.toggle("error", !!error); };
  const post = async (url, body) => (await fetch(url, { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify(body), signal: AbortSignal.timeout(20000) })).json();
  const showJoined = () => { $("report-joined").hidden = !join.checked; };

  async function open() {
    const mine = ++asked;
    app = document.documentElement.dataset.view;
    say(""); text.value = ""; $("report-cut").hidden = true;
    join.checked = false; join.disabled = true; showJoined();
    modal.hidden = false;
    $("report-message").focus();
    let seen = null;
    try {
      const raw = READ[app] ? await READ[app]() : "";
      // the end is what counts, and the server cuts further: no need to send it a whole day of work
      if (raw) seen = await post("/api/feedback/preview", { conversation: raw.slice(-200000) });
    } catch (_) { if (mine === asked) say("La conversation n'a pas pu être lue : seul ton message partira.", true); }
    if (mine !== asked || !seen || !seen.text) return;
    text.value = seen.text;
    $("report-cut").hidden = !seen.cut;
    join.disabled = false; join.checked = true; showJoined();
  }
  const close = () => { asked++; modal.hidden = true; };

  $("report-btn").addEventListener("click", open);
  $("report-x").addEventListener("click", close);
  modal.addEventListener("click", (e) => { if (e.target === modal) close(); });
  join.addEventListener("change", showJoined);
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const send = $("report-send"), mine = asked;
    send.disabled = true;
    say("Envoi…");
    try {
      const r = await post("/api/feedback", { type: "signalement", app: NAMES[app], message: $("report-message").value, email: $("report-email").value, conversation: join.checked ? text.value : "" });
      if (r.ok) $("report-message").value = "";
      if (mine === asked) { if (r.ok) say("Merci, c'est envoyé"); else say(r.error || "L'envoi a échoué. Réessaie plus tard.", true); }
    } catch (_) { if (mine === asked) say("Impossible de joindre Nemos. Réessaie dans un instant.", true); }
    send.disabled = false;
  });
})();
