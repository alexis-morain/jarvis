// One question and its answer, for the Dialogue (app.js) and the Assistant (assistant-ui.js): the steps shown while Nemos
// works, then folded above the answer (#520); "Ce qui a été envoyé" under it (#522); a thread that does not move while the
// user reads higher up (#521).
(() => {
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const linkBtn = (text, on) => { const b = el("button", "link-btn msg-act", T(text)); b.type = "button"; b.dataset.noi18n = ""; b.addEventListener("click", () => on(b)); return b; };

  // ---- the thread follows the new messages only when it was at its end ----
  const NEAR = 90;
  const atEnd = (box) => box.scrollHeight - box.scrollTop - box.clientHeight < NEAR;
  // NEAR is for new messages. Whether the thread is really at its end, and what it measured then, is kept apart:
  // it tells a thread to hold at its end from a reader a few lines above it, or reading what was unfolded below.
  const note = (box, end) => { const f = box._follow; f.end = end; f.sh = box.scrollHeight; f.cw = box.clientWidth; };
  // box: the thread, after something was added to it. force: the user's own message.
  function follow(box, force = false) {
    if (!box._follow) {
      box._follow = { on: true, pill: null };
      // content added below never fires "scroll": the last event says where the user really is
      // (the "scroll" of a move made here says nothing of the reader, and may arrive once the page has changed under it)
      box.addEventListener("scroll", () => {
        const f = box._follow;
        if (box.scrollTop === f.at) return;
        f.at = -1; f.on = atEnd(box); note(box, box.scrollHeight - box.scrollTop - box.clientHeight < 2);
        if (f.on) drop(box);
      }, { passive: true });
      // the thread gets its size after it was filled (drawn while another view was shown, or before the page made room for it)
      if (window.ResizeObserver) new window.ResizeObserver(() => resized(box)).observe(box);
    }
    const f = box._follow;
    if (force || f.on) { f.on = true; drop(box); toEnd(box); return; }
    if (!f.pill) {
      f.pill = el("button", "pill-btn new-msg", T("↓ Nouveau message"));
      f.pill.type = "button"; f.pill.dataset.noi18n = "";
      f.pill.addEventListener("click", () => follow(box, true));
    }
    box.append(f.pill);   // sticky at the bottom of the thread, so always its last child
  }
  function drop(box) { const f = box._follow; if (f && f.pill) { f.pill.remove(); f.pill = null; } }
  // The page changed what is shown without a new message (the actions under the last question):
  // a thread that was at its end stays there, and nothing is announced.
  function keep(box) { const f = box._follow; if (f && f.end) toEnd(box); }
  // The thread changed size (it appears, the question being typed grows, the window is resized): same rule.
  // Same width and another content height: no one here changed it, the reader unfolded something and is reading it.
  function resized(box) {
    const f = box._follow;
    if (!f.end) return;
    if (box.clientWidth === f.cw && box.scrollHeight !== f.sh) { f.end = false; return; }
    toEnd(box);
  }
  function toEnd(box) { box.scrollTop = box.scrollHeight; box._follow.at = box.scrollTop; note(box, true); }

  // ---- the steps of the question being answered ----
  // onStep(text) is called as each one starts. -> { id, model, close() }: id goes with the question, model names the AI asked.
  function listen(onStep) {
    const id = Math.random().toString(36).slice(2, 12) + Math.random().toString(36).slice(2, 8);
    const turn = { id, model: "", close() { if (es) es.close(); } };
    let es = null;
    try {
      es = new EventSource("/api/turn/" + id);
      es.onmessage = (e) => {
        let m; try { m = JSON.parse(e.data); } catch (_) { return; }
        if (m.model) turn.model = m.model;
        if (m.step) onStep(m.step);
      };
    } catch (_) {}
    return turn;
  }
  const noAnswer = (turn) => (turn.model ? `${turn.model} ne répond pas pour le moment. Réessaie dans un instant.` : "Nemos n'a pas reçu de réponse de l'IA. Réessaie dans un instant.");

  // What was read, run or handed over, folded above the answer.
  function stepsBox(reply) {
    const lines = [];
    if (reply.casquette) lines.push("Casquette : " + reply.casquette.name);
    for (const d of reply.delegations || []) if (!d.error) lines.push("Confié à l'agent : " + d.name);
    for (const r of reply.reads || []) lines.push((r.kind === "commande" ? "Lancé : " : "Lu : ") + r.label);
    if (!lines.length) return null;
    const box = el("details", "msg steps-box"), head = el("summary", "", T("Ce que Nemos a fait") + ` (${lines.length})`), ul = el("ul");
    for (const l of lines) ul.append(el("li", "", T(l)));
    box.dataset.noi18n = "";
    box.append(head, ul);
    return box;
  }

  // ---- what was sent to the AI ----
  function sentLink(id) {
    let panel = null;
    return linkBtn("Ce qui a été envoyé", async (b) => {
      if (panel) { panel.remove(); panel = null; b.setAttribute("aria-expanded", "false"); return; }
      let s;
      try { s = await (await fetch("/api/sent/" + id, { headers: { "X-Nemos": "1" } })).json(); } catch (_) { s = { error: "Nemos ne répond pas : relance-le depuis le menu Démarrer." }; }
      panel = el("div", "sent-box");
      panel.dataset.noi18n = "";
      const num = (n) => n.toLocaleString(window.LOCALE) + " " + T("caractères");
      if (s.error) panel.append(el("p", "muted small", T(s.error)));
      else {
        panel.append(el("p", "muted small", `${T("Modèle")} : ${s.model} · ${num(s.size)}` + (s.files ? ` · ${s.files} ${T("fichier(s) ou image(s)")}` : "")));
        const k = s.tokens;   // every call of the question together (#574); null when the service counts nothing
        if (k) {
          const n = (v) => v.toLocaleString(window.LOCALE);
          panel.append(el("p", "muted small", `${T("Jetons envoyés")} : ${n(k.prompt)} (${T("dont relus du cache")} : ${n(k.cached)}) · ${T("Jetons reçus")} : ${n(k.out)}` + (k.calls > 1 ? ` · ${T("Appels à l'IA")} : ${n(k.calls)}` : "")));
        }
        for (const x of s.sections) {
          const d = el("details");
          d.append(el("summary", "", `${T(x.name)} · ${num(x.size)}`), el("pre", "", x.text));
          panel.append(d);
        }
        panel.append(el("p", "muted small", T("Gardé en mémoire seulement, jusqu'à la fermeture de Nemos. Tes clés sont masquées.")));
      }
      b.setAttribute("aria-expanded", "true");
      b.closest(".msg-acts").after(panel);
    });
  }

  window.TurnUI = { follow, keep, listen, noAnswer, stepsBox, sentLink, linkBtn };
})();
