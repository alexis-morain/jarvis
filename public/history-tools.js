// The history beyond the list: conversations of ChatGPT and Claude.ai brought in, one conversation saved as a
// Markdown file, and a new conversation taken up from any of its messages.
(() => {
  const T = (s) => (window.tr || ((x) => x))(s);

  // One conversation as Markdown. The answers are Markdown already, the questions are kept as typed.
  function markdown(s, when) {
    const NE = window.NoteExport;
    const out = ["# " + NE.mdText(s.title || T("Sans titre"))];
    for (const m of s.messages || []) {
      const user = m.role === "user";
      const about = [m.at ? when(m.at) : "", user ? "" : m.via || ""].filter(Boolean).map(NE.mdText).join(" · ");
      out.push(`**${user ? T("Moi") : "Nemos"}**${about ? " (" + about + ")" : ""}`, String(user ? m.text : window.Cites.unspoken(m.text, m.cites)).trim());
    }
    return out.join("\n\n") + "\n";
  }

  // What a new conversation starts with: up to `last` included. The files stay with the conversation they belong to.
  function upTo(messages, last) {
    const i = messages.indexOf(last);
    return i < 0 ? [] : messages.slice(0, i + 1).map(({ docs, ...m }) => m);
  }

  // Several files are sent one after the other: their counts add up. -> { counts, whole, error }
  const LINES = [
    ["added", "Conversations ajoutées"], ["updated", "Conversations mises à jour"], ["unchanged", "Déjà importées"],
    ["kept", "Continuées dans Nemos, laissées telles quelles"], ["empty", "Sans texte, ignorées"],
    ["cut", "Messages raccourcis, trop longs"], ["failed", "Conversations non enregistrées"],
  ];
  function add(total, r) {
    if (r.error) { total.errors.push(r.error); return total; }
    for (const [k] of LINES) total.counts[k] = (total.counts[k] || 0) + (r[k] || 0);
    if (r.whole === false) total.whole = false;
    return total;
  }

  window.HistoryTools = { markdown, upTo, add };
  const btn = document.getElementById("history-import");
  if (!btn) return;

  // The button under an answer; `messages()` is read on click.
  window.HistoryTools.fromHere = (m, messages) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "link-btn msg-skill-btn";
    b.dataset.noi18n = "";
    b.textContent = T("Repartir d'ici");
    b.title = T("Ouvre une nouvelle conversation qui reprend celle-ci jusqu'à cette réponse");
    b.addEventListener("click", () => window.DialogView.branch(upTo(messages(), m), m));
    return b;
  };

  document.getElementById("detail-export").addEventListener("click", () => {
    const s = window.DialogView.viewing();
    if (!s) return;
    const when = (iso) => new Date(iso).toLocaleString(document.documentElement.lang || "fr", { dateStyle: "medium", timeStyle: "short" });
    const url = URL.createObjectURL(new Blob([markdown(s, when)], { type: "text/markdown;charset=utf-8" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = window.NoteExport.fileName(s, "md");
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  });

  const input = document.getElementById("history-import-file"), state = document.getElementById("history-import-state");
  const line = (text, n) => {
    const p = document.createElement("p");
    p.textContent = T(text) + (n === undefined ? "" : (document.documentElement.lang || "fr").startsWith("fr") ? " : " + n : ": " + n);
    return p;
  };
  btn.addEventListener("click", () => input.click());
  input.addEventListener("change", async () => {
    const files = [...input.files];
    input.value = "";
    if (!files.length || btn.disabled) return;
    btn.disabled = true;
    state.replaceChildren(line("Import en cours…"));
    const total = { counts: {}, whole: true, errors: [] };
    for (const f of files) {
      let r;
      try {
        const res = await fetch("/api/sessions-import", { method: "POST", headers: { "X-Nemos": "1", "Content-Type": "application/octet-stream" }, body: f, signal: AbortSignal.timeout(30 * 60 * 1000) });
        r = await res.json().catch(() => ({}));
        if (!res.ok && !r.error) r = { error: "L'import a échoué." };
      } catch (_) { r = { error: "Impossible de joindre le moteur de Nemos." }; }
      add(total, r);
    }
    btn.disabled = false;
    const lines = LINES.filter(([k]) => total.counts[k]).map(([k, text]) => line(text, total.counts[k]));
    if (!total.whole) lines.push(line("Le fichier s'arrête avant la fin : une partie n'a pas été lue."));
    for (const e of new Set(total.errors)) lines.push(line(e));
    state.replaceChildren(...lines);
    window.DialogView.reload();
    if (window.LeftPanel) window.LeftPanel.refresh();
  });
})();
