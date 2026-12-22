# Installs Jarvis 1.63, then dist\Nemos-Desktop-Setup.exe over it: Jarvis must go, its data and its start with
# Windows must stay (hooks.nsh). It uninstalls the Jarvis of this computer: only for the CI.
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "This test replaces the installed Jarvis: it only runs in the CI." }

$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall"
$key = "$env:APPDATA\Jarvis\MES_CLES.txt"
function Install($file) {
  $p = Start-Process $file "/S" -PassThru
  if (-not $p.WaitForExit(120000)) { throw "$file did not finish" }
  if ($p.ExitCode -ne 0) { throw "$file failed: $($p.ExitCode)" }
}
function Check($ok, $what) { if (-not $ok) { throw "Failed: $what" }; Write-Host "ok: $what" }

gh release download v1.63.0 --repo $env:GITHUB_REPOSITORY --pattern Jarvis-Setup.exe --dir old
if ($LASTEXITCODE -ne 0) { throw "Jarvis 1.63 could not be downloaded" }
Install "old\Jarvis-Setup.exe"
Check (Test-Path "$uninstall\Jarvis") "Jarvis 1.63 is installed"
New-Item -ItemType Directory -Force (Split-Path $key) | Out-Null
Set-Content $key "kept"
if (-not (Test-Path $run)) { New-Item $run | Out-Null }
Set-ItemProperty $run "Jarvis" "`"$env:LOCALAPPDATA\Jarvis\Jarvis.exe`" --tray"

Install "dist\Nemos-Desktop-Setup.exe"
$exe = "$env:LOCALAPPDATA\Nemos Desktop\Nemos.exe"
Check (Test-Path $exe) "Nemos Desktop is installed"
Check (Test-Path "$uninstall\Nemos Desktop") "Windows lists Nemos Desktop"
Check (-not (Test-Path "$uninstall\Jarvis")) "Windows no longer lists Jarvis"
Check (-not (Test-Path "$env:LOCALAPPDATA\Jarvis\Jarvis.exe")) "the program of Jarvis is gone"
Check ((Get-Content $key) -eq "kept") "the data is still there"
$values = Get-ItemProperty $run
Check ($values."Nemos Desktop" -eq "`"$exe`" --tray") "Nemos Desktop starts with Windows"
Check (-not $values.Jarvis) "Jarvis no longer does"
