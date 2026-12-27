Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
Name "Scriblers"
OutFile "target\release\Scriblers_${VERSION}_x64-setup.exe"
InstallDir "placeholder\Scriblers"
Icon "..\src-tauri\icons\icon.ico"
UninstallIcon "..\src-tauri\icons\icon.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Scriblers"
VIAddVersionKey "CompanyName" "Scriblers"
VIAddVersionKey "FileDescription" "Scriblers Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Scriblers"

!include "FileFunc.nsh"
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"
!include "Integration.nsh"

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scriblers"
!define PRODUCT "Software\Scriblers\Scriblers"
!define APP "Software\Classes\Applications\scriblers.exe"
!define CLASSES "Software\Classes"
!define MAIN_COMMAND '$\"$INSTDIR\scriblers.exe$\" $\"%1$\"'

!macro CreateScriblersShortcut PATH
  CreateShortcut "${PATH}" "$INSTDIR\scriblers.exe"
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
    ${If} $1 P<> 0
      Push "${PATH}"
      ${IPersistFile::Load} $1 '(s, ${STGM_READWRITE})'
      ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}", .r2)'
      ${If} $2 P<> 0
        System::Call 'OleAut32::SysAllocString(w "app.scriblers") p.r3'
        System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID}) p.r4'
        System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_BSTR},,&i${NSIS_PTR_SIZE} $3) p.r5'
        ${IPropertyStore::SetValue} $2 '($4, $5)'
        System::Call 'OleAut32::SysFreeString(p r3)'
        System::Free $4
        System::Free $5
        ${IPropertyStore::Commit} $2 ""
        ${IUnknown::Release} $2 ""
        Push "${PATH}"
        ${IPersistFile::Save} $1 '(s, 1)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
!macroend

Var PassiveMode
Var UpdateMode
Var NoShortcuts
Var InstallerArgs
Var PreviousInstallDir
Var Stage

!include "target\release\associations.nsh"

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipDirectory
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!define MUI_FINISHPAGE_RUN "$INSTDIR\scriblers.exe"
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Create a desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateDesktopShortcut
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  SetShellVarContext current
  SetRegView 64

  ${GetParameters} $InstallerArgs
  ${GetOptions} $InstallerArgs "/P" $0
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}
  ${GetOptions} $InstallerArgs "/UPDATE" $0
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}
  ${GetOptions} $InstallerArgs "/NS" $0
  ${IfNot} ${Errors}
    StrCpy $NoShortcuts 1
  ${EndIf}

  ; Read the same uninstall key as Tauri and preserve custom install paths.
  ReadRegStr $0 HKCU "${UNINSTALL}" "UninstallString"
  ${If} $0 != ""
    StrCpy $0 $0 -1 1
    ${GetParent} $0 $PreviousInstallDir
    StrCpy $INSTDIR $PreviousInstallDir
  ${ElseIf} $INSTDIR == "placeholder\Scriblers"
    StrCpy $INSTDIR "$LOCALAPPDATA\Scriblers"
  ${EndIf}
FunctionEnd

Function SkipIfPassive
  ${If} $PassiveMode = 1
    Abort
  ${EndIf}
FunctionEnd

Function SkipDirectory
  ${If} $UpdateMode = 1
  ${OrIf} $PreviousInstallDir != ""
    Abort
  ${EndIf}
  Call SkipIfPassive
FunctionEnd

Function CreateDesktopShortcut
  ${If} $UpdateMode != 1
  ${AndIf} $NoShortcuts != 1
  ${AndIfNot} ${FileExists} "$DESKTOP\Scriblers.lnk"
    !insertmacro CreateScriblersShortcut "$DESKTOP\Scriblers.lnk"
  ${EndIf}
FunctionEnd

Section "Scriblers"
  CreateDirectory "$INSTDIR"
  ClearErrors
  GetTempFileName $Stage "$INSTDIR"
  IfErrors install_failed
  Delete "$Stage"
  SetOutPath "$Stage"
  IfErrors install_failed
  File "target\release\scriblers.exe"
  IfErrors install_failed
  File "..\LICENSE"
  IfErrors install_failed
  WriteUninstaller "$Stage\uninstall.exe"
  IfErrors install_failed
  SetOutPath "$INSTDIR"

  ; Allow the previous app time to exit after it starts the update. Replace
  ; the executable only once the staged file is complete and the lock is gone.
  StrCpy $0 40
  replace_exe:
    System::Call 'kernel32::MoveFileExW(w "$Stage\scriblers.exe", w "$INSTDIR\scriblers.exe", i 1) i .r1'
    ${If} $1 = 0
      IntOp $0 $0 - 1
      ${If} $0 > 0
        Sleep 250
        Goto replace_exe
      ${EndIf}
      Goto install_failed
    ${EndIf}

  System::Call 'kernel32::MoveFileExW(w "$Stage\LICENSE", w "$INSTDIR\LICENSE", i 1) i .r1'
  ${If} $1 = 0
    Goto install_failed
  ${EndIf}
  System::Call 'kernel32::MoveFileExW(w "$Stage\uninstall.exe", w "$INSTDIR\uninstall.exe", i 1) i .r1'
  ${If} $1 = 0
    Goto install_failed
  ${EndIf}
  RMDir "$Stage"

  WriteRegStr HKCU "${PRODUCT}" "" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "MainBinaryName" "scriblers.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Scriblers"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" '$\"$INSTDIR\scriblers.exe$\"'
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "Scriblers"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" '$\"$INSTDIR$\"'
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '$\"$INSTDIR\uninstall.exe$\"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" $0

  WriteRegStr HKCU "${APP}" "FriendlyAppName" "Scriblers"
  WriteRegStr HKCU "${APP}\shell\open\command" "" "${MAIN_COMMAND}"
  !insertmacro SupportedTypes
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"

  ; Keep existing shortcuts and their AppUserModelID when updating.
  ${If} $UpdateMode != 1
  ${AndIf} $NoShortcuts != 1
    ${IfNot} ${FileExists} "$SMPROGRAMS\Scriblers.lnk"
      !insertmacro CreateScriblersShortcut "$SMPROGRAMS\Scriblers.lnk"
    ${EndIf}
    ${If} $PassiveMode = 1
    ${OrIf} ${Silent}
      Call CreateDesktopShortcut
    ${EndIf}
  ${EndIf}
  ${If} $PassiveMode = 1
    SetAutoClose true
  ${EndIf}
  Goto install_done

  install_failed:
    SetOutPath "$INSTDIR"
    ${If} $Stage != ""
      Delete "$Stage\scriblers.exe"
      Delete "$Stage\LICENSE"
      Delete "$Stage\uninstall.exe"
      RMDir "$Stage"
    ${EndIf}
    SetErrorLevel 2
    Abort "Could not install Scriblers. Close any running copy and try again."
  install_done:
SectionEnd

Function .onInstSuccess
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    ${GetOptions} $InstallerArgs "/R" $0
    ${IfNot} ${Errors}
      ${GetOptions} $InstallerArgs "/ARGS" $0
      ${If} ${Errors}
        StrCpy $0 ""
      ${EndIf}
      Exec '"$INSTDIR\scriblers.exe" $0'
    ${EndIf}
  ${EndIf}
FunctionEnd

!macro RestoreAssociation EXT CLASS
  ReadRegStr $0 HKCU "${CLASSES}\.${EXT}" ""
  ${If} $0 == "${CLASS}"
    ClearErrors
    ReadRegStr $0 HKCU "${CLASSES}\.${EXT}" "${CLASS}_backup"
    ${If} ${Errors}
    ${OrIf} $0 == ""
    ${OrIf} $0 == "${CLASS}"
      DeleteRegValue HKCU "${CLASSES}\.${EXT}" ""
    ${Else}
      WriteRegStr HKCU "${CLASSES}\.${EXT}" "" "$0"
    ${EndIf}
  ${EndIf}
  DeleteRegValue HKCU "${CLASSES}\.${EXT}" "${CLASS}_backup"
!macroend

!macro UnregisterTauriAssociation CLASS EXTENSIONS
  ReadRegStr $0 HKCU "${CLASSES}\${CLASS}\shell\open\command" ""
  ${If} $0 == "${MAIN_COMMAND}"
    !insertmacro ${EXTENSIONS}
    DeleteRegKey HKCU "${CLASSES}\${CLASS}"
  ${EndIf}
!macroend

Function un.onInit
  SetShellVarContext current
  SetRegView 64
FunctionEnd

Function un.RemoveScriblersShortcut
  Exch $R0
  ${If} ${FileExists} "$R0"
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
    ${If} $0 P<> 0
      ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
      ${If} $1 P<> 0
        Push "$R0"
        ${IPersistFile::Load} $1 '(s, ${STGM_READ})'
        ${IShellLink::GetPath} $0 '(.r2, ${NSIS_MAX_STRLEN}, 0, 0x4)'
        ${IUnknown::Release} $1 ""
        ${If} $2 == "$INSTDIR\scriblers.exe"
          ${UnpinShortcut} "$R0"
          Delete "$R0"
        ${EndIf}
      ${EndIf}
      ${IUnknown::Release} $0 ""
    ${EndIf}
  ${EndIf}
  Pop $R0
FunctionEnd

Section "Uninstall"
  SetOutPath "$TEMP"
  ClearErrors
  Delete "$INSTDIR\scriblers.exe"
  ${If} ${Errors}
    SetErrorLevel 2
    Abort "Close Scriblers before uninstalling it."
  ${EndIf}
  !insertmacro UnregisterTauriAssociations
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegKey HKCU "${APP}"
  DeleteRegValue HKCU "${PRODUCT}" ""
  DeleteRegKey /ifempty HKCU "${PRODUCT}"
  DeleteRegKey /ifempty HKCU "Software\Scriblers"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Scriblers"
  Push "$SMPROGRAMS\Scriblers.lnk"
  Call un.RemoveScriblersShortcut
  Push "$DESKTOP\Scriblers.lnk"
  Call un.RemoveScriblersShortcut
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"
SectionEnd
