// "Is there a newer Jarvis?" (issues #20, #84): asks GitHub for the latest release and remembers why a check failed.
// Kept apart from server.js so it can be tested with a fake fetch (test/update-check.js).
const RELEASES_API = "https://api.github.com/repos/jarvis-la-suite/jarvis/releases/latest";
const RELEASES_PAGE = "https://github.com/jarvis-la-suite/jarvis/releases/";
const ASSET_PREFIX = "https://github.com/jarvis-la-suite/jarvis/releases/download/";
// Every address the repository has had (#406): GitHub may answer with any of them after a transfer, and a
// link refused here silently turns the "Update" button into "Open the download page".
const ASSET_PREFIXES = [ASSET_PREFIX, "https://github.com/vianmora/jarvis/releases/download/"];
const PAGE_PREFIXES = [RELEASES_PAGE, "https://github.com/vianmora/jarvis/releases/"];
const isSetupUrl = (u) => ASSET_PREFIXES.some((p) => String(u || "").startsWith(p)) && !String(u).includes("..");
const UPDATE_EVERY = 6 * 60 * 60 * 1000;   // a release published this morning must show up the same day
const UA = { "User-Agent": "Jarvis-update-check" };

const parseVersion = (v) => { const m = String(v || "").trim().match(/^v?(\d{1,5})\.(\d{1,5})\.(\d{1,5})$/); return m ? m.slice(1).map(Number) : null; };
function newerThan(a, b) {   // is version a strictly above version b?
  const x = parseVersion(a), y = parseVersion(b);
  if (!x || !y) return false;
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i];
  return false;
}

// What this computer can install. A release published without a macOS machine holds the .dmg of an earlier version:
// on a Mac, that version is the latest one (macVersion "" = not known, so nothing is offered until the next check).
function latestFor(latest, platform) {
  if (!latest || platform !== "darwin" || latest.macVersion === undefined || latest.macVersion === latest.version) return latest;
  return { ...latest, version: latest.macVersion, name: "", notes: "" };
}

// Why did the request fail? "timeout", "offline: ENOTFOUND", "HTTP 403"...
function reasonOf(e) {
  if (e && e.httpStatus) return "HTTP " + e.httpStatus;
  if (e && (e.name === "TimeoutError" || e.name === "AbortError")) return "timeout";
  if (e && e.invalid) return "invalid response";
  const code = e && ((e.cause && (e.cause.code || e.cause.message)) || e.code);
  return "offline" + (code ? ": " + String(code).slice(0, 80) : "");
}

// deps: fetch, readCache(), writeCache(obj), isEnabled(), log(msg), now(), timeoutMs
function createUpdateChecker(deps) {
  const { readCache, writeCache, isEnabled } = deps;
  const doFetch = deps.fetch || ((...a) => fetch(...a));
  const now = deps.now || Date.now;
  const log = deps.log || (() => {});
  const timeoutMs = deps.timeoutMs || 10000;
  let running = null;
  let lastError = "";   // reason of the last failed check; cleared by the next success

  async function viaApi() {
    const res = await doFetch(RELEASES_API, { headers: { Accept: "application/vnd.github+json", ...UA }, signal: AbortSignal.timeout(timeoutMs) });
    if (!res.ok) throw Object.assign(new Error("HTTP " + res.status), { httpStatus: res.status });
    const r = await res.json();
    const version = parseVersion(r.tag_name) ? r.tag_name.replace(/^v/, "") : "";
    if (!version || r.draft || r.prerelease) throw Object.assign(new Error("no usable release"), { invalid: true });
    const asset = (r.assets || []).find((a) => a && a.name === "Jarvis-Setup.exe" && isSetupUrl(a.browser_download_url));
    const dmg = (r.assets || []).find((a) => a && a.name === "Jarvis-macOS.dmg");
    const reused = dmg && String(dmg.label || "").match(/\((\d{1,5}\.\d{1,5}\.\d{1,5})\)/);   // label written by publish-release.sh
    const page = String(r.html_url || "");
    return {
      version,
      name: String(r.name || "").slice(0, 200),
      notes: String(r.body || "").slice(0, 6000),
      url: PAGE_PREFIXES.some((p) => page.startsWith(p)) ? page : RELEASES_PAGE + "latest",
      setupUrl: asset ? asset.browser_download_url : "",
      macVersion: !dmg ? "" : reused ? reused[1] : version,
      publishedAt: String(r.published_at || ""),
    };
  }
  // The API is limited to 60 anonymous requests an hour per IP address (an office or a shared connection hits it):
  // the public "latest release" page redirects to the tag and has no such limit.
  async function viaRedirect() {
    const res = await doFetch(RELEASES_PAGE + "latest", { headers: UA, redirect: "manual", signal: AbortSignal.timeout(timeoutMs) });
    const m = String((res.headers && res.headers.get && res.headers.get("location")) || "").match(/\/releases\/tag\/v?(\d{1,5}\.\d{1,5}\.\d{1,5})$/);
    if (!m) throw Object.assign(new Error("no usable release"), { invalid: true });
    return { version: m[1], name: "", notes: "", url: RELEASES_PAGE + "tag/v" + m[1], setupUrl: ASSET_PREFIX + "v" + m[1] + "/Jarvis-Setup.exe", macVersion: "", publishedAt: "" };
  }

  // maxAgeMs: how old a cached answer may be (0 = always ask, still honouring the setting unless forced)
  function check(force, maxAgeMs = UPDATE_EVERY) {
    if (!force && !isEnabled()) return Promise.resolve(readCache());
    if (running) return running;   // a check is already on its way (startup vs page): share it
    const cache = readCache();
    if (!force && cache.checkedAt && now() - Date.parse(cache.checkedAt) < maxAgeMs) return Promise.resolve(cache);
    running = (async () => {
      try {
        let latest;
        try {
          latest = await viaApi();
        } catch (e) {
          // rate limit or server trouble: try the release page; if that fails too, report the API's reason
          if (!(e && e.httpStatus && (e.httpStatus === 403 || e.httpStatus === 429 || e.httpStatus >= 500))) throw e;
          log("update check: API answered " + e.httpStatus + ", trying the release page");
          try { latest = await viaRedirect(); } catch (_) { throw e; }
        }
        const next = { checkedAt: new Date(now()).toISOString(), latest };
        try { writeCache(next); } catch (_) {}
        lastError = "";
        return next;
      } catch (e) {
        lastError = reasonOf(e);
        log("update check failed: " + lastError);
        return cache;   // keep what we knew
      } finally {
        running = null;
      }
    })();
    return running;
  }
  return { check, lastError: () => lastError };
}

// Release notes of the installed version (issue #118): from the update cache when it holds that very release,
// else from the GitHub release tagged v<version>. deps: fetch, readCache(), readSaved(), writeSaved(obj), timeoutMs. Never throws.
function createWhatsNew(deps) {
  const doFetch = deps.fetch || ((...a) => fetch(...a));
  const timeoutMs = deps.timeoutMs || 10000;
  return async function whatsNew(version) {
    const out = (notes) => ({ version, notes: String(notes || "").slice(0, 6000) });
    try {
      const c = deps.readCache() || {};
      if (c.latest && c.latest.version === version && c.latest.notes) return out(c.latest.notes);
      const saved = deps.readSaved() || {};
      if (saved.version === version && saved.notes) return out(saved.notes);
      if (!parseVersion(version)) return out("");
      const res = await doFetch("https://api.github.com/repos/jarvis-la-suite/jarvis/releases/tags/v" + version, { headers: { Accept: "application/vnd.github+json", ...UA }, signal: AbortSignal.timeout(timeoutMs) });
      if (!res.ok) return out("");
      const r = await res.json();
      const notes = String((r && r.body) || "").slice(0, 6000);
      if (notes) { try { deps.writeSaved({ version, notes }); } catch (_) {} }   // only cache a success: a failure is retried next launch
      return out(notes);
    } catch (_) { return out(""); }
  };
}

module.exports = { createWhatsNew, createUpdateChecker, parseVersion, newerThan, latestFor, reasonOf, RELEASES_API, RELEASES_PAGE, ASSET_PREFIX, ASSET_PREFIXES, isSetupUrl, UPDATE_EVERY };
