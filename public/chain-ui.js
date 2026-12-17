// Settings > AI and the first-launch "Ajoute ta première IA" step:
// 1. the AIs added (one card each, "Ajouter une IA" menu), 2. one ordered list of models per use (dictation,
// meeting transcription, chat and summaries), reordered by drag and drop or the arrow keys, 3. where the data goes (ai-setup.js).
// Texts are written in French like the rest of the page: i18n.js translates them.
(() => {
  const NO_SERVER = "Impossible de joindre le moteur de Jarvis.";
  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: body ? { "Content-Type": "application/json" } : {}, body: body ? JSON.stringify(body) : undefined });
      const data = await r.json().catch(() => ({}));
      if (!r.ok && !data.error) data.error = r.status === 404 ? "Cette version de Jarvis ne connaît pas encore ce réglage." : NO_SERVER;
      return data;
    } catch (_) { return { error: NO_SERVER }; }
  }

  const USES = ["dictation", "transcription", "chat"];
  // The one place that reads the server's answer (GET /api/ai, #134, documented in CONTRIBUTING.md "AI settings API"):
  // the rest of this file only sees this shape.
  const BLOCKED = { key: "key", model: "missing", paid: "paid" };
  function normalize(r) {
    const chains = r.chains || {};
    const entry = (e) => ({ provider: String(e.provider || ""), model: String(e.model || ""), ...(e.baseUrl ? { baseUrl: String(e.baseUrl) } : {}), label: e.label || "", ready: e.ready !== false, paid: !!e.paid });
    const ai = {
      providers: (r.providers || []).map((p) => ({
        id: p.id,
        added: p.configured !== undefined ? !!p.configured : p.added !== undefined ? !!p.added : !!(p.hasKey || p.detected),
        keyState: p.keyState || (p.hasKey ? "ok" : "none"),
        detected: !!p.detected,
        keyHelp: p.keyHelp || "",
        baseUrl: p.baseUrl || "",
        credit: p.credit || null,
        // one entry per saved address of "custom" and "ollama" (#284)
        instances: Array.isArray(p.instances) ? p.instances.map((x) => ({ baseUrl: String(x.baseUrl || ""), keyState: x.keyState || (x.hasKey ? "ok" : "none"), detected: !!x.detected, usage: Array.isArray(x.usage) ? x.usage : [], limits: x.limits || null, modelLimits: x.modelLimits || {} })) : null,
        usage: Array.isArray(p.usage) ? p.usage : [],
        limits: p.limits || null,
        modelLimits: p.modelLimits || {},
      })),
      chains: {}, compatible: {}, states: {}, stateItems: [],
      local: r.local || {},
    };
    // each item carries its own state; older drafts sent a separate map keyed "provider:model"
    const stateOf = (s) => {
      if (!s || !s.state || s.state === "ok") return null;
      const until = typeof s.until === "number" ? s.until : s.until ? Date.parse(s.until) : 0;
      return { state: s.state === "blocked" ? BLOCKED[s.reason] || "key" : s.state, until, reason: s.reason || "" };
    };
    for (const [k, s] of Object.entries(r.states || {})) { const x = stateOf(s); if (x) ai.states[k] = x; }
    for (const u of USES) {
      ai.chains[u] = (chains[u] || []).map(entry);
      ai.compatible[u] = ((r.compatible || {})[u] || []).map(entry);
      for (const e of chains[u] || []) {
        const x = stateOf(e.state);
        if (x) { ai.states[String(e.provider) + ":" + String(e.model || "")] = x; ai.stateItems.push({ provider: String(e.provider), baseUrl: String(e.baseUrl || ""), state: x }); }
      }
    }
    return ai;
  }
  // what PUT /api/ai/chains takes back
  const bare = (list) => list.map((e) => ({ provider: e.provider, model: e.model, ...(e.baseUrl ? { baseUrl: e.baseUrl } : {}) }));

  // The editable system prompts (#158), edited from each app's card (Dialogue, Dictée) since the IA settings
  // keep only the providers.
  const PROMPTS = [
    { key: "dictation", title: "Consigne de nettoyage de la dictée", hint: "Sert à corriger le texte dicté dans une autre appli (tics de langage, ponctuation, auto-corrections) sans jamais obéir à ce que tu dictes. Ton profil est ajouté automatiquement." },
    { key: "dialog", title: "Consigne de Jarvis (Dialogue)", hint: "Sa personnalité et sa façon de répondre. Garde {{longueur}} : Jarvis y met la longueur choisie. La date et l'heure, ton profil, tes préférences, ta mémoire, ton agenda et les actions (rappels, notes…) sont ajoutés automatiquement." },
    { key: "focus", title: "Consigne de Focus", hint: "Envoyée quand Focus découpe ta tâche en étapes et quand il fait le bilan de ta session. La forme de la réponse (liste d'étapes) et ta langue sont ajoutées automatiquement." },
    // #363: the meeting transcript clean-up, edited from the Réunion app's settings, with its on/off switch
    { key: "meeting", title: "Consigne de correction de la transcription (Réunion)", hint: "Envoyée à la fin d'une réunion pour réparer les mots mal entendus, recoller les phrases coupées et retirer les doublons d'écho, à partir du titre, des participants, de tes notes et du dictionnaire. Jamais de reformulation ni de résumé. La transcription brute reste disponible." },
  ];
  // When each app's prompt is used (#348): the Assistant shares the Dialogue's, Réunion follows the summary templates
  // and carries the transcript clean-up (#363).
  const APP_PROMPT = { dialogue: "dialog", assistant: "dialog", dictee: "dictation", dictation: "dictation", focus: "focus", reunion: "meeting" };
  const APP_NOTE = {
    assistant: "L'Assistant reprend la consigne de Jarvis du Dialogue : la modifier ici la change aussi dans le Dialogue. La fenêtre capturée lui est ajoutée automatiquement.",
  };
  // The on/off switch that goes with a prompt (its key in the settings, and the label shown).
  const CLEAN = {
    dictation: { key: "cleanDictation", label: "Nettoyer le texte dicté avec l'IA", help: "Dans les autres applis : un peu plus lent, et le texte brut est écrit si l'IA ne répond pas." },
    meeting: { key: "cleanMeeting", label: "Corriger la transcription à la fin de la réunion", help: "L'IA répare les mots mal entendus, les phrases coupées et les doublons. La transcription brute reste disponible, et c'est elle qui est gardée si l'IA échoue." },
  };
  // One editable prompt (title, hint, textarea, save/reset). `pr` holds { defaults, max, saved, draft, flags, scope }.
  function promptBlock(p, pr, saveBody) {
    const block = document.createElement("div");
    const ta = el("textarea", { rows: 10, maxLength: pr.max, spellcheck: false, value: pr.draft[p.key] });
    ta.setAttribute("data-noi18n", "");
    ta.setAttribute("aria-label", p.title);
    const count = el("span", { className: "muted small" });
    const note = el("span", { className: "ok-msg", "aria-live": "polite" });
    const same = () => ta.value.trim() === pr.defaults[p.key].trim();
    const upd = () => { count.textContent = ta.value.length + " / " + pr.max; reset.disabled = same() && !pr.saved[p.key]; };
    const reset = el("button", { type: "button", className: "pill-btn", textContent: "Revenir au texte par défaut" });
    let timer = 0;
    ta.addEventListener("input", () => { pr.draft[p.key] = ta.value; upd(); clearTimeout(timer); timer = setTimeout(save, 1000); });
    ta.addEventListener("change", () => { clearTimeout(timer); save(); });
    const save = async () => { if (await saveBody({ [p.key]: same() ? "" : ta.value }, note)) { pr.saved[p.key] = same() ? "" : ta.value.trim(); upd(); } };
    reset.addEventListener("click", async () => { clearTimeout(timer); ta.value = pr.defaults[p.key]; pr.draft[p.key] = ta.value; if (await saveBody({ [p.key]: "" }, note)) pr.saved[p.key] = ""; upd(); });
    upd();
    block.append(el("details", { className: "more more-block" }, el("summary", { textContent: "Modifier la consigne" }),
      el("h5", { textContent: p.title }), el("p", { className: "muted small", textContent: p.hint }), ta,
      el("div", { className: "row save-row" }, count, note, reset)));
    const clean = p.key === "dictation" || p.key === "meeting" ? CLEAN[p.key] : null;
    if (clean) {
      const cleanId = "ai-clean-" + clean.key + (pr.scope || "");
      const box = el("input", { type: "checkbox", id: cleanId, checked: !!pr.flags[clean.key] });
      const cleanNote = el("span", { className: "ok-msg" });
      box.addEventListener("change", async () => {
        pr.flags[clean.key] = box.checked;
        if (!(await saveBody({ [clean.key]: box.checked }, cleanNote))) { pr.flags[clean.key] = !box.checked; box.checked = pr.flags[clean.key]; }
      });
      block.prepend(el("div", { className: "check-row" }, box, el("label", { htmlFor: cleanId, textContent: clean.label }), cleanNote),
        el("details", { className: "more" }, el("summary", { textContent: "En savoir plus" }), el("p", { className: "muted small", textContent: clean.help })));
    }
    return block;
  }
  // Loads /api/prompts into the shape promptBlock expects, for the given prompt keys.
  async function loadPromptState(keys, scope) {
    const r = await api("GET", "/api/prompts");
    if (r.error || !r.defaults) return { error: r.error || NO_SERVER };
    const draft = {};
    for (const k of keys) draft[k] = r.prompts[k] || r.defaults[k];
    // the switches that may go with them (opt-in for the dictation, opt-out for the meeting, #363)
    const flags = {
      cleanDictation: r.prompts.cleanDictation === true,
      cleanMeeting: r.prompts.cleanMeeting !== false,
    };
    return { defaults: r.defaults, max: r.max || 8000, saved: { ...r.prompts }, draft, flags, scope };
  }
  const keyOf = (e) => e.provider + ":" + e.model;
  const sameEntry = (a, b) => keyOf(a) === keyOf(b) && (a.baseUrl || "") === (b.baseUrl || "");

  // Where each key is created, in case the server does not say.
  const KEY_URL = {
    gemini: "https://aistudio.google.com/apikey", openai: "https://platform.openai.com/api-keys", anthropic: "https://platform.claude.com/settings/keys",
    mistral: "https://console.mistral.ai/api-keys", groq: "https://console.groq.com/keys", openrouter: "https://openrouter.ai/keys",
  };
  const OLLAMA_URL = "http://127.0.0.1:11434/v1";
  // "LM Studio" for an address on its port; the host name for an unknown one
  const localName = (url) => { const i = AiSetup.localInfererOf(url); return i.port ? i.name : (() => { try { return new URL(url).hostname; } catch (_) { return i.name; } })(); };
  const TABS = { dictation: "Dictée", transcription: "Transcription de réunion", chat: "Conversation et synthèses" };
  const COMPATIBLE = { dictation: "Compatibles avec la dictée", transcription: "Compatibles avec la transcription de réunion", chat: "Compatibles avec la conversation et les synthèses" };
  const INTRO = {
    dictation: "Quand tu dictes ou parles à Jarvis, il essaie ces modèles dans l'ordre.",
    transcription: "Pour transcrire tes réunions, Jarvis essaie ces modèles dans l'ordre.",
    chat: "Pour te répondre et écrire les synthèses de tes réunions, Jarvis essaie ces modèles dans l'ordre.",
  };
  const WHY = {
    dictation: "Seuls les modèles qui savent écouter de l'audio apparaissent (Whisper, Voxtral, Gemini, ce PC), et seulement ceux des IA ajoutées à l'étape 1.",
    transcription: "Seuls les modèles qui savent écouter de l'audio apparaissent (Whisper, Voxtral, Gemini, ce PC), et seulement ceux des IA ajoutées à l'étape 1.",
    chat: "Seuls les modèles qui écrivent du texte apparaissent, et seulement ceux des IA ajoutées à l'étape 1.",
  };
  const t = (s) => (typeof window.tr === "function" ? window.tr(s) : s);

  function el(tag, props = {}, ...kids) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (k === "dataset") Object.assign(e.dataset, v);
      else if (k in e && k !== "role") e[k] = v;
      else e.setAttribute(k, v);
    }
    for (const c of kids) if (c != null) e.append(c);
    return e;
  }
  const logo = (id, cls = "ai-logo") => el("img", { src: AiSetup.logoUrl(id), alt: "", className: cls, width: 24, height: 24 });
  const GRIP = '<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><circle cx="9" cy="6" r="1.6"/><circle cx="15" cy="6" r="1.6"/><circle cx="9" cy="12" r="1.6"/><circle cx="15" cy="12" r="1.6"/><circle cx="9" cy="18" r="1.6"/><circle cx="15" cy="18" r="1.6"/></svg>';

  // ---------- what each AI can do, its free tier and prices (#204, ai-catalog.js) ----------
  // Lucide icons, like the rest of the page: audio-lines, image, brain (Nod shows the same three).
  const ICONS = {
    audio: '<path d="M2 10v3"/><path d="M6 6v11"/><path d="M10 3v18"/><path d="M14 8v7"/><path d="M18 5v13"/><path d="M22 10v3"/>',
    images: '<rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>',
    reasoning: '<path d="M12 18V5"/><path d="M15 13a4.17 4.17 0 0 1-3-4 4.17 4.17 0 0 1-3 4"/><path d="M17.598 6.5A3 3 0 1 0 12 5a3 3 0 1 0-5.598 1.5"/><path d="M17.997 5.125a4 4 0 0 1 2.526 5.77"/><path d="M18 18a4 4 0 0 0 2-7.464"/><path d="M19.967 17.483A4 4 0 1 1 12 18a4 4 0 1 1-7.967-.517"/><path d="M6 18a4 4 0 0 1-2-7.464"/><path d="M6.003 5.125a4 4 0 0 0-2.526 5.77"/>',
  };
  const CAPS = [
    ["audio", "Son", "Son : sert à la dictée et aux réunions"],
    ["images", "Images", "Images : lit les captures d'écran"],
    ["reasoning", "Réflexion", "Réflexion : raisonne avant de répondre"],
  ];
  const catalog = (id) => (window.AiCatalog ? AiCatalog.info(id === "whisper" ? "local" : id) : null);
  const icon = (k) => {
    const s = el("span", { className: "ai-cap" });
    s.innerHTML = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + ICONS[k] + "</svg>";
    return s;
  };
  // The small icons next to an AI: the details are in its hover card, so they are only labelled for screen readers.
  function capsEl(id) {
    const c = catalog(id);
    if (!c) return null;
    const wrap = el("span", { className: "ai-caps" });
    for (const [k, , long] of CAPS) if (c.caps[k]) { const s = icon(k); s.setAttribute("role", "img"); s.setAttribute("aria-label", long); wrap.append(s); }
    return wrap.childNodes.length ? wrap : null;
  }

  // One floating card for the whole page, shown on hover or focus: fixed, so the scrolling menu does not clip it.
  let tip = null;
  function hideInfo() { if (tip) tip.hidden = true; }
  function showInfo(target, id) {
    const c = catalog(id);
    if (!c) return;
    if (!tip) { tip = el("div", { className: "ai-info", id: "ai-info-tip", role: "tooltip", hidden: true }); document.body.append(tip); }
    tip.textContent = "";
    const name = id === "whisper" ? AiSetup.WHISPER.name : AiSetup.metaOf(id).name;
    tip.append(el("strong", { className: "ai-info-name", textContent: name }));
    const caps = el("div", { className: "ai-info-caps" });
    for (const [k, short] of CAPS) if (c.caps[k]) caps.append(el("span", { className: "ai-info-cap" }, icon(k), el("span", { textContent: short })));
    if (c.capsNote) caps.append(el("span", { className: "muted", textContent: c.capsNote }));
    tip.append(caps,
      el("p", {}, el("b", { textContent: "Offre gratuite" }), el("br"), el("span", { textContent: c.free })),
      el("p", {}, el("b", { textContent: "Coût" }), el("br"), el("span", { textContent: c.cost })),
      el("p", { className: "muted ai-info-date" }, el("span", { textContent: "Infos vérifiées le" }), " ",
        el("span", { textContent: new Date(AiCatalog.UPDATED + "T12:00:00").toLocaleDateString(LOCALE, { day: "numeric", month: "long", year: "numeric" }), dataset: { noi18n: "" } }),
        el("span", { textContent: ", à confirmer sur le site du service." })));
    tip.hidden = false;
    // beside the target when there is room (so a menu stays readable), else below or above; kept inside the window
    const r = target.getBoundingClientRect(), w = tip.offsetWidth, h = tip.offsetHeight;
    const rtl = document.documentElement.dir === "rtl";
    const side = rtl ? r.left - w - 8 : r.right + 8;
    let left, top;
    if (side >= 8 && side + w <= window.innerWidth - 8) { left = side; top = Math.max(8, Math.min(r.top, window.innerHeight - h - 8)); }
    else {
      left = Math.max(8, Math.min(rtl ? r.right - w : r.left, window.innerWidth - w - 8));
      top = r.bottom + 6 + h <= window.innerHeight - 8 ? r.bottom + 6 : Math.max(8, r.top - h - 6);
    }
    tip.style.left = left + "px";
    tip.style.top = top + "px";
  }
  function withInfo(target, id) {
    if (!catalog(id)) return target;
    target.setAttribute("aria-describedby", "ai-info-tip");
    target.addEventListener("mouseenter", () => showInfo(target, id));
    target.addEventListener("mouseleave", hideInfo);
    target.addEventListener("focusin", () => showInfo(target, id));
    target.addEventListener("focusout", hideInfo);
    return target;
  }
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") hideInfo(); });
  window.addEventListener("scroll", hideInfo, true);

  // Price of a model in a list row: "Gratuit" inside a free tier, else the catalog's price; the details on hover.
  const UNIT = { tokens: "par million de jetons (envoyés / écrits)", min: "par minute d'audio", hour: "par heure d'audio" };
  // { price, free, info } of a model: the short price, whether it is free, and the details for a tooltip.
  function costOf(e) {
    if (!window.AiCatalog) return null;
    const p = AiCatalog.priceOf(e.provider, e.model);
    const paid = p && (p.in || p.out || p.min || p.hour) ? AiCatalog.priceText(p) + " " + t(UNIT[p.min != null ? "min" : p.hour != null ? "hour" : "tokens"]) : "";
    const more = (p && p.approx ? " " + t("Prix du modèle le plus récent de cette famille.") : "") + (p && p.from2027 ? " " + t("Prix doublé à partir du 1er janvier 2027.") : "");
    if (AiCatalog.isFree(e)) {
      const info = t(e.provider === "chrome" || e.provider === "local" || e.provider === "ollama" ? "Gratuit : tourne sur ton ordinateur ou dans Chrome." : "Gratuit dans les limites de l'offre gratuite.")
        + (paid ? " " + t("Avec un compte payant :") + " " + paid + "." + more : "");
      return { price: "Gratuit", free: true, info };
    }
    return paid ? { price: AiCatalog.priceText(p), free: false, info: paid + "." + more } : null;
  }

  const friendlyOf = AiSetup.friendly;
  const modelName = (e) => [el("strong", { textContent: friendlyOf(e) }), ...(e.model ? [" ", el("small", { className: "muted", textContent: e.model, dataset: { noi18n: "" } })] : [])];
  function modelLabel(e) {
    if (e.provider === "chrome") return "Chrome (reconnaissance vocale de la page)";
    if (e.provider === "local") return "Ce PC (whisper.cpp)";
    return AiSetup.optionText(e);
  }
  function untilText(ms) {
    const d = new Date(ms), now = new Date();
    const sameDay = d.toDateString() === now.toDateString();
    return d.toLocaleString(LOCALE, sameDay ? { hour: "numeric", minute: "2-digit" } : { weekday: "long", hour: "numeric", minute: "2-digit" });
  }

  // A quota is a limit of the provider (its key), not of one model: announced once on its card (#176).
  const QUOTA = new Set(["minute", "day", "limit", "credit"]);
  const isQuota = (s) => !!s && s.state === "paused" && QUOTA.has(s.reason) && s.until > Date.now();

  function mount(root, { welcome = false, onChange, settingsOnly = false } = {}) {
    settingsOnly = settingsOnly || root.id === "set-ai";
    const uses = settingsOnly ? ["dictation"] : USES;
    let ai = null, editingLimits = "", editingModel = "", tab = "dictation", adding = null, addingUrl = "", menuOpen = false, dragging = false, advanced = false, trMode = "chunks", meetingLang = "auto";
    let saving = Promise.resolve();
    const box = el("div", { className: "ai-flow" + (welcome ? " ai-welcome" : "") });
    const live = el("p", { className: "sr-only", "aria-live": "polite" });
    root.append(box, live);
    const msg = el("p", { className: "ai-msg" });
    const say = (text, kind) => { msg.className = "ai-msg " + (kind || "warn"); msg.textContent = text; };

    async function refresh() {
      const r = await api("GET", "/api/ai");
      if (r.error || !r.providers) { box.textContent = ""; box.append(el("p", { className: "warn", textContent: r.error || NO_SERVER })); return; }
      ai = normalize(r);
      const cur = await api("GET", "/api/meeting/current");
      if (!cur.error) { trMode = cur.liveMode ? "live" : "chunks"; meetingLang = cur.meetingLanguage || "auto"; }
      render();
      if (onChange) onChange({ ready: chatReady() });
    }
    // a model whose key is missing is skipped, so it does not make the chat usable
    const chatReady = () => !!(ai && ai.chains.chat.some((e) => e.ready));
    function changed() {
      if (onChange) onChange({ ready: chatReady() });
      if (typeof window.refreshSttEngine === "function") window.refreshSttEngine();
    }

    // Saves are queued so a fast series of moves reaches the server in order.
    function saveChains(chains, use) {
      ai.chains = chains;
      render();
      saving = saving.then(async () => {
        const body = {};
        for (const u of uses) body[u] = bare(chains[u]);
        const r = await api("PUT", "/api/ai/chains", body);
        if (r.error || !r.providers) { await refresh(); say(r.error || NO_SERVER); return; }
        ai = normalize(r);
        if (!dragging) render();
        flash(use);
        changed();
      });
      return saving;
    }
    function flash(use) {
      const m = box.querySelector(`.ai-saved[data-use="${use}"]`);
      if (!m) return;
      m.textContent = "✓ Enregistré.";
      clearTimeout(m._t);
      m._t = setTimeout(() => { m.textContent = ""; }, 2000);
    }

    const providerOf = (id) => ai.providers.find((p) => p.id === id) || { id };
    const addedIds = () => ai.providers.filter((p) => p.added && AiSetup.AIS[p.id]).map((p) => p.id);

    function render() {
      if (!ai) return;
      const focus = document.activeElement && box.contains(document.activeElement) ? document.activeElement.dataset.focus : "";
      hideInfo();
      box.textContent = "";
      if (welcome) {
        box.append(el("p", { className: "muted", textContent: "Jarvis se sert d'une IA pour comprendre ta voix, te répondre et transcrire tes réunions. Choisis-en une pour commencer." }));
        const found = cliBanner();
        if (found) box.append(found);
        box.append(renderAdded());
        if (!addedIds().length || adding) box.append(adding ? renderAddForm() : renderMenu(true));
        box.append(msg);
        if (addedIds().length) {
          const recap = el("div");
          AiSetup.renderRecap(recap, ai.chains);
          box.append(recap, el("p", { className: "muted small", textContent: "L'ordre des modèles et les autres IA se règlent ensuite dans Réglages > Intelligence artificielle." }));
        }
      } else {
        const s1 = el("section", { className: "ai-step" }, el("h4", { textContent: "Ajoute tes IA" }));
        s1.append(renderAdded(), adding ? renderAddForm() : renderAddButton(), msg);
        // The IA settings keep only the providers (#…): each app's models and prompts are edited from its home card.
        const s2 = el("section", { className: "ai-step" }, el("h4", { textContent: "Choisis leurs actions" }), renderTabs(), renderHow());
        const s3 = el("section", { className: "ai-step" });
        if (settingsOnly) {
          const adv = el("button", { type: "button", className: "link-btn", textContent: advanced ? "Masquer les options avancées" : "Options avancées", "aria-expanded": String(advanced), dataset: { focus: "advanced" } });
          adv.addEventListener("click", () => { advanced = !advanced; render(); });
          box.append(s1);
          if (ai.providers.some((p) => p.added && !["ollama", "chrome", "local"].includes(p.id))) box.append(adv);
        }
        else { AiSetup.renderRecap(s3, ai.chains); s3.className = "ai-step ai-summary"; box.append(s1, s2, s3, renderPrompts()); }
      }
      if (focus) { const f = box.querySelector(`[data-focus="${focus}"]`); if (f) f.focus(); }
    }

    // ---------- 1. the AIs added ----------
    function renderAdded() {
      const list = el("div", { className: "ai-cards" });
      for (const p of ai.providers.filter((x) => x.added && AiSetup.AIS[x.id])) {
        if (p.instances) for (const inst of p.instances) list.append(renderCard(p, inst));
        else list.append(renderCard(p));
      }
      if (ai.local.installed && !welcome) {
        list.append(withInfo(el("div", { className: "ai-card" }, logo("local"),
          el("div", { className: "ai-card-text" }, el("span", { className: "ai-card-name" }, el("strong", { textContent: "Ce PC (whisper.cpp)" }), capsEl("local")), el("span", { className: "ai-card-state ok", textContent: "Reconnu sur ce PC · aucune clé nécessaire" }))), "local"));
      }
      return list;
    }
    // States of the models of one provider, or of one of its addresses (an Ollama item without address is the default one)
    const mineOf = (p, inst) => ai.stateItems.filter((x) => x.provider === p.id && (!inst || (x.baseUrl || (p.id === "ollama" ? OLLAMA_URL : "")) === inst.baseUrl));
    // The models of a card present in the user's chains or already counted today (#298)
    function modelsOf(p, inst) {
      const url = inst ? inst.baseUrl : "";
      const models = new Set(((inst || p).usage || []).map((u) => u.model));
      for (const u of USES) for (const e of ai.chains[u]) if (e.provider === p.id && (!inst || (e.baseUrl || (p.id === "ollama" ? OLLAMA_URL : "")) === url)) models.add(e.model);
      models.delete("");
      return [...models];
    }
    // Limits of one model: its own plafond, else the card's, else the default of ai-catalog.js
    function limitsFor(p, inst, model) {
      const holder = inst || p;
      const own = (holder.modelLimits && holder.modelLimits[model]) || holder.limits || null;
      const paid = (ai.chains.chat.concat(ai.chains.transcription, ai.chains.dictation).find((e) => e.provider === p.id && e.model === model) || {}).paid;
      return AiCatalog.limitsOf({ provider: p.id, model, paid }, own);
    }
    // Small bar of one model (#286, #294, #298): the busiest of today's requests / tokens (or this minute's requests when only a per-minute
    // limit is known) against its limit; null when no limit is known.
    function barEl(p, inst, model, showName) {
      const lim = limitsFor(p, inst, model);
      if (!lim) return null;
      const u = ((inst || p).usage || []).find((x) => x.model === model) || { requests: 0, tokens: 0, minuteRequests: 0, minuteTokens: 0 };
      // the service's own count (Groq's headers, #365) wins over Jarvis's: it also sees the requests made elsewhere with the same key
      const left = u.remaining && lim.source !== "user" ? u.remaining : null;
      const reqMax = left && left.limit ? left.limit : lim.requestsDay, reqUsed = left && reqMax ? Math.max(0, reqMax - left.requests) : u.requests || 0;
      const daily = [["requests", "requestsDay"], ["tokens", "tokensDay"], ["audioSeconds", "audioSecondsDay"], ["hourAudioSeconds", "audioSecondsHour"]].filter(([, l]) => (l === "requestsDay" ? reqMax : lim[l]))
        .map(([k, l]) => ({ kind: k, per: l === "audioSecondsHour" ? "hour" : "day", used: k === "requests" ? reqUsed : u[k] || 0, max: l === "requestsDay" ? reqMax : lim[l] }));
      const parts = daily.length ? daily : [["requests", "requestsMinute", "minuteRequests"], ["tokens", "tokensMinute", "minuteTokens"]].filter(([, l]) => lim[l]).map(([k, l, f]) => ({ kind: k, per: "minute", used: u[f] || 0, max: lim[l] }));
      if (!parts.length) return null;
      const top = parts.reduce((a, b) => (b.used / b.max > a.used / a.max ? b : a));
      const pct = Math.min(100, Math.round((top.used / top.max) * 100));
      const nf = (n) => Number(n).toLocaleString(LOCALE);
      const head = lim.source === "user" ? "Aujourd'hui, plafond choisi par toi" : lim.source === "paid" ? "Aujourd'hui, palier de base" : "Aujourd'hui, offre gratuite";
      const hhmm = (iso) => new Date(iso).toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
      const lines = [t(head) + " (" + model + ")",
        ...(reqMax ? [t("Requêtes :") + " " + nf(reqUsed) + " / " + nf(reqMax)] : []),
        ...(left ? [t("Reste d'après le service :") + " " + nf(left.requests) + (left.resetAt ? " (" + t("remis à zéro à") + " " + hhmm(left.resetAt) + ")" : "")] : []),
        ...(lim.audioSecondsDay ? [t("Audio envoyé aujourd'hui :") + " " + nf(Math.round(u.audioSeconds || 0)) + " / " + nf(lim.audioSecondsDay) + " s"] : []),
        ...(lim.audioSecondsHour ? [t("Audio envoyé cette heure :") + " " + nf(Math.round(u.hourAudioSeconds || 0)) + " / " + nf(lim.audioSecondsHour) + " s"] : []),
        ...(lim.tokensDay ? [t("Jetons :") + " " + nf(u.tokens) + " / " + nf(lim.tokensDay)] : []),
        ...(lim.requestsMinute ? [t("Cette minute :") + " " + nf(u.minuteRequests) + " / " + nf(lim.requestsMinute) + " " + t("requêtes")] : []),
        ...(lim.tokensMinute ? [t("Cette minute :") + " " + nf(u.minuteTokens) + " / " + nf(lim.tokensMinute) + " " + t("jetons")] : []),
        t(left ? "Les requêtes viennent du service lui-même ; l'audio est compté par Jarvis seulement." : "Compté par Jarvis seulement : les requêtes faites ailleurs avec la même clé ne sont pas vues.")];
      const audio = top.kind === "audioSeconds" || top.kind === "hourAudioSeconds";
      const label = audio ? (top.per === "hour" ? "Audio de l'heure" : "Audio du jour") : top.per === "minute" ? (top.kind === "tokens" ? "Jetons de la minute" : "Requêtes de la minute") : top.kind === "tokens" ? "Jetons du jour" : "Requêtes du jour";
      return el("div", { className: "ai-usage" + (pct >= 100 ? " full" : pct >= 80 ? " warn" : ""), title: lines.join("\n"), role: "meter", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(pct), "aria-label": t(label) + " (" + model + ")" },
        ...(showName ? [el("span", { className: "ai-usage-model", textContent: model, dataset: { noi18n: "" } })] : []),
        el("div", { className: "ai-usage-track" }, el("span", { style: "width:" + pct + "%" })),
        el("span", { className: "ai-usage-text" }, el("span", { textContent: nf(Math.round(top.used)) + " / " + nf(top.max), dataset: { noi18n: "" } }), " ",
          el("span", { textContent: audio ? (top.per === "hour" ? "s d'audio cette heure" : "s d'audio") : top.per === "minute" ? (top.kind === "tokens" ? "jetons par minute" : "requêtes par minute") : top.kind === "tokens" ? "jetons" : "requêtes" })));
    }
    // One bar per model of the card that has a limit; a single one when only one model has (#298)
    function usageEl(p, inst) {
      if (!window.AiCatalog || !AiCatalog.limitsOf) return null;
      const models = modelsOf(p, inst);
      const bars = models.map((m) => [m, limitsFor(p, inst, m)]).filter(([, l]) => l && Object.keys(l).some((k) => k !== "source")).map(([m]) => m);
      const els = bars.map((m) => barEl(p, inst, m, bars.length > 1)).filter(Boolean);
      if (!els.length) return null;
      return els.length === 1 ? els[0] : el("div", { className: "ai-usage-list" }, ...els);
    }
    // The editable "plafond" of a card (#294), or of one of its models (#298): replaces the default limit; emptying every field brings the default back.
    // Local inferers have none.
    function limitsEl(p, inst) {
      if (p.id === "ollama" || p.id === "chrome" || p.id === "local") return null;
      const key = p.id + "|" + (inst ? inst.baseUrl : "");
      const holder = inst || p;
      const toggle = el("button", { type: "button", className: "link-btn ai-limit-toggle", textContent: holder.limits || Object.keys(holder.modelLimits || {}).length ? "Plafond choisi : modifier" : "Fixer un plafond", "aria-expanded": String(editingLimits === key), dataset: { focus: "limit-" + key } });
      toggle.addEventListener("click", () => { editingLimits = editingLimits === key ? "" : key; editingModel = ""; render(); });
      if (editingLimits !== key) return toggle;
      const models = modelsOf(p, inst);
      if (!models.includes(editingModel)) editingModel = "";
      const own = (editingModel ? holder.modelLimits && holder.modelLimits[editingModel] : holder.limits) || null;
      const scope = models.length > 1 ? el("select", { className: "ai-limit-scope", "aria-label": t("Plafond pour") },
        el("option", { value: "", textContent: "Tous les modèles (valeur de la carte)" }), ...models.map((m) => el("option", { value: m, textContent: m, selected: m === editingModel, dataset: { noi18n: "" } }))) : null;
      if (scope) scope.addEventListener("change", () => { editingModel = scope.value; render(); });
      // seconds of audio only for the cards that transcribe (#365)
      const transcribes = models.some((m) => ai.chains.transcription.concat(ai.chains.dictation).some((e) => e.provider === p.id && e.model === m)) || /whisper|transcri|voxtral/i.test(models.join(" "));
      const fields = [["requestsDay", "Requêtes par jour"], ["tokensDay", "Jetons par jour"], ["requestsMinute", "Requêtes par minute"], ["tokensMinute", "Jetons par minute"],
        ...(transcribes ? [["audioSecondsHour", "Secondes d'audio par heure"], ["audioSecondsDay", "Secondes d'audio par jour"]] : [])];
      const inputs = fields.map(([k, label]) => el("label", { className: "ai-limit-field" }, el("span", { textContent: label }),
        el("input", { type: "number", min: "1", step: "1", inputMode: "numeric", value: own && own[k] ? String(own[k]) : "", dataset: { limit: k, focus: "limit-" + key + "-" + k } })));
      const save = el("button", { type: "button", className: "pill-btn", textContent: "Enregistrer le plafond" });
      const reset = el("button", { type: "button", className: "link-btn", textContent: "Revenir à la valeur par défaut" });
      const send = async (body) => {
        const r = await api("PUT", "/api/ai/limits", { provider: p.id, ...(inst ? { baseUrl: inst.baseUrl } : {}), ...(editingModel ? { model: editingModel } : {}), ...body });
        if (r.error || !r.providers) return say(r.error || NO_SERVER);
        ai = normalize(r);
        editingLimits = "";
        editingModel = "";
        say("", "muted");
        render();
      };
      save.addEventListener("click", () => send(Object.fromEntries(inputs.map((l) => { const i = l.querySelector("input"); return [i.dataset.limit, i.value]; }))));
      reset.addEventListener("click", () => send({}));
      return el("div", { className: "ai-limit-form" }, toggle,
        el("p", { className: "small muted", textContent: scope ? "Choisis un modèle pour lui fixer son propre plafond ; sinon, la valeur de la carte remplace la valeur par défaut de chacun. Laisse un champ vide pour ne pas le limiter." : "Ton plafond remplace la valeur par défaut. Laisse un champ vide pour ne pas le limiter." }),
        ...(scope ? [scope] : []),
        el("div", { className: "ai-limit-fields" }, ...inputs), el("div", { className: "ai-limit-actions" }, save, reset));
    }
    const hasLimits = (h) => !!(h.limits || Object.keys(h.modelLimits || {}).length);
    function renderCard(p, inst) {
      const meta = AiSetup.metaOf(p.id);
      const url = inst ? inst.baseUrl : p.baseUrl;
      const name = p.id === "custom" && url ? el("strong", { textContent: AiSetup.placeOf({ provider: "custom", baseUrl: url }).name, dataset: { noi18n: "" } })
        : p.id === "ollama" && url ? el("strong", {}, el("span", { textContent: meta.name }), " · ", el("span", { textContent: localName(url), dataset: { noi18n: "" } }))
        : el("strong", { textContent: meta.name });
      // most severe state of this provider's models (#262): a blocked key, then any other pause (overload...)
      const mine = mineOf(p, inst).map((x) => x.state);
      const keyState = inst ? inst.keyState : p.keyState;
      const detected = inst ? inst.detected : p.detected;
      const keyBlocked = mine.some((s) => s.state === "key");
      const pausedUntil = mine.reduce((m, s) => (s.state === "paused" && !isQuota(s) && s.until > Date.now() ? Math.max(m, s.until) : m), 0);
      const state = keyState === "refused" ? el("span", { className: "ai-card-state bad", textContent: "Clé refusée" })
        : keyBlocked ? el("span", { className: "ai-card-state bad", textContent: "Clé bloquée : Jarvis passe aux autres IA" })
        : pausedUntil ? el("span", { className: "ai-card-state wait" }, el("span", { textContent: "En pause jusqu'à" }), " ", el("span", { textContent: untilText(pausedUntil), dataset: { noi18n: "" } }))
        : (AiSetup.AIS[p.id] || {}).cli && !detected ? el("span", { className: "ai-card-state bad", textContent: "introuvable sur cet ordinateur" })
        : detected || p.id === "ollama" ? el("span", { className: "ai-card-state ok", textContent: "Reconnu sur ce PC · aucune clé nécessaire" })
        : el("span", { className: "ai-card-state ok", textContent: "Clé enregistrée ✓" });
      const text = el("div", { className: "ai-card-text" }, el("span", { className: "ai-card-name" }, name, capsEl(p.id)), state);
      const c = p.credit;
      if (c && c.remaining != null) text.append(el("span", { className: "ai-card-state" }, el("span", { textContent: "Crédit restant :" }), " ", el("span", { textContent: "$" + Number(c.remaining).toLocaleString(LOCALE, { maximumFractionDigits: 2 }), dataset: { noi18n: "" } })));
      else if (c && c.freeRequestsLeft != null) text.append(el("span", { className: "ai-card-state" }, el("span", { textContent: "Requêtes gratuites restantes aujourd'hui :" }), " ", el("span", { textContent: String(c.freeRequestsLeft), dataset: { noi18n: "" } })));
      // latest end of a quota pause among this provider's models
      const until = mine.reduce((m, s) => (isQuota(s) ? Math.max(m, s.until) : m), 0);
      if (until) text.append(el("span", { className: "ai-card-state wait" }, el("span", { textContent: "Quota atteint : Jarvis passe aux autres IA jusqu'à" }), " ", el("span", { textContent: untilText(until), dataset: { noi18n: "" } })));
      const usageBar = usageEl(p, inst);
      if (usageBar) text.append(usageBar);
      const limitBox = welcome || (settingsOnly && !advanced && !hasLimits(inst || p)) ? null : limitsEl(p, inst);
      if (limitBox) text.append(limitBox);
      const card = withInfo(el("div", { className: "ai-card" }, logo(p.id), text), p.id);
      if (keyState === "refused" || keyBlocked) {
        const change = el("button", { type: "button", className: "link-btn", textContent: "Changer la clé", dataset: { focus: "change-" + p.id + (inst ? "-" + inst.baseUrl : "") } });
        change.addEventListener("click", () => openAdd(p.id, inst ? inst.baseUrl : ""));
        card.append(change);
      }
      const remove = el("button", { type: "button", className: "pill-btn ai-remove", textContent: "Retirer", dataset: { focus: "remove-" + p.id + (inst ? "-" + inst.baseUrl : "") } });
      remove.addEventListener("click", async () => {
        if (remove.dataset.armed !== "1") { remove.dataset.armed = "1"; remove.textContent = "Confirmer"; return; }
        remove.disabled = true;
        const r = await api("DELETE", "/api/ai/providers/" + encodeURIComponent(p.id) + (inst ? "?baseUrl=" + encodeURIComponent(inst.baseUrl) : ""));
        if (r.error || !r.providers) return say(r.error || NO_SERVER);
        ai = normalize(r);
        say("", "muted");
        render();
        changed();
      });
      card.append(remove);
      return card;
    }

    function renderAddButton() {
      const wrap = el("div", { className: "ai-add-wrap" });
      if (!AiSetup.AIS || !menuIds().length) return wrap;
      const btn = el("button", { type: "button", className: "pill-btn", textContent: "+ Ajouter une IA", "aria-haspopup": "menu", "aria-expanded": String(menuOpen), dataset: { focus: "add" } });
      btn.addEventListener("click", () => { menuOpen = !menuOpen; render(); if (menuOpen) { const f = box.querySelector(".ai-menu [role=menuitem]"); if (f) f.focus(); } });
      wrap.append(btn);
      if (menuOpen) wrap.append(renderMenu(false));
      return wrap;
    }
    // "Whisper (installer en local)" (#145): Settings only (the first-launch guide picks an AI that can chat), until installed.
    const whisperOffered = () => !welcome && !ai.local.installed && providerOf("local").installable !== false && !!AiSetup.WHISPER;
    // "IA locale" and "Autre service" stay in the menu once added: a second local inferer or API service can be connected (#279, #284)
    const menuIds = () => [...Object.keys(AiSetup.AIS).filter((id) => id === "ollama" || id === "custom" || !providerOf(id).added), ...(whisperOffered() ? ["whisper"] : [])];
    const menuMeta = (id) => (id === "whisper" ? AiSetup.WHISPER : AiSetup.AIS[id]);
    const menuLogo = (id) => (id === "whisper" ? logo("local") : logo(id));

    // The "Ajouter une IA" menu: a popup in Settings, always open in the first-launch guide.
    // Three groups (#565): abonnement, clé API, local.
    function menuItem(id, role) {
      const meta = menuMeta(id);
      const item = el("button", { type: "button", className: "ai-option", role, dataset: { focus: "opt-" + id } }, menuLogo(id),
        el("span", { className: "ai-option-text" }, el("strong", { textContent: meta.name }, abonnementBadge(id)), meta.sub ? el("span", { className: "ai-option-sub", textContent: meta.sub }) : null),
        capsEl(id));
      withInfo(item, id);
      // an abonnement needs no form: one click connects the CLI already there (#565)
      item.addEventListener("click", () => (AiSetup.AIS[id] && AiSetup.AIS[id].cli ? addCli(id) : openAdd(id)));
      return item;
    }
    // The abonnement entries carry their CLI's state (#565): detected, or to install first.
    function abonnementBadge(id) {
      const meta = AiSetup.AIS[id];
      if (!meta || !meta.cli) return null;
      const p = providerOf(id);
      return p.detected ? el("span", { className: "ai-badge ok", textContent: meta.cliName + " détecté" })
        : el("span", { className: "ai-badge wait", textContent: "à installer" });
    }
    // The guide offers a CLI found on this PC (#565): one click, no key, no form. Whether it is logged in is only known once asked.
    let cliOfferDismissed = false;
    const cliOffer = () => (cliOfferDismissed ? "" : ["claude-sub", "openai-sub"].find((id) => providerOf(id).detected && !addedIds().includes(id)) || "");
    function cliBanner() {
      const id = cliOffer();
      if (!id) return null;
      const meta = AiSetup.AIS[id];
      const use = el("button", { type: "button", className: "pill-btn primary", textContent: "Utiliser " + meta.short + " (mon abonnement)" });
      use.addEventListener("click", () => addCli(id));
      const other = el("button", { type: "button", className: "pill-btn", textContent: "Voir un autre choix" });
      other.addEventListener("click", () => { cliOfferDismissed = true; render(); });
      return el("div", { className: "wel-trouve" },
        el("p", { className: "titre", textContent: "Sur ton ordinateur, Jarvis a trouvé " + meta.cliName + "." }),
        el("p", { textContent: "S'il est connecté à ton abonnement, tu peux l'utiliser tout de suite, sans clé API." }),
        el("div", { className: "actions" }, use, other));
    }
    async function addCli(id) {
      const first = !addedIds().length;
      say("Je branche " + AiSetup.AIS[id].short + "…", "muted");
      const r = await api("POST", "/api/ai/providers", { id });
      if (r.error || !r.providers) return say(r.error || NO_SERVER);
      ai = normalize(r);
      adding = null; menuOpen = false;
      say("✓ C'est réglé.", "ok-msg");
      if (welcome && first) await fillFirst(id);   // in Settings the lists already set stay as they are
      render();
      changed();
    }
    function renderMenu(inline) {
      const menu = el("div", { className: "ai-menu" + (inline ? " inline" : ""), role: "menu", "aria-label": "Ajouter une IA" });
      const ids = menuIds();
      for (const g of AiSetup.MENU_GROUPS) {
        const items = ids.filter((id) => g.ids.includes(id));
        if (!items.length) continue;
        const group = el("div", { className: "ai-group" },
          el("p", { className: "ai-group-title", textContent: t(g.title) }),
          ...(g.note ? [el("p", { className: "ai-group-note", textContent: t(g.note) })] : []));
        for (const id of items) group.append(menuItem(id, "menuitem"));
        menu.append(group);
      }
      menu.addEventListener("keydown", (e) => {
        const items = [...menu.querySelectorAll("[role=menuitem]")];
        const i = items.indexOf(document.activeElement);
        if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length].focus(); }
        else if (e.key === "Home") { e.preventDefault(); items[0].focus(); }
        else if (e.key === "End") { e.preventDefault(); items[items.length - 1].focus(); }
        else if (e.key === "Escape" && !inline) { e.preventDefault(); e.stopPropagation(); menuOpen = false; render(); const b = box.querySelector('[data-focus="add"]'); if (b) b.focus(); }
      });
      return menu;
    }
    document.addEventListener("click", (e) => { if (menuOpen && !e.target.closest(".ai-add-wrap")) { menuOpen = false; render(); } });

    function openAdd(id, url = "") {
      adding = id; addingUrl = url; menuOpen = false;
      say("", "muted");
      render();
      const f = box.querySelector(".ai-add select, .ai-add input");
      if (f) f.focus();
      // "IA locale" no longer connects at once: the user picks the inferer, then tests the connection
      if (id === "whisper") { const d = box.querySelector(".ai-local-model"); if (d) d.focus(); }
    }

    // Key (and address) of the AI picked in the menu, checked by the server before anything is saved.
    function renderAddForm() {
      if (adding === "whisper") return renderLocalForm();
      const id = adding, meta = AiSetup.metaOf(id), p = providerOf(id);
      const form = el("form", { className: "ai-add", autocomplete: "off" });
      form.append(el("div", { className: "ai-add-head" }, logo(id), el("strong", { textContent: meta.name }), capsEl(id)));
      if (meta.sub && id === "gemini") form.append(el("p", { className: "muted small", textContent: meta.sub }));
      const info = catalog(id);
      if (info) form.append(el("p", { className: "muted small" }, el("b", { textContent: "Offre gratuite" }), " · ", el("span", { textContent: info.free })));
      if (id === "ollama") {
        // one entry for every local inferer (#279): the picker fills the address, which stays editable
        const start = AiSetup.localInfererOf(addingUrl || OLLAMA_URL);
        const pick = el("select", { name: "inferer", "aria-label": "Logiciel d'IA locale" });
        for (const i of AiSetup.LOCAL_INFERERS) pick.append(el("option", { value: i.id, textContent: i.name, selected: i.id === start.id }));
        const urlInput = el("input", { type: "text", name: "url", value: addingUrl || OLLAMA_URL, placeholder: "Adresse du serveur local, par exemple http://localhost:1234/v1", "aria-label": "Adresse de l'IA locale", spellcheck: false });
        const note = el("p", { className: "muted small" });
        const help = el("p", { className: "muted small" });
        const refresh = (i) => {
          note.textContent = t(i.id === "ollama" ? "Jarvis cherche Ollama sur ce PC. Il n'a pas besoin de clé." : "Jarvis se connecte au serveur local de ce logiciel. Il n'a pas besoin de clé.");
          help.replaceChildren();
          if (i.hint) help.append(el("span", { textContent: i.hint }), " ");
          if (i.link) help.append(i.id === "ollama" ? el("span", { textContent: "Pas encore installé ? " }) : "", el("a", { href: i.link, target: "_blank", rel: "noopener", textContent: i.link.replace(/^https:\/\//, ""), dataset: { noi18n: "" } }));
        };
        pick.addEventListener("change", () => {
          const i = AiSetup.LOCAL_INFERERS.find((x) => x.id === pick.value);
          urlInput.value = i.url;
          refresh(i);
          if (!i.url) urlInput.focus();
        });
        refresh(start);
        form.append(el("div", { className: "row" }, pick), note, el("div", { className: "row" }, urlInput), help);
      } else {
        const url = p.keyHelp || KEY_URL[id];
        if (url) form.append(el("p", { className: "small" }, el("a", { href: url, target: "_blank", rel: "noopener", textContent: "Obtenir une clé" }), " ", el("span", { className: "muted", textContent: "Elle reste sur ton PC (fichier privé)." })));
        if (id === "custom") form.append(el("div", { className: "row" }, el("input", { type: "text", name: "url", value: addingUrl, placeholder: "Adresse du service, par exemple https://…/v1" })));
        form.append(el("div", { className: "row" }, el("input", { type: "password", name: "key", spellcheck: false, placeholder: id === "custom" ? "Clé d'API (si le service en demande une)" : "Colle ta clé ici", "aria-label": "Clé d'API" })));
      }
      const cancel = el("button", { type: "button", className: "link-btn", textContent: "Annuler" });
      cancel.addEventListener("click", () => { adding = null; say("", "muted"); render(); });
      form.append(el("div", { className: "row ai-add-actions" },
        el("button", { type: "submit", className: "pill-btn primary", textContent: id === "ollama" ? "Tester la connexion" : "Vérifier" }),
        cancel));
      form.addEventListener("submit", (e) => { e.preventDefault(); submitAdd(); });
      return form;
    }
    async function submitAdd() {
      const id = adding, form = box.querySelector(".ai-add");
      if (!form) return;
      const key = form.key ? form.key.value.trim() : "";
      const baseUrl = form.url ? form.url.value.trim() : "";
      if (form.key && !key && id !== "custom" && providerOf(id).keyState !== "refused") return say("Colle d'abord ta clé dans la case.");
      say(id === "ollama" ? "Je teste la connexion…" : "Je vérifie ta clé…", "muted");
      const first = !addedIds().length;
      const body = { id };
      if (key) body.key = key;
      if (baseUrl && !(id === "ollama" && baseUrl === OLLAMA_URL)) body.baseUrl = baseUrl;
      const r = await api("POST", "/api/ai/providers", body);
      if (r.error || !r.providers) return say(r.error || NO_SERVER);
      ai = normalize(r);
      adding = null;
      say(id === "ollama" ? (!baseUrl || /^https?:\/\/(127\.0\.0\.1|localhost|\[::1\])(:|\/|$)/i.test(baseUrl) ? "✓ Prêt. Tes conversations restent sur ton ordinateur." : "✓ Prêt. Tes conversations restent sur ton réseau.") : key ? "✓ Clé vérifiée et enregistrée." : "✓ C'est réglé.", "ok-msg");
      if (welcome && first) await fillFirst(id);
      render();
      changed();
    }
    // First AI of the guide: every list gets its compatible models, Chrome first for dictation, this PC last.
    // The server does the same (#134); this only fills what it left empty.
    async function fillFirst(id) {
      const next = {};
      let touched = false;
      for (const u of uses) {
        // models skipped for lack of a key (the defaults of a fresh install) would only confuse the recap
        let list = ai.chains[u].filter((e) => e.ready || e.provider === id);
        if (!list.some((e) => e.provider === id)) list.push(...ai.compatible[u].filter((e) => e.provider === id));
        const chrome = ai.compatible[u].find((e) => e.provider === "chrome");
        if (u === "dictation" && chrome && list[0] && list[0].provider !== "chrome") list = [chrome, ...list.filter((e) => e.provider !== "chrome")];
        const local = ai.compatible[u].find((e) => e.provider === "local");
        if (local && ai.local.installed) list = [...list.filter((e) => e.provider !== "local"), local];
        if (!list.length) list = ai.chains[u].slice();
        if (list.map(keyOf).join() !== ai.chains[u].map(keyOf).join()) touched = true;
        next[u] = list;
      }
      if (!touched) return;
      const saved = await api("PUT", "/api/ai/chains", { dictation: bare(next.dictation) });
      if (saved.error || !saved.providers) return;
      ai = normalize(saved);
      for (const appId of ["dialogue", "reunion", "focus", "assistant"]) {
        const body = { models: bare(next.chat) };
        if (appId === "reunion") body.transcriptionModels = bare(next.transcription);
        const r = await api("PUT", "/api/apps/" + appId + "/models", body);
        if (r.error || !r.ok) return;
      }
    }

    // ---------- whisper.cpp on this PC ----------
    let localSt = null, machine = null, localTimer = 0, wantModel = "";
    const gb = (mb) => (mb >= 1000 ? (Math.round(mb / 100) / 10).toLocaleString(LOCALE) + " Go" : Math.round(mb) + " Mo");
    const pct = (p) => (typeof p === "number" ? p : p && typeof p === "object" ? (p.percent ?? (p.total ? (p.done / p.total) * 100 : 0)) : 0);
    // Opened from the "Ajouter une IA" menu ("Whisper (installer en local)"), like the key form of an AI.
    function renderLocalForm() {
      const form = el("div", { className: "ai-add ai-local" });
      form.append(el("div", { className: "ai-add-head" }, logo("local"), el("strong", { textContent: AiSetup.WHISPER.name })));
      form.append(el("p", { className: "muted small", textContent: "Jarvis télécharge un moteur de transcription (whisper.cpp) et un modèle : ta voix et tes réunions restent sur ton ordinateur. Il faut un ordinateur récent." }));
      const body = el("div", { className: "ai-local-body" });
      const cancel = el("button", { type: "button", className: "link-btn", textContent: "Annuler" });
      cancel.addEventListener("click", () => { adding = null; say("", "muted"); render(); });
      form.append(body, el("div", { className: "row ai-add-actions" }, cancel));
      if (localSt) drawLocal(body);
      loadLocal(body);
      return form;
    }
    async function loadLocal(body) {
      const [e, m] = await Promise.all([api("GET", "/api/engines"), machine ? Promise.resolve(machine) : api("GET", "/api/machine")]);
      if (!m.error) machine = m;
      localSt = e.local || (m && m.local) || null;
      if (body.isConnected) drawLocal(body);
    }
    function drawLocal(body) {
      body.textContent = "";
      const local = localSt || {};
      if (local.supported === false || !(local.models || []).length) { body.append(el("p", { className: "muted", textContent: "La transcription sur ce PC n'est pas disponible sur cet ordinateur." })); return; }
      if (machine && machine.ramGb) body.append(el("p", { className: "muted small" }, el("span", { textContent: "Mémoire :" }), " ", el("b", { textContent: machine.ramGb + " Go" }), " · ", el("span", { textContent: "Espace libre :" }), " ", el("b", { textContent: machine.freeDiskGb == null ? "?" : machine.freeDiskGb + " Go" })));
      const sel = el("select", { className: "ai-local-model", "aria-label": "Modèle de transcription", dataset: { native: "" } });
      let best = local.models[0];
      for (const x of local.models) {
        sel.add(new Option((x.name || x.id) + (x.sizeMb ? " · " + gb(x.sizeMb) : ""), x.id));
        if (machine && x.minRamGb && x.minRamGb <= machine.ramGb && (!best.minRamGb || x.minRamGb >= best.minRamGb)) best = x;
      }
      if (local.models.some((x) => x.id === local.recommended)) best = local.models.find((x) => x.id === local.recommended);
      sel.value = wantModel && local.models.some((x) => x.id === wantModel) ? wantModel : local.model || (best && best.id);
      const installing = local.progress != null && !local.installed && !local.error;
      const go = el("button", { type: "button", className: "pill-btn primary", textContent: "Télécharger", disabled: installing });
      const meter = el("div", { className: "wel-meter ai-meter", hidden: !installing }, el("span", { style: "width:" + Math.min(100, pct(local.progress)) + "%" }));
      const note = el("p", { className: "muted small" });
      if (local.error) { note.className = "warn small"; note.textContent = local.error; }
      else if (installing) note.textContent = local.progress.step === "program" ? "Téléchargement du programme… tu peux continuer pendant ce temps." : "Téléchargement en cours… tu peux continuer pendant ce temps.";
      else note.textContent = "Le modèle conseillé pour ton ordinateur est déjà choisi.";
      go.addEventListener("click", () => installLocal(body, sel.value));
      body.append(el("div", { className: "row" }, sel, go), meter, note);
      if (wantModel) { sel.scrollIntoView({ block: "center" }); sel.focus(); wantModel = ""; }
    }
    async function installLocal(body, model) {
      const r = await api("POST", "/api/local-engine/install", { model });
      if (r.error) { localSt = { ...(localSt || {}), error: r.error }; return drawLocal(body); }
      if (r.local) localSt = r.local;
      drawLocal(body);
      clearTimeout(localTimer);
      const tick = async () => {
        const e = await api("GET", "/api/engines");
        // the form may have been drawn again since the click: update the one in the page
        if (e.local) { localSt = e.local; const b = body.isConnected ? body : box.querySelector(".ai-local-body"); if (b) drawLocal(b); }
        if (e.local && e.local.progress) { localTimer = setTimeout(tick, 1000); return; }
        if (e.local && e.local.installed && !e.local.error) {
          await api("PUT", "/api/engines", { localModel: model });
          // the server puts the new engine last in both audio lists; older servers get it from the page
          const added = await api("POST", "/api/ai/providers", { id: "local" });
          if (!added.error && added.providers) { ai = normalize(added); if (adding === "whisper") adding = null; render(); changed(); return; }
          if (adding === "whisper") adding = null;
          await refresh();
          const next = { ...ai.chains };
          let touched = false;
          for (const u of ["dictation", "transcription"]) {
            const local = ai.compatible[u].find((x) => x.provider === "local") || { provider: "local", model: "" };
            if (!next[u].some((x) => x.provider === "local")) { next[u] = [...next[u], local]; touched = true; }
          }
          if (touched) saveChains(next, "transcription");
        }
      };
      localTimer = setTimeout(tick, 1000);
    }
    // Settings > My computer, "switch to a lighter model": open the local engine form with that model selected.
    async function pickLocalModel(id) {
      wantModel = id || ""; adding = "whisper"; menuOpen = false;
      await refresh();
    }

    // ---------- 2. one ordered list per use ----------
    function renderTabs() {
      const wrap = el("div", { className: "ai-tabs-wrap" });
      const bar = el("div", { className: "ai-tabs", role: "tablist", "aria-label": "Choisis leurs actions" });
      for (const u of uses) {
        const b = el("button", { type: "button", role: "tab", id: "ai-tab-" + u, className: "ai-tab" + (u === tab ? " on" : ""), "aria-selected": String(u === tab), "aria-controls": "ai-panel-" + u, tabIndex: u === tab ? 0 : -1, textContent: TABS[u], dataset: { focus: "tab-" + u } });
        b.addEventListener("click", () => { tab = u; render(); });
        bar.append(b);
      }
      bar.addEventListener("keydown", (e) => {
        if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
        e.preventDefault();
        const rtl = document.documentElement.dir === "rtl";
        const step = (e.key === "ArrowRight") !== rtl ? 1 : uses.length - 1;
        tab = uses[(uses.indexOf(tab) + step) % uses.length];
        render();
        box.querySelector(`[data-focus="tab-${tab}"]`).focus();
      });
      wrap.append(bar, renderPanel(tab));
      return wrap;
    }

    function stateOf(use, e, i, list) {
      const s = ai.states[keyOf(e)] || {};
      if (s.state === "key") return el("span", { className: "ai-state bad", textContent: "Clé refusée" });
      if (s.state === "missing") return el("span", { className: "ai-state bad", textContent: "Modèle introuvable" });
      if (s.state === "paid" || e.paid) return el("span", { className: "ai-state paid", textContent: "Payant", title: "Pas inclus dans l'offre gratuite de ta clé" });
      // quota pauses are explained on the provider's card, not on each model
      if (isQuota(s)) return el("span", { className: "ai-state last", textContent: "En pause", title: "Quota de l'IA atteint : voir l'avertissement sur sa carte, plus haut" });
      if (s.state === "paused" && s.until && s.until > Date.now()) return el("span", { className: "ai-state wait" }, el("span", { textContent: "En pause jusqu'à" }), " ", el("span", { textContent: untilText(s.until), dataset: { noi18n: "" } }));
      if (!e.ready) return el("span", { className: "ai-state bad", textContent: e.provider === "local" ? "Pas installé" : "Clé manquante" });
      if (e.provider === "local" && i === list.length - 1 && list.length > 1) return el("span", { className: "ai-state last", textContent: "Dernier recours" });
      return el("span", { className: "ai-state ok", textContent: "Disponible" });
    }

    function renderPanel(use) {
      const list = ai.chains[use];
      const panel = el("div", { className: "ai-panel-use", role: "tabpanel", id: "ai-panel-" + use, "aria-labelledby": "ai-tab-" + use });
      panel.append(el("p", { className: "muted small", textContent: INTRO[use] }));
      const ol = el("ol", { className: "ai-rows" });
      list.forEach((e, i) => ol.append(renderRow(use, e, i)));
      panel.append(ol);
      if (!list.length) panel.append(el("p", { className: "warn small", textContent: use === "chat" ? "Aucun modèle : Jarvis ne peut pas te répondre. Ajoute-en un." : "Aucun modèle pour cet usage." }));
      const left = ai.compatible[use].filter((c) => !c.paid && !list.some((e) => sameEntry(e, c)));
      const foot = el("div", { className: "row ai-rows-foot" });
      if (left.length) {
        const add = el("button", { type: "button", className: "link-btn", textContent: "+ Ajouter un modèle", dataset: { focus: "addmodel-" + use } });
        add.addEventListener("click", () => {
          // a new model goes before this PC, which stays the last resort
          const at = list.length && list[list.length - 1].provider === "local" ? list.length - 1 : list.length;
          const next = [...list.slice(0, at), left[0], ...list.slice(at)];
          saveChains({ ...ai.chains, [use]: next }, use).then(() => { const s = box.querySelectorAll(".ai-rows select"); if (s[at]) s[at].focus(); });
        });
        foot.append(add);
      }
      foot.append(el("span", { className: "ai-saved ok-msg", dataset: { use } }));
      panel.append(foot, el("p", { className: "muted small ai-why", textContent: WHY[use] }));
      if (use === "transcription" && !welcome && list[0] && list[0].provider === "gemini" && list[0].ready) panel.append(renderTrMode());
      if (use === "transcription" && !welcome) panel.append(renderMeetingLang());
      const paidBy = [...new Set(ai.compatible[use].filter((c) => c.paid).map((c) => c.provider))];
      if (paidBy.length) panel.append(renderPaidNote(paidBy));
      return panel;
    }
    // #412: the language spoken in meetings, apart from Jarvis's own (the summary stays in Jarvis's language)
    function renderMeetingLang() {
      const wrap = el("div", { className: "ai-trmode" });
      const select = el("select", { "aria-label": "Langue de la réunion", dataset: { focus: "meeting-lang" } });
      select.append(el("option", { value: "auto", textContent: "Détection automatique (recommandé)" }));
      // the language names as written in the interface's own list, in their language
      for (const o of document.querySelectorAll("#set-language option")) select.append(el("option", { value: o.value, textContent: o.textContent, dataset: { noi18n: "" } }));
      select.value = meetingLang;
      select.addEventListener("change", async () => {
        const r = await api("PUT", "/api/settings", { meetingLanguage: select.value });
        if (r.error) return say(r.error);
        meetingLang = r.meetingLanguage || "auto";
        flash("transcription");
      });
      wrap.append(el("label", { className: "small" }, el("span", { textContent: "Langue de la réunion" }), " ", select),
        el("p", { className: "muted small", textContent: "Automatique : la langue parlée est reconnue à chaque morceau, et celle qui domine la réunion sert pour les passages faibles ou bruités. Choisis une langue seulement si la détection se trompe. Le compte rendu reste dans la langue de Jarvis." }));
      return wrap;
    }

    // "Par morceaux" / "En direct" (#159): only when Gemini heads the meeting list, the one service with a live stream here.
    function renderTrMode() {
      const wrap = el("div", { className: "ai-trmode" });
      wrap.append(el("p", { className: "small", textContent: "Pendant la réunion, afficher le texte :" }));
      const seg = el("div", { className: "seg", role: "radiogroup", "aria-label": "Affichage de la transcription" });
      for (const [v, label] of [["chunks", "Par morceaux"], ["live", "En direct"]]) {
        const input = el("input", { type: "radio", name: "ai-trmode", value: v, checked: trMode === v, dataset: { focus: "trmode-" + v } });
        input.addEventListener("change", async () => {
          const r = await api("POST", "/api/meeting/transcription-mode", { mode: v });
          if (r.error) return say(r.error);
          trMode = r.mode === "live" ? "live" : "chunks";
          flash("transcription");
        });
        seg.append(el("label", {}, input, el("span", { textContent: label })));
      }
      wrap.append(seg, el("p", { className: "muted small", textContent: "En direct : le texte apparaît pendant que les gens parlent (Gemini Live, inclus dans l'offre gratuite de ta clé). Les morceaux restent enregistrés et transcrits : ils remplacent ce texte au fil de la réunion. Si le direct coupe, Jarvis revient aux morceaux." }));
      return wrap;
    }

    // Models a free key cannot use are greyed (#145); a paying user asks for one check per service, never a probe of every model.
    function renderPaidNote(ids) {
      const note = el("p", { className: "muted small ai-paid-note" }, el("span", { textContent: "Les modèles marqués « Payant » ne sont pas inclus dans l'offre gratuite de ta clé." }), " ");
      const btn = el("button", { type: "button", className: "link-btn", textContent: "J'ai un abonnement payant", dataset: { focus: "paid-plan" } });
      btn.addEventListener("click", async () => {
        btn.disabled = true;
        say("Je vérifie l'accès aux modèles payants…", "muted");
        let last = null;
        for (const id of ids) {
          const r = await api("POST", "/api/ai/plan", { provider: id });
          if (r.error || !r.providers) { btn.disabled = false; return say(r.error || NO_SERVER); }
          last = r;
        }
        ai = normalize(last);
        render();
        say(last.message || "", last.ok ? "ok-msg" : "warn");
      });
      note.append(btn);
      return note;
    }
    function renderRow(use, e, i) {
      const list = ai.chains[use];
      const li = el("li", { className: "ai-row", dataset: { index: String(i) } });
      const handle = el("button", { type: "button", className: "ai-handle", "aria-label": `Rang ${i + 1} sur ${list.length}`, title: "Glisse pour changer l'ordre, ou utilise les flèches haut et bas", dataset: { focus: `handle-${use}-${i}` } });
      handle.innerHTML = GRIP;
      handle.addEventListener("keydown", (ev) => {
        const d = ev.key === "ArrowUp" ? -1 : ev.key === "ArrowDown" ? 1 : 0;
        if (!d) return;
        ev.preventDefault();
        const j = i + d;
        if (j < 0 || j >= list.length) return;
        const next = list.slice();
        [next[i], next[j]] = [next[j], next[i]];
        saveChains({ ...ai.chains, [use]: next }, use);
        const h = box.querySelector(`[data-focus="handle-${use}-${j}"]`);
        if (h) h.focus();
        live.textContent = `Rang ${j + 1} sur ${list.length}`;
      });
      handle.addEventListener("pointerdown", (ev) => startDrag(ev, use, li));

      // Only models this use can run; one no longer offered (its AI was removed) stays visible until changed.
      const sel = el("select", { className: "ai-model", "aria-label": TABS[use] + " " + (i + 1), dataset: { focus: `model-${use}-${i}` } });
      const group = el("optgroup", { label: t(COMPATIBLE[use]) });
      const offered = ai.compatible[use].filter((c) => sameEntry(c, e) || !list.some((x) => sameEntry(x, c)));
      if (!offered.some((c) => sameEntry(c, e))) offered.unshift(e);
      offered.forEach((c, k) => {
        const cost = costOf(c);
        const o = new Option(modelLabel(c) + (c.paid ? " · " + t("Payant") : ""), String(k));
        if (cost) {
          o.dataset.price = t(cost.price);
          if (cost.free) o.dataset.free = "";
          o.dataset.info = cost.info;
        }
        o.selected = sameEntry(c, e);
        o.disabled = c.paid && !o.selected;
        group.append(o);
      });
      sel.append(group);
      sel.addEventListener("change", () => {
        const next = list.slice();
        next[i] = offered[Number(sel.value)];
        saveChains({ ...ai.chains, [use]: next }, use);
      });

      // the server keeps at least one model in each list
      const only = list.length === 1;
      const del = el("button", { type: "button", className: "ai-row-del", title: only ? "Garde au moins un modèle dans chaque liste." : "Retirer ce modèle de la liste", "aria-label": "Retirer ce modèle de la liste", textContent: "✕", disabled: only, dataset: { focus: `del-${use}-${i}` } });
      del.addEventListener("click", () => saveChains({ ...ai.chains, [use]: list.filter((_, k) => k !== i) }, use));
      li.append(handle, el("span", { className: "ai-rank", textContent: String(i + 1), "aria-hidden": "true" }), logo(e.provider), sel, stateOf(use, e, i, list), del);
      return li;
    }

    // Mouse and touch: the row follows the pointer, the others make room; the new order is saved on release.
    // Listened on the window: moving the row in the page drops a pointer capture set on its handle.
    function startDrag(ev, use, li) {
      if (ev.button !== 0) return;
      ev.preventDefault();
      const ol = li.parentElement;
      dragging = true;
      li.classList.add("dragging");
      const move = (e) => {
        const rows = [...ol.children].filter((r) => r !== li);
        const before = rows.find((r) => { const b = r.getBoundingClientRect(); return e.clientY < b.top + b.height / 2; });
        if (before) { if (li.nextElementSibling !== before) ol.insertBefore(li, before); }
        else if (ol.lastElementChild !== li) ol.append(li);
      };
      const end = (e) => {
        window.removeEventListener("pointermove", move);
        window.removeEventListener("pointerup", end);
        window.removeEventListener("pointercancel", end);
        dragging = false;
        li.classList.remove("dragging");
        const list = ai.chains[use];
        const order = [...ol.children].map((r) => Number(r.dataset.index));
        if (e.type === "pointercancel" || order.every((n, k) => n === k)) { render(); return; }
        const j = order.indexOf(Number(li.dataset.index));
        saveChains({ ...ai.chains, [use]: order.map((n) => list[n]) }, use);
        const h = box.querySelector(`[data-focus="handle-${use}-${j}"]`);
        if (h) h.focus();
        live.textContent = `Rang ${j + 1} sur ${list.length}`;
      };
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", end);
      window.addEventListener("pointercancel", end);
    }

    function renderHow() {
      return el("div", { className: "ai-how" },
        el("strong", { textContent: "Comment Jarvis change de modèle" }),
        el("p", { textContent: "Jarvis essaie le premier modèle disponible de la liste. Quand un service dit qu'une limite est atteinte, qu'il est surchargé ou qu'il ne répond pas à temps, Jarvis met ce modèle en pause et passe au suivant. Il y revient tout seul à la fin de la pause. Il n'y a rien à régler." }));
    }

    // ---------- 4. editable system prompts (#158) ----------
    // The textareas keep their draft in `pr`, so a re-render (render() rebuilds the whole box) does not lose typing.
    let pr = null, prLoading = false;
    async function loadPrompts() {
      prLoading = true;
      pr = await loadPromptState(["dictation", "dialog"]);
      prLoading = false;
      render();
    }
    function renderPrompts() {
      const sec = el("section", { className: "ai-step ai-prompts" }, el("h4", { textContent: "Consignes de l'IA" }));
      if (!pr) { if (!prLoading) loadPrompts(); return sec; }
      if (pr.error) { sec.append(el("p", { className: "warn", textContent: pr.error })); return sec; }
      const saveBody = async (patch, note) => {
        const r = await api("PUT", "/api/settings", { prompts: patch });
        if (r.error) { note.textContent = r.error; return false; }
        pr.saved = { ...pr.saved, ...r.prompts };
        note.textContent = "✓ Enregistré.";
        setTimeout(() => { if (note.textContent === "✓ Enregistré.") note.textContent = ""; }, 2000);
        return true;
      };
      for (const p of PROMPTS) sec.append(promptBlock(p, pr, saveBody));
      return sec;
    }

    refresh();
    return { refresh, stop: () => clearTimeout(localTimer), pickLocalModel };
  }

  // An app's ordered model list, saved at each change (#554): the model used is shown, the others are the fallbacks,
  // folded. Shared by the apps' settings and the Dictée card's. save(list, note); `items` is the live array draw() renders.
  function modelListSection({ title, items, compatible, save }) {
    const section = el("section", { className: "app-model-list" }, el("h3", { textContent: title }));
    const rows = el("ol", { className: "ai-rows" }), note = el("span", { className: "ok-msg", role: "status" }), first = el("p", { className: "app-model-first" });
    let saving = Promise.resolve();
    const done = () => { draw(); saving = saving.then(() => save(items, note)).then(() => setTimeout(() => { note.textContent = ""; }, 2500)); };
    const tool = (text, label, off, fn) => { const b = el("button", { type: "button", className: "link-btn", textContent: text, title: label, "aria-label": label, disabled: off }); b.addEventListener("click", () => { fn(); done(); }); return b; };
    const draw = () => {
      first.replaceChildren(...(items.length ? modelName(items[0]) : []));
      rows.replaceChildren(...items.map((m, i) => el("li", { className: "ai-row" }, el("span", { className: "ai-row-label" }, ...modelName(m)),
        tool("↑", "Monter", !i, () => items.splice(i - 1, 0, ...items.splice(i, 1))),
        tool("↓", "Descendre", i === items.length - 1, () => items.splice(i + 1, 0, ...items.splice(i, 1))),
        // the server keeps at least one model in each list
        tool("×", items.length === 1 ? "Garde au moins un modèle dans chaque liste." : "Retirer ce modèle de la liste", items.length === 1, () => items.splice(i, 1)))));
      const free = compatible.filter((x) => !items.some((y) => y.provider === x.provider && y.model === x.model && y.baseUrl === x.baseUrl));
      pick.replaceChildren(new Option(t("+ Ajouter un modèle"), ""), ...free.map((m, k) => new Option(AiSetup.optionText(m), String(k))));
      pick.hidden = !free.length;
      pick.onchange = () => { const m = free[Number(pick.value)]; if (pick.value === "" || !m) return; items.push(m); done(); };
    };
    const pick = el("select", { "aria-label": "Ajouter un modèle", dataset: { noi18n: "" } });
    section.append(first, note, el("details", { className: "more more-block" }, el("summary", { textContent: "Changer de modèle, ajouter un secours" }),
      el("p", { className: "muted small", textContent: "Jarvis se sert du premier ; s'il est en pause ou surchargé, il passe au suivant." }), rows, pick));
    draw();
    return section;
  }

  // An app's AI settings, opened from its home card: its model lists, plus its prompt when it has one
  // (Dialogue: Jarvis's instruction; Dictée: the clean-up of the dictated text, whose model list is the
  // dictation chain — it belongs to no app).
  async function mountAppSettings(root, appId) {
    const promptKey = APP_PROMPT[appId] || "";
    await mountAppModels(root, promptKey === "dictation" ? "dictation" : appId);
    if (root.dataset.error) return;
    const holder = document.createElement("section"); holder.className = "app-model-list";
    holder.append(Object.assign(document.createElement("h3"), { textContent: "Consigne" }));
    if (appId === "reunion") {
      // the meeting summary follows the templates (Settings > Modèles de synthèse), one per kind of meeting
      const go = el("button", { type: "button", className: "pill-btn", textContent: "Ouvrir les modèles de synthèse" });
      go.addEventListener("click", () => { const m = document.getElementById("app-settings"); if (m) m.hidden = true; if (window.openSetup) window.openSetup("", "syntheses"); });
      holder.append(el("p", { className: "muted", textContent: "Les notes améliorées suivent tes modèles de synthèse." }), el("details", { className: "more" }, el("summary", { textContent: "En savoir plus" }), el("p", { className: "muted small", textContent: "Les notes améliorées d'une réunion suivent ses modèles de synthèse (un par type de réunion : coaching, premier appel…). Les questions posées sur une réunion utilisent la consigne de Jarvis du Dialogue. La correction de la transcription, en fin de réunion, suit la consigne ci-dessous et aussi celle de l'app Dictée (hésitations et tics de langage retirés) ; la transcription brute reste disponible." })), go);
      root.append(holder);
      // #363: the transcript clean-up, its editable instruction and its on/off switch
      const state = await loadPromptState(["meeting"], appId);
      if (state.error) { root.append(el("p", { className: "warn", textContent: state.error })); return; }
      const section = document.createElement("section"); section.className = "app-model-list";
      section.append(promptBlock(PROMPTS.find((p) => p.key === "meeting"), state, async (patch, note) => {
        const r = await api("PUT", "/api/settings", { prompts: patch });
        if (r.error) { note.textContent = r.error; return false; }
        state.saved = { ...state.saved, ...r.prompts };
        note.textContent = "✓ Enregistré.";
        setTimeout(() => { if (note.textContent === "✓ Enregistré.") note.textContent = ""; }, 2000);
        return true;
      }));
      root.append(section);
      return;
    }
    if (!promptKey) return;
    const state = await loadPromptState([promptKey], appId);
    if (APP_NOTE[appId]) holder.append(el("p", { className: "muted small", textContent: APP_NOTE[appId] }));
    if (state.error) holder.append(el("p", { className: "warn", textContent: state.error }));
    else holder.append(promptBlock(PROMPTS.find((p) => p.key === promptKey), state, async (patch, note) => {
      const r = await api("PUT", "/api/settings", { prompts: patch });
      if (r.error) { note.textContent = r.error; return false; }
      state.saved = { ...state.saved, ...r.prompts };
      note.textContent = "✓ Enregistré.";
      setTimeout(() => { if (note.textContent === "✓ Enregistré.") note.textContent = ""; }, 2000);
      return true;
    }));
    root.append(holder);
  }

  async function mountAppModels(root, appId) {
    const api = async (method, url, body) => fetch(url, { method, headers: { "Content-Type": "application/json", "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined }).then(r => r.json());
    root.replaceChildren();
    if (appId === "dictation") {
      const state = await api("GET", "/api/ai");
      if (state.error) { root.textContent = state.error; root.dataset.error = "1"; return; }
      const items = state.chains.dictation.slice();
      root.append(modelListSection({ title: "Modèles", items, compatible: state.compatible.dictation,
        save: async (list, note) => {
          const r = await api("PUT", "/api/ai/chains", { dictation: bare(list) });
          if (r.error) { note.textContent = r.error; return; }
          items.splice(0, items.length, ...r.chains.dictation.map((m) => ({ ...m })));
          note.textContent = "✓ Enregistré.";
        } }));
      return;
    }
    const state = await api("GET", "/api/apps/" + encodeURIComponent(appId));
    if (state.error) { root.textContent = state.error; root.dataset.error = "1"; return; }
    const app = state.app, lists = [{ key: "models", title: "Modèles", compatible: state.compatible.chat }];
    if (app.transcription) lists.push({ key: "transcriptionModels", title: "Transcription", compatible: state.compatible.transcription });
    for (const spec of lists) {
      const items = app[spec.key].slice();
      root.append(modelListSection({ title: spec.title, items, compatible: spec.compatible,
        save: async (list, note) => {
          const body = { [spec.key]: list.map(({provider,model,baseUrl}) => ({provider,model,baseUrl})) };
          const r = await api("PUT", "/api/apps/" + encodeURIComponent(appId) + "/models", body);
          if (r.error) { note.textContent = r.error; return; }
          app[spec.key] = r.app[spec.key];
          note.textContent = "✓ Enregistré.";
        } }));
    }
  }
  window.ChainUi = { mount, mountAppModels, mountAppSettings, normalize };
})();
