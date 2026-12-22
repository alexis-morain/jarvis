// Dictionary panel (header button): words Nemos must always recognise, and text snippets
// (a spoken trigger replaced by saved text after a dictation, never in meetings).
// The data lives on the server (dictionnaire.json); the words are used there, the snippets here (window.applySnippets, called by app.js).
(function () {
  const split = (s) => String(s || "").normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().match(/[\p{L}\p{N}]+/gu) || [];

  // Replaces each trigger (case, accents and punctuation ignored, whole words only) by its text; the longest trigger wins.
  // The text around is kept as is, so a full stop after the trigger stays. Inserted text is never scanned again.
  function applySnippets(text, snippets) {
    const src = String(text || "");
    const list = (snippets || []).map((s) => ({ words: split(s.trigger), text: String(s.text || "") }))
      .filter((s) => s.words.length && s.text).sort((a, b) => b.words.length - a.words.length);
    if (!list.length || !src) return src;
    const toks = [];
    for (const m of src.matchAll(/[\p{L}\p{N}\p{M}]+/gu)) toks.push({ start: m.index, end: m.index + m[0].length, w: split(m[0]).join("") });
    let out = "", last = 0;
    for (let i = 0; i < toks.length;) {
      const hit = list.find((s) => i + s.words.length <= toks.length && s.words.every((w, k) => toks[i + k].w === w));
      if (!hit) { i++; continue; }
      const end = toks[i + hit.words.length - 1].end;
      out += src.slice(last, toks[i].start) + hit.text;
      last = end;
      i += hit.words.length;
    }
    return out + src.slice(last);
  }

  if (typeof module !== "undefined" && module.exports) module.exports = { applySnippets };
  if (typeof document === "undefined") return;

  const $ = (id) => document.getElementById(id);
  let data = { words: [], snippets: [] };

  window.applySnippets = (text) => applySnippets(text, data.snippets);

  async function load() {
    try {
      const r = await fetch("/api/dictionary");
      if (r.ok) data = await r.json();
    } catch (_) { /* the server is not reachable yet: no snippet */ }
  }

  function addRow(s = { trigger: "", text: "" }) {
    const row = document.createElement("div");
    row.className = "dict-snippet";
    const trigger = document.createElement("input");
    trigger.type = "text"; trigger.className = "dict-trigger"; trigger.maxLength = 60; trigger.value = s.trigger;
    trigger.placeholder = "Mot déclencheur (ex. : mon lien)";
    trigger.setAttribute("aria-label", "Mot déclencheur");
    const text = document.createElement("textarea");
    text.className = "dict-text"; text.rows = 2; text.maxLength = 5000; text.value = s.text;
    text.placeholder = "Texte à écrire à la place (URL, intro, signature, prompt…)";
    text.setAttribute("aria-label", "Texte à écrire");
    const del = document.createElement("button");
    del.type = "button"; del.className = "btn-ghost small"; del.textContent = "Supprimer";
    del.addEventListener("click", () => row.remove());
    row.append(trigger, text, del);
    $("dict-snippets").appendChild(row);
    return trigger;
  }

  function fill() {
    $("dict-words").value = data.words.join("\n");
    $("dict-snippets").textContent = "";
    for (const s of data.snippets) addRow(s);
    $("dict-msg").textContent = "";
  }

  function open() {
    $("dictionary").hidden = false;
    fill();
    $("dict-words").focus();
  }
  const close = () => { $("dictionary").hidden = true; };

  async function save() {
    const words = $("dict-words").value.split(/[\n,;]+/);
    const snippets = [...document.querySelectorAll("#dict-snippets .dict-snippet")]
      .map((row) => ({ trigger: row.querySelector(".dict-trigger").value, text: row.querySelector(".dict-text").value }));
    $("dict-msg").textContent = "Enregistrement…";
    try {
      const r = await fetch("/api/dictionary", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ words, snippets }) });
      if (!r.ok) throw new Error();
      data = await r.json();
      fill();
      $("dict-msg").textContent = "✓ Dictionnaire enregistré.";
    } catch (_) {
      $("dict-msg").textContent = "Je n'ai pas pu enregistrer le dictionnaire. Réessaie.";
    }
  }

  $("dict-btn").addEventListener("click", open);
  $("dict-x").addEventListener("click", close);
  $("dict-close").addEventListener("click", close);
  $("dict-save").addEventListener("click", save);
  $("dict-add").addEventListener("click", () => addRow().focus());
  $("dictionary").addEventListener("click", (e) => { if (e.target === $("dictionary")) close(); });
  $("dictionary").addEventListener("keydown", (e) => { if (e.key === "Escape") close(); });
  load();
})();
