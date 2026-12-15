// Agent identities: the name, avatar, personality and voice of every agent, built-in (Jarvis)
// or added (agents.json). One store fed by GET /api/agents, read by the home page, the Dialogue bubbles,
// the agents window and the voice. The built-in ones are saved through PUT /api/agents/<id>/identity.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (tag, cls, text) => { const e = el(tag, cls, text); e.dataset.noi18n = ""; return e; };

  // Small line drawings, no image file: they take the theme's colours (currentColor).
  const S = (body) => '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + body + "</svg>";
  const AVATARS = {
    jarvis: "",   // the app icon itself
    orbe: S('<circle cx="12" cy="12" r="8"/><path d="M4 12h16"/><path d="M12 4a12 12 0 0 1 0 16"/><path d="M12 4a12 12 0 0 0 0 16"/>'),
    onde: S('<path d="M3 12h2"/><path d="M7 8v8"/><path d="M11 5v14"/><path d="M15 9v6"/><path d="M19 11v2"/>'),
    plume: S('<path d="M20 4c-6 0-12 4-13 13l-3 3"/><path d="M20 4c0 7-5 12-13 13"/><path d="M9 15l5-5"/>'),
    cible: S('<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="4"/><circle cx="12" cy="12" r="0.8" fill="currentColor"/>'),
    boussole: S('<circle cx="12" cy="12" r="8"/><path d="m15.5 8.5-2 5-5 2 2-5z"/>'),
    bulle: S('<path d="M5 5h14a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-8l-4 3v-3H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z"/><path d="M8 10h8"/><path d="M8 13h5"/>'),
    soleil: S('<circle cx="12" cy="12" r="3.5"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4"/>'),
    etoile: S('<path d="m12 4 2.4 5 5.4.6-4 3.7 1.1 5.4L12 16l-4.9 2.7 1.1-5.4-4-3.7 5.4-.6z"/>'),
    feuille: S('<path d="M5 19c0-9 5-14 14-14 0 9-5 14-14 14z"/><path d="M5 19 13 11"/>'),
    robot: S('<rect x="5" y="8" width="14" height="11" rx="3"/><path d="M12 4v4"/><circle cx="9.5" cy="13" r="1"/><circle cx="14.5" cy="13" r="1"/><path d="M10 16.5h4"/>'),
    eclair: S('<path d="M13 3 5 14h6l-1 7 8-11h-6z"/>'),
  };

  let data = { agents: [], builtin: [], examples: [] };
  const listeners = [];
  function set(d) {
    if (!d || !d.agents || !d.builtin) return;
    data = d;
    for (const fn of listeners) { try { fn(d); } catch (_) {} }
  }
  async function load() {
    try {
      const r = await fetch("/api/agents", { headers: { "X-Jarvis": "1" } });
      set(await r.json());
    } catch (_) {}
  }
  // { id, name, avatar, icon, voice, role?, fields?, builtin } of a built-in or added agent; the Dialogue when unknown.
  function get(id) {
    if (!id || id === "dialogue") id = "jarvis";   // Jarvis's id before #309
    const b = data.builtin.find((x) => x.id === id);
    if (b) return b;
    const a = data.agents.find((x) => x.id === id);
    if (a) return { ...a, fields: ["name", "avatar", "personality", "voice"], builtin: false };
    return data.builtin.find((x) => x.id === "jarvis") || { id: "jarvis", name: "Jarvis", avatar: "g:jarvis", voice: "", builtin: true };
  }
  const voiceFor = (id) => (get(id).voice || "");

  function avatarEl(it, size) {
    const s = el("span", "avatar");
    if (size) { s.style.width = s.style.height = size + "px"; s.style.fontSize = Math.round(size * 0.5) + "px"; }
    const v = (it && it.avatar) || "";
    if (v === "g:jarvis") { const img = el("img"); img.src = "/icon-192.png"; img.alt = ""; s.classList.add("avatar-app"); s.append(img); }
    else if (v.startsWith("g:") && AVATARS[v.slice(2)]) s.innerHTML = AVATARS[v.slice(2)];
    else if (v.startsWith("data:image/")) { const img = el("img"); img.src = v; img.alt = ""; s.classList.add("avatar-photo"); s.append(img); }
    else { s.dataset.noi18n = ""; s.textContent = (it && it.icon) || ((it && it.name) || "?").slice(0, 1).toUpperCase(); }
    return s;
  }

  // A 96 px square cut from the middle of the image: small enough for reglages.json or agents.json.
  function shrink(file) {
    return new Promise((resolve) => {
      const rd = new FileReader();
      rd.onload = () => {
        const img = new Image();
        img.onload = () => {
          const c = document.createElement("canvas");
          c.width = c.height = 96;
          const side = Math.min(img.width, img.height);
          c.getContext("2d").drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, 96, 96);
          resolve(c.toDataURL("image/webp", 0.85));
        };
        img.onerror = () => resolve("");
        img.src = rd.result;
      };
      rd.onerror = () => resolve("");
      rd.readAsDataURL(file);
    });
  }

  // Gallery + import. Returns { el, value() }.
  function avatarPicker(current, fallback) {
    let value = current || "";
    const box = el("div", "avatar-grid");
    const mark = () => { for (const b of box.querySelectorAll(".avatar-pick")) b.setAttribute("aria-pressed", String(b.dataset.v === value)); };
    const pick = (v, title) => {
      const b = el("button", "avatar-pick");
      b.type = "button";
      b.dataset.v = v;
      b.title = title;
      b.setAttribute("aria-label", title);
      b.append(avatarEl({ avatar: v, icon: fallback && fallback.icon, name: fallback && fallback.name }, 36));
      b.addEventListener("click", () => { value = v; mark(); });
      return b;
    };
    for (const k of Object.keys(AVATARS)) box.append(pick("g:" + k, T("Image de la galerie")));
    if (value.startsWith("data:")) box.append(pick(value, T("Ton image")));
    const file = el("input");
    file.type = "file";
    file.accept = "image/png,image/jpeg,image/webp,image/gif";
    file.hidden = true;
    const imp = el("button", "avatar-pick avatar-import", "+");
    imp.type = "button";
    imp.title = T("Importer une image");
    imp.setAttribute("aria-label", T("Importer une image"));
    imp.addEventListener("click", () => file.click());
    file.addEventListener("change", async () => {
      const f = file.files && file.files[0];
      if (!f) return;
      const url = await shrink(f);
      file.value = "";
      if (!url) return;
      const old = box.querySelector('.avatar-pick[data-v^="data:"]');
      if (old) old.remove();
      box.insertBefore(pick(url, T("Ton image")), imp);
      value = url;
      mark();
    });
    box.append(imp, file);
    mark();
    return { el: box, value: () => value };
  }

  // The voices of the page's language, plus the default one (Settings > Voice). Returns { el, value() }.
  function voicePicker(current, name) {
    const row = el("div", "row");
    const sel = el("select");
    sel.append(new Option(T("Voix par défaut (Réglages > Voix)"), ""));
    const voices = typeof frenchVoices === "function" ? frenchVoices() : [];
    for (const v of voices) { const o = new Option(v.name.replace(/^Microsoft /, "").replace(/ - [^-]*$/, ""), v.name); o.dataset.noi18n = ""; sel.append(o); }
    if (current && !voices.some((v) => v.name === current)) { const o = new Option(current, current); o.dataset.noi18n = ""; sel.append(o); }
    sel.value = current || "";
    const test = el("button", "btn-ghost small", "Écouter");
    test.type = "button";
    test.addEventListener("click", () => { if (typeof speak === "function") speak((typeof name === "function" ? name() : name) + ". " + T("Je suis là si tu as besoin de moi."), true, sel.value); });
    row.append(sel, test);
    // the app's own dropdown, like "Modèle" below it (#450): this select is built after rich-select.js enhanced the page.
    // Voice names stay as they are (the default entry is translated when it is created).
    sel.dataset.noi18n = "";
    row.classList.add("voice-row");
    if (window.richSelect) window.richSelect(sel);
    return { el: row, value: () => sel.value };
  }

  // ---- identity window of a built-in agent ----
  const modal = el("div", "modal");
  modal.id = "identity";
  modal.hidden = true;
  modal.innerHTML = '<div class="modal-box identity-box" role="dialog" aria-modal="true" aria-labelledby="identity-title">' +
    '<button type="button" class="icon-btn modal-x" title="Fermer" aria-label="Fermer"><svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg></button>' +
    '<h2 id="identity-title">Personnaliser l\'agent</h2><p class="muted small identity-role"></p><form autocomplete="off"></form></div>';
  document.body.appendChild(modal);
  const close = () => { modal.hidden = true; };
  modal.querySelector(".modal-x").addEventListener("click", close);
  modal.addEventListener("click", (e) => { if (e.target === modal) close(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !modal.hidden) close(); });

  const field = (label, child) => { const f = el("div", "field"); f.append(el("span", "field-label", label), child); return f; };
  function edit(id) {
    const it = get(id);
    if (!it.builtin) { if (window.openAgentForm) window.openAgentForm(id); return; }
    if (window.openAgentForm) { window.openAgentForm(id); return; }
    const role = modal.querySelector(".identity-role");
    role.textContent = "";
    role.append(el("span", "", "Agent"), " ", el("span", "", it.role || ""));
    const form = modal.querySelector("form");
    form.innerHTML = "";
    const name = el("input");
    name.type = "text"; name.maxLength = 40; name.value = it.name; name.dataset.noi18n = "";
    const nf = field("Nom", name);
    // short or common names are hard to call by voice (#247): said while typing, never refused
    const hint = el("p", "muted small");
    const nameHint = () => { const t = window.WakeWords ? window.WakeWords.issueText(name.value || it.name) : ""; hint.textContent = T(t); hint.hidden = !t; };
    name.addEventListener("input", nameHint);
    nameHint();
    nf.append(hint);
    form.append(nf);
    const av = avatarPicker(it.avatar, it);
    form.append(field("Image", av.el));
    let pers = null, voice = null;
    if ((it.fields || []).includes("personality")) {
      pers = el("textarea");
      pers.rows = 4; pers.maxLength = 1000; pers.value = it.personality || "";
      pers.placeholder = T("Par exemple : pince-sans-rire, phrases courtes, une touche d'humour.");
      const f = field("Personnalité (facultatif)", pers);
      f.append(el("p", "muted small", "Elle règle son ton ; ses consignes et ses outils ne changent pas."));
      form.append(f);
    }
    if ((it.fields || []).includes("voice")) {
      voice = voicePicker(it.voice, () => name.value || it.name);
      form.append(field("Voix", voice.el));
    }
    const msg = el("span", "warn");
    const r = el("div", "row"); r.append(msg); form.append(r);
    const foot = el("div", "modal-foot identity-foot");
    const reset = el("button", "btn-ghost", "Rétablir");
    reset.type = "button";
    const save = el("button", "btn-primary", "Enregistrer");
    save.type = "submit";
    foot.append(reset, save);
    form.append(foot);
    const send = async (body) => {
      save.disabled = reset.disabled = true;
      let res;
      try {
        res = await (await fetch("/api/agents/" + id + "/identity", { method: "PUT", headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: JSON.stringify(body) })).json();
      } catch (_) { res = { error: "Impossible de joindre le moteur de Jarvis." }; }
      save.disabled = reset.disabled = false;
      if (res.error) { msg.textContent = res.error; return; }
      set(res);
      close();
    };
    reset.addEventListener("click", () => { if (confirm(T("Rétablir le nom, l'image, la personnalité et la voix d'origine ?"))) send({}); });
    form.onsubmit = (e) => { e.preventDefault(); send({ name: name.value, avatar: av.value(), personality: pers ? pers.value : "", voice: voice ? voice.value() : "" }); };
    modal.hidden = false;
    name.focus();
  }

  window.Identity = { AVATARS, set, load, get, list: () => data, voiceFor, avatarEl, avatarPicker, voicePicker, edit, onChange: (fn) => listeners.push(fn) };
  load();
})();
