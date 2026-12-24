// What a spoken sentence alone means, for the Dialogue (app.js) and the small sphere (voice.js).
(() => {
  // Hands-free: saying only "stop" (or an equivalent, whole utterance) closes the listening without sending anything.
  // Exact match on purpose: "stop the container" must go through as a normal request.
  const STOP_PHRASES = {
    fr: ["stop", "stoppe", "arrete", "arrete toi", "c est tout", "ca suffit", "ca suffit merci"],
    en: ["stop", "stop listening", "that s all", "that is all", "enough", "that will be all"],
    es: ["para", "basta", "detente", "eso es todo", "ya esta"],
    de: ["stopp", "stop", "halt", "das ist alles", "das war s", "das wars", "genug", "es reicht"],
    it: ["stop", "basta", "fermati", "e tutto", "ferma", "puo bastare"],
    pt: ["pare", "para", "chega", "e tudo", "isso e tudo", "ja chega"],
    ru: ["стоп", "хватит", "это все", "достаточно", "все"],
    zh: ["停", "停止", "够了", "就这样", "就这些", "好了"],
    ja: ["ストップ", "止まって", "以上", "もういい", "終わり", "やめて"],
    hi: ["रुको", "बस", "स्टॉप", "बंद करो", "बस इतना ही"],
    bn: ["থামো", "থামুন", "স্টপ", "যথেষ্ট", "এটুকুই"],
    ar: ["توقف", "قف", "كفى", "ستوب", "هذا كل شيء"],
  };
  // Unicode-aware: lower case, no Latin accents, no punctuation.
  function stopNorm(t) {
    return String(t || "").toLowerCase().replace(/ё/g, "е").normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^\p{L}\p{N}\p{M}]+/gu, " ").trim();
  }
  function isStopPhrase(text) {
    const n = stopNorm(text);
    return !!n && (n === "stop" || (STOP_PHRASES[LANG] || []).some((p) => stopNorm(p) === n));
  }

  // "oui", said to a card waiting for its confirmation
  function isYes(text) {
    const n = stopNorm(text);
    return /^(oui|ok|okay|confirme|je confirme|vas y|go|d accord|valide|envoie|c est bon)( (oui|vas y|merci|nemos?|confirme))*$/.test(n);
  }

  window.VoiceWords = { isStop: isStopPhrase, isYes };
})();
