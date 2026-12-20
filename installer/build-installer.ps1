$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$build = Join-Path $root 'build'
$dist = Join-Path $root 'dist'
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'

Remove-Item $build -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $build, $dist | Out-Null
$ico = Join-Path $build 'jarvis.ico'

Write-Host '1/4 Node.js...'
# Jarvis ships its own node.exe, so nobody has to install Node.js. The download is checked against installer/node-runtime.txt.
$pin = Get-Content (Join-Path $PSScriptRoot 'node-runtime.txt') | Where-Object { $_ -and -not $_.StartsWith('#') }
$nodeVersion = $pin[0].Trim()
$nodeName = "node-$nodeVersion-win-x64"
$nodeSum = (($pin | Where-Object { $_ -match "\s$nodeName\.zip$" }) -split '\s+')[0]
if (-not $nodeSum) { throw "No checksum for $nodeName.zip in node-runtime.txt." }
$nodeZip = Join-Path ([IO.Path]::GetTempPath()) "$nodeName.zip"
# plain .NET rather than Get-FileHash / Invoke-WebRequest, which are missing when PowerShell 7 starts this script
function Get-Sha256([string]$file) {
  $sha = [Security.Cryptography.SHA256]::Create(); $f = [IO.File]::OpenRead($file)
  try { return ([BitConverter]::ToString($sha.ComputeHash($f)) -replace '-', '').ToLower() } finally { $f.Dispose(); $sha.Dispose() }
}
if (-not (Test-Path $nodeZip) -or (Get-Sha256 $nodeZip) -ne $nodeSum) {
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  (New-Object Net.WebClient).DownloadFile("https://nodejs.org/dist/$nodeVersion/$nodeName.zip", $nodeZip)
}
if ((Get-Sha256 $nodeZip) -ne $nodeSum) { throw "The Node.js download doesn't match node-runtime.txt." }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($nodeZip)
try {
  foreach ($name in 'node.exe', 'LICENSE') {
    $entry = $zip.GetEntry("$nodeName/$name")
    $in = $entry.Open()
    $out = [IO.File]::Create((Join-Path $build "node-$name.gz"))
    $gz = New-Object IO.Compression.GZipStream($out, [IO.Compression.CompressionLevel]::Optimal)
    try { $in.CopyTo($gz) } finally { $gz.Dispose(); $out.Dispose(); $in.Dispose() }
  }
} finally { $zip.Dispose() }

Write-Host '2/4 Icon...'
& (Join-Path $PSScriptRoot 'make-icon.ps1') -Out $ico -PngDir (Join-Path $root 'public')

Write-Host '3/4 Jarvis.exe...'
& $csc /nologo /target:winexe /optimize+ "/win32icon:$ico" `
  /r:System.Windows.Forms.dll /r:System.Management.dll /r:System.Web.Extensions.dll /r:System.Speech.dll `
  "/lib:$(Split-Path $csc)\WPF" /r:UIAutomationClient.dll /r:UIAutomationTypes.dll /r:WindowsBase.dll `
  "/out:$build\Jarvis.exe" (Join-Path $PSScriptRoot 'Launcher.cs') (Join-Path $PSScriptRoot 'Actions.cs') (Join-Path $PSScriptRoot 'Assistant.cs') (Join-Path $PSScriptRoot 'Theme.cs')
if ($LASTEXITCODE -ne 0) { throw 'Compiling Jarvis.exe failed.' }
# the terminals of the App Code (ConPTY)
& $csc /nologo /target:exe /platform:x64 /optimize+ "/win32icon:$ico" "/out:$build\jarvis-pty.exe" (Join-Path $PSScriptRoot 'Pty.cs')
if ($LASTEXITCODE -ne 0) { throw 'Compiling jarvis-pty.exe failed.' }

Write-Host '4/4 Jarvis-Setup.exe...'
$res = @(
  "/resource:$build\Jarvis.exe,Jarvis.exe",
  "/resource:$ico,jarvis.ico",
  "/resource:$build\node-node.exe.gz,node.exe.gz",
  "/resource:$build\node-LICENSE.gz,node-LICENSE.gz",
  "/resource:$root\server.js,server.js",
  "/resource:$root\agenda.js,agenda.js",
  "/resource:$root\meetings.js,meetings.js",
  "/resource:$root\meeting-context.js,meeting-context.js",
  "/resource:$root\memory.js,memory.js",
  "/resource:$root\history-search.js,history-search.js",
  "/resource:$root\turns.js,turns.js",
  "/resource:$root\ollama.js,ollama.js",
  "/resource:$root\backup.js,backup.js",
  "/resource:$root\gesture-risk.js,gesture-risk.js",
  "/resource:$root\quick-orders.js,quick-orders.js",
  "/resource:$root\notify.js,notify.js",
  "/resource:$root\mood.js,mood.js",
  "/resource:$root\mission.js,mission.js",
  "/resource:$root\activity.js,activity.js",
  "/resource:$root\history-summary.js,history-summary.js",
  "/resource:$root\skills-store.js,skills-store.js",
  "/resource:$root\learning.js,learning.js",
  "/resource:$root\transcribe.js,transcribe.js",
  "/resource:$root\stt-live.js,stt-live.js",
  "/resource:$root\updater.js,updater.js",
  "/resource:$root\disk-usage.js,disk-usage.js",
  "/resource:$root\recorder.js,recorder.js",
  "/resource:$root\stt.js,stt.js",
  "/resource:$root\native-speech.js,native-speech.js",
  "/resource:$root\summary.js,summary.js",
  "/resource:$root\providers.js,providers.js",
  "/resource:$root\connector.js,connector.js",
  "/resource:$root\tools.js,tools.js",
  "/resource:$root\focus.js,focus.js",
  "/resource:$root\stats.js,stats.js",
  "/resource:$root\usage-counter.js,usage-counter.js",
  "/resource:$root\feedback.js,feedback.js",
  "/resource:$root\profile-source.js,profile-source.js",
  "/resource:$root\prompts.js,prompts.js",
  "/resource:$root\dictionary-store.js,dictionary-store.js",
  "/resource:$root\local-tools.js,local-tools.js",
  "/resource:$root\local-files.js,local-files.js",
  "/resource:$root\local-shell.js,local-shell.js",
  "/resource:$root\browser-pilot.js,browser-pilot.js",
  "/resource:$root\mcp.js,mcp.js",
  "/resource:$root\mcp-client.js,mcp-client.js",
  "/resource:$root\mcp-oauth.js,mcp-oauth.js",
  "/resource:$root\notion-mcp.js,notion-mcp.js",
  "/resource:$root\services.js,services.js",
  "/resource:$root\mcp-import.js,mcp-import.js",
  "/resource:$root\agents.js,agents.js",
  "/resource:$root\casquettes.js,casquettes.js",
  "/resource:$root\clarify.js,clarify.js",
  "/resource:$root\public\actions.js,actions.js",
  "/resource:$root\public\index.html,index.html",
  "/resource:$root\public\style.css,style.css",
  "/resource:$root\public\app.js,app.js",
  "/resource:$root\public\native-speech.js,public-native-speech.js",
  "/resource:$root\public\turn-ui.js,turn-ui.js",
  "/resource:$root\public\local-models-ui.js,local-models-ui.js",
  "/resource:$root\public\backup-ui.js,backup-ui.js",
  "/resource:$root\public\activity-ui.js,activity-ui.js",
  "/resource:$root\public\sphere.js,sphere.js",
  "/resource:$root\public\notes.js,notes.js",
  "/resource:$root\public\learn-card.js,learn-card.js",
  "/resource:$root\public\memory-ui.js,memory-ui.js",
  "/resource:$root\public\home.js,home.js",
  "/resource:$root\public\identity.js,identity.js",
  "/resource:$root\public\agent-picker.js,agent-picker.js",
  "/resource:$root\public\wake-words.js,wake-words.js",
  "/resource:$root\public\app-launch.js,app-launch.js",
  "/resource:$root\public\focus-ui.js,focus-ui.js",
  "/resource:$root\public\templates-ui.js,templates-ui.js",
  "/resource:$root\public\tools-ui.js,tools-ui.js",
  "/resource:$root\public\agents-ui.js,agents-ui.js",
  "/resource:$root\public\frontmatter.js,frontmatter.js",
  "/resource:$root\public\ask-card.js,ask-card.js",
  "/resource:$root\public\harnais-ui.js,harnais-ui.js",
  "/resource:$root\public\code.js,code.js",
  "/resource:$root\public\modals.js,modals.js",
  "/resource:$root\public\xterm.js,xterm.js",
  "/resource:$root\public\xterm-fit.js,xterm-fit.js",
  "/resource:$root\public\xterm.css,xterm.css",
  "/resource:$root\public\proposal-card.js,proposal-card.js",
  "/resource:$root\public\connect-card.js,connect-card.js",
  "/resource:$root\public\casquettes-ui.js,casquettes-ui.js",
  "/resource:$root\public\mail-ui.js,mail-ui.js",
  "/resource:$root\public\connectors.js,connectors.js",
  "/resource:$root\public\meeting-send.js,meeting-send.js",
  "/resource:$root\public\service-logos.js,service-logos.js",
  "/resource:$root\public\services-catalog.js,services-catalog.js",
  "/resource:$root\public\mcp-ui.js,mcp-ui.js",
  "/resource:$root\public\learning-ui.js,learning-ui.js",
  "/resource:$root\public\notify-ui.js,notify-ui.js",
  "/resource:$root\public\welcome.js,welcome.js",
  "/resource:$root\public\tutorial.js,tutorial.js",
  "/resource:$root\public\stats-ui.js,stats-ui.js",
  "/resource:$root\public\feedback-ui.js,feedback-ui.js",
  "/resource:$root\public\tips.js,tips.js",
  "/resource:$root\public\donate.js,donate.js",
  "/resource:$root\public\dictionary.js,dictionary.js",
  "/resource:$root\public\i18n.js,i18n.js",
  "/resource:$root\public\i18n-es.js,i18n-es.js",
  "/resource:$root\public\i18n-de.js,i18n-de.js",
  "/resource:$root\public\i18n-it.js,i18n-it.js",
  "/resource:$root\public\i18n-pt.js,i18n-pt.js",
  "/resource:$root\public\i18n-ru.js,i18n-ru.js",
  "/resource:$root\public\i18n-zh.js,i18n-zh.js",
  "/resource:$root\public\i18n-ja.js,i18n-ja.js",
  "/resource:$root\public\i18n-hi.js,i18n-hi.js",
  "/resource:$root\public\i18n-bn.js,i18n-bn.js",
  "/resource:$root\public\i18n-ar.js,i18n-ar.js",
  "/resource:$root\languages.js,languages.js",
  "/resource:$root\mailer.js,mailer.js",
  "/resource:$root\connectors-store.js,connectors-store.js",
  "/resource:$root\machine.js,machine.js",
  "/resource:$root\public\ai-catalog.js,ai-catalog.js",
  "/resource:$root\public\ai-setup.js,ai-setup.js",
  "/resource:$root\public\rich-select.js,rich-select.js",
  "/resource:$root\chain.js,chain.js",
  "/resource:$root\public\chain-ui.js,chain-ui.js",
  "/resource:$root\shortcuts.js,shortcuts.js",
  "/resource:$root\assistant.js,assistant.js",
  "/resource:$root\window-context.js,window-context.js",
  "/resource:$root\public\assistant.html,assistant.html",
  "/resource:$root\public\assistant-ui.js,assistant-ui.js",
  "/resource:$root\attachments.js,attachments.js",
  "/resource:$root\public\attach-ui.js,attach-ui.js",
  "/resource:$root\public\shortcuts-ui.js,shortcuts-ui.js",
  "/resource:$root\public\platform.js,platform.js",
  "/resource:$root\open-url.js,open-url.js",
  "/resource:$root\claude-agents.js,claude-agents.js",
  "/resource:$root\harnais-store.js,harnais-store.js",
  "/resource:$root\app-code.js,app-code.js",
  "/resource:$root\code-sessions.js,code-sessions.js",
  "/resource:$root\code-terminal.js,code-terminal.js",
  "/resource:$root\github.js,github.js",
  "/resource:$build\jarvis-pty.exe,jarvis-pty.exe",
  "/resource:$root\public\manifest.webmanifest,manifest.webmanifest",
  "/resource:$root\public\icon-192.png,icon-192.png",
  "/resource:$root\public\icon-512.png,icon-512.png",
  "/resource:$root\public\icon-assistant-192.png,icon-assistant-192.png",
  "/resource:$root\public\logos\gemini.svg,logo-gemini.svg",
  "/resource:$root\public\logos\openai.svg,logo-openai.svg",
  "/resource:$root\public\logos\claude.svg,logo-claude.svg",
  "/resource:$root\public\logos\mistral.svg,logo-mistral.svg",
  "/resource:$root\public\logos\groq.svg,logo-groq.svg",
  "/resource:$root\public\logos\openrouter.svg,logo-openrouter.svg",
  "/resource:$root\public\logos\ollama.svg,logo-ollama.svg",
  "/resource:$root\public\logos\other.svg,logo-other.svg",
  "/resource:$root\public\logos\pc.svg,logo-pc.svg",
  "/resource:$root\public\logos\chrome.svg,logo-chrome.svg",
  "/resource:$root\public\logos\CREDITS.md,logos-CREDITS.md"
)
$target = Join-Path $dist 'Jarvis-Setup.exe'
& $csc /nologo /target:winexe /optimize+ "/win32icon:$ico" `
  /r:System.Windows.Forms.dll /r:System.Management.dll /r:System.Drawing.dll /r:Microsoft.CSharp.dll /r:System.Core.dll `
  @res "/out:$target" (Join-Path $PSScriptRoot 'Setup.cs') (Join-Path $PSScriptRoot 'Theme.cs')
if ($LASTEXITCODE -ne 0) { throw 'Compiling the installer failed.' }

Write-Host "Done: $target"
