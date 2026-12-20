// Plain node check of #570: the GitHub repository of a session's folder, the issue/PR lists through the public API
// (no token, cached), the session's own issue or PR marked and first. No network, no git: both are injected.
// Run: node test/github.js
const assert = require("assert");
const gh = require("../github");

// ---- the repository from a remote URL ----
const ok = (url, full) => assert.strictEqual((gh.parseRepo(url) || {}).fullName, full, url);
ok("https://github.com/jarvis-la-suite/jarvis.git", "jarvis-la-suite/jarvis");
ok("https://github.com/jarvis-la-suite/jarvis", "jarvis-la-suite/jarvis");
ok("https://github.com/jarvis-la-suite/jarvis/", "jarvis-la-suite/jarvis");
ok("git@github.com:jarvis-la-suite/jarvis.git", "jarvis-la-suite/jarvis");
ok("ssh://git@github.com/jarvis-la-suite/jarvis.git", "jarvis-la-suite/jarvis");
ok("git://github.com/jarvis-la-suite/jarvis.git", "jarvis-la-suite/jarvis");
ok("https://user:pass@github.com/a/b.git", "a/b");   // a remote with credentials: only owner/repo are kept
for (const bad of ["", "  ", "https://gitlab.com/a/b.git", "C:\\repos\\jarvis", "https://github.com/a", "https://github.com/-bad/x",
  "https://github.com/a/x y", "ftp://github.com/a/b", null, undefined]) {
  assert.strictEqual(gh.parseRepo(bad), null, String(bad));
}

// ---- the session's numbers: "#123" in its title, a number in its branch (never a version) ----
assert.deepStrictEqual(gh.numbersOf("Corrige #529 et #12", ""), [12, 529]);
assert.deepStrictEqual(gh.numbersOf("Menu GitHub #570", "claude/feat-570-github"), [570]);
assert.deepStrictEqual(gh.numbersOf("", "fix/123"), [123]);
assert.deepStrictEqual(gh.numbersOf("", "release-1.59.0"), []);
assert.deepStrictEqual(gh.numbersOf("#007 pas un identifiant", ""), [7]);
assert.deepStrictEqual(gh.numbersOf(null, null), []);

(async () => {
  // ---- fake git and fake GitHub ----
  const calls = [];
  let remote = "git@github.com:jarvis-la-suite/jarvis.git", branch = "claude/feat-570-github";
  const git = async (folder, args) => {
    if (!folder.toLowerCase().includes("projet")) return "";
    if (args[0] === "config") return remote;
    if (args[0] === "symbolic-ref") return branch;
    return "";
  };
  const issues = [
    { number: 570, title: "Menu  GitHub  #570", user: { login: "vianmora" }, updated_at: "2026-12-20T09:00:00Z" },
    { number: 12, title: "Autre issue", user: { login: "bob" }, updated_at: "2026-12-18T09:00:00Z" },
    { number: 99, title: "Une PR dans la liste des issues", user: { login: "bob" }, pull_request: { url: "x" } },
  ];
  const pulls = [
    { number: 600, title: "Une PR plus récente", user: { login: "bob" }, updated_at: "2026-12-19T09:00:00Z", head: { ref: "autre" } },
    { number: 570, title: "Menu GitHub", user: { login: "vianmora" }, updated_at: "2026-12-20T09:30:00Z", draft: true, head: { ref: "claude/feat-570-github" } },
    { number: 601, title: "PR de la branche", user: { login: "bob" }, updated_at: "2026-12-17T09:00:00Z", head: { ref: "claude/feat-570-github" } },
  ];
  let reply = { ok: true, status: 200, json: async () => issues, headers: { get: () => "59" } };
  const doFetch = async (url, opts) => {
    calls.push({ url, opts });
    if (reply === "throw") throw new Error("offline");
    if (reply && reply.ok && url.includes("/pulls?")) return { ...reply, json: async () => pulls };
    return reply;
  };
  let now = 1000;
  const g = gh.createGithub({ fetch: doFetch, git, now: () => now, cacheMs: 60000 });

  // not a GitHub folder: no repo, no request
  let st = await g.state("/tmp/ailleurs", "issues", { title: "x #1" });
  assert.deepStrictEqual([st.repo, st.items.length, calls.length], [null, 0, 0]);

  // repo only: the repo, the branch, the numbers, no GitHub request
  st = await g.state("/home/projet", "repo", { title: "Menu GitHub #570" });
  assert.deepStrictEqual([st.repo.fullName, st.branch, st.numbers, calls.length], ["jarvis-la-suite/jarvis", "claude/feat-570-github", [570], 0]);
  assert.strictEqual(st.repo.url, "https://github.com/jarvis-la-suite/jarvis");

  // issues: public API, no token, pull requests filtered out, the session's issue marked, titles trimmed
  st = await g.state("/home/projet", "issues", { title: "Menu GitHub #570" });
  assert.strictEqual(calls.length, 1);
  assert.ok(/^https:\/\/api\.github\.com\/repos\/jarvis-la-suite\/jarvis\/issues\?state=open/.test(calls[0].url), calls[0].url);
  assert.ok(!Object.keys(calls[0].opts.headers).some((h) => /authorization/i.test(h)), "no token sent");
  assert.ok(calls[0].opts.signal, "a timeout signal on every request");
  assert.deepStrictEqual(st.items.map((x) => [x.number, x.current, x.title]), [[570, true, "Menu GitHub #570"], [12, false, "Autre issue"]]);
  assert.strictEqual(st.error, "");
  assert.strictEqual(st.items[0].url, "https://github.com/jarvis-la-suite/jarvis/issues/570");

  // cached: a second call does not ask GitHub again; refresh does
  await g.state("/home/projet", "issues", { title: "x" });
  assert.strictEqual(calls.length, 1);
  await g.state("/home/projet", "issues", { title: "x", refresh: true });
  assert.strictEqual(calls.length, 2);
  now += 61000;
  await g.state("/home/projet", "issues", { title: "x" });
  assert.strictEqual(calls.length, 3, "cache expired after a few minutes");

  // pulls: the session's PR by branch, first and marked; draft kept
  now += 100000;
  st = await g.state("/home/projet", "pulls", { title: "" });
  assert.deepStrictEqual(st.items.map((x) => [x.number, x.current]), [[570, true], [601, true], [600, false]]);
  assert.strictEqual(st.items[0].draft, true);
  assert.strictEqual(st.items[0].url, "https://github.com/jarvis-la-suite/jarvis/pull/570");

  // a folder checked out on its PR's head branch marks that PR even without its number
  branch = "autre";
  now += 100000;
  st = await g.state("/home/projet", "pulls", { title: "" });
  assert.deepStrictEqual(st.items.map((x) => [x.number, x.current]), [[600, true], [570, false], [601, false]]);

  // failures: readable reasons, cached a short while
  now += 100000;
  reply = { ok: false, status: 404, headers: { get: () => "58" } };
  st = await g.state("/home/projet", "issues", { title: "", refresh: true });
  assert.ok(/introuvable ou privé/.test(st.error) && st.items.length === 0, st.error);
  now += 100000;
  reply = { ok: false, status: 403, headers: { get: () => "0" } };
  st = await g.state("/home/projet", "issues", { title: "", refresh: true });
  assert.ok(/Limite de l'API GitHub/.test(st.error), st.error);
  now += 100000;
  reply = { ok: false, status: 500, headers: { get: () => "10" } };
  st = await g.state("/home/projet", "issues", { title: "", refresh: true });
  assert.ok(/erreur \(500\)/.test(st.error), st.error);
  now += 100000;
  reply = "throw";
  st = await g.state("/home/projet", "issues", { title: "", refresh: true });
  assert.ok(/Impossible de joindre GitHub/.test(st.error), st.error);
  now += 100000;
  reply = { ok: true, status: 200, headers: { get: () => "1" }, json: async () => "pas une liste" };
  st = await g.state("/home/projet", "issues", { title: "", refresh: true });
  assert.ok(/illisible/.test(st.error), st.error);

  // another remote: GitHub no more
  remote = "https://github.com/autre/repo.git";
  g.clear();
  st = await g.state("/home/projet", "repo", { title: "" });
  assert.strictEqual(st.repo.fullName, "autre/repo");
  remote = "https://gitlab.com/autre/repo.git";
  now += 100000;
  st = await g.state("/home/projet", "repo", { title: "" });
  assert.strictEqual(st.repo, null);
  console.log("github: ok");
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
