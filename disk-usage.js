// What Jarvis keeps on the disk (#409): old update installers to clean up, and the space used per category.
// Kept apart from server.js so the tests can run it on a temporary folder.
const fs = require("fs");
const path = require("path");

const INSTALLER = /^Jarvis-Setup-.*\.exe$/i;
// An installer this recent may still be running (the update that started this Jarvis): left for the next start.
const KEEP_RECENT = 30 * 60 * 1000;

// Deletes the Jarvis-Setup-*.exe left in the temporary folder by one-click updates (about 40 MB each).
// keep: a file name never to delete (the update being installed right now).
function cleanInstallers({ dir, keep = "", now = Date.now(), keepRecentMs = KEEP_RECENT } = {}) {
  const out = { removed: 0, bytes: 0 };
  let names = [];
  try { names = fs.readdirSync(dir); } catch (_) { return out; }
  for (const name of names) {
    if (!INSTALLER.test(name) || name === keep) continue;
    const file = path.join(dir, name);
    try {
      const st = fs.statSync(file);
      if (!st.isFile() || now - st.mtimeMs < keepRecentMs) continue;
      fs.unlinkSync(file);   // still running or held by an antivirus: it fails, and is retried at the next start
      out.removed++;
      out.bytes += st.size;
    } catch (_) {}
  }
  return out;
}

// Size of a folder, without following links; stops counting after maxEntries so a huge folder cannot freeze the server.
async function folderSize(dir, { skip = [], maxEntries = 200000 } = {}) {
  let bytes = 0, files = 0, entries = 0, partial = false;
  const stack = [dir];
  const skipped = skip.map((d) => path.resolve(d).toLowerCase());
  while (stack.length) {
    const d = stack.pop();
    if (skipped.includes(path.resolve(d).toLowerCase())) continue;
    let list;
    try { list = await fs.promises.readdir(d, { withFileTypes: true }); } catch (_) { continue; }
    for (const e of list) {
      if (++entries > maxEntries) { partial = true; stack.length = 0; break; }
      const p = path.join(d, e.name);
      if (e.isDirectory()) stack.push(p);
      else if (e.isFile()) { try { bytes += (await fs.promises.stat(p)).size; files++; } catch (_) {} }
    }
  }
  return { bytes, files, partial };
}

async function installersSize(dir) {
  let bytes = 0, files = 0;
  let names = [];
  try { names = await fs.promises.readdir(dir); } catch (_) { return { bytes, files }; }
  for (const n of names) if (INSTALLER.test(n)) { try { bytes += (await fs.promises.stat(path.join(dir, n))).size; files++; } catch (_) {} }
  return { bytes, files };
}

// places: { app, data, notes, whisper, browser, temp }: the folders of this computer (server.js knows them).
// Each category is measured once: the data folder without the notes and whisper folders inside it.
async function usage(places) {
  const rows = [];
  const add = async (id, dir, opts) => { if (dir && fs.existsSync(dir)) rows.push({ id, dir, ...(await folderSize(dir, opts)) }); };
  // a source install keeps its data in the app folder: then one row, "data", counts both
  const same = places.app && places.data && path.resolve(places.app).toLowerCase() === path.resolve(places.data).toLowerCase();
  if (!same) await add("app", places.app, { skip: [places.data, places.notes, places.whisper].filter(Boolean) });
  await add("whisper", places.whisper);
  await add("notes", places.notes);
  await add("browser", places.browser);
  await add("data", places.data, { skip: [places.notes, places.whisper, places.browser].filter(Boolean) });
  if (places.temp) { const t = await installersSize(places.temp); if (t.files) rows.push({ id: "installers", dir: places.temp, ...t }); }
  return { rows, total: rows.reduce((n, r) => n + r.bytes, 0) };
}

module.exports = { cleanInstallers, folderSize, usage, INSTALLER };
