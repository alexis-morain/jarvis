// The installers the CI already built and tested are the ones a release publishes (#487, #620): nothing is compiled
// twice, and no second macOS machine is asked for. Only the jobs that succeeded on exactly the same files (same git
// tree) are taken; release.yml builds the others itself.
// Usage: node .github/scripts/reuse-installers.js <commit>   (NOT_REUSED="macos windows": the ones to build and sign)
//   -> the files in dist/, and "macos=true"… in $GITHUB_OUTPUT for each one found.
const { execFileSync } = require("child_process");
const fs = require("fs");

// ci.yml's job -> its artifact and the file in it
const INSTALLERS = {
  windows: ["Nemos-Desktop-Setup", "Nemos-Desktop-Setup.exe"],
  macos: ["Nemos-Desktop-macOS", "Nemos-Desktop-macOS.dmg"],
  unix: ["Nemos-Desktop-Linux", "Nemos-Desktop-Linux-x64.deb"],
  "linux-arm64": ["Nemos-Desktop-Linux-arm64", "Nemos-Desktop-Linux-arm64.deb"],
};
// A pull_request run builds the merge commit, not its head_sha: its files cannot be tied to a tree.
const EVENTS = new Set(["push", "workflow_dispatch"]);

// { job: run id } from the newest runs usable for this tree. treeOf, jobsOf and artifactsOf are only called when needed.
function pick(runs, tree, wanted, { treeOf, jobsOf, artifactsOf }) {
  const found = {};
  if (!tree) return found;
  for (const run of runs || []) {
    if (wanted.every((job) => found[job])) break;
    if (!EVENTS.has(run.event) || treeOf(run.head_sha) !== tree) continue;
    const jobs = jobsOf(run.id), artifacts = artifactsOf(run.id);
    for (const job of wanted) {
      if (found[job]) continue;
      if (!jobs.some((j) => j.name === job && j.conclusion === "success")) continue;
      if (artifacts.some((a) => a.name === INSTALLERS[job][0] && !a.expired)) found[job] = run.id;
    }
  }
  return found;
}

function main() {
  const commit = process.argv[2];
  if (!/^[0-9a-f]{40}$/.test(String(commit || ""))) { console.error("usage: reuse-installers.js <commit>"); process.exit(2); }
  const skip = (process.env.NOT_REUSED || "").split(/\s+/);
  const wanted = Object.keys(INSTALLERS).filter((job) => !skip.includes(job));
  const repo = process.env.GITHUB_REPOSITORY;
  const api = (p) => JSON.parse(execFileSync("gh", ["api", `repos/${repo}/${p}`], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024, timeout: 60000 }));
  const trees = new Map();
  const treeOf = (sha) => {
    if (!trees.has(sha)) trees.set(sha, api(`git/commits/${sha}`).tree.sha);
    return trees.get(sha);
  };
  const found = pick(api("actions/workflows/ci.yml/runs?per_page=50").workflow_runs, treeOf(commit), wanted, {
    treeOf,
    jobsOf: (id) => api(`actions/runs/${id}/jobs?filter=latest&per_page=100`).jobs || [],
    artifactsOf: (id) => api(`actions/runs/${id}/artifacts?per_page=100`).artifacts || [],
  });
  for (const job of wanted) {
    const [artifact, file] = INSTALLERS[job];
    if (!found[job]) { console.log(`${file}: no CI run built these exact files, the release builds it.`); continue; }
    execFileSync("gh", ["run", "download", String(found[job]), "--repo", repo, "--name", artifact, "--dir", "dist"], { stdio: "inherit", timeout: 600000 });
    if (!fs.existsSync(`dist/${file}`)) throw new Error(`The artifact holds no ${file}`);
    console.log(`::notice title=${file} reused::Built and tested by https://github.com/${repo}/actions/runs/${found[job]}, on the same files.`);
    fs.appendFileSync(process.env.GITHUB_OUTPUT || "/dev/null", `${job}=true\n`);
  }
}

if (require.main === module) main();
module.exports = { pick };
