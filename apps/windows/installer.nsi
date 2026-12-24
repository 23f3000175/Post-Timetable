; Installs Post Timetable for the current user. No administrator rights needed.
Unicode true
SetCompressor /SOLID lzma
!define NAME "Post Timetable"
!define VERSION "1.0.0"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\PostTimetable"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Name "${NAME}"
OutFile "dist\PostTimetable-Setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Post Timetable"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
BrandingText " "
ManifestDPIAware true
ManifestSupportedOS all
VIProductVersion "1.0.0.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""

!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!include LogicLib.nsh
!include FileFunc.nsh

Var Update

!define MUI_ICON "App\Assets\app.ico"
!define MUI_UNICON "App\Assets\app.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "installer-side.bmp"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "${NAME} is installed"
!define MUI_FINISHPAGE_TEXT "Posts go out only while the app is running. Let it start with Windows so a restart doesn't hold them up. You can change this in the app's Settings."
!define MUI_FINISHPAGE_RUN "$INSTDIR\PostTimetable.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open ${NAME}"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Start ${NAME} when I sign in to Windows"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION StartWithWindows
!define MUI_PAGE_CUSTOMFUNCTION_SHOW KeepChoice
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function StartWithWindows
  WriteRegStr HKCU "${RUN}" "PostTimetable" '"$INSTDIR\PostTimetable.exe" --background'
FunctionEnd

; An update leaves the earlier choice alone.
Function KeepChoice
  ${If} $Update == 1
    SendMessage $mui.FinishPage.ShowReadme ${BM_SETCHECK} ${BST_UNCHECKED} 0
    ShowWindow $mui.FinishPage.ShowReadme ${SW_HIDE}
  ${EndIf}
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "${NAME} needs 64-bit Windows 10 or 11." /SD IDOK
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP "${NAME} needs Windows 10 or 11." /SD IDOK
    Abort
  ${EndIf}
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $Update 1
  ${EndIf}
FunctionEnd

; Asks a running copy to close, and waits until Windows lets go of its file.
!macro CloseApp un
Function ${un}CloseApp
  again:
  IfFileExists "$INSTDIR\PostTimetable.exe" 0 done
  IfFileExists "$INSTDIR\runtime\*.*" 0 +2
    ExecWait '"$INSTDIR\PostTimetable.exe" --quit'
  StrCpy $1 0
  wait:
    ClearErrors
    FileOpen $2 "$INSTDIR\PostTimetable.exe" a
    ${IfNot} ${Errors}
      FileClose $2
      Goto done
    ${EndIf}
    IntOp $1 $1 + 1
    Sleep 300
    ${If} $1 < 30
      Goto wait
    ${EndIf}
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME} is still running, or is sending a post right now. Wait a moment, or right-click its icon next to the clock and choose Quit. Then try again." /SD IDCANCEL IDRETRY again
  Abort
  done:
FunctionEnd
!macroend
!insertmacro CloseApp ""
!insertmacro CloseApp "un."

Section
  Call CloseApp
  RMDir /r "$INSTDIR\runtime"
  SetOutPath "$INSTDIR"
  File /r "out\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\PostTimetable.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\PostTimetable.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" "$0"
SectionEnd

; Posts, copies and sign-ins in %LOCALAPPDATA%\PostTimetable stay where they are.
Section Uninstall
  Call un.CloseApp
  Delete "$INSTDIR\PostTimetable.exe"
  Delete "$INSTDIR\PostTimetable.dll"
  Delete "$INSTDIR\PostTimetable.Core.dll"
  Delete "$INSTDIR\PostTimetable.deps.json"
  Delete "$INSTDIR\PostTimetable.runtimeconfig.json"
  Delete "$INSTDIR\Barlow-font-license.txt"
  RMDir /r "$INSTDIR\runtime"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegValue HKCU "${RUN}" "PostTimetable"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
