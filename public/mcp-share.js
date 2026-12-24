// Settings > Connectors: how to add Nemos, read only, to another AI app (mcp_server.rs). The engine gives its own
// program path and data folder, so what is copied always points at this install.
(() => {
  const $ = (id) => document.getElementById(id);
  const box = $("mcp-share");
  if (!box) return;
  const msg = (text) => { $("mcp-share-msg").textContent = text; };
  // a downloaded app still under quarantine is stopped by Gatekeeper when another app starts it first
  $("mcp-share-mac").hidden = window.NEMOS_OS !== "mac";

  let placeholder = "";
  // same headers as the other writes of this server: only Nemos's own page may ask
  async function post(path, body) {
    const r = await fetch(path, { method: "POST", headers: { "X-Nemos": "1", "Content-Type": "application/json" }, body: JSON.stringify(body || {}) });
    const v = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(v.error || "refused");
    return v;
  }

  // The HTTP transport: off at first; the token stays out of the page until a Copy button asks for it.
  function showHttp(http) {
    placeholder = http.placeholder;
    $("mcp-http-on").checked = http.enabled;
    $("mcp-http-box").hidden = !http.enabled;
    $("mcp-http-cli").textContent = http.claudeCode;
    $("mcp-http-cursor").textContent = http.cursor;
    $("mcp-http-vscode").textContent = http.vscode;
  }

  async function copyWithToken(text) {
    const full = post("/api/mcp/http/token").then((v) => text.replace(placeholder, v.token));
    // WKWebView only accepts a copy started by the click itself: hand it the promise
    if (window.ClipboardItem) {
      try {
        const blob = full.then((t) => new Blob([t], { type: "text/plain" }));
        await navigator.clipboard.write([new ClipboardItem({ "text/plain": blob })]);
        return;
      } catch (_) { /* an older webview: plain copy below */ }
    }
    await navigator.clipboard.writeText(await full);
  }

  $("mcp-http-on").addEventListener("change", async (e) => {
    msg("");
    try {
      await post("/api/mcp/http", { enabled: e.target.checked });
      $("mcp-http-box").hidden = !e.target.checked;
    } catch (_) {
      e.target.checked = !e.target.checked;
      msg("Nemos ne peut pas enregistrer ce réglage.");
    }
  });

  $("mcp-skills-on").addEventListener("change", async (e) => {
    msg("");
    try {
      await post("/api/mcp/skills", { enabled: e.target.checked });
      msg("C'est noté : rouvre les autres IA pour qu'elles voient le changement.");
    } catch (_) {
      e.target.checked = !e.target.checked;
      msg("Nemos ne peut pas enregistrer ce réglage.");
    }
  });

  $("mcp-http-renew").addEventListener("click", async () => {
    try {
      await post("/api/mcp/http/renew");
      msg("Nouveau jeton créé : recopie la configuration dans tes apps.");
    } catch (_) {
      msg("Nemos ne peut pas enregistrer ce réglage.");
    }
  });

  async function load() {
    try {
      const v = await (await fetch("/api/mcp/share", { headers: { "X-Nemos": "1" } })).json();
      if (!v.command) throw new Error("no command");
      $("mcp-share-desktop").textContent = v.desktop;
      $("mcp-share-cli").textContent = v.claudeCode;
      $("mcp-share-path").textContent = v.command;
      showHttp(v.http);
      $("mcp-skills-on").checked = v.skills;
    } catch (_) {
      msg("Impossible de joindre le moteur de Nemos.");
    }
  }

  box.addEventListener("click", async (e) => {
    const b = e.target.closest("[data-copy-from], [data-copy-token]");
    if (!b) return;
    const text = $(b.dataset.copyFrom || b.dataset.copyToken).textContent;
    if (!text) return;
    try {
      if (b.dataset.copyToken) await copyWithToken(text);
      else await navigator.clipboard.writeText(text);
      msg("Copié ✓");
    } catch (_) {
      msg("Copie impossible.");
    }
  });

  load();
})();
