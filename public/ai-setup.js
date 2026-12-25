// What the page knows about each AI (name, logo, menu text) and the "Où vont tes données" recap,
// shared by Settings > AI and the first-launch guide (chain-ui.js), and by the meeting notes' privacy badge (notes.js).
// Texts are written in French like the rest of the page: i18n.js translates them.
(function () {
  // Order of the "Ajouter une IA" menu: the abonnement CLIs first (#565, no key), then Gemini, the free default.
  const AIS = {
    "claude-sub": { name: "Claude (abonnement)", short: "Claude", logo: "claude", sub: "Pro, Max ou Team · via Claude Code", zone: "anthropic", who: "Anthropic", cli: true, cliName: "Claude Code" },
    "openai-sub": { name: "ChatGPT (abonnement)", short: "ChatGPT", logo: "openai", sub: "Plus, Pro ou Business · via Codex CLI", zone: "openai", who: "OpenAI", cli: true, cliName: "Codex" },
    gemini: { name: "Google (Gemini)", short: "Gemini", logo: "gemini", sub: "IA gratuite, utilisée par défaut, attention à la confidentialité !", zone: "google", who: "Google" },
    openai: { name: "OpenAI", short: "OpenAI", logo: "openai", zone: "openai", who: "OpenAI" },
    anthropic: { name: "Anthropic (Claude)", short: "Claude", logo: "claude", zone: "anthropic", who: "Anthropic" },
    mistral: { name: "Mistral AI (Mistral)", short: "Mistral", logo: "mistral", sub: "IA française", zone: "europe", who: "Mistral AI" },
    groq: { name: "Groq", short: "Groq", logo: "groq", sub: "IA gratuite et très rapide", zone: "groq", who: "Groq" },
    openrouter: { name: "OpenRouter", short: "OpenRouter", logo: "openrouter", sub: "Comparez et utilisez différents modèles", zone: "openrouter", who: "OpenRouter" },
    ollama: { name: "IA locale", short: "Ollama", logo: "ollama", sub: "Ollama, LM Studio, llama.cpp, Jan… sur votre ordinateur", zone: "local" },
    custom: { name: "Autre service compatible OpenAI", short: "", logo: "other", sub: "Connectez votre fournisseur via son API (Scaleway, Infomaniak, etc.)", zone: "other" },
  };
  // The three groups of the "Ajouter une IA" menu (#565).
  const MENU_GROUPS = [
    { title: "Tu as un abonnement ?", note: "Nemos passe par le CLI déjà connecté sur ton ordinateur, sans clé API.", ids: ["claude-sub", "openai-sub"] },
    { title: "Tu as une clé API ?", ids: ["gemini", "openai", "anthropic", "mistral", "groq", "openrouter"] },
    { title: "Sur ton ordinateur et tes services", ids: ["ollama", "whisper", "custom"] },
  ];
  // Not in the menu: Chrome's speech recognition (dictation) and whisper.cpp run by Nemos on this PC.
  const BUILTIN = {
    chrome: { name: "Chrome", short: "Chrome", logo: "chrome", zone: "google", who: "Google" },
    local: { name: "Ce PC", short: "Ce PC", logo: "pc", zone: "local" },
    windows: { name: "Windows", short: "Windows", logo: "pc", zone: "local" },
    apple: { name: "Apple", short: "Apple", logo: "pc", zone: "apple", who: "Apple" },   // like Windows: the computer, no brand mark
  };
  // Menu-only entry (#145): installs whisper.cpp on this PC; once installed it shows as BUILTIN.local.
  const WHISPER = { name: "Whisper (installer en local)", logo: "pc", sub: "Transcrire la voix sur cet ordinateur sans internet" };
  // Local inference servers behind the single "IA locale" entry (#279); same list as LOCAL_INFERERS in providers.js.
  // "ollama" is the provider id they are all saved under; an entry with an address is told apart by its port.
  const LOCAL_INFERERS = [
    { id: "ollama", name: "Ollama", url: "http://127.0.0.1:11434/v1", port: 11434, link: "https://ollama.com/download", hint: "" },
    { id: "lmstudio", name: "LM Studio", url: "http://localhost:1234/v1", port: 1234, link: "https://lmstudio.ai", hint: "Dans LM Studio, charge un modèle puis démarre le serveur local (onglet Développeur). Pour les longues réunions, augmente sa taille de contexte (Context Length) au chargement." },
    { id: "llamacpp", name: "llama.cpp", url: "http://localhost:8080/v1", port: 8080, link: "https://github.com/ggml-org/llama.cpp", hint: "Lance « llama-server -m ton-modele.gguf -c 32768 » : il écoute sur le port 8080, et -c est la taille de contexte (la place pour les longues réunions)." },
    { id: "jan", name: "Jan", url: "http://localhost:1337/v1", port: 1337, link: "https://jan.ai", hint: "Dans Jan, active le serveur d'API local (Réglages > Serveur local). Pour les longues réunions, augmente la taille de contexte (Context Size) du modèle." },
    { id: "strata", name: "Strata", url: "", port: 0, link: "", hint: "Indique l'adresse du serveur compatible OpenAI de Strata." },
    { id: "other", name: "Autre (URL compatible OpenAI)", url: "", port: 0, link: "", hint: "Entre l'adresse d'un serveur compatible OpenAI de ton PC ou de ton réseau (souvent terminée par /v1)." },
  ];
  function localInfererOf(url) {
    if (!url) return LOCAL_INFERERS[0];
    let port = 0;
    try { port = Number(new URL(url).port); } catch (_) {}
    return LOCAL_INFERERS.find((i) => port && i.port === port) || LOCAL_INFERERS[LOCAL_INFERERS.length - 1];
  }
  const metaOf = (id) => AIS[id] || BUILTIN[id] || { name: id, short: id, logo: "other", zone: "other" };
  const logoUrl = (id) => "/logos/" + metaOf(id).logo + ".svg";

  const ZONES = {
    local: "Sur ton ordinateur",
    france: "En France (Scaleway)",
    europe: "En Europe (Mistral)",
    google: "Chez Google",
    apple: "Chez Apple",
    openai: "Chez OpenAI (États-Unis)",
    anthropic: "Chez Anthropic (États-Unis)",
    openrouter: "Chez OpenRouter (États-Unis)",
    groq: "Chez Groq (États-Unis)",
    other: "Sur un autre service :",
    none: "Pas encore réglé",
  };
  const BADGES = {
    local: "Traitée en local", france: "Traitée en France", europe: "Traitée en Europe", google: "Traitée chez Google",
    openai: "Traitée chez OpenAI", anthropic: "Traitée chez Anthropic", openrouter: "Traitée chez OpenRouter", groq: "Traitée chez Groq", other: "Traitée hors de ton ordinateur",
  };
  // Where the recap says a service is, after its name.
  const REGION = { google: "(Google)", openai: "(États-Unis)", anthropic: "(États-Unis)", openrouter: "(États-Unis)", groq: "(États-Unis)", europe: "(Europe)", france: "(France)" };
  const RANK = { local: 0, france: 1, europe: 2 };

  function zoneOfHost(host) {
    host = String(host || "").toLowerCase();
    if (!host || host === "localhost" || /^127\./.test(host) || host === "[::1]" || /^(10|192\.168)\./.test(host)) return "local";
    if (/(^|\.)scaleway\.(ai|com)$|(^|\.)scw\.cloud$/.test(host)) return "france";
    if (/(^|\.)mistral\.ai$/.test(host)) return "europe";
    if (/(^|\.)googleapis\.com$/.test(host)) return "google";
    if (/(^|\.)openai\.com$/.test(host)) return "openai";
    if (/(^|\.)anthropic\.com$/.test(host)) return "anthropic";
    if (/(^|\.)openrouter\.ai$/.test(host)) return "openrouter";
    if (/(^|\.)groq\.com$/.test(host)) return "groq";
    return "other";
  }
  const hostOf = (url) => { try { return new URL(url).hostname; } catch (_) { return ""; } };

  // Where one entry of a list sends its data: Ollama and custom services depend on their address.
  function placeOf(entry) {
    const m = metaOf(entry.provider);
    if (entry.provider === "custom" || (entry.provider === "ollama" && entry.baseUrl)) {
      const host = hostOf(entry.baseUrl);
      const zone = zoneOfHost(host);
      return { zone, who: zone === "local" ? "" : host || "?", name: host || m.name };
    }
    return { zone: m.zone, who: m.who || "", name: m.short };
  }

  // Free offers whose terms allow training on what is sent: Gemini's free tier, OpenRouter's ":free" models.
  const mayTrain = (e) => e.provider === "gemini" || (e.provider === "openrouter" && /:free$/.test(e.model || ""));

  // One line per use, computed from the three ordered lists (fallbacks included).
  function recap(chains) {
    const out = {};
    for (const use of ["dictation", "transcription", "chat"]) {
      // a model without its key (or an engine not installed) is skipped, so nothing goes there
      const list = ((chains && chains[use]) || []).filter((e) => e.ready !== false);
      const steps = [], whos = [];
      for (const e of list) {
        const p = placeOf(e);
        const step = p.zone === "local" ? { local: true } : { name: p.name, region: REGION[p.zone] || "" };
        if (!steps.some((s) => (s.local && step.local) || (!s.local && s.name === step.name))) steps.push(step);
        if (p.who && !whos.includes(p.who)) whos.push(p.who);
      }
      out[use] = { steps, empty: !list.length, local: !!list.length && !whos.length, sentTo: whos, mayTrain: list.some(mayTrain) };
    }
    return out;
  }

  const USES = [
    ["dictation", "Dictée"],
    ["transcription", "Transcription de réunion"],
    ["chat", "Conversation et synthèses"],
  ];
  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  const noI18n = (e) => { e.dataset.noi18n = ""; return e; };

  // Fills `box` with the recap; called again whenever the lists change.
  function renderRecap(box, chains) {
    const r = recap(chains);
    box.textContent = "";
    box.className = "ai-summary";
    box.append(el("h4", "", "Où vont tes données"));
    if (USES.every(([u]) => r[u].local)) box.append(el("p", "ai-allhome", "✓ Rien ne sort de ton ordinateur."));
    const ul = el("ul", "ai-recap");
    for (const [use, label] of USES) {
      const x = r[use];
      const li = el("li");
      const path = el("span", "ai-recap-path");
      if (x.empty) path.append(el("span", "muted", ZONES.none));
      x.steps.forEach((s, i) => {
        if (i) path.append(el("span", "ai-recap-sep", ", puis "));
        if (s.local) path.append(el("span", "", i ? "ce PC" : "Ce PC"));
        else {
          path.append(noI18n(el("span", "ai-recap-name", s.name)));
          if (s.region) path.append(" ", el("span", "", s.region));
        }
      });
      const badges = el("span", "ai-recap-badges");
      if (x.local) badges.append(el("span", "ai-tag z-local", "Reste sur ce PC"));
      else if (x.sentTo.length) {
        const b = el("span", "ai-tag z-" + (x.sentTo.length === 1 && x.sentTo[0] === "Google" ? "google" : "other"));
        b.append(el("span", "", "Envoyé à"), " ", noI18n(el("span", "", x.sentTo.join(", "))));
        badges.append(b);
      }
      if (x.mayTrain) badges.append(el("span", "ai-tag z-train", "Offre gratuite : peut servir à entraîner l'IA"));
      li.append(el("span", "ai-use-name", label), path, badges);
      ul.append(li);
    }
    box.append(ul);
  }

  // Notes written before the engine choice existed were all transcribed by Gemini.
  // `engines` holds every engine that really transcribed a chunk, fallbacks included, so the badge shows the worst place.
  const ENGINE_ZONE = { local: "local", gemini: "google", ollama: "local", groq: "groq", openai: "openai", "openai-sub": "openai", mistral: "europe", openrouter: "openrouter", anthropic: "anthropic", "claude-sub": "anthropic" };
  function noteBadge(note) {
    const engines = note.engines && note.engines.length ? note.engines : note.chunks ? ["gemini"] : [];
    if (!engines.length) return null;
    const zones = [];
    for (const e of engines) {
      if (e === "local") zones.push("local");
      else if (e === "gemini") zones.push("google");
      else if (!(note.engineHosts || []).length) zones.push(ENGINE_ZONE[e] || "other");
      else for (const h of note.engineHosts) zones.push(zoneOfHost(h));
    }
    const worst = zones.sort((a, b) => (RANK[b] ?? 9) - (RANK[a] ?? 9))[0];
    return { zone: worst, label: BADGES[worst] || BADGES.other };
  }

  // What a model is for someone who does not know its technical name (#554): always shown with that name after it
  function friendly(e) {
    if (e.provider === "gemini") return /lite/.test(e.model) ? "Gemini léger" : /flash/.test(e.model) ? "Gemini rapide" : /pro/.test(e.model) ? "Gemini avancé" : "Gemini";
    if (e.provider === "local") return "Sur ce PC";
    if (e.provider === "chrome") return "Chrome";
    const p = placeOf(e);
    return p.zone === "local" ? "Sur ce PC" : p.name || metaOf(e.provider).short;
  }
  // The text of a model in a list: "Gemini rapide · gemini-flash-latest"
  const optionText = (e) => (e.label && !e.baseUrl && e.provider === "custom" ? e.label : (window.tr ? window.tr(friendly(e)) : friendly(e)) + (e.model ? " · " + e.model : ""));

  window.AiSetup = { friendly, optionText, LOCAL_INFERERS, localInfererOf, AIS, MENU_GROUPS, WHISPER, metaOf, logoUrl, placeOf, recap, renderRecap, noteBadge, zoneOfHost };
})();
