// Plain node check of the update check (issue #84), with a fake fetch: newer / same version, HTTP 403, timeout, offline.
// Run: node test/update-check.js
const assert = require("assert");
const { createUpdateChecker, newerThan, latestFor } = require("../updater");

const release = (tag) => ({
  tag_name: tag, name: "Jarvis " + tag, body: "notes", html_url: "https://github.com/jarvis-la-suite/jarvis/releases/tag/" + tag, published_at: "2026-01-01T00:00:00Z",
  assets: [{ name: "Jarvis-Setup.exe", browser_download_url: "https://github.com/jarvis-la-suite/jarvis/releases/download/" + tag + "/Jarvis-Setup.exe" }],
});
const ok = (body) => ({ ok: true, status: 200, json: async () => body });
const status = (n, headers = {}) => ({ ok: false, status: n, headers: { get: (k) => headers[k.toLowerCase()] || null }, json: async () => ({}) });

function make(fetchImpl, cache = {}) {
  const logs = [];
  let stored = cache;
  const c = createUpdateChecker({
    fetch: fetchImpl, readCache: () => stored, writeCache: (n) => { stored = n; }, isEnabled: () => true, log: (m) => logs.push(m),
  });
  return { c, logs, stored: () => stored };
}

(async () => {
  assert.ok(newerThan("1.20.0", "1.19.0") && !newerThan("1.19.0", "1.19.0") && !newerThan("1.9.0", "1.19.0"));

  // success: a newer release is found, cached, and no error is reported
  let t = make(async () => ok(release("v1.20.0")));
  let r = await t.c.check(true);
  assert.strictEqual(r.latest.version, "1.20.0");
  assert.ok(newerThan(r.latest.version, "1.19.0"));
  assert.ok(r.latest.setupUrl.endsWith("/v1.20.0/Jarvis-Setup.exe"));
  assert.strictEqual(t.c.lastError(), "");
  assert.strictEqual(t.stored().latest.version, "1.20.0");

  // a Mac is only offered the version of the .dmg in the release: its own, or an earlier one named by the label
  const dmg = (label) => { const x = release("v1.20.0"); x.assets.push({ name: "Jarvis-macOS.dmg", label }); return x; };
  const onMac = async (rel) => { const u = make(async () => ok(rel)); return latestFor((await u.c.check(true)).latest, "darwin").version; };
  assert.strictEqual(await onMac(dmg("")), "1.20.0");
  assert.strictEqual(await onMac(dmg("Jarvis-macOS.dmg (1.19.0)")), "1.19.0");
  assert.ok(!newerThan(await onMac(release("v1.20.0")), "1.19.0"), "no .dmg: nothing to offer");
  assert.strictEqual(latestFor({ version: "1.20.0", macVersion: "1.19.0" }, "win32").version, "1.20.0");
  assert.strictEqual(latestFor({ version: "1.20.0" }, "darwin").version, "1.20.0", "cache written before macVersion");
  assert.strictEqual(latestFor(undefined, "darwin"), undefined);

  // same version: found, but not newer
  t = make(async () => ok(release("v1.19.0")));
  r = await t.c.check(true);
  assert.ok(!newerThan(r.latest.version, "1.19.0"));
  assert.strictEqual(t.c.lastError(), "");

  // 403 on the API and the release page unusable: the reason is reported, the old cache kept
  const old = { checkedAt: "2026-01-01T00:00:00.000Z", latest: { version: "1.18.0" } };
  t = make(async () => status(403), old);
  r = await t.c.check(true);
  assert.strictEqual(t.c.lastError(), "HTTP 403");
  assert.strictEqual(r, old);
  assert.ok(t.logs.some((m) => m.includes("HTTP 403")));

  // 403 on the API but the release page redirects to the tag: the check still works
  t = make(async (url) => (String(url).includes("api.github.com") ? status(403) : status(302, { location: "https://github.com/jarvis-la-suite/jarvis/releases/tag/v1.20.0" })));
  r = await t.c.check(true);
  assert.strictEqual(r.latest.version, "1.20.0");
  assert.strictEqual(t.c.lastError(), "");

  // timeout
  t = make(async () => { throw Object.assign(new Error("timed out"), { name: "TimeoutError" }); });
  await t.c.check(true);
  assert.strictEqual(t.c.lastError(), "timeout");

  // offline (what Node's fetch throws), then a later success clears the error
  let up = false;
  t = make(async () => { if (!up) throw Object.assign(new TypeError("fetch failed"), { cause: { code: "ENOTFOUND" } }); return ok(release("v1.20.0")); });
  await t.c.check(true);
  assert.strictEqual(t.c.lastError(), "offline: ENOTFOUND");
  up = true;
  await t.c.check(true);
  assert.strictEqual(t.c.lastError(), "");

  // a forced check goes to GitHub even when the cache is fresh; a normal one does not
  let calls = 0;
  const fresh = { checkedAt: new Date().toISOString(), latest: { version: "1.19.0" } };
  t = make(async () => { calls++; return ok(release("v1.20.0")); }, fresh);
  await t.c.check(false);
  assert.strictEqual(calls, 0);
  await t.c.check(true);
  assert.strictEqual(calls, 1);

  // startup check (maxAge 0) asks GitHub despite a fresh cache, but still respects the setting; a stale cache (> 6 h) is refreshed
  calls = 0;
  t = make(async () => { calls++; return ok(release("v1.20.0")); }, fresh);
  r = await t.c.check(false, 0);
  assert.strictEqual(calls, 1);
  assert.strictEqual(r.latest.version, "1.20.0");
  let enabled = false;
  const off = createUpdateChecker({ fetch: async () => { calls++; return ok(release("v1.21.0")); }, readCache: () => fresh, writeCache() {}, isEnabled: () => enabled });
  assert.strictEqual((await off.check(false, 0)).latest.version, "1.19.0");
  assert.strictEqual(calls, 1);
  enabled = true;
  const stale = { checkedAt: new Date(Date.now() - 7 * 3600 * 1000).toISOString(), latest: { version: "1.19.0" } };
  calls = 0;
  t = make(async () => { calls++; return ok(release("v1.20.0")); }, stale);
  assert.strictEqual((await t.c.check(false)).latest.version, "1.20.0");
  assert.strictEqual(calls, 1);
  // two overlapping checks share one request
  calls = 0;
  t = make(async () => { calls++; return ok(release("v1.20.0")); }, stale);
  await Promise.all([t.c.check(false, 0), t.c.check(false)]);
  assert.strictEqual(calls, 1);

  // #406: GitHub may answer with the repository's old address (vianmora) or its new one: both keep the one-click update
  const { isSetupUrl } = require("../updater");
  for (const owner of ["vianmora", "jarvis-la-suite"]) {
    const rel = release("v1.60.0");
    rel.html_url = "https://github.com/" + owner + "/jarvis/releases/tag/v1.60.0";
    rel.assets[0].browser_download_url = "https://github.com/" + owner + "/jarvis/releases/download/v1.60.0/Jarvis-Setup.exe";
    t = make(async () => ok(rel));
    r = await t.c.check(true);
    assert.strictEqual(r.latest.setupUrl, rel.assets[0].browser_download_url, owner + ": setupUrl kept");
    assert.strictEqual(r.latest.url, rel.html_url, owner + ": release page kept");
    assert.ok(isSetupUrl(rel.assets[0].browser_download_url));
  }
  // any other address stays refused
  const evil = release("v1.60.0");
  evil.assets[0].browser_download_url = "https://github.com/someone/jarvis/releases/download/v1.60.0/Jarvis-Setup.exe";
  t = make(async () => ok(evil));
  r = await t.c.check(true);
  assert.strictEqual(r.latest.setupUrl, "");
  assert.ok(!isSetupUrl("https://evil.example/jarvis/releases/download/x.exe"));

  console.log("update-check: ok");
})().catch((e) => { console.error(e); process.exit(1); });
