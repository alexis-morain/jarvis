// A release only reuses installers built on exactly the same files (.github/scripts/reuse-installers.js).
const assert = require("assert");
const { pick } = require("../.github/scripts/reuse-installers.js");

const runs = [
  { id: 1, event: "pull_request", head_sha: "same" },
  { id: 2, event: "workflow_dispatch", head_sha: "same" },
  { id: 3, event: "push", head_sha: "same" },
  { id: 4, event: "push", head_sha: "other" },
];
const jobs = {
  2: [{ name: "windows", conclusion: "success" }, { name: "macos", conclusion: "cancelled" }, { name: "unix", conclusion: "success" }],
  3: [{ name: "windows", conclusion: "success" }, { name: "macos", conclusion: "success" }, { name: "unix", conclusion: "success" }],
  4: [{ name: "linux-arm64", conclusion: "success" }],
};
const read = {
  treeOf: (sha) => sha,
  jobsOf: (id) => jobs[id] || [],
  artifactsOf: (id) => ["Nemos-Desktop-Setup", "Nemos-Desktop-macOS", "Nemos-Desktop-Linux", "Nemos-Desktop-Linux-arm64"]
    .map((name) => ({ name, expired: id === 2 && name === "Nemos-Desktop-Linux" })),
};
// the newest usable run, job by job: 2 has no macOS and its Linux package expired; other files never count
assert.deepStrictEqual(pick(runs, "same", ["windows", "macos", "unix", "linux-arm64"], read), { windows: 2, macos: 3, unix: 3 });
assert.deepStrictEqual(pick(runs, "", ["windows"], read), {});
console.log("OK: reuse-installers");
