// Plain node check of #487: a release takes the .dmg of a CI run only when its macOS job succeeded on the same files,
// and the publish script no longer asks for the previous version's .dmg then. Run: node test/reuse-dmg.js
const assert = require("assert");
const { pickRun } = require("../.github/scripts/reuse-dmg");

const mac = (conclusion) => [{ name: "check", conclusion: "success" }, { name: "macos", conclusion }];
const world = (over = {}) => ({
  treeOf: (sha) => ({ a: "T1", b: "T2", merge: "T1" })[sha],
  jobsOf: () => mac("success"),
  artifactsOf: () => [{ name: "Jarvis-macOS", expired: false }],
  ...over,
});
const run = (id, head_sha, event = "workflow_dispatch") => ({ id, head_sha, event });

// same tree under another commit (the merge into main): taken
assert.strictEqual(pickRun([run(1, "b"), run(2, "a")], "T1", world()).id, 2);
assert.strictEqual(pickRun([run(3, "a", "push")], "T1", world()).id, 3);
// other files, a pull_request run, no tree: never
assert.strictEqual(pickRun([run(1, "b")], "T1", world()), null);
assert.strictEqual(pickRun([run(1, "a", "pull_request")], "T1", world()), null);
assert.strictEqual(pickRun([run(1, "a")], undefined, world({ treeOf: () => undefined })), null);
// the macOS job skipped, failed or left without a machine, or its file gone: never
for (const c of ["skipped", "failure", "cancelled", null]) assert.strictEqual(pickRun([run(1, "a")], "T1", world({ jobsOf: () => mac(c) })), null);
assert.strictEqual(pickRun([run(1, "a")], "T1", world({ artifactsOf: () => [{ name: "Jarvis-macOS", expired: true }] })), null);
assert.strictEqual(pickRun([run(1, "a")], "T1", world({ artifactsOf: () => [{ name: "Jarvis-Setup", expired: false }] })), null);
// the newest run has no Mac (version branch), an older one has: the older one
assert.strictEqual(pickRun([run(9, "a"), run(8, "a")], "T1", world({ jobsOf: (id) => mac(id === 8 ? "success" : "skipped") })).id, 8);
console.log("reuse-dmg: ok");
