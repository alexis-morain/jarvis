// Fills the package manager templates for one release, from its SHA256SUMS.txt (#653).
//   node packaging/render.js <version> <SHA256SUMS.txt> <outDir> [winget|homebrew|aur ...]
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");

// what each channel writes, and which release files it needs the sums of
const CHANNELS = {
  winget: ["", ".installer", ".locale.en-US", ".locale.fr-FR"].map((s) => `Nemos.NemosDesktop${s}.yaml`),
  homebrew: ["Casks/nemos-desktop.rb", "README.md"],
  aur: ["PKGBUILD", ".SRCINFO"],
};
const ASSETS = {
  SHA256_WINDOWS: "Nemos-Desktop-Setup.exe",
  SHA256_MACOS: "Nemos-Desktop-macOS.dmg",
  SHA256_LINUX_X64: "Nemos-Desktop-Linux-x64.deb",
  SHA256_LINUX_ARM64: "Nemos-Desktop-Linux-arm64.deb",
};

function render(version, sums, outDir, channels = Object.keys(CHANNELS)) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`Not a release version: ${version}`);
  const hashes = new Map([...sums.matchAll(/^([0-9a-f]{64}) [ *](.+?)\r?$/gim)].map((m) => [m[2], m[1].toLowerCase()]));
  // the sum of the file GitHub serves, whatever line endings the checkout used
  const license = fs.readFileSync(path.join(__dirname, "..", "LICENSE"), "utf8").replace(/\r\n/g, "\n");
  const values = { VERSION: version, SHA256_LICENSE: crypto.createHash("sha256").update(license).digest("hex") };
  for (const [key, file] of Object.entries(ASSETS)) values[key] = hashes.get(file);
  for (const channel of channels) {
    if (!CHANNELS[channel]) throw new Error(`Unknown channel: ${channel}`);
    for (const file of CHANNELS[channel]) {
      const text = fs.readFileSync(path.join(__dirname, channel, file), "utf8").replace(/\{\{(\w+)\}\}/g, (_, key) => {
        if (!values[key]) throw new Error(`No value for ${key} (${ASSETS[key] || "unknown"}) in ${channel}/${file}`);
        return values[key];
      });
      const out = path.join(outDir, channel, file);
      fs.mkdirSync(path.dirname(out), { recursive: true });
      fs.writeFileSync(out, text);
    }
  }
}

if (require.main === module) {
  const [version, sums, outDir, ...channels] = process.argv.slice(2);
  if (!outDir) { console.error("usage: render.js <version> <SHA256SUMS.txt> <outDir> [winget|homebrew|aur ...]"); process.exit(2); }
  render(version.replace(/^v/, ""), fs.readFileSync(sums, "utf8"), outDir, channels.length ? channels : undefined);
}
module.exports = { render, CHANNELS };
