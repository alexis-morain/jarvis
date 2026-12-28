// Settings > AI, "Modèles sur ce PC" (#516): whisper.cpp for the voice, Ollama for the conversation: what is here, its size,
// what suits this computer, downloads with their progress. On Windows, installs Ollama too (#517). Server side: ollama.js.
(() => {
  const box = document.getElementById("set-local-models");
  if (!box) return;
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };
  const gb = (mb) => (mb >= 1000 ? T((Math.round(mb / 100) / 10).toLocaleString(window.LOCALE || "fr-FR") + " Go") : T(Math.round(mb) + " Mo"));
  let st = null, timer = 0, changed = () => {}, typed = "", note = { text: "", cls: "" }, wasBusy = false, voiceBusy = false;

  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: body ? JSON.stringify(body) : undefined });
      const d = await r.json().catch(() => ({}));
      return r.ok || d.error ? d : { error: "Impossible de joindre le moteur de Nemos." };
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos." }; }
  }
  const say = (text, cls = "warn") => { note = { text, cls }; };
  async function act(what, body, ok) {
    say("");
    const r = await api("POST", "/api/local-models/" + what, body || {});
    if (r.error) say(r.error);
    else { st = r; if (ok) say(ok, "ok-msg"); if (what === "remove" || what === "use") changed(); }
    render();
    later();
    return !r.error;
  }

  const button = (text, cls, fn, label) => { const b = el("button", cls, text); b.type = "button"; if (label) b.setAttribute("aria-label", T(text) + " : " + label); b.addEventListener("click", fn); return b; };
  const meter = (percent) => { const m = el("div", "wel-meter ai-meter"), s = el("span"); s.style.width = Math.min(100, percent || 0) + "%"; m.setAttribute("role", "progressbar"); m.setAttribute("aria-valuenow", String(percent || 0)); m.append(s); return m; };
  function row(name, sub, ...right) {
    const r = el("div", "ai-card"), t = el("div", "ai-card-text");
    t.append(own("strong", "", name));
    if (sub) t.append(sub);
    r.append(t, ...right.filter(Boolean));
    return r;
  }
  const subOf = (...parts) => { const s = el("span", "ai-card-state muted"); parts.filter(Boolean).forEach((p, i) => { if (i) s.append(" · "); s.append(typeof p === "string" ? el("span", "", p) : p); }); return s; };
  const size = (mb) => own("span", "", gb(mb));

  function voice() {
    const w = st.whisper, out = [el("h5", "", "Pour la voix (Whisper)")];
    if (w.supported === false) return [...out, el("p", "muted small", "La transcription sur ce PC n'est pas disponible sur cet ordinateur.")];
    const cards = el("div", "ai-cards");
    for (const m of w.models) {
      const busy = w.progress && w.progress.model === m.id;
      const c = row(m.name, subOf(size(m.sizeMb), m.shared ? "Reconnu sur ce PC" : m.installed ? "Installé" : m.id === w.recommended ? "Conseillé pour ton ordinateur" : ""),
        // the file of another app: not ours to delete
        m.shared ? null : m.installed ? button("Supprimer", "link-btn", () => { if (confirm(T("Supprimer ce modèle de ton ordinateur ?"))) act("remove", { name: m.id, engine: "whisper" }); }, m.name)
          : busy ? null : button("Télécharger", "pill-btn", async () => {
            say("");
            const r = await api("POST", "/api/local-engine/install", { model: m.id });
            if (r.error) say(r.error); else voiceBusy = true;
            await load();
          }, m.name));
      if (busy) c.append(meter(w.progress.percent));
      cards.append(c);
    }
    out.push(cards);
    if (w.error) out.push(el("p", "warn small", w.error));
    return out;
  }

  function setup(s) {
    const out = [];
    const STEPS = { download: "Téléchargement d'Ollama… tu peux continuer pendant ce temps.", check: "Vérification de la signature…", window: "Suis les étapes dans la fenêtre d'installation d'Ollama.", start: "Nemos attend qu'Ollama démarre…" };
    if (s.step) { out.push(el("p", "muted small", STEPS[s.step])); if (s.step === "download") out.push(meter(s.percent)); return out; }
    out.push(el("p", "muted small", "Ollama fait tourner des IA sur ton ordinateur, gratuitement et sans internet. Il n'est pas installé, ou il est fermé."));
    const line = el("div", "row"), a = el("a", "", "Page officielle d'Ollama");
    a.href = s.link; a.target = "_blank"; a.rel = "noopener";
    if (s.present) line.append(button("Ouvrir Ollama", "pill-btn primary", () => act("open")));
    else if (s.offered) line.append(button("Installer Ollama", "pill-btn primary", () => act("install")), el("span", "muted small", "Environ 2 Go à télécharger"));
    line.append(a);
    out.push(line);
    if (s.error) out.push(el("p", "warn small", s.error));
    return out;
  }

  function talk() {
    const o = st.ollama, out = [el("h5", "", "Pour la discussion (Ollama)")];
    if (!o.running) return [...out, ...setup(o.setup)];
    const cards = el("div", "ai-cards");
    for (const m of o.models) {
      cards.append(row(m.name, subOf(size(m.sizeMb), m.params ? own("span", "", m.params) : ""),
        button("Discuter avec", "pill-btn", () => act("use", { name: m.name }, "✓ Ce modèle répond maintenant en premier dans le Dialogue."), m.name),
        button("Supprimer", "link-btn", () => { if (confirm(T("Supprimer ce modèle de ton ordinateur ?"))) act("remove", { name: m.name }); }, m.name)));
    }
    for (const p of o.pulls) {
      const c = row(p.name, p.error ? el("span", "ai-card-state bad", p.error) : subOf(own("span", "", p.total ? `${gb(p.received / 1e6)} / ${gb(p.total / 1e6)}` : "…"), own("span", "", p.percent + " %")),
        p.error ? button("Réessayer", "link-btn", () => act("pull", { name: p.name }), p.name) : null,
        button(p.error ? "Retirer" : "Annuler", "link-btn", () => act("cancel", { name: p.name }), p.name));
      if (!p.error) c.append(meter(p.percent));
      cards.append(c);
    }
    out.push(cards);
    const left = o.suggested.filter((m) => !m.installed && !o.pulls.some((p) => p.name === m.id));
    if (left.length) {
      out.push(el("p", "muted small", "Conseillés selon la mémoire de ton ordinateur :"));
      const more = el("div", "ai-cards");
      for (const m of left) {
        more.append(row(m.name, subOf(size(m.sizeMb), m.about, m.best ? "Conseillé pour ton ordinateur" : m.fits ? "" : "Trop lourd pour cet ordinateur"),
          button("Télécharger", m.best ? "pill-btn primary" : "pill-btn", () => { if (m.fits || confirm(T("Ce modèle risque d'être très lent ou de ne pas démarrer sur cet ordinateur. Le télécharger quand même ?"))) act("pull", { name: m.id }); }, m.name)));
      }
      out.push(more);
    }
    const form = el("form", "row"), input = el("input");
    input.type = "text"; input.value = typed; input.spellcheck = false;
    input.placeholder = "Nom d'un modèle Ollama, ou adresse Hugging Face";
    input.setAttribute("aria-label", "Nom d'un modèle Ollama, ou adresse Hugging Face");
    input.addEventListener("input", () => { typed = input.value; });
    const go = el("button", "pill-btn", "Télécharger");
    go.type = "submit";
    form.append(input, go);
    form.addEventListener("submit", async (e) => { e.preventDefault(); if (typed.trim() && await act("pull", { name: typed })) { typed = ""; render(); } });
    out.push(form);
    return out;
  }

  function render() {
    if (!st) return;
    // typing a name goes on while the progress bars move
    const focused = box.contains(document.activeElement) && document.activeElement.tagName === "INPUT" ? document.activeElement.selectionStart : -1;
    const used = [...st.whisper.models.filter((m) => m.installed && !m.shared), ...st.ollama.models].reduce((n, m) => n + m.sizeMb, 0);
    const facts = el("p", "muted small");
    facts.append(el("span", "", "Mémoire :"), " ", own("b", "", T(st.ramGb + " Go")), " · ", el("span", "", "Espace libre :"), " ", own("b", "", st.freeDiskGb == null ? "?" : T(st.freeDiskGb + " Go")), " · ", el("span", "", "Utilisé par les modèles :"), " ", own("b", "", gb(used)));
    const sec = el("section", "ai-step");
    sec.append(el("h4", "", "Modèles sur ce PC"), facts, ...voice(), ...talk());
    if (note.text) { const p = el("p", note.cls + " small", note.text); p.setAttribute("role", "status"); sec.append(p); }
    box.replaceChildren(sec);
    if (focused >= 0) { const i = box.querySelector("input"); if (i) { i.focus(); i.setSelectionRange(focused, focused); } }
  }

  const busy = () => !!st && (st.ollama.pulls.some((p) => !p.error) || !!st.ollama.setup.step || !!st.whisper.progress);
  function later() {
    clearTimeout(timer);
    const now = busy();
    if (wasBusy && !now) { changed(); if (voiceBusy) finishVoice(); }
    wasBusy = now;
    if (now) timer = setTimeout(load, 1000);
  }
  // the engine just installed joins the transcription lists, as from "Ajouter une IA"
  async function finishVoice() { voiceBusy = false; if (st.whisper.installed && !st.whisper.error) { await api("POST", "/api/ai/providers", { id: "local" }); changed(); } }
  async function load() {
    const r = await api("GET", "/api/local-models");
    if (r.ollama) { st = r; render(); }
    later();
  }
  window.loadLocalModels = (onChange) => { if (onChange) changed = onChange; load(); };
})();
