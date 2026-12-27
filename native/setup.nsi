Unicode true
RequestExecutionLevel user
Name "Scriblers Native"
OutFile "target\release\ScriblersNativeSetup.exe"
InstallDir "$LOCALAPPDATA\Programs\Scriblers Native"
Icon "..\src-tauri\icons\icon.ico"
UninstallIcon "..\src-tauri\icons\icon.ico"
!include "FileFunc.nsh"
!include "MUI2.nsh"
!include "target\release\associations.nsh"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\ScriblersNative"
!define APP "Software\Classes\Applications\scriblers-native.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Scriblers Native"
  SetOutPath "$INSTDIR"
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors +2
    Sleep 1500
  File "target\release\scriblers-native.exe"
  File "..\LICENSE"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Scriblers Native.lnk" "$INSTDIR\scriblers-native.exe" "" "$INSTDIR\scriblers-native.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Scriblers Native"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${APP}" "FriendlyAppName" "Scriblers Native"
  WriteRegStr HKCU "${APP}\shell\open\command" "" '"$INSTDIR\scriblers-native.exe" "%1"'
  !insertmacro SupportedTypes
  Exec '"$INSTDIR\scriblers-native.exe"'
SectionEnd

Section "Uninstall"
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegKey HKCU "${APP}"
  Delete "$SMPROGRAMS\Scriblers Native.lnk"
  Delete "$INSTDIR\scriblers-native.exe"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
