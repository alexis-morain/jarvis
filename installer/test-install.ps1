# Installs dist\Nemos-Desktop-Setup.exe on a computer that never had it: only for the CI.
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "This test installs Nemos Desktop: it only runs in the CI." }
function Check($ok, $what) { if (-not $ok) { throw "Failed: $what" }; Write-Host "ok: $what" }

$p = Start-Process "dist\Nemos-Desktop-Setup.exe" "/S" -PassThru
if (-not $p.WaitForExit(120000)) { throw "the installer did not finish" }
Check ($p.ExitCode -eq 0) "the installer succeeds"
Check (Test-Path "$env:LOCALAPPDATA\Nemos\Nemos.exe") "Nemos Desktop is in its folder"
Check (Test-Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Nemos Desktop") "Windows lists Nemos Desktop"
