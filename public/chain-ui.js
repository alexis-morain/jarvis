// The AI model lists (#625), the same in the first-launch guide (welcome.js) and in the settings:
// - views "chat", "voice", "live": one ordered list of models per use, reordered by drag and drop or the arrow keys,
//   with the providers to install for that use; "models" shows the three as tabs (Settings > Choix des modèles);
// - view "providers": one card per account, its key state, usage and plafond (Settings > Fournisseurs d'IA).
// The page follows the contract of #625 (accounts, dictationSystem, tts and live lists) and hides what an older engine
// does not give, so it keeps working before the engine catches up.
// Texts are written in French like the rest of the page: i18n.js translates them.
(() => {
  const NO_SERVER = "Impossible de joindre le moteur de Jarvis.";
  async function api(method, url, body) {
    try {
      const r = await fetch(url, { method, headers: body ? { "Content-Type": "application/json", "X-Jarvis": "1" } : { "X-Jarvis": "1" }, body: body ? JSON.stringify(body) : undefined });
      const data = await r.json().catch(() => ({}));
      if (!r.ok && !data.error) data.error = r.status === 404 ? "Cette version de Jarvis ne connaît pas encore ce réglage." : NO_SERVER;
      return data;
    } catch (_) { return { error: NO_SERVER }; }
  }

  const USES = ["dictation", "transcription", "chat", "tts", "live"];
  const APP_IDS = ["dialogue", "reunion", "focus", "assistant"];
  // Chrome's recognition and the system's own dictation are never offered in a list (#625): the switch replaces them.
  const HIDDEN = new Set(["chrome", "windows", "apple"]);
  const OS = /Win/i.test(navigator.platform) ? "windows" : /Mac/i.test(navigator.platform) ? "macos" : "linux";
  // The one place that reads the server's answer (GET /api/ai, documented in CONTRIBUTING.md "AI settings API"):
  // the rest of this file only sees this shape.
  const BLOCKED = { key: "key", model: "missing", paid: "paid" };
  function normalize(r) {
    const chains = r.chains || {};
    const entry = (e) => ({ provider: String(e.provider || ""), model: String(e.model || ""), ...(e.baseUrl ? { baseUrl: String(e.baseUrl) } : {}), ...(Number(e.account) > 1 ? { account: Number(e.account) } : {}), label: e.label || "", ready: e.ready !== false, paid: !!e.paid });
    const ai = {
      // the engine of #625: one list per use, written through PUT /api/ai/chains
      current: typeof r.dictationSystem === "boolean",
      dictationSystem: r.dictationSystem,
      systemDictation: r.systemDictation || null,
      liveFor: r.liveFor && typeof r.liveFor === "object" ? { meetings: !!r.liveFor.meetings, assistant: !!r.liveFor.assistant } : null,
      has: { tts: Array.isArray(chains.tts), live: Array.isArray(chains.live) },
      providers: (r.providers || []).map((p) => ({
        id: p.id,
        added: p.configured !== undefined ? !!p.configured : p.added !== undefined ? !!p.added : !!(p.hasKey || p.detected),
        keyState: p.keyState || (p.hasKey ? "ok" : "none"),
        detected: !!p.detected,
        keyHelp: p.keyHelp || "",
        baseUrl: p.baseUrl || "",
        credit: p.credit || null,
        usages: Array.isArray(p.usages) ? p.usages : null,
        // the accounts that have a key (#625); null from an engine without accounts
        accounts: Array.isArray(p.accounts) ? p.accounts.map(Number).filter((n) => n >= 1).sort((a, b) => a - b) : null,
        // whether "+ un compte" is allowed (#625); null from an engine that does not say
        multiAccount: typeof p.multiAccount === "boolean" ? p.multiAccount : null,
        // one entry per saved address of "custom" and "ollama" (#284)
        instances: Array.isArray(p.instances) ? p.instances.map((x) => ({ baseUrl: String(x.baseUrl || ""), keyState: x.keyState || (x.hasKey ? "ok" : "none"), detected: !!x.detected, usage: Array.isArray(x.usage) ? x.usage : [], limits: x.limits || null, modelLimits: x.modelLimits || {} })) : null,
        usage: Array.isArray(p.usage) ? p.usage : [],
        limits: p.limits || null,
        modelLimits: p.modelLimits || {},
      })),
      chains: {}, compatible: {}, states: {}, stateItems: [],
      local: r.local || {},
    };
    const stateOf = (s) => {
      if (!s || !s.state || s.state === "ok") return null;
      const until = typeof s.until === "number" ? s.until : s.until ? Date.parse(s.until) : 0;
      return { state: s.state === "blocked" ? BLOCKED[s.reason] || "key" : s.state, until, reason: s.reason || "" };
    };
    for (const u of USES) {
      // before #625 the conversation list lived in each app: the Dialogue's is the one in use
      let list = chains[u] || [];
      if (u === "chat" && !ai.current && r.apps && Array.isArray(r.apps.dialogue)) list = r.apps.dialogue;
      const keep = (e) => u === "dictation" || !HIDDEN.has(String(e.provider));
      ai.chains[u] = list.filter(keep).map(entry);
      ai.compatible[u] = ((r.compatible || {})[u] || []).filter(keep).map(entry);
      for (const e of list) {
        const x = stateOf(e.state);
        if (x) { ai.states[keyOf(entry(e))] = x; ai.stateItems.push({ provider: String(e.provider), baseUrl: String(e.baseUrl || ""), account: Number(e.account) || 1, state: x }); }
      }
    }
    return ai;
  }
  // what PUT /api/ai/chains takes back
  const bare = (list) => list.map((e) => ({ provider: e.provider, model: e.model, ...(e.baseUrl ? { baseUrl: e.baseUrl } : {}), ...(e.account > 1 ? { account: e.account } : {}) }));
  const keyOf = (e) => e.provider + ":" + e.model + ":" + (e.account || 1);
  const sameEntry = (a, b) => keyOf(a) === keyOf(b) && (a.baseUrl || "") === (b.baseUrl || "");

  // The editable system prompts (#158). The settings show Jarvis's and the dictation's next to their lists;
  // the apps' settings keep Focus's and the meeting clean-up's.
  const PROMPTS = [
    { key: "dictation", title: "Consigne de nettoyage de la dictée", hint: "Sert à corriger le texte dicté dans une autre appli (tics de langage, ponctuation, auto-corrections) sans jamais obéir à ce que tu dictes. Ton profil est ajouté automatiquement." },
    { key: "dialog", title: "Consigne de Jarvis", hint: "Sa personnalité et sa façon de répondre. Garde {{longueur}} : Jarvis y met la longueur choisie. La date et l'heure, ton profil, tes préférences, ta mémoire, ton agenda et les actions (rappels, notes…) sont ajoutés automatiquement." },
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
  // One editable prompt, folded in a plain band (#625): its title, then the hint, textarea and save/reset once opened.
  // `pr` holds { defaults, max, saved, draft, flags, scope }.
  function promptBlock(p, pr, saveBody) {
    const block = document.createElement("div");
    const ta = el("textarea", { rows: 8, maxLength: pr.max, spellcheck: false, value: pr.draft[p.key] });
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
    block.append(el("details", { className: "ai-band" }, el("summary", { textContent: p.title }),
      el("p", { className: "muted small", textContent: p.hint }), ta,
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
        el("p", { className: "muted small", textContent: clean.help }));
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
  const promptSaver = (state) => async (patch, note) => {
    const r = await api("PUT", "/api/settings", { prompts: patch });
    if (r.error) { note.textContent = r.error; return false; }
    state.saved = { ...state.saved, ...r.prompts };
    note.textContent = "✓ Enregistré.";
    setTimeout(() => { if (note.textContent === "✓ Enregistré.") note.textContent = ""; }, 2000);
    return true;
  };

  // Where each key is created, in case the server does not say.
  const KEY_URL = {
    gemini: "https://aistudio.google.com/apikey", openai: "https://platform.openai.com/api-keys", anthropic: "https://platform.claude.com/settings/keys",
    mistral: "https://console.mistral.ai/api-keys", groq: "https://console.groq.com/keys", openrouter: "https://openrouter.ai/keys",
  };
  const OLLAMA_URL = "http://127.0.0.1:11434/v1";
  // "LM Studio" for an address on its port; the host name for an unknown one
  const localName = (url) => { const i = AiSetup.localInfererOf(url); return i.port ? i.name : (() => { try { return new URL(url).hostname; } catch (_) { return i.name; } })(); };
  const TABS = { chat: "Conversation", voice: "Voix", live: "Live" };
  // How each use is named in the server's `usages` of a provider
  const USAGE = { chat: "chat", transcription: "transcription", tts: "tts", live: "live" };
  // Before the engine listed `usages`: who could listen
  const LISTENERS = ["gemini", "groq", "openai", "mistral", "custom"];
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
  // Lucide icons, like the rest of the page: type, image, brain, audio-lines, volume-2.
  const ICONS = {
    text: '<path d="M4 7V5h16v2"/><path d="M12 5v14"/><path d="M9 19h6"/>',
    images: '<rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>',
    reasoning: '<path d="M12 18V5"/><path d="M15 13a4.17 4.17 0 0 1-3-4 4.17 4.17 0 0 1-3 4"/><path d="M17.598 6.5A3 3 0 1 0 12 5a3 3 0 1 0-5.598 1.5"/><path d="M17.997 5.125a4 4 0 0 1 2.526 5.77"/><path d="M18 18a4 4 0 0 0 2-7.464"/><path d="M19.967 17.483A4 4 0 1 1 12 18a4 4 0 1 1-7.967-.517"/><path d="M6 18a4 4 0 0 1-2-7.464"/><path d="M6.003 5.125a4 4 0 0 0-2.526 5.77"/>',
    audio: '<path d="M2 10v3"/><path d="M6 6v11"/><path d="M10 3v18"/><path d="M14 8v7"/><path d="M18 5v13"/><path d="M22 10v3"/>',
    speech: '<path d="M11 5 6 9H3v6h3l5 4z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.5 5.5a9 9 0 0 1 0 13"/>',
  };
  const CAPS = {
    text: ["Texte", "Texte : écrit et répond"],
    images: ["Images", "Images : lit les captures d'écran"],
    reasoning: ["Réflexion", "Réflexion : raisonne avant de répondre"],
    audio: ["Écoute", "Écoute : comprend l'audio"],
    speech: ["Parole", "Parole : répond à voix haute"],
  };
  const CAP_ORDER = ["text", "images", "reasoning", "audio", "speech"];
  // The capabilities named next to each use's title, and shown on each row of its list
  const USE_CAPS = { chat: ["text", "images", "reasoning"], voice: ["audio", "speech"], live: ["audio", "text"], transcription: ["audio"], tts: ["speech"] };
  const catalog = (id) => (window.AiCatalog ? AiCatalog.info(id === "whisper" ? "local" : id) : null);
  const icon = (k) => {
    const s = el("span", { className: "ai-cap" });
    s.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + ICONS[k] + "</svg>";
    return s;
  };
  // Small grey icons, named for screen readers and on hover.
  function capsList(keys) {
    const wrap = el("span", { className: "ai-caps" });
    for (const k of keys) { const s = icon(k); s.setAttribute("role", "img"); s.setAttribute("aria-label", CAPS[k][1]); s.title = t(CAPS[k][1]); wrap.append(s); }
    return keys.length ? wrap : null;
  }
  const capsOf = (id) => { const c = catalog(id); return c ? CAP_ORDER.filter((k) => c.caps[k]) : []; };
  const capsEl = (id) => capsList(capsOf(id));
  // The same icons with their name, next to a title (guide steps, settings tabs).
  function capsHead(keys) {
    const wrap = el("span", { className: "ai-uses" });
    for (const k of keys) wrap.append(el("span", { title: CAPS[k][1] }, icon(k), el("span", { textContent: CAPS[k][0] })));
    return wrap;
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
    for (const k of CAP_ORDER) if (c.caps[k]) caps.append(el("span", { className: "ai-info-cap" }, icon(k), el("span", { textContent: CAPS[k][0] })));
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
  function costOf(e) {
    if (!window.AiCatalog) return null;
    const p = AiCatalog.priceOf(e.provider, e.model);
    const paid = p && (p.in || p.out || p.min || p.hour) ? AiCatalog.priceText(p) + " " + t(UNIT[p.min != null ? "min" : p.hour != null ? "hour" : "tokens"]) : "";
    const more = (p && p.approx ? " " + t("Prix du modèle le plus récent de cette famille.") : "") + (p && p.from2027 ? " " + t("Prix doublé à partir du 1er janvier 2027.") : "");
    if (AiCatalog.isFree(e)) {
      const info = t(e.provider === "local" || e.provider === "ollama" ? "Gratuit : tourne sur ton ordinateur." : "Gratuit dans les limites de l'offre gratuite.")
        + (paid ? " " + t("Avec un compte payant :") + " " + paid + "." + more : "");
      return { price: "Gratuit", free: true, info };
    }
    return paid ? { price: AiCatalog.priceText(p), free: false, info: paid + "." + more } : null;
  }

  function untilText(ms) {
    const d = new Date(ms), now = new Date();
    const sameDay = d.toDateString() === now.toDateString();
    return d.toLocaleString(LOCALE, sameDay ? { hour: "numeric", minute: "2-digit" } : { weekday: "long", hour: "numeric", minute: "2-digit" });
  }

  // A quota is a limit of the provider (its key), not of one model: announced once on its card (#176).
  const QUOTA = new Set(["minute", "day", "limit", "credit"]);
  const isQuota = (s) => !!s && s.state === "paused" && QUOTA.has(s.reason) && s.until > Date.now();
  // An on/off switch drawn like the guide's (#625)
  function switchEl(on, label, disabled, onToggle) {
    const b = el("button", { type: "button", className: "ai-switch", role: "switch", "aria-checked": String(!!on), "aria-label": label, disabled: !!disabled });
    b.addEventListener("click", () => onToggle(!on));
    return b;
  }
  // A framed line with a title, a text and a switch on its side
  function switchRow(title, text, sw, ...more) {
    return el("div", { className: "ai-perm" }, el("div", { className: "ai-perm-body" }, el("strong", { textContent: title }), text ? el("p", { className: "muted small", textContent: text }) : null, ...more), el("div", { className: "ai-perm-act" }, sw));
  }

  // mount(root, { view, welcome, onChange }): view is "chat", "voice", "live", "models" (the three as tabs) or "providers".
  function mount(root, { view = "models", welcome = false, onChange } = {}) {
    let ai = null, tab = "chat", openMenu = "", adding = null, editingLimits = "", editingModel = "", dragging = false, advanced = false;
    let trMode = "chunks", meetingLang = "auto";
    let saving = Promise.resolve();
    const box = el("div", { className: "ai-flow" + (welcome ? " ai-welcome" : "") });
    const live = el("p", { className: "sr-only", "aria-live": "polite" });
    root.append(box, live);
    box.append(el("p", { className: "muted", textContent: "Chargement…" }));   // /api/ai can take seconds
    const msg = el("p", { className: "ai-msg" });
    const say = (text, kind) => { msg.className = "ai-msg " + (kind || "warn"); msg.textContent = text; };

    async function refresh() {
      const r = await api("GET", "/api/ai");
      if (r.error || !r.providers) { box.textContent = ""; box.append(el("p", { className: "warn", textContent: r.error || NO_SERVER })); return; }
      ai = normalize(r);
      if (!welcome && (view === "models" || view === "voice" || view === "live")) {
        const cur = await api("GET", "/api/meeting/current");
        if (!cur.error) { trMode = cur.liveMode ? "live" : "chunks"; meetingLang = cur.meetingLanguage || "auto"; }
      }
      render();
      report();
    }
    // a model whose key is missing is skipped, so it does not make the use work
    const readyOf = (use) => !!(ai && ai.chains[use] && ai.chains[use].some((e) => e.ready));
    function report() {
      if (onChange && ai) onChange({ ready: readyOf("chat"), chat: readyOf("chat"), transcription: readyOf("transcription"), live: readyOf("live"), hasLive: ai.has.live });
    }
    function changed() {
      report();
      if (typeof window.refreshSttEngine === "function") window.refreshSttEngine();
    }

    // Writes one list. Before #625 the conversation list belonged to each app and the meeting list to Réunion.
    async function putUse(use, list) {
      if (ai.current || (use !== "chat" && use !== "transcription")) return api("PUT", "/api/ai/chains", { [use]: bare(list) });
      if (use === "transcription") {
        const r = await api("PUT", "/api/apps/reunion/models", { transcriptionModels: bare(list) });
        return r.error ? r : api("GET", "/api/ai");
      }
      for (const id of APP_IDS) {
        const r = await api("PUT", "/api/apps/" + id + "/models", { models: bare(list) });
        if (r.error) return r;
      }
      return api("GET", "/api/ai");
    }
    // Saves are queued so a fast series of moves reaches the server in order.
    function saveChain(use, list) {
      ai.chains[use] = list;
      render();
      saving = saving.then(async () => {
        const r = await putUse(use, list);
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
    // "compte 2" once a provider has more than one account
    const multi = (id) => { const a = providerOf(id).accounts; return !!(a && a.length > 1); };
    function modelLabel(e) {
      if (e.provider === "local") return "Ce PC (whisper.cpp)";
      if (e.provider === "system") return t("Voix du système");   // the system's own voice (#625)
      const base = AiSetup.optionText(e);
      if (!multi(e.provider)) return base;
      const [head, ...rest] = base.split(" · ");
      return [head, t("compte") + " " + (e.account || 1), ...rest].join(" · ");
    }

    function render() {
      if (!ai) return;
      const focus = document.activeElement && box.contains(document.activeElement) ? document.activeElement.dataset.focus : "";
      hideInfo();
      box.textContent = "";
      if (view === "providers") box.append(renderProviders());
      else if (view === "models") box.append(renderModels());
      else box.append(renderPanel(view));
      if (focus) { const f = box.querySelector(`[data-focus="${CSS.escape(focus)}"]`); if (f) f.focus(); }
    }

    // ---------- Choix des modèles: three tabs ----------
    function renderModels() {
      const wrap = el("div");
      const go = el("button", { type: "button", className: "link-btn", textContent: "Fournisseurs d'IA" });
      go.addEventListener("click", () => { const b = document.querySelector('#set-nav [data-sec="fournisseurs"]'); if (b) b.click(); });
      wrap.append(el("p", { className: "muted" }, el("span", { textContent: "Les modèles que Jarvis utilise, dans l'ordre. Tes comptes et leurs clés sont dans" }), " ", go, "."));
      const tabs = Object.keys(TABS);
      const bar = el("div", { className: "ai-tabs", role: "tablist", "aria-label": "Choix des modèles" });
      for (const u of tabs) {
        const b = el("button", { type: "button", role: "tab", id: "ai-tab-" + u, className: "ai-tab" + (u === tab ? " on" : ""), "aria-selected": String(u === tab), "aria-controls": "ai-panel-" + u, tabIndex: u === tab ? 0 : -1, textContent: TABS[u], dataset: { focus: "tab-" + u } });
        b.addEventListener("click", () => { tab = u; openMenu = ""; adding = null; render(); });
        bar.append(b);
      }
      bar.addEventListener("keydown", (e) => {
        if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
        e.preventDefault();
        const rtl = document.documentElement.dir === "rtl";
        const step = (e.key === "ArrowRight") !== rtl ? 1 : tabs.length - 1;
        tab = tabs[(tabs.indexOf(tab) + step) % tabs.length];
        render();
        box.querySelector(`[data-focus="tab-${tab}"]`).focus();
      });
      const panel = renderPanel(tab);
      panel.setAttribute("role", "tabpanel");
      panel.id = "ai-panel-" + tab;
      panel.setAttribute("aria-labelledby", "ai-tab-" + tab);
      wrap.append(bar, panel);
      return wrap;
    }

    const LEADS = {
      chat: "Le modèle qui te répond et résume tes réunions.",
      voice: "Les modèles qui t'écoutent et ceux qui te parlent.",
      live: "Le modèle qui écrit pendant qu'on parle, sans attendre la fin : pour tes réunions et pour l'Assistant.",
    };
    // One use of the guide or one tab of the settings
    function renderPanel(which) {
      const panel = el("div", { className: "ai-panel-use" });
      // the guide draws its own title, with the same icons
      if (!welcome) panel.append(el("div", { className: "ai-head" }, el("p", { className: "muted", textContent: LEADS[which] }), capsHead(USE_CAPS[which])));
      if (which === "chat") {
        panel.append(renderUse("chat"), msg);
        if (!welcome) panel.append(renderPrompt("dialog"));
      } else if (which === "voice") {
        const sysOn = systemOn();
        panel.append(sub("Pour t'écouter", sysOn ? "tes réunions" : "dictée, Dialogue, Assistant et réunions"), renderUse("transcription"));
        if (!welcome) panel.append(renderMeetingLang());
        panel.append(sub("Pour te parler", "text-to-speech"), renderUse("tts"));
        if (!welcome) {
          const hear = el("button", { type: "button", className: "pill-btn", textContent: "Écouter la voix" });
          hear.addEventListener("click", () => { if (typeof window.speak === "function") window.speak("Salut ! C'est Jarvis. Je suis là si tu as besoin de moi.", true); });
          panel.append(el("div", { className: "row" }, hear));
        }
        panel.append(msg);
        const dict = renderDictation();
        if (dict) panel.append(dict);
        if (!welcome) panel.append(renderPrompt("dictation"));
      } else {
        if (ai.has.live) panel.append(renderUse("live"), msg);
        if (!welcome) panel.append(renderLiveFor());
      }
      return panel;
    }
    const sub = (title, what) => el("h4", { className: "ai-sub" }, el("span", { textContent: title }), " ", el("span", { className: "ai-sub-what" }, "· ", el("span", { textContent: what })));

    // ---------- one ordered list ----------
    // Whether a provider of the menu can serve this use ("all": the providers' page)
    function serves(id, use) {
      if (use === "all") return true;
      if (id === "whisper") return use === "transcription";
      const p = providerOf(id);
      if (p.usages && p.usages.length) return p.usages.includes(USAGE[use]);
      return use === "chat" ? true : use === "transcription" ? LISTENERS.includes(id) : false;
    }
    const installed = (id) => (id === "whisper" ? !!ai.local.installed : !!providerOf(id).added);
    // A provider already there stays offered when it can take another account (#625) or another address (#279, #284)
    const another = (id) => {
      if (id === "ollama" || id === "custom") return true;
      const p = providerOf(id);
      if (p.multiAccount !== null && p.multiAccount !== undefined) return p.multiAccount;
      return !!p.accounts && !(AiSetup.AIS[id] || {}).cli && id !== "whisper";
    };
    const whisperOffered = () => providerOf("local").installable !== false && !!AiSetup.WHISPER;
    const menuIds = (use) => [...Object.keys(AiSetup.AIS), ...(whisperOffered() ? ["whisper"] : [])]
      .filter((id) => serves(id, use) && (!installed(id) || another(id)));

    function renderUse(use) {
      const wrap = el("div", { className: "ai-use" });
      if (use === "tts" && !ai.has.tts) return wrap.append(renderSystemVoice()), wrap;
      const list = ai.chains[use] || [];
      const none = !ai.compatible[use].length;
      if (none) {
        wrap.append(el("p", { className: "ai-empty" }, el("b", { textContent: use === "live" ? "Aucun modèle disponible pour le live" : "Aucun modèle disponible" }),
          el("span", { textContent: use === "live" && addedIds().length ? "Tes fournisseurs actuels n'en proposent pas. Installe un fournisseur pour en choisir un." : "Installe un fournisseur pour en choisir un." })));
        if (adding && adding.use === use) wrap.append(renderAddForm());
        else wrap.append(renderMenu(use));
        return wrap;
      }
      const ol = el("ol", { className: "ai-rows" });
      list.forEach((e, i) => ol.append(renderRow(use, e, i)));
      if (list.length) wrap.append(ol);
      const left = ai.compatible[use].filter((c) => !c.paid && !list.some((e) => sameEntry(e, c)));
      const links = el("div", { className: "ai-links" });
      if (list.length && use !== "tts") links.append(el("p", { className: "ai-help", textContent: "Si le premier modèle est en panne ou a atteint sa limite, Jarvis passe tout seul au suivant." }));
      if (left.length) {
        const add = el("button", { type: "button", className: "link-btn", textContent: list.length ? "+ Ajouter un modèle supplémentaire" : "+ Choisir un modèle", dataset: { focus: "addmodel-" + use } });
        add.addEventListener("click", () => {
          // a new model goes before this PC, which stays the last resort
          const at = list.length && list[list.length - 1].provider === "local" ? list.length - 1 : list.length;
          const next = [...list.slice(0, at), left[0], ...list.slice(at)];
          saveChain(use, next).then(() => { const s = box.querySelectorAll(`.ai-rows select[data-use="${use}"]`); if (s[at]) s[at].focus(); });
        });
        links.append(add);
      }
      links.append(el("span", { className: "ai-saved ok-msg", dataset: { use } }));
      if (menuIds(use).length && !(adding && adding.use === use)) {
        const open = openMenu === use;
        const btn = el("button", { type: "button", className: "ai-btn-out", textContent: open ? "Fermer la liste" : "Installer un fournisseur supplémentaire", "aria-expanded": String(open), dataset: { focus: "install-" + use } });
        btn.addEventListener("click", () => { openMenu = open ? "" : use; render(); });
        links.append(btn);
      }
      wrap.append(links);
      if (adding && adding.use === use) wrap.append(renderAddForm());
      else if (openMenu === use) wrap.append(renderMenu(use));
      const paidBy = [...new Set(ai.compatible[use].filter((c) => c.paid).map((c) => c.provider))];
      if (paidBy.length && !welcome) wrap.append(renderPaidNote(paidBy));
      return wrap;
    }
    // Before the text-to-speech lists (#625), Jarvis speaks with the voices of the computer only
    function renderSystemVoice() {
      const ol = el("ol", { className: "ai-rows" });
      ol.append(el("li", { className: "ai-row" }, el("span", { className: "ai-rank", textContent: "1", "aria-hidden": "true" }), logo(OS === "macos" ? "apple" : "local"),
        el("span", { className: "ai-row-label" }, el("strong", { textContent: "Voix du système" })), capsList(USE_CAPS.tts), el("span", { className: "ai-state ok", textContent: "Disponible" })));
      return ol;
    }

    function stateOf(e, i, list) {
      const s = ai.states[keyOf(e)] || {};
      if (s.state === "key") return el("span", { className: "ai-state bad", textContent: "Clé refusée" });
      if (s.state === "missing") return el("span", { className: "ai-state bad", textContent: "Modèle introuvable" });
      if (s.state === "paid" || e.paid) return el("span", { className: "ai-state paid", textContent: "Payant", title: "Pas inclus dans l'offre gratuite de ta clé" });
      // quota pauses are explained on the provider's card
      if (isQuota(s)) return el("span", { className: "ai-state wait" }, el("span", { textContent: "En pause jusqu'à" }), " ", el("span", { textContent: untilText(s.until), dataset: { noi18n: "" } }));
      if (s.state === "paused" && s.until && s.until > Date.now()) return el("span", { className: "ai-state wait" }, el("span", { textContent: "En pause jusqu'à" }), " ", el("span", { textContent: untilText(s.until), dataset: { noi18n: "" } }));
      if (!e.ready) return el("span", { className: "ai-state bad", textContent: e.provider === "local" ? "Pas installé" : "Clé manquante" });
      if (e.provider === "local" && i === list.length - 1 && list.length > 1) return el("span", { className: "ai-state last", textContent: "Dernier recours" });
      return el("span", { className: "ai-state ok", textContent: "Disponible" });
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
        saveChain(use, next);
        const h = box.querySelector(`[data-focus="handle-${use}-${j}"]`);
        if (h) h.focus();
        live.textContent = `Rang ${j + 1} sur ${list.length}`;
      });
      handle.addEventListener("pointerdown", (ev) => startDrag(ev, use, li));

      // Only models this use can run; one no longer offered (its AI was removed) stays visible until changed.
      const sel = el("select", { className: "ai-model", "aria-label": "Modèle" + " " + (i + 1), dataset: { focus: `model-${use}-${i}`, use } });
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
        sel.append(o);
      });
      sel.addEventListener("change", () => {
        const next = list.slice();
        next[i] = offered[Number(sel.value)];
        saveChain(use, next);
      });
      const caps = use === "chat" ? capsList(capsOf(e.provider).filter((k) => USE_CAPS.chat.includes(k))) : capsList(USE_CAPS[use] || []);
      // the server keeps at least one model in each list, but live may be empty
      const only = list.length === 1 && use !== "live";
      const del = el("button", { type: "button", className: "ai-row-del", title: only ? "Garde au moins un modèle dans chaque liste." : "Retirer ce modèle de la liste", "aria-label": "Retirer ce modèle de la liste", textContent: "✕", disabled: only, dataset: { focus: `del-${use}-${i}` } });
      del.addEventListener("click", () => saveChain(use, list.filter((_, k) => k !== i)));
      li.append(handle, el("span", { className: "ai-rank", textContent: String(i + 1), "aria-hidden": "true" }), logo(e.provider === "system" ? (OS === "macos" ? "apple" : "local") : e.provider), sel, caps, stateOf(e, i, list), del);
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
        saveChain(use, order.map((n) => list[n]));
        const h = box.querySelector(`[data-focus="handle-${use}-${j}"]`);
        if (h) h.focus();
        live.textContent = `Rang ${j + 1} sur ${list.length}`;
      };
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", end);
      window.addEventListener("pointercancel", end);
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

    // ---------- the system's dictation (#625) ----------
    const sysInfo = () => {
      const s = ai.systemDictation || {};
      const os = s.os || OS;
      return { os, usable: os !== "linux" && s.available !== false && !s.languageMissing, languageMissing: !!s.languageMissing };
    };
    // Whether the dictation uses the system's tool; an older engine keeps the meeting list apart from the dictation
    const systemOn = () => (typeof ai.dictationSystem === "boolean" ? ai.dictationSystem && sysInfo().usable : true);
    function renderDictation() {
      if (typeof ai.dictationSystem !== "boolean") return null;
      const s = sysInfo(), on = systemOn();
      const title = s.os === "macos" ? "Dicter avec l'outil de macOS" : s.os === "linux" ? "Dicter avec l'outil de l'ordinateur" : "Dicter avec l'outil de Windows";
      const text = s.os === "linux" ? "Linux n'a pas d'outil de dictée intégré. La dictée, le Dialogue et l'Assistant utilisent les modèles « Pour t'écouter »."
        : s.languageMissing ? (s.os === "macos" ? "La reconnaissance vocale de macOS ne connaît pas cette langue." : "La reconnaissance vocale de Windows n'est pas installée pour cette langue.")
        : on ? (s.os === "macos" ? "La dictée, le Dialogue et l'Assistant utilisent la reconnaissance vocale de macOS : gratuite, sans internet, et le texte s'écrit pendant que tu parles. Si elle ne répond pas, Jarvis passe aux modèles « Pour t'écouter »."
          : "La dictée, le Dialogue et l'Assistant utilisent la reconnaissance vocale de Windows : gratuite, sans internet, et le texte s'écrit pendant que tu parles. Si elle ne répond pas, Jarvis passe aux modèles « Pour t'écouter ».")
        : "La dictée, le Dialogue et l'Assistant utilisent les modèles « Pour t'écouter », comme les réunions.";
      const more = [];
      if (s.languageMissing && s.os === "windows") more.push(el("p", { className: "ai-warnbox" }, el("span", { textContent: "Ajoute-la dans Paramètres Windows › Heure et langue › Langue et région, puis dans les options de la langue." }), " ",
        el("a", { href: "ms-settings:regionlanguage", textContent: "Ouvrir les paramètres" })));
      const sw = switchEl(on, title, !s.usable, async (v) => {
        const r = await api("PUT", "/api/ai/chains", { dictationSystem: v });
        if (r.error || !r.providers) return say(r.error || NO_SERVER);
        ai = normalize(r);
        render();
        changed();
      });
      return el("div", { className: "ai-sys" }, switchRow(title, text, sw, ...more));
    }

    // ---------- Live (#625) ----------
    function renderLiveFor() {
      const wrap = el("div");
      if (ai.liveFor) {
        const set = async (k, v) => {
          const next = { ...ai.liveFor, [k]: v };
          // the engine of #625 takes it with the lists; an older one in its settings
          const r = ai.current ? await api("PUT", "/api/ai/chains", { liveFor: next }) : await api("PUT", "/api/settings", { liveFor: next });
          if (r.error) say(r.error); else { ai.liveFor = next; render(); }
        };
        wrap.append(el("h4", { className: "ai-sub", textContent: "Utiliser le live pour" }),
          switchRow("Mes réunions", ai.liveFor.meetings ? "Le texte apparaît pendant que les gens parlent." : "Le texte arrive par morceaux, avec les modèles de Voix.", switchEl(ai.liveFor.meetings, "Live pour mes réunions", false, (v) => set("meetings", v))),
          switchRow("L'Assistant", ai.liveFor.assistant ? "Tes paroles s'écrivent pendant que tu parles à l'Assistant." : "Ta question est écrite quand tu as fini de parler, avec les modèles de Voix.", switchEl(ai.liveFor.assistant, "Live pour l'Assistant", false, (v) => set("assistant", v))));
        return wrap;
      }
      // before #625: the meeting's live text, only when Gemini heads the meeting list (#159)
      const head = ai.chains.transcription[0];
      const can = !!(head && head.provider === "gemini" && head.ready);
      const on = can && trMode === "live";
      const sw = switchEl(on, "Live pour mes réunions", !can, async (v) => {
        const r = await api("POST", "/api/meeting/transcription-mode", { mode: v ? "live" : "chunks" });
        if (r.error) return say(r.error);
        trMode = r.mode === "live" ? "live" : "chunks";
        render();
      });
      wrap.append(switchRow("Mes réunions", can ? "En direct : le texte apparaît pendant que les gens parlent (Gemini Live, inclus dans l'offre gratuite de ta clé). Les morceaux restent enregistrés et transcrits : ils remplacent ce texte au fil de la réunion. Si le direct coupe, Jarvis revient aux morceaux." : "Le live demande Gemini en tête de la liste « Pour t'écouter », dans l'onglet Voix.", sw), msg);
      return wrap;
    }

    // #412: the language spoken in meetings, apart from Jarvis's own (the summary stays in Jarvis's language)
    function renderMeetingLang() {
      const wrap = el("div", { className: "ai-field" });
      const select = el("select", { id: "ai-meeting-lang", dataset: { focus: "meeting-lang" } });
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
      wrap.append(el("label", { htmlFor: "ai-meeting-lang", textContent: "Langue parlée en réunion" }), select,
        el("p", { className: "muted small", textContent: "Automatique : la langue parlée est reconnue à chaque morceau, et celle qui domine la réunion sert pour les passages faibles ou bruités. Choisis une langue seulement si la détection se trompe. Le compte rendu reste dans la langue de Jarvis." }));
      return wrap;
    }

    // ---------- prompts (#158), next to their list ----------
    // The textareas keep their draft in `pr`, so a re-render (render() rebuilds the whole box) does not lose typing.
    let pr = null, prLoading = false;
    async function loadPrompts() {
      prLoading = true;
      pr = await loadPromptState(["dictation", "dialog"]);
      prLoading = false;
      render();
    }
    function renderPrompt(key) {
      const holder = el("div", { className: "ai-prompt" });
      if (!pr) { if (!prLoading) loadPrompts(); return holder; }
      if (pr.error) { holder.append(el("p", { className: "warn", textContent: pr.error })); return holder; }
      holder.append(promptBlock(PROMPTS.find((p) => p.key === key), pr, promptSaver(pr)));
      return holder;
    }

    // ---------- installing a provider ----------
    // The menu of providers, in three groups (#565): only those that serve this use.
    function renderMenu(use) {
      const menu = el("div", { className: "ai-menu inline", role: "group", "aria-label": "Installer un fournisseur supplémentaire" });
      const ids = menuIds(use);
      for (const g of AiSetup.MENU_GROUPS) {
        const items = ids.filter((id) => g.ids.includes(id));
        if (!items.length) continue;
        const group = el("div", { className: "ai-group" },
          el("p", { className: "ai-group-title", textContent: t(g.title) }),
          ...(g.note ? [el("p", { className: "ai-group-note", textContent: t(g.note) })] : []));
        for (const id of items) group.append(menuItem(id, use));
        menu.append(group);
      }
      return menu;
    }
    function menuItem(id, use) {
      const meta = id === "whisper" ? AiSetup.WHISPER : AiSetup.AIS[id];
      const again = installed(id);
      const badge = again && id !== "ollama" && id !== "custom" ? el("span", { className: "ai-badge ok", textContent: "+ un compte" })
        : meta.cli ? (providerOf(id).detected ? el("span", { className: "ai-badge ok", textContent: "Détecté" }) : el("span", { className: "ai-badge wait", textContent: "À installer" })) : null;
      const item = el("button", { type: "button", className: "ai-option", dataset: { focus: "opt-" + use + "-" + id } }, id === "whisper" ? logo("local") : logo(id),
        el("span", { className: "ai-option-text" }, el("strong", { textContent: meta.name }), meta.sub ? el("span", { className: "ai-option-sub", textContent: meta.sub }) : null, capsEl(id)),
        badge);
      withInfo(item, id);
      // an abonnement needs no form: one click connects the CLI already there (#565)
      item.addEventListener("click", () => (meta.cli ? addCli(id, use) : openAdd(id, { use, newAccount: again && !!providerOf(id).accounts && id !== "ollama" && id !== "custom" })));
      return item;
    }
    async function addCli(id, use) {
      say("Je branche " + AiSetup.AIS[id].short + "…", "muted");
      const r = await api("POST", "/api/ai/providers", { id });
      if (r.error || !r.providers) return say(r.error || NO_SERVER);
      ai = normalize(r);
      adding = null; openMenu = "";
      say("✓ C'est réglé.", "ok-msg");
      if (welcome) await fillGuide(id, use);
      render();
      changed();
    }
    // adding: { id, use, url, account, newAccount, edit }
    function openAdd(id, opts = {}) {
      adding = { id, use: opts.use || "all", url: opts.url || "", account: opts.account || 0, newAccount: !!opts.newAccount, edit: !!opts.edit };
      openMenu = "";
      say("", "muted");
      render();
      const f = box.querySelector(".ai-add select, .ai-add input");
      if (f) f.focus();
    }
    // Key (and address) of the AI picked in the menu, checked by the server before anything is saved.
    function renderAddForm() {
      if (adding.id === "whisper") return renderLocalForm();
      const id = adding.id, meta = AiSetup.metaOf(id), p = providerOf(id);
      const form = el("form", { className: "ai-add", autocomplete: "off" });
      const extra = adding.edit ? " · " + t("changer la clé") : adding.newAccount ? " · " + t("nouveau compte") : "";
      form.append(el("div", { className: "ai-add-head" }, logo(id), el("strong", { textContent: meta.name + extra }), capsEl(id)));
      if (meta.sub && id === "gemini") form.append(el("p", { className: "muted small", textContent: meta.sub }));
      const info = catalog(id);
      if (info && !adding.edit) form.append(el("p", { className: "muted small" }, el("b", { textContent: "Offre gratuite" }), " · ", el("span", { textContent: info.free })));
      if (id === "ollama") {
        // one entry for every local inferer (#279): the picker fills the address, which stays editable
        const start = AiSetup.localInfererOf(adding.url || OLLAMA_URL);
        const pick = el("select", { name: "inferer", "aria-label": "Logiciel d'IA locale" });
        for (const i of AiSetup.LOCAL_INFERERS) pick.append(el("option", { value: i.id, textContent: i.name, selected: i.id === start.id }));
        const urlInput = el("input", { type: "text", name: "url", value: adding.url || OLLAMA_URL, placeholder: "Adresse du serveur local, par exemple http://localhost:1234/v1", "aria-label": "Adresse de l'IA locale", spellcheck: false });
        const note = el("p", { className: "muted small" });
        const help = el("p", { className: "muted small" });
        const refreshHelp = (i) => {
          note.textContent = t(i.id === "ollama" ? "Jarvis cherche Ollama sur ce PC. Il n'a pas besoin de clé." : "Jarvis se connecte au serveur local de ce logiciel. Il n'a pas besoin de clé.");
          help.replaceChildren();
          if (i.hint) help.append(el("span", { textContent: i.hint }), " ");
          if (i.link) help.append(i.id === "ollama" ? el("span", { textContent: "Pas encore installé ? " }) : "", el("a", { href: i.link, target: "_blank", rel: "noopener", textContent: i.link.replace(/^https:\/\//, ""), dataset: { noi18n: "" } }));
        };
        pick.addEventListener("change", () => {
          const i = AiSetup.LOCAL_INFERERS.find((x) => x.id === pick.value);
          urlInput.value = i.url;
          refreshHelp(i);
          if (!i.url) urlInput.focus();
        });
        refreshHelp(start);
        form.append(el("div", { className: "row" }, pick), note, el("div", { className: "row" }, urlInput), help);
      } else {
        const url = p.keyHelp || KEY_URL[id];
        if (url) form.append(el("p", { className: "small" }, el("a", { href: url, target: "_blank", rel: "noopener", textContent: "Obtenir une clé" }), " ", el("span", { className: "muted", textContent: "Elle reste sur ton PC (fichier privé)." })));
        if (id === "custom" && !adding.edit) form.append(el("div", { className: "row" }, el("input", { type: "text", name: "url", value: adding.url, placeholder: "Adresse du service, par exemple https://…/v1" })));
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
      const a = adding, id = a.id, form = box.querySelector(".ai-add");
      if (!form) return;
      const key = form.key ? form.key.value.trim() : "";
      const baseUrl = form.url ? form.url.value.trim() : a.edit ? a.url : "";
      if (form.key && !key && id !== "custom") return say("Colle d'abord ta clé dans la case.");
      say(id === "ollama" ? "Je teste la connexion…" : "Je vérifie ta clé…", "muted");
      const body = { id };
      if (key) body.key = key;
      if (baseUrl && !(id === "ollama" && baseUrl === OLLAMA_URL)) body.baseUrl = baseUrl;
      if (a.newAccount) body.newAccount = true;
      if (a.account > 1) body.account = a.account;
      const r = await api("POST", "/api/ai/providers", body);
      if (r.error || !r.providers) return say(r.error || NO_SERVER);
      ai = normalize(r);
      adding = null;
      say(id === "ollama" ? (!baseUrl || /^https?:\/\/(127\.0\.0\.1|localhost|\[::1\])(:|\/|$)/i.test(baseUrl) ? "✓ Prêt. Tes conversations restent sur ton ordinateur." : "✓ Prêt. Tes conversations restent sur ton réseau.") : key ? "✓ Clé vérifiée et enregistrée." : "✓ C'est réglé.", "ok-msg");
      if (welcome) await fillGuide(id, a.use);
      render();
      changed();
    }
    // In the guide, a provider installed for a use gives it its models, and the models of a fresh install without a key
    // (skipped, so only confusing there) leave the lists it can serve. The server already adds the defaults (#134).
    async function fillGuide(id) {
      for (const u of ["chat", "transcription", "tts", "live"]) {
        if (!ai.chains[u] || (u === "tts" && !ai.has.tts) || (u === "live" && !ai.has.live)) continue;
        const mine = ai.compatible[u].filter((e) => e.provider === id);
        if (!mine.length) continue;
        let list = ai.chains[u].filter((e) => e.ready || e.provider === id);
        if (!list.some((e) => e.provider === id)) list.push(mine[0]);
        if (list.map(keyOf).join() === ai.chains[u].map(keyOf).join() || !list.length) continue;
        const r = await putUse(u, list);
        if (!r.error && r.providers) ai = normalize(r);
      }
    }

    // ---------- whisper.cpp on this PC ----------
    let localSt = null, machine = null, localTimer = 0, wantModel = "";
    const gb = (mb) => (mb >= 1000 ? (Math.round(mb / 100) / 10).toLocaleString(LOCALE) + " Go" : Math.round(mb) + " Mo");
    const pct = (p) => (typeof p === "number" ? p : p && typeof p === "object" ? (p.percent ?? (p.total ? (p.done / p.total) * 100 : 0)) : 0);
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
          // the server puts the new engine last in the audio lists
          const added = await api("POST", "/api/ai/providers", { id: "local" });
          if (adding && adding.id === "whisper") adding = null;
          if (!added.error && added.providers) { ai = normalize(added); render(); changed(); return; }
          await refresh();
        }
      };
      localTimer = setTimeout(tick, 1000);
    }
    // Settings > My computer, "switch to a lighter model": open the local engine form with that model selected.
    async function pickLocalModel(id) {
      wantModel = id || ""; adding = { id: "whisper", use: "all" }; openMenu = "";
      await refresh();
    }

    // ---------- Fournisseurs d'IA: one card per account (#625) ----------
    function renderProviders() {
      const wrap = el("div");
      wrap.append(el("p", { className: "muted", textContent: "Tes comptes d'IA et ce qu'ils consomment aujourd'hui. Les modèles se choisissent dans Choix des modèles." }));
      const list = el("div", { className: "ai-cards" });
      const sys = systemCard();
      if (sys) list.append(sys);
      for (const p of ai.providers.filter((x) => x.added && AiSetup.AIS[x.id])) {
        if (p.instances) for (const inst of p.instances) list.append(renderCard(p, inst, 0));
        else if (p.accounts && p.accounts.length > 1) for (const n of p.accounts) list.append(renderCard(p, null, n));
        else list.append(renderCard(p, null, 0));
      }
      if (ai.local.installed) {
        list.append(withInfo(el("div", { className: "ai-card" }, logo("local"),
          el("div", { className: "ai-card-text" }, el("span", { className: "ai-card-name" }, el("strong", { textContent: "Ce PC (whisper.cpp)" }), capsEl("local")),
            el("span", { className: "ai-card-state ok", textContent: "Reconnu sur ce PC" }), usesEl({ id: "local" }, null, 0))), "local"));
      }
      wrap.append(list);
      const links = el("div", { className: "ai-links" });
      if (ai.providers.some((p) => p.added && !["ollama", "chrome", "local", "windows", "apple", "system"].includes(p.id))) {
        const adv = el("button", { type: "button", className: "link-btn", textContent: advanced ? "Masquer les plafonds" : "Fixer des plafonds", "aria-expanded": String(advanced), dataset: { focus: "advanced" } });
        adv.addEventListener("click", () => { advanced = !advanced; render(); });
        links.append(adv);
      }
      if (!(adding && adding.use === "all") && menuIds("all").length) {
        const open = openMenu === "all";
        const btn = el("button", { type: "button", className: "ai-btn-out", textContent: open ? "Fermer la liste" : "Installer un fournisseur supplémentaire", "aria-expanded": String(open), dataset: { focus: "install-all" } });
        btn.addEventListener("click", () => { openMenu = open ? "" : "all"; render(); });
        links.append(btn);
      }
      wrap.append(links, msg);
      if (adding && adding.use === "all") wrap.append(renderAddForm());
      else if (openMenu === "all") wrap.append(renderMenu("all"));
      return wrap;
    }
    // The computer's own dictation and voices (#625)
    function systemCard() {
      const os = (ai.systemDictation && ai.systemDictation.os) || OS;
      if (os === "linux") return null;
      return el("div", { className: "ai-card" }, logo(os === "macos" ? "apple" : "local"),
        el("div", { className: "ai-card-text" }, el("span", { className: "ai-card-name" }, el("strong", { textContent: os === "macos" ? "macOS" : "Windows" }), capsList(["audio", "speech"])),
          el("span", { className: "ai-card-state ok", textContent: "Déjà sur ton ordinateur" }),
          el("span", { className: "ai-card-uses", textContent: "Reconnaissance vocale pour la dictée, et voix du système" })));
    }
    // "Sert à : Conversation, Voix": the uses whose list holds a model of this account
    function usesEl(p, inst, account) {
      const url = inst ? inst.baseUrl : "";
      const mine = (e) => e.provider === p.id && (!inst || (e.baseUrl || (p.id === "ollama" ? OLLAMA_URL : "")) === url) && (!account || (e.account || 1) === account);
      const names = [];
      for (const [u, n] of [["chat", "Conversation"], ["transcription", "Voix"], ["tts", "Voix"], ["dictation", "Voix"], ["live", "Live"]]) {
        if ((ai.chains[u] || []).some(mine) && !names.includes(n)) names.push(n);
      }
      if (!names.length) return el("span", { className: "ai-card-uses", textContent: "Dans aucune liste pour l'instant" });
      const s = el("span", { className: "ai-card-uses" }, el("span", { textContent: "Sert à :" }), " ");
      names.forEach((n, i) => { if (i) s.append(", "); s.append(el("span", { textContent: n })); });
      return s;
    }
    // States of the models of one provider, or of one of its addresses or accounts
    const mineOf = (p, inst, account) => ai.stateItems.filter((x) => x.provider === p.id && (!inst || (x.baseUrl || (p.id === "ollama" ? OLLAMA_URL : "")) === inst.baseUrl) && (!account || x.account === account));
    // The models of a card present in the user's chains or already counted today (#298)
    function modelsOf(p, inst) {
      const url = inst ? inst.baseUrl : "";
      const models = new Set(((inst || p).usage || []).map((u) => u.model));
      for (const u of USES) for (const e of ai.chains[u] || []) if (e.provider === p.id && (!inst || (e.baseUrl || (p.id === "ollama" ? OLLAMA_URL : "")) === url)) models.add(e.model);
      models.delete("");
      return [...models];
    }
    // Limits of one model: its own plafond, else the card's, else the default of ai-catalog.js
    function limitsFor(p, inst, model) {
      const holder = inst || p;
      const own = (holder.modelLimits && holder.modelLimits[model]) || holder.limits || null;
      const paid = (USES.flatMap((u) => ai.chains[u] || []).find((e) => e.provider === p.id && e.model === model) || {}).paid;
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
      const pc = Math.min(100, Math.round((top.used / top.max) * 100));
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
      return el("div", { className: "ai-usage" + (pc >= 100 ? " full" : pc >= 80 ? " warn" : ""), title: lines.join("\n"), role: "meter", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(pc), "aria-label": t(label) + " (" + model + ")" },
        ...(showName ? [el("span", { className: "ai-usage-model", textContent: model, dataset: { noi18n: "" } })] : []),
        el("div", { className: "ai-usage-track" }, el("span", { style: "width:" + pc + "%" })),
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
    function limitsEl(p, inst) {
      if (p.id === "ollama" || p.id === "local") return null;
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
    function renderCard(p, inst, account) {
      const meta = AiSetup.metaOf(p.id);
      const url = inst ? inst.baseUrl : p.baseUrl;
      const name = p.id === "custom" && url ? el("strong", { textContent: AiSetup.placeOf({ provider: "custom", baseUrl: url }).name, dataset: { noi18n: "" } })
        : p.id === "ollama" && url ? el("strong", {}, el("span", { textContent: meta.name }), " · ", el("span", { textContent: localName(url), dataset: { noi18n: "" } }))
        : account ? el("strong", {}, el("span", { textContent: meta.name }), " · ", el("span", { textContent: "compte" }), " " + account)
        : el("strong", { textContent: meta.name });
      // most severe state of this account's models (#262): a blocked key, then a quota or any other pause
      const mine = mineOf(p, inst, account).map((x) => x.state);
      const keyState = inst ? inst.keyState : p.keyState;
      const detected = inst ? inst.detected : p.detected;
      const keyBlocked = mine.some((s) => s.state === "key");
      const until = mine.reduce((m, s) => (s.state === "paused" && s.until > Date.now() ? Math.max(m, s.until) : m), 0);
      const paid = USES.some((u) => (ai.chains[u] || []).some((e) => e.provider === p.id && e.paid && (!account || (e.account || 1) === account)));
      const cli = (AiSetup.AIS[p.id] || {}).cli;
      const state = keyState === "refused" ? el("span", { className: "ai-card-state bad", textContent: "Clé refusée" })
        : keyBlocked ? el("span", { className: "ai-card-state bad", textContent: "Clé bloquée : Jarvis passe aux autres IA" })
        : until ? el("span", { className: "ai-card-state wait" }, el("span", { textContent: "En pause jusqu'à" }), " ", el("span", { textContent: untilText(until), dataset: { noi18n: "" } }))
        : cli && !detected ? el("span", { className: "ai-card-state bad", textContent: "introuvable sur cet ordinateur" })
        : detected || p.id === "ollama" ? el("span", { className: "ai-card-state ok", textContent: "Reconnu sur ce PC" })
        : paid ? el("span", { className: "ai-card-state ok", textContent: "Payant" })
        : el("span", { className: "ai-card-state ok", textContent: "Disponible" });
      const text = el("div", { className: "ai-card-text" }, el("span", { className: "ai-card-name" }, name, capsEl(p.id)), state);
      const c = p.credit;
      if (c && c.remaining != null) text.append(el("span", { className: "ai-card-state" }, el("span", { textContent: "Crédit restant :" }), " ", el("span", { textContent: "$" + Number(c.remaining).toLocaleString(LOCALE, { maximumFractionDigits: 2 }), dataset: { noi18n: "" } })));
      else if (c && c.freeRequestsLeft != null) text.append(el("span", { className: "ai-card-state" }, el("span", { textContent: "Requêtes gratuites restantes aujourd'hui :" }), " ", el("span", { textContent: String(c.freeRequestsLeft), dataset: { noi18n: "" } })));
      // the usage is counted per provider: a card of one account among several would show the others' too
      const usageBar = account ? null : usageEl(p, inst);
      if (usageBar) text.append(usageBar);
      text.append(usesEl(p, inst, account));
      const limitBox = advanced || hasLimits(inst || p) ? (account > 1 ? null : limitsEl(p, inst)) : null;
      if (limitBox) text.append(limitBox);
      const actions = el("div", { className: "ai-card-act" });
      const tag = p.id + (inst ? "-" + inst.baseUrl : "") + (account ? "-" + account : "");
      if (!cli && p.id !== "ollama") {
        const change = el("button", { type: "button", className: "link-btn", textContent: "Changer la clé", dataset: { focus: "change-" + tag } });
        change.addEventListener("click", () => openAdd(p.id, { use: "all", url: inst ? inst.baseUrl : "", account, edit: true }));
        actions.append(change);
      }
      const remove = el("button", { type: "button", className: "link-btn", textContent: "Retirer", dataset: { focus: "remove-" + tag } });
      remove.addEventListener("click", async () => {
        if (remove.dataset.armed !== "1") { remove.dataset.armed = "1"; remove.textContent = t("Confirmer"); return; }
        remove.disabled = true;
        const q = inst ? "?baseUrl=" + encodeURIComponent(inst.baseUrl) : account ? "?account=" + account : "";
        const r = await api("DELETE", "/api/ai/providers/" + encodeURIComponent(p.id) + q);
        if (r.error || !r.providers) return say(r.error || NO_SERVER);
        ai = normalize(r);
        say("", "muted");
        render();
        changed();
      });
      actions.append(remove);
      text.append(actions);
      return withInfo(el("div", { className: "ai-card" }, logo(p.id), text), p.id);
    }

    refresh();
    return { refresh, stop: () => clearTimeout(localTimer), pickLocalModel, setView: (v) => { view = v; openMenu = ""; adding = null; render(); } };
  }

  // An app's settings, opened from its home card (#625): its prompt only, the models follow the general lists.
  async function mountAppPrompts(root, appId) {
    root.replaceChildren();
    const promptKey = APP_PROMPT[appId] || "";
    const go = el("button", { type: "button", className: "link-btn", textContent: "Choix des modèles" });
    go.addEventListener("click", () => { const m = document.getElementById("app-settings"); if (m) m.hidden = true; if (window.openSetup) window.openSetup("", "ia"); });
    root.append(el("p", { className: "muted small" }, el("span", { textContent: "Cette app suit les modèles choisis dans Réglages >" }), " ", go, "."));
    const holder = el("section", { className: "app-model-list" }, el("h3", { textContent: "Consigne" }));
    if (appId === "reunion") {
      // the meeting summary follows the templates (Settings > Modèles de synthèse), one per kind of meeting
      const open = el("button", { type: "button", className: "pill-btn", textContent: "Ouvrir les modèles de synthèse" });
      open.addEventListener("click", () => { const m = document.getElementById("app-settings"); if (m) m.hidden = true; if (window.openSetup) window.openSetup("", "syntheses"); });
      holder.append(el("p", { className: "muted", textContent: "Les notes améliorées suivent tes modèles de synthèse." }), el("details", { className: "more" }, el("summary", { textContent: "En savoir plus" }), el("p", { className: "muted small", textContent: "Les notes améliorées d'une réunion suivent ses modèles de synthèse (un par type de réunion : coaching, premier appel…). Les questions posées sur une réunion utilisent la consigne de Jarvis du Dialogue. La correction de la transcription, en fin de réunion, suit la consigne ci-dessous et aussi celle de l'app Dictée (hésitations et tics de langage retirés) ; la transcription brute reste disponible." })), open);
      root.append(holder);
      // #363: the transcript clean-up, its editable instruction and its on/off switch
      const state = await loadPromptState(["meeting"], appId);
      if (state.error) { root.append(el("p", { className: "warn", textContent: state.error })); return; }
      root.append(el("section", { className: "app-model-list" }, promptBlock(PROMPTS.find((p) => p.key === "meeting"), state, promptSaver(state))));
      return;
    }
    if (!promptKey) return;
    const state = await loadPromptState([promptKey], appId);
    if (APP_NOTE[appId]) holder.append(el("p", { className: "muted small", textContent: APP_NOTE[appId] }));
    if (state.error) holder.append(el("p", { className: "warn", textContent: state.error }));
    else holder.append(promptBlock(PROMPTS.find((p) => p.key === promptKey), state, promptSaver(state)));
    root.append(holder);
  }

  window.ChainUi = { mount, mountAppPrompts, normalize, capsHead, USE_CAPS };
})();
