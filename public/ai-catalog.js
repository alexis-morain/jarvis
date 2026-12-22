// Static catalog of the AI providers (#204): what their models can do, their free tier and their prices.
// Shown on hover in Settings > AI and the first-launch guide (chain-ui.js); never fetched, so it may age: the date is shown.
// Texts are written in French like the rest of the page: i18n.js translates them.
// Capabilities follow Nod (github.com/n8n-io/nod, src/shared/models.ts): `images`, `audio` and thinking (`efforts`),
// shown as three icons; prices are in US dollars per million tokens (input / output), or per minute or hour of audio.
//
// Checked on 2026-12-08 on the services' own pages:
// - Gemini: https://aistudio.google.com/docs/pricing (prices, "Free of charge" / "Not available"),
//   https://aistudio.google.com/docs/rate-limits (free limits are "viewed in Google AI Studio"). The page does not say which model
//   gemini-flash-latest / gemini-flash-lite-latest point to: their price is the newest Flash / Flash-Lite one, marked approximate.
// - Groq: https://console.groq.com/docs/rate-limits ("Free Plan Limits" table), https://console.groq.com/docs/models (prices),
//   https://console.groq.com/docs/model/qwen/qwen3.8-27b (images, reasoning).
// - OpenAI: https://developers.openai.com/api/docs/pricing (no free tier listed for text or transcription).
// - Anthropic: https://platform.claude.com/docs/en/about-claude/pricing ("The Claude API has no free tier", $5 minimum).
// - Mistral: https://docs.mistral.ai/inference/pricing (prices), https://docs.mistral.ai/deployment/ai-studio/tier
//   (free mode: "no API usage", requests fail with 402), https://docs.mistral.ai/models (vision, reasoning, Voxtral).
// - OpenRouter: https://openrouter.ai/docs/api/reference/limits (":free" models: 20 per minute, 50 per day, 1,000 with 10 credits bought).
//
// Default limits (#294), checked on 2026-12-09 (free tier, or the base paid tier when the service has no free tier); see LIMITS below.
// A number that no page gives stays unknown (no bar) rather than guessed:
// - Gemini: https://aistudio.google.com/docs/rate-limits gives numbers only for a few Live / preview models, none for the text models
//   Jarvis uses (they are "viewed in Google AI Studio", per model and per account): unknown.
// - Groq: https://console.groq.com/docs/rate-limits, "Free Plan Limits", read again on 2026-12-14 (#365: much lower than in March 2026),
//   per model and shared by every key of the organisation: whisper-large-v3 / -turbo 10 requests/min, 100/day, 1,800 s of audio per
//   hour, 7,200 s per day; gpt-oss-120b / gpt-oss-20b / qwen3.8-27b 10 requests/min, 100/day, 8,000 tokens/min, 200,000/day.
//   When Groq's own headers say what is left (x-ratelimit-remaining-requests), the bar shows that instead (usage-counter.js).
// - OpenRouter: see above (:free models only; the other models depend on the credit and the upstream service: unknown).
// - OpenAI: https://developers.openai.com/api/docs/guides/rate-limits, first paid tier ("Build"): gpt-6 / gpt-5.6 families
//   (Astra, Sol, Terra) 5,000 requests/min and 1,000,000 tokens/min, Luna 5,000 and 2,000,000; no daily figure; older models not listed: unknown.
// - Anthropic: https://platform.claude.com/docs/en/api/rate-limits, "Start" tier (the first one): requests/min only, 4,000 for the
//   5.5 and Fable models, 1,000 for the others. Input and output tokens per minute are limited apart (ITPM / OTPM, cache reads not
//   counted), which Jarvis's single token counter cannot tell: not used.
// - Mistral: https://docs.mistral.ai/deployment/ai-studio/tier names tokens/min and requests/second but gives no number
//   ("Admin Panel > API > Rate limits"): unknown.
// - Scaleway (an "Autre service" address): scaleway.com/en/docs/generative-apis/reference-content/rate-limits answers 403 to our
//   fetch and the copies found disagree (300 or 600 requests/min, 200K to 1M tokens/min depending on the model and on identity checks): unknown.
// - Cerebras (not a provider of Jarvis, also an "Autre service"): https://inference-docs.cerebras.ai/support/rate-limits, free trial credits:
//   gpt-oss-120b 5 requests/min, 1M tokens/day; qwen-3.8-27b 300 requests/min; not stored here as the address is the user's.
// - Ollama, whisper.cpp, Chrome: on this computer, no limit.
(function () {
  const UPDATED = "2026-12-08";

  // caps: text = writes and answers; audio = Jarvis can use it to listen (dictation, meetings); images = reads screenshots;
  // reasoning = thinks before answering; speech = speaks aloud (text-to-speech, #625).
  const PROVIDERS = {
    gemini: {
      caps: { text: true, audio: true, images: true, reasoning: true, speech: true },
      freeTier: true,
      free: "Offre gratuite pour la plupart des modèles Flash, avec des limites par minute et par jour propres à chaque modèle (visibles dans Google AI Studio), remises à zéro à minuit, heure du Pacifique. Google peut se servir de ce que tu envoies pour améliorer ses produits.",
      cost: "Au-delà, ou avec un compte payant : de 0,10 $ à 4 $ par million de jetons envoyés selon le modèle. Les modèles Pro et Gemini 4 Carbon, Neon et Argon sont réservés aux comptes payants.",
    },
    groq: {
      caps: { text: true, audio: true, images: true, reasoning: true, speech: false },
      freeTier: true,
      free: "Offre gratuite : par modèle, 10 requêtes par minute et 100 par jour (8 000 jetons par minute, 200 000 par jour). Whisper : 10 requêtes par minute, 100 par jour, 30 min d'audio par heure et 2 h par jour, soit environ 12 min de réunion par jour et par modèle.",
      cost: "Avec un compte payant : de 0,17 $ à 0,80 $ par million de jetons envoyés, Whisper de 0,04 $ à 0,11 $ par heure d'audio.",
    },
    openai: {
      caps: { text: true, audio: true, images: true, reasoning: true, speech: false },
      free: "Pas d'offre gratuite : il faut ajouter du crédit à ton compte.",
      cost: "De 0,05 $ à 10 $ par million de jetons envoyés selon le modèle ; transcription de 0,003 $ à 0,006 $ par minute.",
    },
    anthropic: {
      caps: { text: true, audio: false, images: true, reasoning: true, speech: false },
      free: "Pas d'offre gratuite : crédit à acheter (5 $ minimum), ou crédits mensuels inclus dans les abonnements Claude Max, Ultra et Team.",
      cost: "De 0,10 $ (Haiku 5.5) à 10 $ par million de jetons envoyés, et de 0,50 $ à 50 $ par million de jetons écrits.",
    },
    mistral: {
      caps: { text: true, audio: true, images: true, reasoning: true, speech: true },
      free: "Pas d'usage gratuit de l'API : le mode gratuit permet de créer une clé, mais ses requêtes sont refusées tant que le paiement à l'usage ou un abonnement n'est pas activé.",
      cost: "De 0,10 $ à 2 $ par million de jetons envoyés ; transcription Voxtral de 0,0035 $ à 0,008 $ par minute.",
    },
    openrouter: {
      caps: { text: true, audio: false, images: true, reasoning: true, speech: false },
      capsNote: "Selon le modèle choisi.",
      freeTier: true,
      free: "Les modèles « :free » sont gratuits : 20 requêtes par minute et 50 par jour, 1 000 par jour après un achat d'au moins 10 $ de crédit. Ce que tu leur envoies peut servir à entraîner l'IA.",
      cost: "Les autres modèles sont facturés au prix de chaque fournisseur, affiché sur openrouter.ai/models.",
    },
    ollama: {
      caps: { text: true, audio: false, images: true, reasoning: true, speech: false },
      capsNote: "Selon le modèle téléchargé.",
      freeTier: true,
      free: "Gratuit : l'IA tourne sur ton ordinateur, sans autre limite que sa puissance.",
      cost: "Aucun coût d'utilisation.",
    },
    // The abonnement CLIs (#565): Jarvis asks the CLI connected to the user's plan; no API billing,
    // the quotas are the subscription's own (rolling windows, not per request). capsNote: the CLI reads
    // what is given to it, images and PDFs included; it does not transcribe audio.
    "claude-sub": {
      caps: { text: true, audio: false, images: true, reasoning: true, speech: false },
      capsNote: "Via Claude Code, avec ton abonnement Claude.",
      freeTier: true,
      free: "Inclus dans ton abonnement Claude (Pro, Max ou Team) : pas de clé API, pas de facturation à la requête. Les plafonds d'utilisation de l'abonnement s'appliquent.",
      cost: "Aucun coût d'utilisation : l'abonnement sert au CLI et à Jarvis.",
    },
    "openai-sub": {
      caps: { text: true, audio: false, images: true, reasoning: true, speech: false },
      capsNote: "Via Codex CLI, avec ton abonnement ChatGPT.",
      freeTier: true,
      free: "Inclus dans ton abonnement ChatGPT (Plus, Pro ou Business) : pas de clé API, pas de facturation à la requête. Les plafonds d'utilisation de l'abonnement s'appliquent.",
      cost: "Aucun coût d'utilisation : l'abonnement sert au CLI et à Jarvis.",
    },
    // whisper.cpp run by Jarvis on this PC ("Whisper (installer en local)" in the menu)
    local: {
      caps: { text: false, audio: true, images: false, reasoning: false, speech: false },
      freeTier: true,
      free: "Gratuit : la transcription tourne sur ton ordinateur, sans internet.",
      cost: "Aucun coût d'utilisation.",
    },
    custom: {
      caps: { text: true, audio: false, images: false, reasoning: false, speech: true },
      capsNote: "Selon le service choisi.",
      free: "Dépend du service choisi.",
      cost: "Voir les tarifs du service.",
    },
  };

  // Model prices, first match wins: [pattern, price]. in/out: $ per million tokens; min/hour: $ per minute/hour of audio.
  // approx: an alias whose target the page does not name. from2027: Gemini's announced price from 2027-01-01.
  const D = "(-\\d{4}-?\\d{2}-?\\d{2}|-latest)?$"; // optional date or -latest suffix
  const m = (id) => new RegExp("^" + id.replace(/[.*+?^${}()|[\]\\\/]/g, "\\$&") + D);
  const MODELS = {
    gemini: [
      [/^gemini-flash-lite-latest$/, { in: 0.3, out: 2.5, approx: true }],
      [/^gemini-flash-latest$/, { in: 0.75, out: 3.75, approx: true }],
      [/^gemini-3\.[68]-flash$/, { in: 0.75, out: 3.75, from2027: true }],
      [m("gemini-3.5-flash-lite"), { in: 0.3, out: 2.5 }],
      [m("gemini-3.5-transcribe"), { min: 0.003 }],
      [m("gemini-3.1-flash-lite"), { in: 0.25, out: 1.5 }],
      [m("gemini-3-flash-preview"), { in: 0.5, out: 3 }],
      [/^gemini-3\.1-pro-preview/, { in: 2, out: 12 }],
      [m("gemini-2.5-flash-lite"), { in: 0.1, out: 0.4 }],
      [m("gemini-4-hydrogen"), { in: 1.5, out: 7.5 }],
      [m("gemini-4-neon"), { in: 3, out: 15 }],
      [/^gemini-4-(carbon|argon)/, { in: 4, out: 20 }],
    ],
    groq: [
      [m("openai/gpt-oss-120b"), { in: 0.33, out: 0.71 }],
      [m("openai/gpt-oss-20b"), { in: 0.17, out: 0.36 }],
      [m("qwen/qwen3.8-27b"), { in: 0.8, out: 4 }],
      [m("whisper-large-v3-turbo"), { hour: 0.04 }],
      [m("whisper-large-v3"), { hour: 0.111 }],
    ],
    openai: [
      [m("gpt-6.2-astra"), { in: 8, out: 40 }], [m("gpt-6.2-sol"), { in: 2, out: 10 }],
      [m("gpt-6.1-sol"), { in: 2, out: 10 }], [m("gpt-6.1-terra"), { in: 1, out: 5 }],
      [m("gpt-6-astra"), { in: 10, out: 50 }], [m("gpt-6-sol"), { in: 2, out: 10 }], [m("gpt-6-luna"), { in: 0.1, out: 0.5 }],
      [m("gpt-5.6-sol"), { in: 5, out: 30 }], [m("gpt-5.6-terra"), { in: 2, out: 12 }], [m("gpt-5.6-luna"), { in: 0.2, out: 1.2 }],
      [m("gpt-5.5"), { in: 5, out: 30 }],
      [m("gpt-5.4-mini"), { in: 0.75, out: 4.5 }], [m("gpt-5.4-nano"), { in: 0.2, out: 1.25 }], [m("gpt-5.4"), { in: 2.5, out: 15 }],
      [m("gpt-5-mini"), { in: 0.25, out: 2 }], [m("gpt-5-nano"), { in: 0.05, out: 0.4 }],
      [m("gpt-transcribe"), { min: 0.0045 }], [m("gpt-4o-mini-transcribe"), { min: 0.003 }],
      [/^gpt-4o-transcribe/, { min: 0.006 }], [m("whisper-1"), { min: 0.006 }],
    ],
    anthropic: [
      [m("claude-fable-5-2"), { in: 8, out: 40 }], [m("claude-fable-5-1"), { in: 10, out: 50 }], [m("claude-fable-5"), { in: 10, out: 50 }],
      [m("claude-opus-5-5"), { in: 4, out: 20 }], [m("claude-opus-5"), { in: 5, out: 25 }], [/^claude-opus-4-[5-8]/, { in: 5, out: 25 }],
      [m("claude-sonnet-5-5"), { in: 2, out: 10 }], [m("claude-sonnet-5"), { in: 2, out: 10 }], [m("claude-sonnet-4-6"), { in: 3, out: 15 }],
      [m("claude-haiku-5-5"), { in: 0.1, out: 0.5 }], [m("claude-haiku-4-5"), { in: 1, out: 5 }],
    ],
    mistral: [
      [/^mistral-large-(4|latest)/, { in: 0.7, out: 2.1 }],
      [/^mistral-small-(4|latest)/, { in: 0.15, out: 0.6 }],
      [/^magistral-small/, { in: 0.5, out: 1.5 }], [/^magistral-medium/, { in: 2, out: 5 }],
      [/^ministral-3-14b/, { in: 0.2, out: 0.2 }], [/^ministral-3-8b/, { in: 0.15, out: 0.15 }], [/^ministral-3-3b/, { in: 0.1, out: 0.1 }],
      [/^voxtral-mini-transcribe-realtime/, { min: 0.008 }],
      [/^voxtral-mini-(transcribe-3|latest)/, { min: 0.0035 }],
      [/^voxtral-small/, { min: 0.004 }],
    ],
    openrouter: [[/:free$/, { in: 0, out: 0 }]],
  };

  const has = (o, k) => !!o && Object.prototype.hasOwnProperty.call(o, k);
  const info = (id) => (has(PROVIDERS, id) ? PROVIDERS[id] : null);

  function priceOf(provider, model) {
    const list = has(MODELS, provider) ? MODELS[provider] : [];
    for (const [re, p] of list) if (re.test(String(model || ""))) return p;
    return null;
  }

  // "Gratuit" in a model row: inside a free tier (not marked paid), a ":free" model, or on this PC.
  function isFree(entry) {
    const p = entry.provider;
    if (p === "chrome" || p === "local" || p === "ollama") return true;
    if (p === "openrouter") return /:free$/.test(entry.model || "");
    return !!(info(p) && info(p).freeTier) && !entry.paid;
  }

  const money = (n) => Number(n).toLocaleString(typeof LOCALE === "string" ? LOCALE : "fr-FR", {
    style: "currency", currency: "USD", currencyDisplay: "narrowSymbol", minimumFractionDigits: Number.isInteger(n) ? 0 : 2, maximumFractionDigits: 4,
  });
  // Short, language-free price: "0,33 $ / 0,71 $", "0,04 $ / h", "0,006 $ / min"; "≈" when approximate.
  function priceText(p) {
    if (!p || (p.min == null && p.hour == null && !p.in && !p.out)) return "";
    const s = p.min != null ? money(p.min) + " / min" : p.hour != null ? money(p.hour) + " / h" : money(p.in) + " / " + money(p.out);
    return (p.approx ? "≈ " : "") + s;
  }

  // Default limits (#294) as numbers, per model, first match wins: [pattern, limits, freeOnly]. requestsDay / tokensDay / requestsMinute /
  // tokensMinute, and for transcription audioSecondsHour / audioSecondsDay (#365); sources and dates above. freeOnly: a free-tier figure, dropped once the model is marked paid (the account's plan differs).
  const LIMITS = {
    groq: [
      [/whisper/, { requestsDay: 100, requestsMinute: 10, audioSecondsHour: 1800, audioSecondsDay: 7200 }, true],
      [/^openai\/gpt-oss-safeguard-20b/, { requestsDay: 100, tokensDay: 200000, requestsMinute: 3, tokensMinute: 2000 }, true],
      [/^(openai\/gpt-oss-(120b|20b)|qwen\/qwen3\.8-27b)/, { requestsDay: 100, tokensDay: 200000, requestsMinute: 10, tokensMinute: 8000 }, true],
    ],
    openrouter: [[/:free$/, { requestsDay: 50, requestsMinute: 20 }, true]],
    openai: [
      [/^gpt-(6(\.\d)?|5\.6)-luna/, { requestsMinute: 5000, tokensMinute: 2000000 }],
      [/^gpt-(6(\.\d)?|5\.6)-(astra|sol|terra)/, { requestsMinute: 5000, tokensMinute: 1000000 }],
    ],
    anthropic: [
      [/^claude-(fable|(opus|sonnet|haiku)-5-5)/, { requestsMinute: 4000 }],
      [/^claude-/, { requestsMinute: 1000 }],
    ],
  };

  const LIMIT_KEYS = ["requestsDay", "tokensDay", "requestsMinute", "tokensMinute", "audioSecondsHour", "audioSecondsDay"];
  // The limits of one model: the user's own plafond (`override`, from the card, any of the four numbers) replaces the default;
  // none for what runs on this computer. Returns { ...numbers, source: "user" | "free" | "paid" } or null.
  function limitsOf(entry, override) {
    const p = entry.provider;
    if (p === "chrome" || p === "local" || p === "ollama") return null;
    if (override && LIMIT_KEYS.some((k) => override[k] > 0)) {
      const o = {};
      for (const k of LIMIT_KEYS) if (override[k] > 0) o[k] = override[k];
      return { ...o, source: "user" };
    }
    const m = String(entry.model || "");
    for (const [re, lim, freeOnly] of has(LIMITS, p) ? LIMITS[p] : []) {
      if (!re.test(m)) continue;
      if (freeOnly && (entry.paid || !isFree(entry))) return null;
      return { ...lim, source: freeOnly ? "free" : "paid" };
    }
    return null;
  }

  window.AiCatalog = { UPDATED, info, priceOf, priceText, isFree, limitsOf, money, LIMIT_KEYS };
})();
