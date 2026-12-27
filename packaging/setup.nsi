Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!define NAME "NatorWorks Hub"
!define REG "Software\Microsoft\Windows\CurrentVersion\Uninstall\NatorWorksHub"
Name "${NAME}"
OutFile "${AUSGABE}"
InstallDir "$LOCALAPPDATA\Programs\NatorWorks Hub"
RequestExecutionLevel user
ManifestDPIAware true
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey FileDescription "${NAME} Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey LegalCopyright "© 2026 Sascha Pape"
!define MUI_ICON hub.ico
!define MUI_UNICON hub.ico
!define MUI_FINISHPAGE_RUN "$INSTDIR\natorworks-hub.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE German
!insertmacro MUI_LANGUAGE English
LangString LAEUFT ${LANG_GERMAN} "Der NatorWorks Hub läuft noch. Bitte schließe ihn und klicke dann auf „Wiederholen“."
LangString LAEUFT ${LANG_ENGLISH} "NatorWorks Hub is still running. Please close it, then click Retry."

!macro WARTEN un
Function ${un}Warten
  ; Nach einem Selbst-Update braucht der Hub einen Moment zum Beenden.
  StrCpy $1 0
  nochmal:
  IfFileExists "$INSTDIR\natorworks-hub.exe" 0 frei
  ClearErrors
  FileOpen $0 "$INSTDIR\natorworks-hub.exe" a
  IfErrors belegt
  FileClose $0
  Goto frei
  belegt:
  Sleep 500
  IntOp $1 $1 + 1
  IntCmp $1 30 0 nochmal 0
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(LAEUFT)" /SD IDCANCEL IDRETRY wieder
  Abort
  wieder:
  StrCpy $1 0
  Goto nochmal
  frei:
FunctionEnd
!macroend
!insertmacro WARTEN ""
!insertmacro WARTEN "un."

Section
  Call Warten
  SetOutPath "$INSTDIR"
  File natorworks-hub.exe
  File LICENSE.txt
  File DRITTLIZENZEN.txt
  File AENDERUNGEN.txt
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\NatorWorks Hub.lnk" "$INSTDIR\natorworks-hub.exe"
  ; Symbol auf dem Desktop nur einmal anlegen: Wer es löscht, bekommt es bei Updates nicht wieder.
  ReadRegStr $2 HKCU "${REG}" Desktopsymbol
  StrCmp $2 "1" +3
  CreateShortcut "$DESKTOP\NatorWorks Hub.lnk" "$INSTDIR\natorworks-hub.exe"
  WriteRegStr HKCU "${REG}" Desktopsymbol "1"
  WriteRegStr HKCU "${REG}" DisplayName "${NAME}"
  WriteRegStr HKCU "${REG}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${REG}" Publisher "Sascha Pape"
  WriteRegStr HKCU "${REG}" DisplayIcon "$INSTDIR\natorworks-hub.exe"
  WriteRegStr HKCU "${REG}" InstallLocation "$INSTDIR"
  WriteRegStr HKCU "${REG}" UninstallString '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${REG}" QuietUninstallString '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${REG}" NoModify 1
  WriteRegDWORD HKCU "${REG}" NoRepair 1
SectionEnd
Function .onInstSuccess
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/NEUSTART" $1
  IfErrors +2
  Exec '"$INSTDIR\natorworks-hub.exe"'
FunctionEnd
Section Uninstall
  Call un.Warten
  Delete "$INSTDIR\natorworks-hub.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\DRITTLIZENZEN.txt"
  Delete "$INSTDIR\AENDERUNGEN.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\NatorWorks Hub.lnk"
  Delete "$DESKTOP\NatorWorks Hub.lnk"
  RMDir /r "$LOCALAPPDATA\NatorWorks Hub\cache"
  RMDir /r "$LOCALAPPDATA\NatorWorks Hub\daten"
  RMDir "$LOCALAPPDATA\NatorWorks Hub"
  DeleteRegKey HKCU "${REG}"
SectionEnd
