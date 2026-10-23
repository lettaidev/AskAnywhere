; AskAnywhere hooks for Tauri's NSIS installer template (bundle.windows.nsis.installerHooks).
; Hooks also run in update mode ($UpdateMode = 1), so each one checks it where it matters.

!macro NSIS_HOOK_PREINSTALL
  ; Windows 10 1809 (build 17763) or newer: older builds lack the UI Automation and
  ; clipboard behaviour the app relies on.
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
  ${If} $0 != ""
  ${AndIf} $0 < 17763
    MessageBox MB_ICONSTOP "AskAnywhere needs Windows 10 version 1809 or newer." /SD IDOK
    Abort
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; "Delete app data" ticked: the uninstaller removes the data folders; the app removes the
  ; API keys from Credential Manager and its crash-report exclusion. Never on update.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; The template asks to close a running app only after this hook: ask first, so a user
    ; who cancels there still has their keys.
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    nsExec::Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall-cleanup'
    Pop $0
  ${EndIf}
!macroend
