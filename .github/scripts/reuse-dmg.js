// The .dmg the CI already built, opened and started is the one a release publishes (#487), instead of asking GitHub
// for another macOS machine. Only a run whose macOS job succeeded on exactly the same files (same git tree) is taken.
// Usage: node .github/scripts/reuse-dmg.js <commit>   -> dist/Jarvis-macOS.dmg and "found=true" in $GITHUB_OUTPUT;
// "found=false" when there is none: release.yml then builds it on a Mac.
const { execFileSync } = require("child_process");
const fs = require("fs");

const ARTIFACT = "Jarvis-macOS";
// A pull_request run builds the merge commit, not its head_sha: its .dmg cannot be tied to a tree.
const EVENTS = new Set(["push", "workflow_dispatch"]);

// The newest run usable for this tree, or null. treeOf, jobsOf and artifactsOf are only called when needed.
function pickRun(runs, tree, { treeOf, jobsOf, artifactsOf }) {
  if (!tree) return null;
  for (const run of runs || []) {
    if (!EVENTS.has(run.event) || treeOf(run.head_sha) !== tree) continue;
    if (!jobsOf(run.id).some((j) => j.name === "macos" && j.conclusion === "success")) continue;
    if (artifactsOf(run.id).some((a) => a.name === ARTIFACT && !a.expired)) return run;
  }
  return null;
}

function main() {
  const commit = process.argv[2];
  if (!/^[0-9a-f]{40}$/.test(String(commit || ""))) { console.error("usage: reuse-dmg.js <commit>"); process.exit(2); }
  const repo = process.env.GITHUB_REPOSITORY;
  const api = (p) => JSON.parse(execFileSync("gh", ["api", `repos/${repo}/${p}`], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024, timeout: 60000 }));
  const trees = new Map();
  const treeOf = (sha) => {
    if (!trees.has(sha)) trees.set(sha, api(`git/commits/${sha}`).tree.sha);
    return trees.get(sha);
  };
  const run = pickRun(api("actions/workflows/ci.yml/runs?per_page=50").workflow_runs, treeOf(commit), {
    treeOf,
    jobsOf: (id) => api(`actions/runs/${id}/jobs?filter=latest&per_page=100`).jobs || [],
    artifactsOf: (id) => api(`actions/runs/${id}/artifacts?per_page=100`).artifacts || [],
  });
  if (run) {
    execFileSync("gh", ["run", "download", String(run.id), "--repo", repo, "--name", ARTIFACT, "--dir", "dist"], { stdio: "inherit", timeout: 600000 });
    if (!fs.existsSync("dist/Jarvis-macOS.dmg")) throw new Error("The artifact holds no Jarvis-macOS.dmg");
    console.log(`::notice title=macOS installer reused::Built and tested by ${run.html_url}, on the same files.`);
  } else console.log("No CI run tested these exact files on macOS: the release builds the .dmg itself.");
  fs.appendFileSync(process.env.GITHUB_OUTPUT || "/dev/null", `found=${!!run}\n`);
}

if (require.main === module) main();
module.exports = { pickRun };
