// Plan mode of the Dialogue: a "Plan" chip by the text field, and the plan followed, on the left, with its
// boxes. The model writes and ticks it (dialogue_plan.rs); the user can edit it, tick it or drop it.
(() => {
  const $ = (id) => document.getElementById(id);
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const btn = (cls, text, act) => { const b = el("button", cls, text); b.type = "button"; b.addEventListener("click", act); return b; };
  const workarea = document.querySelector(".workarea"), main = document.querySelector(".workmain"), screenBtn = $("composer-screen");
  if (!workarea || !main || !screenBtn) return;

  const FOLDED = "nemos.planFolded";
  let session = "", plan = null, planning = false, editing = false;

  const chip = btn("plan-chip", "Plan", () => setPlanning(!planning));
  chip.title = T("Mode plan : Nemos propose les étapes sans rien faire");
  screenBtn.before(chip);
  function setPlanning(on) {
    planning = on;
    chip.classList.toggle("on", on);
    chip.setAttribute("aria-pressed", String(on));
  }
  setPlanning(false);

  const root = el("aside", "plan-panel");
  root.id = "plan-panel"; root.hidden = true; root.setAttribute("aria-label", T("Plan suivi"));
  workarea.insertBefore(root, main);

  async function save(next) {
    const asked = session;
    plan = next.steps.length ? next : null;
    render();
    try {
      const r = await fetch("/api/docs/" + encodeURIComponent(asked) + "/plan", { method: "POST", headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: JSON.stringify(next), signal: AbortSignal.timeout(15000) });
      const d = await r.json();
      if (r.ok && asked === session) { plan = d.plan; if (!editing) render(); }
    } catch (_) {}
  }

  function act() {
    setPlanning(false);
    // eslint-disable-next-line no-undef -- app.js globals
    if (!busy) handleUserText(T("Passe à l'action : suis le plan."));
  }

  function render() {
    root.hidden = !plan;
    if (!plan) { editing = false; return; }
    const folded = localStorage.getItem(FOLDED) === "1";
    root.className = "plan-panel" + (folded ? " pp-folded" : "");
    const done = plan.steps.filter((s) => s.done).length;
    const toggle = btn("dp-toggle", folded ? "›" : "‹", () => { localStorage.setItem(FOLDED, folded ? "0" : "1"); render(); });
    toggle.title = T(folded ? "Afficher le plan" : "Replier"); toggle.setAttribute("aria-label", toggle.title);
    toggle.setAttribute("aria-expanded", String(!folded));
    const head = el("div", "pp-head");
    if (!folded) head.appendChild(el("strong", "", T("Plan")));
    const count = el("span", "pp-count", `${done}/${plan.steps.length}`);
    count.dataset.noi18n = "";
    head.append(count, toggle);
    root.replaceChildren(head);
    if (folded) return;
    if (plan.title) { const t = el("p", "pp-title", plan.title); t.dataset.noi18n = ""; root.appendChild(t); }
    const list = el("ol", "pp-steps"), tools = el("div", "pp-tools");
    if (editing) {
      const row = (step) => {
        const li = el("li"), input = el("input");
        input.value = step.text; input.dataset.done = step.done ? "1" : ""; input.maxLength = 300;
        input.setAttribute("aria-label", T("Étape"));
        const x = btn("dp-toggle", "×", () => li.remove());
        x.title = T("Retirer l'étape"); x.setAttribute("aria-label", x.title);
        li.append(input, x);
        return li;
      };
      list.append(...plan.steps.map(row));
      tools.append(
        btn("btn-ghost small", T("Ajouter une étape"), () => { const li = row({ text: "", done: false }); list.appendChild(li); li.firstChild.focus(); }),
        btn("btn-ghost small", T("Enregistrer"), () => {
          editing = false;
          const steps = [...list.querySelectorAll("input")].map((i) => ({ text: i.value.trim(), done: !!i.dataset.done })).filter((s) => s.text);
          save({ title: plan.title, steps });
        }),
        btn("btn-ghost small", T("Annuler"), () => { editing = false; render(); }),
      );
    } else {
      plan.steps.forEach((s, i) => {
        const li = el("li", s.done ? "done" : ""), label = el("label"), box = el("input");
        box.type = "checkbox"; box.checked = s.done;
        box.addEventListener("change", () => save({ title: plan.title, steps: plan.steps.map((x, j) => (j === i ? { ...x, done: box.checked } : x)) }));
        const text = el("span", "", s.text);
        text.dataset.noi18n = "";
        label.append(box, text); li.appendChild(label); list.appendChild(li);
      });
      if (done < plan.steps.length) tools.appendChild(btn("btn-ghost small pp-go", T("Passer à l'action"), act));
      tools.append(
        btn("btn-ghost small", T("Modifier"), () => { editing = true; render(); }),
        btn("btn-ghost small", T("Abandonner le plan"), () => { if (confirm(T("Abandonner ce plan ?"))) save({ title: "", steps: [] }); }),
      );
    }
    root.append(list, tools);
  }

  async function setSession(id) {
    if (!id || id === session) return;
    session = id; plan = null; editing = false; setPlanning(false); render();
    try {
      const r = await fetch("/api/docs/" + encodeURIComponent(id), { headers: { "X-Nemos": "1" }, signal: AbortSignal.timeout(15000) });
      const d = await r.json();
      if (id === session && r.ok) { plan = d.plan; render(); }
    } catch (_) {}
  }

  document.addEventListener("nemos:session", (e) => setSession(e.detail));
  document.addEventListener("nemos:reply", (e) => {
    const reply = e.detail || {}, now = window.DialogView && window.DialogView.current();
    // the first answer of a new conversation: the chip stays as the user left it
    if (now !== session) { session = now; plan = null; editing = false; }
    if ("plan" in reply && !editing) { plan = reply.plan; render(); }
  });

  setSession(window.DialogView && window.DialogView.current());
  window.PlanPanel = { body: () => (planning ? { plan: true } : {}) };
})();
