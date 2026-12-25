!include "${TAURIDIR}\windows\install-directory.nsh"

; Remember the previous installation before the maintenance page can uninstall it.
; The Tauri template includes this file before defining PRODUCTNAME and BUNDLEID.
!define MUI_CUSTOMFUNCTION_GUIINIT FDRememberInstall
!define FD_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!macro FDClearHost vendor
  ReadRegStr $0 HKCU "Software\${vendor}\NativeMessagingHosts\app.filedirect.downloads" ""
  ${If} $0 == "$APPDATA\${BUNDLEID}\browser-host.json"
    DeleteRegKey HKCU "Software\${vendor}\NativeMessagingHosts\app.filedirect.downloads"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode != 1
    !insertmacro FDClearHost "Microsoft\Edge"
    !insertmacro FDClearHost "Google\Chrome"
  ${EndIf}
!macroend
Var FDPreviousExe
Var FDStartup
Var FDRemembered

!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_FINISHPAGE_TEXT "$(MUI_TEXT_FINISH_INFO_TEXT)$\r$\n$\r$\n$INSTDIR"

  Function FDRememberInstall
    Call GetPreviousInstallLocation
    ${If} $PreviousInstallDir != ""
      StrCpy $FDPreviousExe "$PreviousInstallDir\${MAINBINARYNAME}.exe"
    ${EndIf}
    ; Only migrate the exact --background command written by FileDirect.
    ReadRegStr $0 HKCU "${FD_RUN_KEY}" "${PRODUCTNAME}"
    StrLen $1 '\${MAINBINARYNAME}.exe$\" --background'
    IntOp $1 0 - $1
    StrCpy $2 $0 "" $1
    StrCpy $3 $0 1
    ${If} $3 == '$\"'
    ${AndIf} $2 == '\${MAINBINARYNAME}.exe$\" --background'
      StrCpy $FDStartup $0
    ${EndIf}
    StrCpy $FDRemembered 1
  FunctionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Silent installs skip MUI's GUI initialization.
  ${If} $FDRemembered != 1
    Call FDRememberInstall
  ${EndIf}

  ; The default Restart Manager check only looks at the destination EXE.
  ; An older instance in another directory would receive the launch instead.
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode != 1
  ${AndIf} $UpdateMode != 1
    fd_check_instance:
    FindWindow $0 "${BUNDLEID}-sic" "${BUNDLEID}-siw"
    ${If} $0 != 0
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "FileDirect 仍在运行。请右键单击系统托盘图标，选择「退出 FileDirect」，再点击「重试」。$\r$\n$\r$\n安装目录：$INSTDIR" IDRETRY fd_check_instance
      Abort "FileDirect 仍在运行。"
    ${EndIf}
  ${EndIf}
!macroend

; Tauri's default shortcut migration compares against the *new* directory.
; Recreate only links pointing to the prior EXE, including their working directory.
!macro FDRefreshLink link
  ${If} ${FileExists} "${link}"
    !insertmacro IsShortcutTarget "${link}" "$FDPreviousExe"
    Pop $4
    ${If} $4 == 1
      CreateShortcut "${link}" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "${link}"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $FDPreviousExe != ""
  ${AndIf} $FDPreviousExe != "$INSTDIR\${MAINBINARYNAME}.exe"
    SetOutPath "$INSTDIR"
    !insertmacro FDRefreshLink "$DESKTOP\${PRODUCTNAME}.lnk"
    !insertmacro FDRefreshLink "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  ${EndIf}
  ${If} $FDStartup != ""
    ReadRegStr $0 HKCU "${FD_RUN_KEY}" "${PRODUCTNAME}"
    ${If} $0 == $FDStartup
    ${OrIf} $0 == ""
      WriteRegStr HKCU "${FD_RUN_KEY}" "${PRODUCTNAME}" '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" --background'
    ${EndIf}
  ${EndIf}
!macroend
