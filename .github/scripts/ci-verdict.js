// Verdict of a CI run for "Release dev to main" (#416): a macOS job GitHub never gave a machine to (cancelled after
// 15 min, runner 0, no step) is let through with a warning; any other failure, or a run cancelled by hand, stops the release.
// Usage: node .github/scripts/ci-verdict.js <run_id> [--release]
//   --release: the run publishes the installers (release.yml). Windows and Linux go out without macOS (#484), so a
//   shortage is a warning that says how to add the .dmg later; the run may still be waiting for its macOS machine.
const { execFileSync } = require("child_process");

const GOOD = new Set(["success", "skipped", "neutral"]);
// a job that never started: no machine was found for it
const neverStarted = (j) => j.conclusion === "cancelled" && !j.runner_id && !(j.steps || []).length;
const waiting = (j) => j.status === "queued" && !j.runner_id;
const isMac = (j) => /^macos\b/i.test(String(j.name || ""));
// ci.yml's watch-macos job cancels the run when macOS waited 8 min without a machine; it is cancelled with it
const WATCH = "watch-macos";

// run: { status, conclusion }, jobs: [{ name, conclusion, runner_id, steps }] of the run's latest attempt
// -> { ok, abandoned: [job names], failed: [job names], reason }
function verdict(run, jobs, { release = false } = {}) {
  if (!run) return { ok: false, abandoned: [], failed: [], reason: "not finished" };
  if (run.status !== "completed") {
    const published = (jobs || []).some((j) => j.name === "publish" && j.conclusion === "success");
    const macs = (jobs || []).filter((j) => isMac(j) && waiting(j)).map((j) => j.name);
    if (release && published && macs.length) return { ok: true, abandoned: macs, failed: [], reason: "macos abandoned" };
    return { ok: false, abandoned: [], failed: [], reason: "not finished" };
  }
  // a run with a job left without machine ends "failure"; one cut short by watch-macos, or stopped by hand, "cancelled"
  const watched = (jobs || []).some((j) => j.name === WATCH);
  if (run.conclusion === "cancelled" && !watched) return { ok: false, abandoned: [], failed: [], reason: "cancelled" };
  const abandoned = [], failed = [];
  for (const j of jobs || []) {
    if (GOOD.has(j.conclusion)) continue;
    if (j.name === WATCH && j.conclusion === "cancelled") continue;
    // the package managers' jobs of release.yml come after the release is out: their failure does not undo it
    if (release && String(j.name || "").startsWith("packages-")) continue;
    if (isMac(j) && neverStarted(j)) abandoned.push(j.name);
    else failed.push(j.name);
  }
  if (failed.length) return { ok: false, abandoned, failed, reason: "failed" };
  // cancelled with no macOS job left waiting: stopped by hand
  if (run.conclusion === "cancelled" && !abandoned.length) return { ok: false, abandoned, failed, reason: "cancelled" };
  if (run.conclusion !== "success" && !abandoned.length) return { ok: false, abandoned, failed, reason: run.conclusion || "unknown" };
  return { ok: true, abandoned, failed, reason: abandoned.length ? "macos abandoned" : "success" };
}

function gh(args) { return JSON.parse(execFileSync("gh", args, { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 })); }

function main() {
  const id = process.argv[2];
  const release = process.argv.includes("--release");
  if (!/^\d+$/.test(String(id || ""))) { console.error("usage: ci-verdict.js <run_id> [--release]"); process.exit(2); }
  const repo = process.env.GITHUB_REPOSITORY;
  const run = gh(["api", `repos/${repo}/actions/runs/${id}`]);
  const jobs = gh(["api", `repos/${repo}/actions/runs/${id}/jobs?filter=latest&per_page=100`]).jobs || [];
  const v = verdict(run, jobs, { release });
  for (const name of v.abandoned) {
    if (release) console.log(`::warning title=Published without macOS::GitHub found no machine for "${name}": Windows and Linux are published, with the macOS installer of the previous version. To add this version's, open ${run.html_url} and click "Re-run failed jobs" once the job has ended (do not start "Release dev to main" again).`);
    else console.log(`::warning title=macOS abandoned::GitHub found no machine for "${name}" in ${run.html_url}: test CI goes on without macOS.`);
  }
  if (v.failed.length) console.log(`::error::CI failed (${v.failed.join(", ")}): ${run.html_url}`);
  else if (!v.ok && !v.abandoned.length) console.log(`::error::CI did not succeed (${v.reason}): ${run.html_url}`);
  process.exit(v.ok ? 0 : 1);
}

if (require.main === module) main();
module.exports = { verdict, neverStarted };
