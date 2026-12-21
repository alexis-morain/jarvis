// The uninstaller's "delete the application data" (installer/hooks.nsh) on a made-up data folder: what goes, what stays.
// Needs makensis, which `tauri build` downloads: skipped where it is missing.
const { execFileSync } = require("child_process");
const fs = require("fs"), os = require("os"), path = require("path"), assert = require("assert");

const cache = path.join(process.env.LOCALAPPDATA || "", "tauri");
const makensis = process.platform === "win32" && fs.existsSync(cache)
  && fs.readdirSync(cache).map((d) => path.join(cache, d, "makensis.exe")).find((f) => fs.existsSync(f));
if (!makensis) { console.log("uninstall-data: skipped (no makensis)"); process.exit(0); }

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-uninstall-"));
const data = path.join(tmp, "data"), outside = path.join(tmp, "outside");
const put = (f) => { fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, "x"); };
function run(ticked, update) {
  fs.writeFileSync(path.join(tmp, "t.nsi"), `Unicode true
!include LogicLib.nsh
!define JARVIS_TEST
!define JARVIS_DATA "${data}"
!define JARVIS_BROWSER "${path.join(tmp, "browser")}"
!include "${path.join(__dirname, "..", "installer", "hooks.nsh")}"
Var DeleteAppDataCheckboxState
Var UpdateMode
Name t
OutFile "${path.join(tmp, "t.exe")}"
RequestExecutionLevel user
SilentInstall silent
Section
  StrCpy $DeleteAppDataCheckboxState ${ticked}
  StrCpy $UpdateMode ${update}
  !insertmacro NSIS_HOOK_POSTUNINSTALL
SectionEnd
`);
  execFileSync(makensis, ["/V2", "/WX", path.join(tmp, "t.nsi")], { stdio: "inherit", timeout: 60000 });
  execFileSync(path.join(tmp, "t.exe"), ["/S"], { timeout: 60000 });
}

try {
  for (const f of ["MES_CLES.txt", "reglages.json", ".astuce-vue", "dossier-notes.json", "sessions/a.json", "whisper/bin/w.exe", "reunions/r1/reunion.json", "harnais/claude-code/CLAUDE.md"]) put(path.join(data, f));
  fs.mkdirSync(path.join(data, "notes"));
  put(path.join(tmp, "browser", "Cookies"));
  put(path.join(outside, "mine.txt"));
  fs.symlinkSync(outside, path.join(data, "sessions", "link"), "junction");
  const all = fs.readdirSync(data).length;

  run(0, 0); assert.strictEqual(fs.readdirSync(data).length, all, "box not ticked: nothing goes");
  run(1, 1); assert.strictEqual(fs.readdirSync(data).length, all, "an update never deletes");
  run(1, 0);
  assert.deepStrictEqual(fs.readdirSync(data).sort(), ["dossier-notes.json", "harnais", "reunions"]);
  assert(fs.existsSync(path.join(data, "reunions", "r1", "reunion.json")));
  assert(fs.existsSync(path.join(data, "harnais", "claude-code", "CLAUDE.md")));
  assert(!fs.existsSync(path.join(tmp, "browser")));
  assert(fs.existsSync(path.join(outside, "mine.txt")), "a link's target is never emptied");
  console.log("uninstall-data: ok");
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
