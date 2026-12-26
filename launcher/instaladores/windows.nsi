; Instalador de Windows. No pide permisos de administrador: así el launcher puede actualizarse solo.
Unicode true
!include MUI2.nsh
Name "404 Hz"
OutFile "${SALIDA}"
InstallDir "$LOCALAPPDATA\Programs\404 Hz"
InstallDirRegKey HKCU "Software\404Hz" "Carpeta"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "${ICONO}"
!define MUI_UNICON "${ICONO}"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\404Hz-Launcher.exe"
!define MUI_FINISHPAGE_RUN_PARAMETERS "--abrir 404hz"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir 404 Hz"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "English"
!define QUITAR "Software\Microsoft\Windows\CurrentVersion\Uninstall\404Hz"
Section
  SetOutPath "$INSTDIR"
  File "/oname=404Hz-Launcher.exe" "${LANZADOR}"
  File "/oname=404hz.ico" "${ICONO}"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\404 Hz.lnk" "$INSTDIR\404Hz-Launcher.exe" "--abrir 404hz" "$INSTDIR\404hz.ico"
  CreateShortcut "$DESKTOP\404 Hz.lnk" "$INSTDIR\404Hz-Launcher.exe" "--abrir 404hz" "$INSTDIR\404hz.ico"
  WriteRegStr HKCU "Software\404Hz" "Carpeta" "$INSTDIR"
  WriteRegStr HKCU "${QUITAR}" "DisplayName" "404 Hz"
  WriteRegStr HKCU "${QUITAR}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${QUITAR}" "Publisher" "Ivi Olivos"
  WriteRegStr HKCU "${QUITAR}" "DisplayIcon" "$INSTDIR\404hz.ico"
  WriteRegStr HKCU "${QUITAR}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${QUITAR}" "NoModify" 1
  WriteRegDWORD HKCU "${QUITAR}" "NoRepair" 1
SectionEnd
; Quita el programa. La biblioteca, los ajustes y la música de la persona se quedan.
Section "Uninstall"
  Delete "$INSTDIR\404Hz-Launcher.exe"
  Delete "$INSTDIR\404Hz-Launcher.viejo"
  Delete "$INSTDIR\404hz.ico"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$LOCALAPPDATA\404hz-launcher\404Hz-*.exe"
  Delete "$LOCALAPPDATA\404hz-launcher\instalada.json"
  Delete "$LOCALAPPDATA\404hz-launcher\abierta.json"
  Delete "$LOCALAPPDATA\404hz-launcher\catalogo.json"
  RMDir "$LOCALAPPDATA\404hz-launcher"
  Delete "$SMPROGRAMS\404 Hz.lnk"
  Delete "$DESKTOP\404 Hz.lnk"
  DeleteRegKey HKCU "${QUITAR}"
  DeleteRegKey HKCU "Software\404Hz"
SectionEnd
