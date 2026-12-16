// Settings > General, "Sauvegarder et restaurer" (#512): one .zip with the user's data, the keys only when ticked,
// and its restoration after showing what it holds. Server side: backup.js.
(() => {
  const box = document.getElementById("set-backup");
  if (!box) return;
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const button = (text, cls, fn) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", fn); return b; };
  const OFFLINE = "Impossible de joindre le moteur de Jarvis.";
  const head = { "X-Jarvis": "1" };
  async function post(what, body) {
    const raw = body instanceof Blob;
    try {
      const r = await fetch("/api/backup" + what, { method: "POST", headers: raw ? head : { ...head, "Content-Type": "application/json" }, body: raw ? body : JSON.stringify(body || {}) });
      const d = await r.json().catch(() => ({}));
      return r.ok || d.error ? d : { error: OFFLINE };
    } catch (_) { return { error: OFFLINE }; }
  }

  const keys = el("input"), keysRow = el("label", "check-row"), priv = el("p", "warn", "Garde ce fichier pour toi : avec lui, n'importe qui peut utiliser tes clés et tes accès. Ne l'envoie à personne.");
  keys.type = "checkbox"; keys.id = "backup-keys"; priv.hidden = true;
  keysRow.append(keys, " ", el("span", "", "Inclure mes clés et mes accès (clés API, outils externes, services, agenda)"));
  keys.addEventListener("change", () => { priv.hidden = !keys.checked; });
  const file = el("input"), found = el("div", "warn-box"), msg = el("p", "ok-msg");
  file.type = "file"; file.accept = ".zip,application/zip"; file.hidden = true;
  found.hidden = true;
  msg.setAttribute("role", "status");
  const say = (text, cls = "warn") => { msg.className = cls; msg.textContent = text; };

  const save = button("Sauvegarder", "pill-btn primary", async () => {
    say("");
    const r = await post("", { keys: keys.checked });
    if (r.error) return say(r.error);
    const a = el("a"); a.href = r.url; a.download = ""; document.body.append(a); a.click(); a.remove();
    say("✓ Sauvegarde lancée : le fichier .zip arrive dans tes téléchargements. Garde-le ailleurs que sur cet ordinateur.", "ok-msg");
  });
  const load = button("Restaurer…", "pill-btn", () => { file.value = ""; file.click(); });
  const busy = (on) => { save.disabled = load.disabled = on; };
  file.addEventListener("change", async () => {
    const f = file.files[0];
    if (!f) return;
    found.hidden = true; busy(true); say("Vérification du fichier…", "ok-msg");
    const r = await post("/check", f);
    busy(false);
    if (r.error) return say(r.error);
    say(""); show(r);
  });

  const SYSTEMS = { win32: "Windows", darwin: "macOS", linux: "Linux" };
  function show({ id, info }) {
    const date = info.createdAt ? new Date(info.createdAt).toLocaleString(window.LOCALE || "fr-FR", { dateStyle: "long", timeStyle: "short" }) : "?";
    const own = (text) => { const s = el("span", "", text); s.dataset.noi18n = ""; return s; };
    const title = el("strong", "", "Contenu de la sauvegarde"), from = el("p"), ul = el("ul");
    from.append(own(date + " · Jarvis " + info.version + (SYSTEMS[info.platform] ? " · " + SYSTEMS[info.platform] : "")));
    const c = info.counts;
    for (const [n, label] of [[c.meetings, "Réunions"], [c.sessions, "Conversations"], [c.memories, "Souvenirs"], [c.agents, "Agents ajoutés"], [c.skills, "Skills"], [c.knowHow, "Savoir-faire"]]) {
      const li = el("li"); li.append(el("span", "", label), own(" : " + n)); ul.append(li);
    }
    const row = el("div", "row");
    row.append(
      button("Restaurer cette sauvegarde", "pill-btn primary", () => go(id)),
      button("Annuler", "link-btn", () => { found.hidden = true; post("/cancel"); }),
    );
    found.replaceChildren(title, from, ul,
      el("p", "", info.keys ? "Tes clés et tes accès sont dans ce fichier : ils remplaceront ceux de cet ordinateur." : "Ce fichier ne contient pas de clés : celles de cet ordinateur sont gardées."),
      el("p", "", "Tes réglages, souvenirs et agents seront remplacés par ceux du fichier. Les réunions et conversations s'ajoutent à celles d'ici. L'état actuel est sauvegardé juste avant."),
      el("p", "", "Ne restaure qu'un fichier que tu as fait toi-même."), row);
    found.hidden = false;
    found.scrollIntoView({ block: "nearest" });
  }
  async function go(id) {
    found.hidden = true; busy(true); say("Restauration en cours… Jarvis va redémarrer.", "ok-msg");
    const before = await (await fetch("/api/backup").catch(() => null))?.json().catch(() => null);
    const r = await post("/restore", { id });
    if (r.error) { busy(false); return say(r.error); }
    // the engine restarts: reload once another one answers
    for (let i = 0; i < 60; i++) {
      await new Promise((ok) => setTimeout(ok, 1000));
      try {
        const now = await (await fetch("/api/backup", { signal: AbortSignal.timeout(3000) })).json();
        if (now.boot && now.boot !== (before || {}).boot) { alert(T("✓ Sauvegarde restaurée. L'état d'avant est gardé dans ce fichier :") + "\n" + r.saved); return location.reload(); }
      } catch (_) {}
    }
    busy(false); say("Ta sauvegarde est restaurée, mais Jarvis n'a pas redémarré. Ferme-le, puis ouvre-le de nouveau.");
  }

  const row = el("div", "row");
  row.append(save, load, file);
  box.append(el("h3", "", "Sauvegarder et restaurer"),
    el("p", "muted", "Réunions, conversations, souvenirs, agents, skills et réglages dans un seul fichier .zip, pour changer d'ordinateur ou te protéger d'une panne."),
    keysRow, priv, row, found, msg);
})();
