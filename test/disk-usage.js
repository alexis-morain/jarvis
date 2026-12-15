// Plain node check of #409: old update installers are deleted from the temporary folder (never a recent one,
// nor the one being installed), and the space used is counted once per category.
// Run: node test/disk-usage.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const du = require("../disk-usage");

(async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-disk-"));
  process.on("exit", () => { try { fs.rmSync(tmp, { recursive: true, force: true }); } catch (_) {} });
  const temp = path.join(tmp, "temp");
  fs.mkdirSync(temp);
  const put = (p, bytes, ageMin = 0) => {
    fs.mkdirSync(path.dirname(p), { recursive: true });
    fs.writeFileSync(p, Buffer.alloc(bytes));
    const t = new Date(Date.now() - ageMin * 60000);
    fs.utimesSync(p, t, t);
  };
  put(path.join(temp, "Jarvis-Setup-1.48.0.exe"), 1000, 600);
  put(path.join(temp, "Jarvis-Setup-1.49.0.exe"), 2000, 120);
  put(path.join(temp, "Jarvis-Setup-1.50.0.exe"), 3000, 1);     // the update that just started this Jarvis
  put(path.join(temp, "Jarvis-Setup-1.51.0.exe"), 4000, 600);   // the one being installed
  put(path.join(temp, "Other-Setup.exe"), 500, 600);
  put(path.join(temp, "jarvis-setup-notes.txt"), 10, 600);

  // ---- sizes per category, before the clean-up ----
  const app = path.join(tmp, "app"), data = path.join(tmp, "data");
  put(path.join(app, "server.js"), 100);
  put(path.join(data, "reglages.json"), 10);
  put(path.join(data, "whisper", "ggml-small.bin"), 5000);
  put(path.join(data, "reunions", "a", "reunion.json"), 50);
  put(path.join(tmp, "state", "Navigateur", "Default", "Cache", "x"), 700);
  const u = await du.usage({ app, data, notes: path.join(data, "reunions"), whisper: path.join(data, "whisper"), browser: path.join(tmp, "state", "Navigateur"), temp });
  const by = Object.fromEntries(u.rows.map((r) => [r.id, r.bytes]));
  assert.deepStrictEqual(by, { app: 100, whisper: 5000, notes: 50, browser: 700, data: 10, installers: 10000 });
  assert.strictEqual(u.total, 100 + 5000 + 50 + 700 + 10 + 10000, "each byte counted once");

  // a source install keeps its data in the app folder: one row, nothing counted twice
  const same = await du.usage({ app: data, data, notes: path.join(data, "reunions"), whisper: path.join(data, "whisper") });
  assert.deepStrictEqual(same.rows.map((r) => [r.id, r.bytes]), [["whisper", 5000], ["notes", 50], ["data", 10]]);

  // ---- the clean-up ----
  const r = du.cleanInstallers({ dir: temp, keep: "Jarvis-Setup-1.51.0.exe" });
  assert.deepStrictEqual(r, { removed: 2, bytes: 3000 });
  assert.deepStrictEqual(fs.readdirSync(temp).sort(), ["Jarvis-Setup-1.50.0.exe", "Jarvis-Setup-1.51.0.exe", "Other-Setup.exe", "jarvis-setup-notes.txt"]);
  // the button in the settings deletes the recent one too, never the one being installed
  assert.deepStrictEqual(du.cleanInstallers({ dir: temp, keep: "Jarvis-Setup-1.51.0.exe", keepRecentMs: 0 }), { removed: 1, bytes: 3000 });
  // a missing folder is not an error
  assert.deepStrictEqual(du.cleanInstallers({ dir: path.join(tmp, "nope") }), { removed: 0, bytes: 0 });
  console.log("disk-usage: ok");
})().catch((e) => { console.error(e); process.exit(1); });
