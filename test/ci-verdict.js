// Plain node check of #416: "Release dev to main" lets through a macOS job GitHub never found a machine for, in the
// test CI only; a real failure, a run cancelled by hand, or the same shortage in the release build still stop it.
// The jobs below copy the API answers of the runs seen on 14/12/2026. Run: node test/ci-verdict.js
const assert = require("assert");
const { verdict } = require("../.github/scripts/ci-verdict");

const ok = (name) => ({ name, conclusion: "success", runner_id: 12, steps: [{ name: "Set up job" }] });
const noMachine = { name: "macos", conclusion: "cancelled", runner_id: 0, steps: [] };
const macFailed = { name: "macos", conclusion: "failure", runner_id: 1000000060, steps: [{ name: "Set up job" }, { name: "Build" }] };
const done = (conclusion) => ({ status: "completed", conclusion });
const ci = (mac) => [ok("check"), ok("linux-deb"), ok("unix"), mac];

// success
assert.deepStrictEqual(verdict(done("success"), ci(ok("macos"))), { ok: true, abandoned: [], failed: [], reason: "success" });
// shortage in the test CI: the run ends "failure", macOS is abandoned with a warning, the release goes on
assert.deepStrictEqual(verdict(done("failure"), ci(noMachine)), { ok: true, abandoned: ["macos"], failed: [], reason: "macos abandoned" });
// a real macOS failure stops it
assert.strictEqual(verdict(done("failure"), ci(macFailed)).ok, false);
assert.deepStrictEqual(verdict(done("failure"), ci(macFailed)).failed, ["macos"]);
// another job that never started is not let through: only macOS is
assert.strictEqual(verdict(done("failure"), [ok("check"), { ...noMachine, name: "check" }, ok("macos")]).ok, false);
// a run cancelled by hand stops it, even with the same job shape
assert.deepStrictEqual(verdict(done("cancelled"), ci(noMachine)).reason, "cancelled");
assert.strictEqual(verdict(done("cancelled"), ci(noMachine)).ok, false);
// watch-macos gave up on macOS after 8 min and cancelled the run: abandoned, like GitHub's own 15 min shortage
const watch = (conclusion) => ({ name: "watch-macos", conclusion, runner_id: 13, steps: [{ name: "Set up job" }] });
assert.deepStrictEqual(verdict(done("cancelled"), [...ci(noMachine), watch("cancelled")]), { ok: true, abandoned: ["macos"], failed: [], reason: "macos abandoned" });
// with the watcher, a run cancelled by hand while another job ran still stops it
assert.strictEqual(verdict(done("cancelled"), [ok("check"), { ...noMachine, name: "unix" }, noMachine, watch("cancelled")]).ok, false);
// with the watcher, a cancel after macOS had started stops it
assert.strictEqual(verdict(done("cancelled"), [...ci({ ...macFailed, conclusion: "cancelled" }), watch("cancelled")]).ok, false);
// with the watcher and every job done: cancelled by hand with nothing left waiting
assert.strictEqual(verdict(done("cancelled"), [...ci(ok("macos")), watch("success")]).reason, "cancelled");
// the watcher is never taken for the macOS job
assert.strictEqual(verdict(done("success"), [...ci(ok("macos")), watch("success")]).ok, true);
// a shortage plus a real failure elsewhere: stopped
assert.strictEqual(verdict(done("failure"), [{ ...ok("check"), conclusion: "failure" }, noMachine]).ok, false);
// not finished
assert.strictEqual(verdict({ status: "in_progress", conclusion: null }, ci(ok("macos"))).ok, false);
// the release build: macOS stays required, a shortage stops it with its own reason (for the clear message)
const r = verdict(done("failure"), [ok("windows"), ok("linux"), noMachine, { name: "publish", conclusion: "skipped", runner_id: 0, steps: [] }], { release: true });
assert.deepStrictEqual(r, { ok: false, abandoned: ["macos"], failed: [], reason: "macos shortage" });
assert.strictEqual(verdict(done("success"), [ok("windows"), ok("macos"), ok("linux"), ok("publish")], { release: true }).ok, true);
console.log("ci-verdict: ok");
