// Donation bar (#352, after #69 and docs/funding.md): a bar across the top of the window, at most once every 6 months.
// The date of the last showing is kept in the settings (donationAskedAt), so it survives a new Chrome profile.
// Never at the first launch: the first time the page sees no date, it pretends one was shown 5 months ago,
// so the first call comes about a month after install. Not during the guided start or a tutorial, not while a
// meeting is in progress, never over a tip. Closing it, either way, gives the full 6 months of rest.
(() => {
  const $ = (id) => document.getElementById(id);
  const box = $("donate-banner");
  if (!box) return;
  const MONTH = 30 * 24 * 3600 * 1000;
  const GAP = 6 * MONTH, FIRST = 1 * MONTH;
  const CHECK_EVERY = 30 * 60 * 1000;
  const url = () => (typeof DONATION_URL === "string" ? DONATION_URL : "");   // app.js

  const save = (at) => fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ donationAskedAt: at }) }).catch(() => {});
  const busy = () => {
    const h = document.documentElement.classList;
    if (h.contains("welcoming") || h.contains("tutoring") || localStorage.getItem("nemos.welcome") !== "done") return true;
    const tip = $("tip-banner");
    return document.hidden || !box.hidden || (tip && !tip.hidden && tip.checkVisibility()) || document.title.includes("·");   // "·": Nemos is listening or speaking
  };
  async function meetingOn() {
    try { const m = await (await fetch("/api/meeting/current", { signal: AbortSignal.timeout(5000) })).json(); return !!m.active; } catch (_) { return true; }
  }
  async function check() {
    if (!url() || busy()) return;
    let at = 0;
    try { at = Number((await (await fetch("/api/settings", { signal: AbortSignal.timeout(5000) })).json()).donationAskedAt) || 0; } catch (_) { return; }
    const now = Date.now();
    if (!at) { await save(now - GAP + FIRST); return; }
    if (at <= now && now - at < GAP) return;            // a clock set back counts as due
    if (busy() || (await meetingOn())) return;
    box.hidden = false;
    await save(now);                                     // shown = asked: at most once every 6 months, even if ignored
  }
  const close = () => { box.hidden = true; };
  $("donate-go").addEventListener("click", () => { window.open(url(), "_blank", "noopener"); close(); });
  $("donate-later").addEventListener("click", close);
  $("donate-x").addEventListener("click", close);
  setTimeout(check, 60 * 1000);                          // not in the rush of the start
  setInterval(check, CHECK_EVERY);
})();
