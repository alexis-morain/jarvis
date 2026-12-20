// GitHub issues and pull requests of a Code session's repository (#570), through GitHub's public API:
// no token (and none in the settings), only the repository's remote found by git in the session's folder.
// The anonymous API allows 60 requests an hour per address: answers are cached a few minutes, failures a few seconds.
// Zero npm dependency; everything is injected (fetch, git, clock) so test/github.js checks it without the network or git.
const path = require("path");
const { execFile } = require("child_process");

const API = "https://api.github.com";
const REQUEST_TIMEOUT = 10000;        // AbortSignal.timeout on every request to GitHub
const GIT_TIMEOUT = 5000;             // a hung git must not hold the panel
const CACHE_MS = 3 * 60 * 1000;       // list answers: a few minutes, well under 60 requests an hour
const ERROR_CACHE_MS = 30 * 1000;     // a failure is retried soon, not on every click
const FOLDER_CACHE_MS = 60 * 1000;    // remote and branch of a folder (a harness may switch branch during a session)
const MAX_ITEMS = 50;                 // per list (one page, sorted by last update)
const HEADERS = { Accept: "application/vnd.github+json", "User-Agent": "Jarvis", "X-GitHub-Api-Version": "2022-11-28" };

const trim = (s) => String(s || "").trim();
const firstLine = (s) => trim(s).split(/\r?\n/)[0].trim();

// A GitHub repository from a git remote URL: https://github.com/owner/repo(.git), git@github.com:owner/repo.git,
// ssh://git@github.com/owner/repo, git://github.com/owner/repo. Another host or anything odd: null.
function parseRepo(raw) {
  const s = trim(raw);
  if (!s || s.length > 500 || /[\u0000-\u001f\u007f\s]/.test(s)) return null;
  const m = s.match(/^(?:https?|git|ssh):\/\/(?:[^@/]+@)?(?:www\.)?github\.com(?::\d+)?\/([^/]+)\/([^/?#]+?)(?:\.git)?\/?$/i)
    || s.match(/^(?:[^@/]+@)?github\.com:([^/]+)\/([^/?#]+?)(?:\.git)?\/?$/i);
  if (!m) return null;
  const owner = m[1], repo = m[2];
  if (!/^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$/.test(owner) || owner.endsWith("-")) return null;
  if (!/^[A-Za-z0-9._-]{1,100}$/.test(repo) || /^\.+$/.test(repo)) return null;
  return { owner, repo, fullName: owner + "/" + repo, url: "https://github.com/" + owner + "/" + repo };
}

// The session's issues and PRs, from the data Jarvis keeps of a session:
// - "#123" written in its title (its first message; app-code.js keeps the first 70 characters);
// - a number standing alone in the current branch of its folder (claude/feat-570-github, fix/123…),
//   never the parts of a version such as 1.59.0 (a dot is not a separator here).
// On GitHub, issues and pull requests share the same numbers. For a PR, the branch of the folder is also compared
// with the PR's head branch (github.state): that works even when the number is not in the title.
function numbersOf(title, branch) {
  const out = new Set();
  for (const m of String(title || "").matchAll(/#(\d{1,7})\b/g)) if (+m[1] > 0) out.add(+m[1]);
  for (const m of String(branch || "").matchAll(/(?:^|[/_-])(\d{1,7})(?=$|[/_-])/g)) if (+m[1] > 0) out.add(+m[1]);
  return [...out].sort((a, b) => a - b);
}

// One git value of a folder ("git -C folder …", never a shell), "" when git fails or is absent.
function gitValue(folder, args) {
  return new Promise((resolve) => {
    try {
      execFile("git", ["-C", folder, ...args], {
        timeout: GIT_TIMEOUT, windowsHide: true, encoding: "utf8", maxBuffer: 1024 * 1024,
        env: { ...process.env, GIT_TERMINAL_PROMPT: "0", LC_ALL: "C" },
      }, (err, out) => resolve(err ? "" : trim(out)));
    } catch (_) { resolve(""); }
  });
}

// deps: fetch, git(folder, args), now(), timeoutMs, cacheMs (tests only; the defaults are the real ones)
function createGithub(deps = {}) {
  const doFetch = deps.fetch || ((...a) => fetch(...a));
  const git = deps.git || gitValue;
  const now = deps.now || Date.now;
  const timeoutMs = deps.timeoutMs || REQUEST_TIMEOUT;
  const cacheMs = deps.cacheMs == null ? CACHE_MS : deps.cacheMs;
  const folders = new Map();   // folder key -> { at, repo, branch }
  const lists = new Map();     // owner/repo:kind -> { at, items, error }
  const pending = new Map();   // the same list already on its way: shared, one request

  const folderKey = (folder) => { const p = path.resolve(folder); return process.platform === "linux" ? p : p.toLowerCase(); };

  // The GitHub repository of a folder and its current branch, remembered a minute.
  async function info(folder) {
    const p = trim(folder);
    if (!p) return { repo: null, branch: "" };
    const k = folderKey(p), hit = folders.get(k);
    if (hit && now() - hit.at < FOLDER_CACHE_MS) return hit;
    const remote = firstLine(await git(p, ["config", "--get", "remote.origin.url"]));
    const repo = parseRepo(remote);
    let branch = "";
    if (repo) {
      const b = firstLine(await git(p, ["symbolic-ref", "--quiet", "--short", "HEAD"]));
      branch = b && b !== "HEAD" && b.length <= 200 && !/[\u0000-\u001f\u007f]/.test(b) ? b : "";
    }
    const r = { at: now(), repo, branch };
    folders.set(k, r);
    return r;
  }

  function repoUrl(repo, kind, number) {
    return "https://github.com/" + repo.owner + "/" + repo.repo + "/" + (kind === "pulls" ? "pull" : "issues") + "/" + number;
  }

  // What GitHub answered: a readable reason, shown in the panel (never a stack trace nor a raw status).
  function failure(status, remaining) {
    if (status === 404) return "Dépôt introuvable ou privé : l'API publique GitHub ne le montre pas sans jeton.";
    if (status === 429 || (status === 403 && String(remaining) === "0")) return "Limite de l'API GitHub atteinte (60 requêtes par heure sans jeton) : réessaie plus tard.";
    return "GitHub a répondu une erreur (" + status + ").";
  }

  // The list of GitHub, normalized once (user content: title, author, branch). The "current" mark is per session.
  async function fetchList(repo, kind) {
    const url = API + "/repos/" + encodeURIComponent(repo.owner) + "/" + encodeURIComponent(repo.repo) + "/" + kind
      + "?state=open&sort=updated&direction=desc&per_page=" + MAX_ITEMS;
    let res;
    try {
      res = await doFetch(url, { headers: { ...HEADERS }, signal: AbortSignal.timeout(timeoutMs) });
    } catch (_) {
      return { items: [], error: "Impossible de joindre GitHub : vérifie la connexion." };
    }
    if (!res || !res.ok) {
      const remaining = res && res.headers && typeof res.headers.get === "function" ? res.headers.get("x-ratelimit-remaining") : "";
      return { items: [], error: failure(res ? res.status : 0, remaining) };
    }
    let raw;
    try { raw = await res.json(); } catch (_) { return { items: [], error: "Réponse de GitHub illisible." }; }
    if (!Array.isArray(raw)) return { items: [], error: "Réponse de GitHub illisible." };
    const items = [];
    for (const x of raw.slice(0, MAX_ITEMS)) {
      if (!x || typeof x !== "object") continue;
      // the issues endpoint also lists pull requests, each with a pull_request field
      if (kind === "issues" && x.pull_request) continue;
      const n = +x.number;
      if (!Number.isInteger(n) || n <= 0) continue;
      const branch = kind === "pulls" && x.head && typeof x.head.ref === "string" ? x.head.ref.slice(0, 200) : "";
      items.push({
        number: n,
        title: String(x.title || "").replace(/\s+/g, " ").trim().slice(0, 300),
        url: repoUrl(repo, kind, n),
        author: x.user && typeof x.user.login === "string" ? x.user.login.slice(0, 60) : "",
        updatedAt: typeof x.updated_at === "string" ? x.updated_at.slice(0, 30) : "",
        draft: !!x.draft,
        branch: /[\u0000-\u001f\u007f]/.test(branch) ? "" : branch,
      });
    }
    return { items, error: "" };
  }

  async function itemsOf(repo, kind, refresh) {
    const key = repo.fullName.toLowerCase() + ":" + kind, hit = lists.get(key);
    if (!refresh && hit && now() - hit.at < (hit.error ? ERROR_CACHE_MS : cacheMs)) return hit;
    if (!refresh && pending.has(key)) return pending.get(key);
    const p = (async () => {
      const r = await fetchList(repo, kind);
      const entry = { at: now(), items: r.items, error: r.error };
      lists.set(key, entry);
      return entry;
    })();
    pending.set(key, p);
    try { return await p; } finally { pending.delete(key); }
  }

  // kind: "repo" (only the repository, no GitHub request), "issues" or "pulls"; opts: { title, refresh }
  async function state(folder, kind, opts = {}) {
    const k = kind === "pulls" || kind === "prs" ? "pulls" : kind === "repo" ? "repo" : "issues";
    const { repo, branch } = await info(folder);
    if (!repo) return { repo: null, kind: k, branch: "", numbers: [], items: [], error: "" };
    const numbers = numbersOf(opts.title, branch);
    const base = { repo: { owner: repo.owner, repo: repo.repo, fullName: repo.fullName, url: repo.url }, kind: k, branch, numbers };
    if (k === "repo") return { ...base, items: [], error: "" };
    const entry = await itemsOf(repo, k, !!opts.refresh);
    if (entry.error) return { ...base, items: [], error: entry.error };
    // the session's PR: its number in the title or the branch, or the folder checked out on its head branch
    const items = entry.items.map((x) => ({
      ...x,
      current: numbers.includes(x.number) || (k === "pulls" && !!branch && x.branch === branch),
    }));
    if (k === "pulls") items.sort((a, b) => (b.current ? 1 : 0) - (a.current ? 1 : 0));   // stable: the session's PR first
    return { ...base, items, error: "" };
  }

  return { info, state, clear() { folders.clear(); lists.clear(); pending.clear(); } };
}

module.exports = { parseRepo, numbersOf, gitValue, createGithub };
