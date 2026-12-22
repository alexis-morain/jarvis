; Run by Tauri's Windows installer. Up to 1.63 the product was called Jarvis. The user's data is in
; %APPDATA%\Nemos (the app renames the Jarvis folder at its first start): installing never touches it, uninstalling
; only does when the user ticks the box.

!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define JARVIS_UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Jarvis"
!ifndef JARVIS_TEST
  Var JarvisRun
!endif

; The folder is called Nemos, not after the product name. An installation already in "Nemos Desktop" stays there.
!macro NEMOS_FOLDER
  ${If} $INSTDIR == "$LOCALAPPDATA\Nemos Desktop"
  ${AndIfNot} ${FileExists} "$INSTDIR\uninstall.exe"
    StrCpy $INSTDIR "$LOCALAPPDATA\Nemos"
  ${EndIf}
!macroend
!ifndef JARVIS_TEST
  ; before the pages, so the folder page shows it
  !define MUI_CUSTOMFUNCTION_GUIINIT NemosFolder
  Function NemosFolder
    !insertmacro NEMOS_FOLDER
  FunctionEnd
!endif

; Another product name is another program for Windows: without this, Jarvis stayed next to Nemos Desktop, with its
; shortcuts, and held the port.
!macro NSIS_HOOK_PREINSTALL
  ; a silent installation has no pages
  ${If} ${Silent}
    !insertmacro NEMOS_FOLDER
    SetOutPath $INSTDIR
  ${EndIf}

  ReadRegStr $JarvisRun HKCU "${RUN_KEY}" "Jarvis"

  ; 1.61 to 1.63: its own uninstaller, silent, so it keeps the data. "_?=" makes it run in place and be waited for.
  ReadRegStr $0 HKCU "${JARVIS_UNINST}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $1 $0 1
    ${If} $1 == '"'
      StrCpy $0 $0 -1 1
    ${EndIf}
    ${If} ${FileExists} "$0\uninstall.exe"
      ExecWait '"$0\uninstall.exe" /S _?=$0'
      Delete "$0\uninstall.exe"
      RMDir "$0"
    ${EndIf}
  ${EndIf}

  ; up to 1.60: a C# launcher with its own Node and a Chrome window
  nsExec::Exec `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-CimInstance Win32_Process | Where-Object { $$_.ExecutablePath -like ($$env:LOCALAPPDATA + '\Programs\Jarvis\*') -or (($$_.Name -eq 'chrome.exe' -or $$_.Name -eq 'msedge.exe') -and $$_.CommandLine -like '*\Jarvis\Navigateur*') } | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force -ErrorAction SilentlyContinue }"`
  Pop $0
  StrCpy $0 "$LOCALAPPDATA\Programs\Jarvis"
  ${If} ${FileExists} "$0\server.js"
    Sleep 500
    Delete "$0\*.js"
    Delete "$0\*.exe"
    Delete "$0\jarvis.ico"
    RMDir /r "$0\node"
    RMDir /r "$0\public"
    RMDir "$0"
    Delete "$SMPROGRAMS\Jarvis.lnk"
    Delete "$DESKTOP\Jarvis.lnk"
    DeleteRegKey HKCU "${JARVIS_UNINST}"
  ${EndIf}
  DeleteRegValue HKCU "${RUN_KEY}" "Jarvis"
!macroend

; Jarvis started with Windows: so does Nemos Desktop
!macro NSIS_HOOK_POSTINSTALL
  ${If} $JarvisRun != ""
    WriteRegStr HKCU "${RUN_KEY}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --tray'
  ${EndIf}
!macroend

!define /ifndef JARVIS_DATA "$APPDATA\Nemos"
!define /ifndef JARVIS_BROWSER "$LOCALAPPDATA\Jarvis\Navigateur"

; Tauri's "delete the application data" only knows its own folder: without this, the keys and the settings stayed
; and the welcome guide never came back. Kept: the meeting notes, and the code apps' folders, which are the real
; ones (~/.claude may be a link to them).
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !ifndef JARVIS_TEST
      ; the speech engine and the piloted browser can outlive Nemos and hold their files
      nsExec::Exec `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-CimInstance Win32_Process | Where-Object { $$_.ExecutablePath -like ($$env:APPDATA + '\Nemos\whisper\*') -or (($$_.Name -eq 'chrome.exe' -or $$_.Name -eq 'msedge.exe') -and $$_.CommandLine -like '*\Jarvis\Navigateur*') } | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force -ErrorAction SilentlyContinue }"`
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
        MessageBox MB_OK|MB_ICONINFORMATION "Tes notes de réunion sont toujours sur cet ordinateur : elles n'ont pas été supprimées.$2$\n$\nNemos les retrouvera si tu le réinstalles. Pour les effacer, supprime leur dossier." /SD IDOK
      ${Else}
        MessageBox MB_OK|MB_ICONINFORMATION "Your meeting notes are still on this computer: they were not deleted.$2$\n$\nNemos will find them if you reinstall it. To erase them, delete their folder." /SD IDOK
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
