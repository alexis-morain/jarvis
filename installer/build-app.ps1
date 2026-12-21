# Builds the Jarvis desktop app (Tauri v2) and its Windows installer.
# The app embeds the Rust server and the page of public/: Node and the C# launcher are not needed.
$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root "rust\crates\jarvis-tauri"

if (-not (Get-Command cargo-tauri -ErrorAction SilentlyContinue)) {
  Write-Host "Installing the Tauri CLI..."
  cargo install tauri-cli --version "^2"
}

Push-Location $app
try {
  cargo tauri build --bundles nsis
  $out = Join-Path $root "dist"
  New-Item -ItemType Directory -Force $out | Out-Null
  $setup = Get-ChildItem "target\release\bundle\nsis\*.exe" | Select-Object -First 1
  if (-not $setup) { throw "The NSIS installer was not produced." }
  Copy-Item $setup.FullName (Join-Path $out "Jarvis-Setup.exe") -Force
  Write-Host "Installer: dist\Jarvis-Setup.exe"
} finally {
  Pop-Location
}
