; Instalador do PrismHub para Windows. Por usuário, sem pedir administrador.
; Compilar (depois de `cargo build --release -p prismhub`):
;   makensis /INPUTCHARSET UTF8 /DVERSION=0.1.2 /DEXE=caminho\PrismHub.exe /DOUT=caminho\PrismHub-Setup.exe prismhub.nsi
Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
!include "MUI2.nsh"
!include "FileFunc.nsh"

!define NAME "PrismHub"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${UNINSTALL}" "InstallLocation"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1046 "ProductName" "${NAME}"
VIAddVersionKey /LANG=1046 "FileDescription" "Instalador do ${NAME}"
VIAddVersionKey /LANG=1046 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1046 "LegalCopyright" "${NAME}"

!define MUI_ICON "..\apps\prismhub\assets\icons\app.ico"
!define MUI_UNICON "..\apps\prismhub\assets\icons\app.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${NAME}.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

; O exe aberto não pode ser trocado nem apagado.
!macro CloseApp
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM ${NAME}.exe'
  Pop $0
  Sleep 500
!macroend

Section
  !insertmacro CloseApp
  SetOutPath "$INSTDIR"
  File "/oname=${NAME}.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${NAME}.exe"
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${NAME}.exe"

  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\${NAME}.exe"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\Desinstalar.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" "$0"

  ; "Abrir com o Windows" ligado numa cópia antiga passa a apontar para a instalada.
  ReadRegStr $0 HKCU "${RUN}" "${NAME}"
  StrCmp $0 "" autostart_fim
  ; "Iniciar minimizado" mora no comando registrado: mantém.
  StrCpy $1 $0 "" -12
  StrCpy $2 ""
  StrCmp $1 "--minimizado" 0 +2
  StrCpy $2 " --minimizado"
  WriteRegStr HKCU "${RUN}" "${NAME}" '"$INSTDIR\${NAME}.exe"$2'
  autostart_fim:
SectionEnd

; A atualização de dentro do app roda com /S /RELAUNCH: abre a versão nova ao terminar.
Function .onInstSuccess
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELAUNCH" $1
  IfErrors +2
  Exec '"$INSTDIR\${NAME}.exe"'
FunctionEnd

; A biblioteca e as configurações (%LOCALAPPDATA%\PrismHub) ficam.
Section "Uninstall"
  !insertmacro CloseApp
  Delete "$INSTDIR\${NAME}.exe"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegValue HKCU "${RUN}" "${NAME}"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
