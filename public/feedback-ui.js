// "Nemos te plaît ?" card of the right panel (#180): five faces, then a message. The page only talks to the local
// server, which sends the e-mail. The card of the shortcuts and the donation link of the same panel are wired here too.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const form = $("feedback-form"), more = $("feedback-more"), status = $("feedback-status"), faces = $("feedback-faces");
  const MOUTH = ["M8 16.500c1-1.700 2.400-2.500 4-2.500s3 .8 4 2.500", "M8.500 15.800c1-.900 2.200-1.300 3.500-1.300s2.500.4 3.500 1.300", "M8.500 15h7", "M8.500 14.300c1 .9 2.200 1.300 3.500 1.300s2.500-.4 3.500-1.300", "M7.500 13.500c.6 2.400 2.300 3.600 4.500 3.600s3.900-1.200 4.500-3.600z"];
  const NAMES = ["Très déçu", "Déçu", "Mitigé", "Content", "Ravi"];
  const ASK = ["Qu'est-ce qui ne va pas ?", "Qu'est-ce qui ne va pas ?", "Qu'est-ce qui pourrait être mieux ?", "Qu'est-ce qui te plaît ?", "Qu'est-ce qui te plaît ?"];
  let mark = 0;

  function say(text, isError) {
    status.textContent = text;
    status.classList.toggle("error", !!isError);
  }
  function choose(n) {
    mark = n;
    for (const b of faces.children) b.setAttribute("aria-pressed", String(+b.dataset.mark === n));
    more.hidden = !n;
    if (!n) return;
    say("");
    $("feedback-ask").textContent = ASK[n - 1];
    $("feedback-message").focus();
  }
  NAMES.forEach((name, i) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "face face-" + (i + 1);
    b.dataset.mark = i + 1;
    b.title = T(name);
    b.setAttribute("aria-label", T(name));
    b.setAttribute("aria-pressed", "false");
    b.innerHTML = `<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="M9 9.500v.01M15 9.500v.01" stroke-width="2.400"/><path d="${MOUTH[i]}"/></svg>`;
    b.addEventListener("click", () => choose(mark === i + 1 ? 0 : i + 1));
    faces.append(b);
  });
  $("feedback-cancel").addEventListener("click", () => { const b = faces.children[mark - 1]; choose(0); if (b) b.focus(); });

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const btn = $("feedback-send");
    btn.disabled = true;
    say("Envoi…", false);
    try {
      const r = await fetch("/api/feedback", {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Nemos": "1" },
        body: JSON.stringify({ type: "avis" + mark, message: $("feedback-message").value, email: $("feedback-email").value }),
      });
      const j = await r.json().catch(() => ({}));
      if (r.ok && j.ok) {
        $("feedback-message").value = "";
        choose(0);
        say("Merci, c'est envoyé", false);
      } else {
        say(j.error || "L'envoi a échoué. Réessaie plus tard.", true);
      }
    } catch (_) {
      say("Impossible de joindre Nemos. Réessaie dans un instant.", true);
    }
    btn.disabled = false;
  });

  // ---- the donation ----
  if (typeof DONATION_URL === "string" && DONATION_URL) $("side-donate-go").href = DONATION_URL; else $("side-donate").hidden = true;

  // ---- the shortcuts, as set in Settings > Voix ----
  const KEYS = [["talk", "Dicter", "handsfree", "dictée continue"], ["dialog", "Parler à Nemos", "dialogfree", "mains libres"]];
  function drawKeys() {
    const { state, label } = window.ShortcutsUi, set = state().shortcuts || {}, box = $("side-keys");
    box.replaceChildren();
    for (const [main, name, free, freeName] of KEYS) {
      const row = document.createElement("div"), top = document.createElement("div"), n = document.createElement("span"), k = document.createElement("kbd");
      row.className = "side-key"; top.className = "side-key-top";
      n.textContent = name;
      k.textContent = label(set[main]); k.dataset.noi18n = "";
      top.append(n, k);
      row.append(top);
      if (set[free]) {
        const p = document.createElement("p"), parts = set[free].split("+"), last = parts[parts.length - 1], keys = document.createElement("span"), what = document.createElement("span");
        const twice = parts.length > 1 && parts[parts.length - 2] === last;
        p.className = "muted small";
        keys.dataset.noi18n = "";
        keys.textContent = label(twice ? last : set[free]);
        what.textContent = (twice ? "deux fois : " : ": ") + freeName;
        p.append(keys, " ", what);
        row.append(p);
      }
      box.append(row);
    }
  }
  if (window.ShortcutsUi) {
    window.ShortcutsUi.subscribe(drawKeys);
    new MutationObserver(() => { if (!$("side-panel").hidden) window.ShortcutsUi.load(); }).observe($("side-panel"), { attributes: true, attributeFilter: ["hidden"] });
  }
  $("side-keys-edit").addEventListener("click", () => { window.openSetup("", "voix"); const b = $("shortcuts-box"); if (b) b.scrollIntoView({ block: "center" }); });
})();
