// Settings > Services: how to add Nemos, read only, to another AI app (mcp_server.rs). The engine gives its own
// program path and data folder, so what is copied always points at this install.
(() => {
  const $ = (id) => document.getElementById(id);
  const box = $("mcp-share");
  if (!box) return;
  const msg = (text) => { $("mcp-share-msg").textContent = text; };
  // a downloaded app still under quarantine is stopped by Gatekeeper when another app starts it first
  $("mcp-share-mac").hidden = window.NEMOS_OS !== "mac";

  async function load() {
    try {
      const v = await (await fetch("/api/mcp/share", { headers: { "X-Nemos": "1" } })).json();
      if (!v.command) throw new Error("no command");
      $("mcp-share-desktop").textContent = v.desktop;
      $("mcp-share-cli").textContent = v.claudeCode;
      $("mcp-share-path").textContent = v.command;
    } catch (_) {
      msg("Impossible de joindre le moteur de Nemos.");
    }
  }

  box.addEventListener("click", async (e) => {
    const b = e.target.closest("[data-copy-from]");
    if (!b) return;
    const text = $(b.dataset.copyFrom).textContent;
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      msg("Copié ✓");
    } catch (_) {
      msg("Copie impossible.");
    }
  });

  load();
})();
