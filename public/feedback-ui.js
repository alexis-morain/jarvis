// "Un problème, une envie ?" form of the side panel (#180). The page only talks to the local server, which sends the e-mail.
(() => {
  const $ = (id) => document.getElementById(id);
  const form = $("feedback-form");
  const status = $("feedback-status");

  function say(text, isError) {
    status.textContent = text;
    status.classList.toggle("error", !!isError);
  }

  $("feedback-toggle").addEventListener("click", () => {
    form.hidden = !form.hidden;
    $("feedback-toggle").setAttribute("aria-expanded", String(!form.hidden));
    if (!form.hidden) $("feedback-message").focus();
  });

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const btn = $("feedback-send");
    btn.disabled = true;
    say("Envoi…", false);
    try {
      const r = await fetch("/api/feedback", {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Jarvis": "1" },
        body: JSON.stringify({ type: $("feedback-type").value, message: $("feedback-message").value, nom: $("feedback-name").value, email: $("feedback-email").value }),
      });
      const j = await r.json().catch(() => ({}));
      if (r.ok && j.ok) {
        $("feedback-message").value = "";
        say("Merci, c'est envoyé", false);
      } else {
        say(j.error || "L'envoi a échoué. Réessaie plus tard.", true);
      }
    } catch (_) {
      say("Impossible de joindre Nemos. Réessaie dans un instant.", true);
    }
    btn.disabled = false;
  });
})();
