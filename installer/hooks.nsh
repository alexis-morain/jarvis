; Run by Tauri's Windows installer. The user's data is in %APPDATA%\Nemos: installing never
; touches it, uninstalling only does when the user ticks the box.

; The folder is called Nemos, not after the product name. An installation already in "Nemos Desktop" stays there.
!macro NEMOS_FOLDER
  ${If} $INSTDIR == "$LOCALAPPDATA\Nemos Desktop"
  ${AndIfNot} ${FileExists} "$INSTDIR\uninstall.exe"
    StrCpy $INSTDIR "$LOCALAPPDATA\Nemos"
  ${EndIf}
!macroend
!ifndef NEMOS_TEST
  ; before the pages, so the folder page shows it
  !define MUI_CUSTOMFUNCTION_GUIINIT NemosFolder
  Function NemosFolder
    !insertmacro NEMOS_FOLDER
  FunctionEnd
!endif

!macro NSIS_HOOK_PREINSTALL
  ; a silent installation has no pages
  ${If} ${Silent}
    !insertmacro NEMOS_FOLDER
    SetOutPath $INSTDIR
  ${EndIf}
!macroend

!define /ifndef NEMOS_DATA "$APPDATA\Nemos"
!define /ifndef NEMOS_BROWSER "$LOCALAPPDATA\Nemos\Navigateur"

; Tauri's "delete the application data" only knows its own folder: without this, the keys and the settings stayed
; and the welcome guide never came back. Kept: the meeting notes, and the code apps' folders, which are the real
; ones (~/.claude may be a link to them).
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !ifndef NEMOS_TEST
      ; the speech engine and the piloted browser can outlive Nemos and hold their files
      nsExec::Exec `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-CimInstance Win32_Process | Where-Object { $$_.ExecutablePath -like ($$env:APPDATA + '\Nemos\whisper\*') -or (($$_.Name -eq 'chrome.exe' -or $$_.Name -eq 'msedge.exe') -and $$_.CommandLine -like '*\Nemos\Navigateur*') } | ForEach-Object { Stop-Process -Id $$_.ProcessId -Force -ErrorAction SilentlyContinue }"`
      Pop $0
      Sleep 500
    !endif
    ; not RMDir /r: it goes through folder links and would empty the folders behind them
    nsExec::Exec `"$SYSDIR\cmd.exe" /c rmdir /s /q "${NEMOS_BROWSER}"`
    Pop $3
    FindFirst $0 $1 "${NEMOS_DATA}\*.*"
    ${DoWhile} $1 != ""
      ${Select} $1
        ${Case5} "." ".." "reunions" "notes" "dossier-notes.json"
        ${Case2} "harnais" "harnais-backups"
        ${CaseElse}
          ${If} ${FileExists} "${NEMOS_DATA}\$1\*.*"
            nsExec::Exec `"$SYSDIR\cmd.exe" /c rmdir /s /q "${NEMOS_DATA}\$1"`
            Pop $3
          ${Else}
            Delete "${NEMOS_DATA}\$1"
          ${EndIf}
      ${EndSelect}
      FindNext $0 $1
    ${Loop}
    FindClose $0
    ; without /r, only empty folders go
    RMDir "${NEMOS_DATA}\reunions"
    RMDir "${NEMOS_DATA}\notes"
    RMDir "${NEMOS_DATA}"

    StrCpy $2 ""
    ${If} ${FileExists} "${NEMOS_DATA}\reunions\*.*"
      StrCpy $2 "$\n$\n${NEMOS_DATA}\reunions"
    ${EndIf}
    ${If} $2 != ""
    ${OrIf} ${FileExists} "${NEMOS_DATA}\dossier-notes.json"
      ${If} $LANGUAGE = 1036
        MessageBox MB_OK|MB_ICONINFORMATION "Tes notes de réunion sont toujours sur cet ordinateur : elles n'ont pas été supprimées.$2$\n$\nNemos les retrouvera si tu le réinstalles. Pour les effacer, supprime leur dossier." /SD IDOK
      ${Else}
        MessageBox MB_OK|MB_ICONINFORMATION "Your meeting notes are still on this computer: they were not deleted.$2$\n$\nNemos will find them if you reinstall it. To erase them, delete their folder." /SD IDOK
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
