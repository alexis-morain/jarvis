// Settings > Connectors: the user's own Telegram bot (#774). The server listens to it (telegram.rs); here its token is
// given once, and a one-time code pairs the phone. The token never comes back to the page.
(() => {
  const box = document.getElementById("telegram");
  if (!box) return;
  const T = (s) => (window.tr ? window.tr(s) : s);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const own = (e) => { e.dataset.noi18n = ""; return e; };
  const btn = (text, act) => { const b = el("button", "pill-btn", text); b.type = "button"; b.addEventListener("click", act); return b; };
  const msg = el("p", "warn small"), body = el("div");
  msg.setAttribute("role", "status");
  let shown = "", timer = 0;

  async function api(method, data) {
    try {
      const r = await fetch("/api/telegram", { method, headers: { "Content-Type": "application/json", "X-Nemos": "1" }, body: data ? JSON.stringify(data) : undefined, signal: AbortSignal.timeout(20000) });
      return await r.json();
    } catch (_) { return { error: "Impossible de joindre le moteur de Nemos.", failed: true }; }
  }
  // an answer without "connected" is a refusal: the screen stays as it is
  function adopt(v) {
    msg.textContent = v.error || "";
    if (v.connected !== undefined && JSON.stringify(v) !== shown) { shown = JSON.stringify(v); draw(v); }
    clearTimeout(timer);
    if (v.code || v.failed) timer = setTimeout(refresh, 3000);   // until the phone has sent the code
  }
  async function refresh() {
    if (!box.offsetWidth) { timer = setTimeout(refresh, 3000); return; }
    adopt(await api("GET"));
  }

  function draw(v) {
    if (!v.connected) {
      const label = el("label", "wel-mode-label", "Jeton du bot"), input = el("input");
      input.type = "password"; input.id = "telegram-token"; input.autocomplete = "off"; input.placeholder = "123456789:AA…"; label.htmlFor = input.id;
      const go = btn("Connecter", async () => { go.disabled = true; adopt(await api("PUT", { token: input.value })); go.disabled = false; });
      body.replaceChildren(el("p", "muted small", "Dans Telegram, écris /newbot à @BotFather, puis colle ici le jeton qu'il te donne."), label, input, go);
      return;
    }
    const parts = [];
    const bot = el("p"); bot.append(el("strong", "", v.paired ? "Relié à" : "Bot connecté :"), own(el("span", "", " " + (v.paired && v.name ? v.name + " · " : "") + "@" + v.bot)));
    parts.push(bot);
    if (v.code) {
      const link = el("a", "pill-btn", "Ouvrir dans Telegram");
      link.href = "https://t.me/" + encodeURIComponent(v.bot) + "?start=" + v.code; link.target = "_blank"; link.rel = "noopener";
      parts.push(el("p", "muted small", "Envoie ce code à ton bot depuis ton téléphone. Il marche une fois, pendant 10 minutes :"), own(el("pre", "mcp-share-code", v.code)), link);
    } else parts.push(btn(v.paired ? "Relier un autre téléphone" : "Nouveau code", async () => adopt(await api("POST"))));
    parts.push(btn("Déconnecter", async () => adopt(await api("DELETE"))));
    body.replaceChildren(...parts);
  }

  box.append(
    el("h3", "", "Parler à Nemos par Telegram"),
    el("p", "muted", "Pose une question, retrouve une réunion ou garde une idée depuis ton téléphone, quand ton ordinateur est allumé et Nemos ouvert. Par Telegram, Nemos ne fait que lire et répondre : il n'agit jamais sur ton ordinateur."),
    el("p", "muted small", "Tes questions et les réponses, extraits de réunion compris, passent par les serveurs de Telegram, qui peut les lire."),
    body, msg,
  );
  refresh();
})();
