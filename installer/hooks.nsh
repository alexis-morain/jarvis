; Run by Tauri's Windows installer. Up to 1.60, Jarvis was a C# launcher (Jarvis.exe) with its own Node and a
; Chrome window: they are stopped and removed here, or the shortcuts would keep opening them and hold the port.
; The user's data is in %APPDATA%\Jarvis: installing never touches it, uninstalling only does when the user
; ticks the box.

!macro NSIS_HOOK_PREINSTALL
  ; the programs run from the installation folder, and the Chrome windows that use Jarvis's own profile
  nsExec::Exec `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-CimInstance Win32_Process | Where-Object { $$_.ExecutablePath -like ($$env:LOCALAPPDATA + '\Programs\Jarvis\*') -or (($$_.Name -eq 'chrome.exe' -or $$_.Name -eq 'msedge.exe') -and $$_.CommandLine -like '*\Jarvis\Navigateur*') } | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force -ErrorAction SilentlyContinue }"`
  Pop $0
  Sleep 500
  ${If} ${FileExists} "$INSTDIR\server.js"
    Delete "$INSTDIR\*.js"
    Delete "$INSTDIR\jarvis.ico"
    Delete "$INSTDIR\jarvis-pty.exe"
    RMDir /r "$INSTDIR\node"
    RMDir /r "$INSTDIR\public"
  ${EndIf}
  ; the name of the program in 1.61.0
  Delete "$INSTDIR\jarvis-tauri.exe"
!macroend

!define /ifndef JARVIS_DATA "$APPDATA\Jarvis"
!define /ifndef JARVIS_BROWSER "$LOCALAPPDATA\Jarvis\Navigateur"

; Tauri's "delete the application data" only knows its own folder: without this, the keys and the settings stayed
; and the welcome guide never came back. Kept: the meeting notes, and the code apps' folders, which are the real
; ones (~/.claude may be a link to them).
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !ifndef JARVIS_TEST
      ; the speech engine and the piloted browser can outlive Jarvis and hold their files
      nsExec::Exec `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-CimInstance Win32_Process | Where-Object { $$_.ExecutablePath -like ($$env:APPDATA + '\Jarvis\whisper\*') -or (($$_.Name -eq 'chrome.exe' -or $$_.Name -eq 'msedge.exe') -and $$_.CommandLine -like '*\Jarvis\Navigateur*') } | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force -ErrorAction SilentlyContinue }"`
      Pop $0
      Sleep 500
    !endif
    ; not RMDir /r: it goes through folder links and would empty the folders behind them
    nsExec::Exec `"$SYSDIR\cmd.exe" /c rmdir /s /q "${JARVIS_BROWSER}"`
    Pop $3
    FindFirst $0 $1 "${JARVIS_DATA}\*.*"
    ${DoWhile} $1 != ""
      ${Select} $1
        ${Case5} "." ".." "reunions" "notes" "dossier-notes.json"
        ${Case2} "harnais" "harnais-backups"
        ${CaseElse}
          ${If} ${FileExists} "${JARVIS_DATA}\$1\*.*"
            nsExec::Exec `"$SYSDIR\cmd.exe" /c rmdir /s /q "${JARVIS_DATA}\$1"`
            Pop $3
          ${Else}
            Delete "${JARVIS_DATA}\$1"
          ${EndIf}
      ${EndSelect}
      FindNext $0 $1
    ${Loop}
    FindClose $0
    ; without /r, only empty folders go
    RMDir "${JARVIS_DATA}\reunions"
    RMDir "${JARVIS_DATA}\notes"
    RMDir "${JARVIS_DATA}"

    StrCpy $2 ""
    ${If} ${FileExists} "${JARVIS_DATA}\reunions\*.*"
      StrCpy $2 "$\n$\n${JARVIS_DATA}\reunions"
    ${EndIf}
    ${If} $2 != ""
    ${OrIf} ${FileExists} "${JARVIS_DATA}\dossier-notes.json"
      ${If} $LANGUAGE = 1036
        MessageBox MB_OK|MB_ICONINFORMATION "Tes notes de réunion sont toujours sur cet ordinateur : elles n'ont pas été supprimées.$2$\n$\nJarvis les retrouvera si tu le réinstalles. Pour les effacer, supprime leur dossier." /SD IDOK
      ${Else}
        MessageBox MB_OK|MB_ICONINFORMATION "Your meeting notes are still on this computer: they were not deleted.$2$\n$\nJarvis will find them if you reinstall it. To erase them, delete their folder." /SD IDOK
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
