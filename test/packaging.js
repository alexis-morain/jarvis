// The package manager files of a release (#653): filled from SHA256SUMS.txt, and sent only when they are right.
// Fake gh and git: nothing leaves the machine.
const assert = require("assert");
const { execFileSync } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { render, CHANNELS } = require("../packaging/render");
const { verdict } = require("../.github/scripts/ci-verdict");

const root = path.join(__dirname, "..");
const read = (...p) => fs.readFileSync(path.join(...p), "utf8");
const tauri = JSON.parse(read(root, "rust/crates/nemos-tauri/tauri.conf.json"));
const sum = (c) => c.repeat(64);
const sums = [["a", "Setup.exe"], ["b", "Linux-x64.deb"], ["c", "Linux-arm64.deb"], ["d", "macOS.dmg"]]
  .map(([c, f]) => `${sum(c)}  Nemos-Desktop-${f}\n`).join("");
const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), "packaging-"));

const out = tmp();
render("9.8.7", sums, out);
for (const [channel, files] of Object.entries(CHANNELS)) {
  for (const file of files) assert(!/\{\{|\}\}/.test(read(out, channel, file)), `${file}: placeholder left`);
}

const installer = read(out, "winget", "Nemos.NemosDesktop.installer.yaml");
assert(installer.includes("releases/download/v9.8.7/Nemos-Desktop-Setup.exe") && installer.includes(sum("a")));
assert(!installer.includes("latest/download"));
assert(installer.includes(`ProductCode: ${tauri.productName}\n`), "the uninstall key is named after the product");

const cask = read(out, "homebrew", "Casks/nemos-desktop.rb");
assert(cask.includes('version "9.8.7"') && cask.includes(`sha256 "${sum("d")}"`));
assert(cask.includes(`app "${tauri.productName}.app"`) && cask.includes(tauri.identifier));
const mac = JSON.parse(read(root, "rust/crates/nemos-tauri/tauri.macos.conf.json")).bundle.macOS.minimumSystemVersion;
assert.strictEqual(mac, "12.0", "update depends_on macos in the cask");
assert(cask.includes("depends_on macos: :monterey"));
assert(!/trash:[^\]]*data\/(harnais|reunions|notes)\b/.test(cask), "zap must keep notes and code folders");

// .SRCINFO is written by hand (no makepkg here): it must say what PKGBUILD says
const pkgbuild = read(out, "aur", "PKGBUILD");
const info = read(out, "aur", ".SRCINFO");
const array = (name) => {
  const body = pkgbuild.match(new RegExp(`^${name}=\\(([^)]*)\\)`, "m"))[1];
  return [...body.matchAll(/'([^']*)'|"([^"]*)"/g)].map((m) => (m[1] ?? m[2])
    .replace(/\$url/g, "https://github.com/nemos-suite/nemos-desktop").replace(/\$pkgver/g, "9.8.7"));
};
for (const name of ["arch", "license", "depends", "optdepends", "provides", "conflicts", "options", "source",
  "source_x86_64", "source_aarch64", "sha256sums", "sha256sums_x86_64", "sha256sums_aarch64"]) {
  const listed = [...info.matchAll(new RegExp(`^\\t${name} = (.*)$`, "gm"))].map((m) => m[1]);
  assert.deepStrictEqual(listed, array(name), `.SRCINFO: ${name}`);
}
assert(info.includes("pkgver = 9.8.7") && array("sha256sums_aarch64")[0] === sum("c"));

assert.throws(() => render("9.8", sums, tmp()), /version/);
// a release without the arm64 package: no AUR files, but winget still goes
const x64Only = sums.replace(/.*arm64.*\n/, "");
assert.throws(() => render("9.8.7", x64Only, tmp(), ["aur"]), /SHA256_LINUX_ARM64/);
render("9.8.7", x64Only, tmp(), ["winget"]);

// a failed package job does not fail the release
const jobs = [{ name: "publish", conclusion: "success" }, { name: "packages-aur", conclusion: "failure" }];
assert(verdict({ status: "completed", conclusion: "success" }, jobs, { release: true }).ok);

if (process.platform === "win32") { console.log("packaging: ok (publish script skipped, no sh)"); process.exit(0); }

// Runs publish-packages.sh with a fake release; returns what it printed and what it pushed.
function publish(channel, { latest = "v9.8.7", label = "", dmg = "dmg" } = {}) {
  const dir = tmp(), bin = path.join(dir, "bin");
  fs.mkdirSync(bin);
  const hash = require("crypto").createHash("sha256").update("dmg\n").digest("hex");
  fs.writeFileSync(path.join(dir, "sums"), sums.replace(sum("d"), hash));
  const fake = (name, body) => fs.writeFileSync(path.join(bin, name), "#!/bin/sh\n" + body, { mode: 0o755 });
  fake("gh", `case "$*" in
  *"--json tagName"*) echo ${latest} ;;
  *"--json assets"*) echo "${label}" ;;
  *"--pattern SHA256SUMS.txt"*) cp sums packages-out/SHA256SUMS.txt ;;
  *"--pattern Nemos-Desktop-macOS.dmg"*) echo ${dmg} >packages-out/Nemos-Desktop-macOS.dmg ;;
esac
`);
  fake("git", `case "$*" in
  *clone*) for last; do :; done; mkdir -p "$last" ;;
  *symbolic-ref*) echo main ;;
  *"diff --cached"*) exit 1 ;;
  *push*) echo "$*" >>pushed ;;
esac
`);
  fake("sha256sum", "exec " + (process.platform === "darwin" ? "shasum -a 256" : "/usr/bin/sha256sum") + ' "$@"\n');
  let status = 0, output = "";
  try {
    output = execFileSync("sh", [path.join(root, ".github/scripts/publish-packages.sh"), channel, "v9.8.7"], {
      cwd: dir, encoding: "utf8", stdio: "pipe",
      env: { PATH: `${bin}:${process.env.PATH}`, PACKAGES_TOKEN: "secret-token", AUR_SSH_KEY: "secret-key" },
    });
  } catch (e) { status = e.status; output = e.stdout + e.stderr; }
  assert(!/secret-(token|key)/.test(output), "a secret was printed");
  const pushed = fs.existsSync(path.join(dir, "pushed")) ? read(dir, "pushed") : "";
  return { status, output, pushed };
}

assert(publish("homebrew").pushed.includes("HEAD:main"));
assert(publish("aur").pushed.includes("HEAD:master"));
let r = publish("homebrew", { label: "Nemos-Desktop-macOS.dmg (9.8.6)" });
assert(r.status === 0 && !r.pushed && /earlier version/.test(r.output), "a reused .dmg must not reach the cask");
r = publish("homebrew", { dmg: "other" });
assert(r.status !== 0 && !r.pushed, "a wrong sum must not reach the cask");
r = publish("aur", { latest: "v9.9.0" });
assert(r.status === 0 && !r.pushed, "an older release must not replace a newer package");

console.log("packaging: ok");
