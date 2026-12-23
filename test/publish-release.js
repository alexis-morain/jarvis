// The .dmg.sig of a release is always the signature of the .dmg it publishes (.github/scripts/publish-release.sh,
// #651). Fake gh and npx: nothing leaves the machine.
const assert = require("assert");
const { execFileSync } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");

if (process.platform === "win32") { console.log("publish-release: skipped (no sh)"); process.exit(0); }

const script = path.join(__dirname, "..", ".github", "scripts", "publish-release.sh");
const DMG = "Nemos-Desktop-macOS.dmg";

// Runs the script in an empty release folder; returns the gh calls that change the release.
function run(action, { built, key, previousSig, signerFails }) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "publish-"));
  const bin = path.join(dir, "bin"), dist = path.join(dir, "dist");
  fs.mkdirSync(bin);
  fs.mkdirSync(dist);
  for (const f of ["Nemos-Desktop-Setup.exe", "Nemos-Desktop-Linux-x64.deb", ...(built ? [DMG] : [])]) fs.writeFileSync(path.join(dist, f), "new");
  const fake = (name, body) => fs.writeFileSync(path.join(bin, name), "#!/bin/sh\n" + body, { mode: 0o755 });
  fake("gh", `case "$2" in
  view) case "$*" in *tagName*) echo v1.0.0 ;; esac ;;
  download)
    case "$*" in *"--pattern ${DMG}.sig"*) [ -n "${previousSig ? 1 : ""}" ] || exit 1; f=${DMG}.sig ;; *"--pattern ${DMG}"*) f=${DMG} ;; *) exit 1 ;; esac
    mkdir -p dist/previous; echo old >"dist/previous/$f" ;;
  *) echo "$*" >>calls ;;
esac
`);
  // the last argument is the file to sign
  fake("npx", signerFails ? "exit 1\n" : `for f; do :; done; echo signed >"$f.sig"\n`);
  const env = { ...process.env, PATH: bin + path.delimiter + process.env.PATH, TAURI_SIGNING_PRIVATE_KEY: key ? "k" : "" };
  execFileSync("sh", [script, action, "v1.1.0"], { cwd: dir, env, stdio: "pipe" });
  const calls = fs.readFileSync(path.join(dir, "calls"), "utf8").trim().split("\n");
  fs.rmSync(dir, { recursive: true, force: true });
  return calls;
}

const assets = (calls) => calls.find((c) => c.startsWith("release create")).split(" ");
const sigs = (calls) => assets(calls).filter((a) => a.endsWith(".sig"));

assert.deepStrictEqual(sigs(run("create", { built: true, key: true })), [`dist/${DMG}.sig`]);
// a fork without the secret, or a signer that fails, still publishes
assert.deepStrictEqual(sigs(run("create", { built: true })), []);
assert.deepStrictEqual(sigs(run("create", { built: true, key: true, signerFails: true })), []);
// a reused .dmg goes with its own signature, or none: it is never signed again
assert.deepStrictEqual(sigs(run("create", { key: true, previousSig: true })), [`dist/previous/${DMG}.sig`]);
assert.deepStrictEqual(sigs(run("create", { key: true })), []);

// replacing the .dmg: the old signature goes first, the new one comes after the new file
const replaced = run("macos", { built: true, key: true }).filter((c) => c.includes(DMG));
assert.deepStrictEqual(replaced, [
  `release delete-asset v1.1.0 ${DMG}.sig --yes`,
  `release upload v1.1.0 dist/${DMG} --clobber`,
  `release upload v1.1.0 dist/${DMG}.sig --clobber`,
]);
assert.ok(!run("macos", { built: true }).some((c) => c.startsWith("release upload") && c.includes(".sig")));
console.log("OK: publish-release");
