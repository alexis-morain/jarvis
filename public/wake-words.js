// Wake words (#247, #313): in hands-free, Nemos and the user's agents answer to their name.
// "Nemos" itself keeps its own matching in app.js (WAKE_RE): this file only adds the other names.
// Pure functions, shared by the page (window.WakeWords) and the node test (test/wake-words.js).
(function (root) {
  // Unicode-aware: lower case, no accents, no punctuation (a name may be "Zoé", "Jean-Luc" or "Нора").
  function norm(t) {
    return String(t || "").toLowerCase().replace(/ё/g, "е").normalize("NFD").replace(/[̀-ͯ]/g, "")
      .replace(/[^\p{L}\p{N}\p{M}]+/gu, " ").trim();
  }
  const letters = (t) => norm(t).replace(/ /g, "").length;
  // Said before a name: "dis Nemos", "hey Léa", "ok Léa".
  // (also the "hey" / "ok" of the other languages the tips name; Arabic once its hamza is gone)
  const GREET = new Set(["dis", "di", "hey", "he", "hei", "ok", "okay", "oke", "salut", "bonjour", "coucou", "hello", "hi", "eh", "hallo", "ehi", "ciao",
    "эи", "эй", "ок", "хей", "هاي", "اوكي", "हे", "ओके", "হে", "ওকে"].map(norm));
  // Everyday words a name may collide with: heard all the time, so only "dis <name>, …" or the name alone calls them.
  const COMMON = new Set(("notes note focus agent agents oui non merci stop bonjour salut alors voila aide test rappel rappels message messages "
    + "musique minuteur journal agenda mail email courriel idee idees liste tache taches projet bureau maison travail demain hier "
    + "dialogue reunion reunions assistant music timer list task tasks home work help today tomorrow yes no hello meeting meetings")
    .split(" "));
  // Nemos's own names stay with app.js's WAKE_RE. "Jarvis", its name up to 1.63, still calls it.
  const JARVIS = /^(nemos+e?|nemo|nemoz|nimos|jarvis+e?|jarvi|djarvis|jarvisse|jarviss|jar vis|jervis|charvis)$/;

  // "" when the name can be called; "short" (under 3 letters: never called) or "common" (called only after "dis", "ok"…).
  function nameIssue(name) {
    const n = norm(name);
    if (letters(n) < 3) return "short";
    if (COMMON.has(n) || GREET.has(n)) return "common";
    return "";
  }

  // data: GET /api/agents ({ builtin, agents }). The Dialogue is listed only once renamed (its new name acts as "Nemos").
  function build(data) {
    const out = [];
    const add = (id, kind, name, extra) => {
      const issue = nameIssue(name), tokens = norm(name).split(" ").filter(Boolean);
      if (issue === "short" || !tokens.length || JARVIS.test(tokens.join(" "))) return;
      out.push({ id, kind, name, tokens, common: issue === "common", ...extra });
    };
    for (const b of (data && data.builtin) || []) add(b.id, "builtin", b.name);
    for (const a of (data && data.agents) || []) {
      if (a.enabled === false) continue;
      add(a.id, "agent", a.name, { manual: (a.triggers || []).some((t) => t.type === "manual") });
    }
    // longest first: "Léa Pro" wins over "Léa"
    return out.sort((x, y) => y.tokens.length - x.tokens.length);
  }

  // A heard word matches a name word: exact, or with one more final h, e or s ("Jarvish", "Clarah") for 4 letters and more.
  const same = (heard, want) => heard === want || (want.length >= 4 && heard.length === want.length + 1 && heard.startsWith(want) && /[hes]$/.test(heard));

  // The name must open the sentence (after "dis", "hey"…), so a name said in passing never calls anyone.
  // Returns { id, kind, name, manual, rest } with rest the request in the user's own words, or null.
  function match(text, list) {
    const words = String(text || "").trim().split(/\s+/).filter(Boolean);
    const toks = [];
    words.forEach((w, i) => { for (const t of norm(w).split(" ")) if (t) toks.push({ t, w: i }); });
    let p = 0;
    while (p < toks.length && p < 2 && GREET.has(toks[p].t)) p++;
    const greeted = p > 0;
    for (const e of list || []) {
      if (!e.tokens.every((t, k) => toks[p + k] && same(toks[p + k].t, t))) continue;
      const last = toks[p + e.tokens.length - 1];
      const rest = words.slice(last.w + 1).join(" ").replace(/^[\s,.;:!?…\-–—]+/, "").trim();
      if (e.common && !greeted && rest) continue;
      return { id: e.id, kind: e.kind, name: e.name, manual: !!e.manual, rest };
    }
    return null;
  }

  // Focus: "25 minutes", "une heure sur le rapport", "1 h 30 pour les mails" → { minutes, task }.
  function splitFocus(rest) {
    let s = String(rest || "").trim(), minutes = 0;
    const take = (re, fn) => { const m = s.match(re); if (m && !minutes) { minutes = fn(m); s = (s.slice(0, m.index) + " " + s.slice(m.index + m[0].length)).trim(); } };
    take(/\b(?:une |1 )?demi[- ]heure\b|\bhalf an hour\b/i, () => 30);
    take(/\b(\d+)\s*(?:h|heures?|hours?)\s*(?:et\s*)?(\d+)?\s*(?:min(?:utes?)?|mn)?\b/i, (m) => Number(m[1]) * 60 + Number(m[2] || 0));
    take(/\b(?:une|un|an|one|a)\s+(?:heure|hour)\b/i, () => 60);
    take(/\b(\d+)\s*(?:min(?:utes?)?|mn)\b/i, (m) => Number(m[1]));
    s = s.replace(/\s+/g, " ").replace(/^[\s,.;:!?…-]*(?:(?:de|d'|pendant|pour|sur|focus|mode|on|for|about)\s+)*/i, "").replace(/[\s,.;:!?…-]+$/, "").trim();
    return { minutes: minutes > 0 && minutes <= 600 ? minutes : 0, task: s };
  }

  // Shown under a name field while it is typed (identity.js, agents-ui.js); translated by the page.
  const ISSUE_TEXT = {
    short: "Moins de 3 lettres : il ne pourra pas être appelé par son nom en mains libres.",
    common: "Mot courant : en mains libres, il ne répond que si son nom est précédé de « dis » ou « ok », pour éviter les faux déclenchements.",
  };
  const issueText = (name) => ISSUE_TEXT[nameIssue(name)] || "";

  const api = { norm, nameIssue, issueText, build, match, splitFocus, COMMON, GREET };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  else root.WakeWords = api;
})(typeof window !== "undefined" ? window : globalThis);
