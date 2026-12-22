# Builds the Nemos desktop app (Tauri v2) and its Windows installer.
# The app embeds the Rust server and the page of public/: Node and the C# launcher are not needed.
$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root "rust\crates\jarvis-tauri"

Push-Location $app
try {
  # the prebuilt CLI: compiling it with cargo install takes 8 minutes (#620)
  npx --yes "@tauri-apps/cli@2" build --bundles nsis
  if ($LASTEXITCODE -ne 0) { throw "The build failed." }
  $out = Join-Path $root "dist"
  New-Item -ItemType Directory -Force $out | Out-Null
  # the newest: a local build keeps the installers of the versions before
  $setup = Get-ChildItem "target\release\bundle\nsis\*.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
  if (-not $setup) { throw "The NSIS installer was not produced." }
  Copy-Item $setup.FullName (Join-Path $out "Nemos-Desktop-Setup.exe") -Force
  Write-Host "Installer: dist\Nemos-Desktop-Setup.exe"
} finally {
  Pop-Location
}
