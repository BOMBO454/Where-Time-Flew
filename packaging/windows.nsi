Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\WhereTimeFlew"
Name "Where Time Flew"
OutFile "..\target\dist\WTF-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\WhereTimeFlew"
SetCompressor /SOLID lzma
VIProductVersion "$%WTF_VERSION%.0"
VIAddVersionKey "ProductName" "Where Time Flew"
VIAddVersionKey "FileDescription" "Where Time Flew Setup"
VIAddVersionKey "FileVersion" "$%WTF_VERSION%"
VIAddVersionKey "LegalCopyright" "MIT License - BOMBO454 and contributors"
!define MUI_ICON "..\wtf.ico"
!define MUI_UNICON "..\wtf.ico"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\WTF.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

!macro CheckRunning
  FindWindow $0 "WhereTimeFlew.Collector"
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "Закройте Where Time Flew через меню значка в трее и повторите попытку." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "Требуется Windows x64." /SD IDOK
    Abort
  ${EndIf}
  !insertmacro CheckRunning
FunctionEnd

Function un.onInit
  !insertmacro CheckRunning
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File /oname=WTF.exe "..\target\release\wtf.exe"
  File "..\LICENSE"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Where Time Flew.lnk" "$INSTDIR\WTF.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Where Time Flew"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "$%WTF_VERSION%"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\WTF.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  SetRegView 64
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WhereTimeFlew"
  ${If} $0 == '"$INSTDIR\WTF.exe" --tray'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WhereTimeFlew"
  ${EndIf}
  SetRegView 32
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  Delete "$SMPROGRAMS\Where Time Flew.lnk"
  Delete "$INSTDIR\WTF.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
