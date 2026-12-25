; Replace the legacy NSIS browser which can append "\FileDirect" to an empty path.
!include nsDialogs.nsh
!include LogicLib.nsh
Var FDDirEdit
Var FDChoice

!macroundef MUI_PAGE_DIRECTORY
!macro MUI_PAGE_DIRECTORY
  Page custom FDShowDirectory FDLeaveDirectory
  Function FDShowDirectory
    !insertmacro MUI_PAGE_FUNCTION_CUSTOM PRE
    !insertmacro MUI_HEADER_TEXT "选择安装位置" "选择 FileDirect 的安装文件夹。"
    ${GetRoot} "$INSTDIR" $0
    ${If} $0 == ""
      ReadEnvStr $1 "LOCALAPPDATA"
      StrCpy $INSTDIR "$1\${PRODUCTNAME}"
    ${EndIf}
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 12u 100% 12u "安装文件夹"
    Pop $0
    ${NSD_CreateDirRequest} 0 29u -58u 15u "$INSTDIR"
    Pop $FDDirEdit
    ${NSD_CreateBrowseButton} -53u 28u 53u 17u "浏览(&B)…"
    Pop $0
    ${NSD_OnClick} $0 FDBrowse
    ${NSD_CreateLabel} 0 55u 100% 26u "选择父文件夹后会自动添加 FileDirect。也可以直接输入完整的安装路径。"
    Pop $0
    ${NSD_SetFocus} $FDDirEdit
    nsDialogs::Show
  FunctionEnd

  Function FDLeaveDirectory
    ${NSD_GetText} $FDDirEdit $0
    ${GetRoot} "$0" $1
    StrLen $2 $1
    StrCpy $3 $0 1 $2
    ${If} $1 == ""
    ${OrIf} $3 != "\"
      Goto fd_invalid
    ${EndIf}
    ; NSIS GetFullPathName fails on a directory that has yet to be created.
    ; Win32 resolves the name without requiring the final component to exist.
    System::Call 'kernel32::GetFullPathNameW(w r0,i ${NSIS_MAX_STRLEN},w .r1,p0)i.r2'
    ${If} $2 = 0
    ${OrIf} $2 >= ${NSIS_MAX_STRLEN}
      Goto fd_invalid
    ${EndIf}
    System::Call 'shlwapi::PathIsRootW(w r1)i.r2'
    ${If} $2 != 0
      Goto fd_invalid
    ${EndIf}
    StrLen $2 $1
    ${If} $2 > 240
      MessageBox MB_ICONEXCLAMATION "安装路径过长，请选择更短的路径。"
      Abort
    ${EndIf}
    ${If} ${FileExists} "$1"
    ${AndIfNot} ${FileExists} "$1\*.*"
      Goto fd_invalid
    ${EndIf}
    StrCpy $INSTDIR "$1"
    Return
    fd_invalid:
      MessageBox MB_ICONEXCLAMATION "请输入有效的完整文件夹路径，例如 D:\Apps\FileDirect。"
      Abort
  FunctionEnd

  Function FDBrowse
    Pop $0
    System::Store S
    StrCpy $FDChoice ""
    ; IFileOpenDialog
    !insertmacro ComHlpr_CreateInProcInstance "{DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7}" "{D57C7288-D4AD-4768-BE02-9D969532D960}" r0 ".r1"
    ${If} $1 != 0
      Goto fd_picker_error
    ${EndIf}
    System::Call '$0->10(*i.r1)i.r2' ; GetOptions
    IntOp $1 $1 | 0x860 ; FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST
    System::Call '$0->9(i r1)i.r2' ; SetOptions
    ${If} $2 != 0
      Goto fd_release
    ${EndIf}
    System::Call '$0->17(w "选择 FileDirect 安装位置")i'
    ${NSD_GetText} $FDDirEdit $3
    ${IfNot} ${FileExists} "$3\*.*"
      ${GetParent} "$3" $3
    ${EndIf}
    System::Call 'shell32::SHCreateItemFromParsingName(w r3,p0,g"${IID_IShellItem}",*p.r1)i.r2'
    ${If} $2 == 0
      System::Call '$0->12(p r1)i' ; SetFolder
      ${IUnknown::Release} $1 ""
    ${EndIf}
    System::Call '$0->3(p $HWNDPARENT)i.r2' ; Show
    ${If} $2 != 0
      Goto fd_release
    ${EndIf}
    System::Call '$0->20(*p.r1)i.r2' ; GetResult
    ${If} $2 == 0
      ${IShellItem::GetDisplayName} $1 '(0x80058000,.r3).r2' ; SIGDN_FILESYSPATH
      ${If} $2 == 0
        System::Call 'kernel32::lstrlenW(p r3)i.r4'
        ${If} $4 <= 240
          ; The shell allocates only the returned string, not a full NSIS buffer.
          System::Call 'kernel32::lstrcpynW(w .r4,p r3,i ${NSIS_MAX_STRLEN})'
          StrCpy $FDChoice "$4"
        ${EndIf}
        System::Call 'ole32::CoTaskMemFree(p r3)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    fd_release:
    ${IUnknown::Release} $0 ""
    ${If} $2 = 0x800704C7 ; HRESULT_FROM_WIN32(ERROR_CANCELLED)
      Goto fd_done
    ${EndIf}
    ${GetRoot} "$FDChoice" $1
    ${If} $1 == ""
    ${OrIfNot} ${FileExists} "$FDChoice\*.*"
      Goto fd_picker_error
    ${EndIf}
    ${GetFileName} "$FDChoice" $1
    ${If} $1 != "${PRODUCTNAME}"
      StrCpy $1 $FDChoice 1 -1
      ${If} $1 != "\"
        StrCpy $FDChoice "$FDChoice\"
      ${EndIf}
      StrCpy $FDChoice "$FDChoice${PRODUCTNAME}"
    ${EndIf}
    ${NSD_SetText} $FDDirEdit "$FDChoice"
    Goto fd_done
    fd_picker_error:
      MessageBox MB_ICONEXCLAMATION "无法读取所选文件夹。请重新选择，或直接输入完整的安装路径。"
    fd_done:
    System::Store L
  FunctionEnd
!macroend
