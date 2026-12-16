// Opens a web link in the system's default browser (#179), not in the Chrome window Jarvis runs in.
// Only plain http(s) addresses: the page posts them to POST /api/open-url, which checks the Origin first.
const { spawn } = require("child_process");

// The cleaned-up address, or "" when it must not be opened.
function checkUrl(raw) {
  const s = String(raw || "").trim();
  if (!s || s.length > 6000) return "";
  let u;
  try { u = new URL(s); } catch (_) { return ""; }
  if (u.protocol !== "http:" && u.protocol !== "https:") return "";
  if (!u.hostname || u.username || u.password) return "";
  // href is percent-encoded: no space, quote or control character reaches the command line
  return /[\s"<>\\]/.test(u.href) ? "" : u.href;
}

// The program and its arguments; never through a shell.
function command(url, platform = process.platform) {
  if (platform === "win32") return { cmd: "rundll32.exe", args: ["url.dll,FileProtocolHandler", url] };
  if (platform === "darwin") return { cmd: "open", args: [url] };
  return { cmd: "xdg-open", args: [url] };
}

// Resolves { ok } or { error }; xdg-open may wait for the browser, so the child is left running on its own.
function openUrl(raw) {
  const url = checkUrl(raw);
  if (!url) return Promise.resolve({ error: "Adresse refusée : seuls les liens http et https s'ouvrent." });
  const { cmd, args } = command(url);
  return new Promise((resolve) => {
    let done = false;
    const end = (r) => { if (!done) { done = true; resolve(r); } };
    try {
      const child = spawn(cmd, args, { detached: true, stdio: "ignore", windowsHide: true });
      child.on("error", () => end({ error: "Impossible d'ouvrir le navigateur." }));
      child.on("exit", (code) => end(code && process.platform !== "win32" ? { error: "Impossible d'ouvrir le navigateur." } : { ok: true }));
      child.unref();
      setTimeout(() => end({ ok: true }), 1500);
    } catch (_) {
      end({ error: "Impossible d'ouvrir le navigateur." });
    }
  });
}

module.exports = { checkUrl, command, openUrl };
