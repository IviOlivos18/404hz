; Instalador de Windows del launcher solo. No pide permisos de administrador: así el launcher puede actualizarse solo.
Unicode true
!include MUI2.nsh
Name "Ivi Olivos Launcher"
OutFile "${SALIDA}"
InstallDir "$LOCALAPPDATA\Programs\Ivi Olivos Launcher"
InstallDirRegKey HKCU "Software\IviOlivosLauncher" "Carpeta"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "${ICONO}"
!define MUI_UNICON "${ICONO}"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Launcher.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir el launcher"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "English"
!define QUITAR "Software\Microsoft\Windows\CurrentVersion\Uninstall\IviOlivosLauncher"
Section
  SetOutPath "$INSTDIR"
  File "/oname=Launcher.exe" "${LANZADOR}"
  File "/oname=launcher.ico" "${ICONO}"
  WriteUninstaller "$INSTDIR\Desinstalar.exe"
  CreateShortcut "$SMPROGRAMS\Ivi Olivos Launcher.lnk" "$INSTDIR\Launcher.exe" "" "$INSTDIR\launcher.ico"
  CreateShortcut "$DESKTOP\Ivi Olivos Launcher.lnk" "$INSTDIR\Launcher.exe" "" "$INSTDIR\launcher.ico"
  WriteRegStr HKCU "Software\IviOlivosLauncher" "Carpeta" "$INSTDIR"
  WriteRegStr HKCU "${QUITAR}" "DisplayName" "Ivi Olivos Launcher"
  WriteRegStr HKCU "${QUITAR}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${QUITAR}" "Publisher" "Ivi Olivos"
  WriteRegStr HKCU "${QUITAR}" "DisplayIcon" "$INSTDIR\launcher.ico"
  WriteRegStr HKCU "${QUITAR}" "UninstallString" '"$INSTDIR\Desinstalar.exe"'
  WriteRegDWORD HKCU "${QUITAR}" "NoModify" 1
  WriteRegDWORD HKCU "${QUITAR}" "NoRepair" 1
SectionEnd
; Quita el launcher y los programas que instaló. La biblioteca, los ajustes y la música de la persona se quedan.
Section "Uninstall"
  Delete "$INSTDIR\Launcher.exe"
  Delete "$INSTDIR\Launcher.viejo"
  Delete "$INSTDIR\launcher.ico"
  Delete "$INSTDIR\Desinstalar.exe"
  RMDir "$INSTDIR"
  Delete "$LOCALAPPDATA\404hz-launcher\404Hz-*.exe"
  Delete "$LOCALAPPDATA\404hz-launcher\instalada.json"
  Delete "$LOCALAPPDATA\404hz-launcher\abierta.json"
  Delete "$LOCALAPPDATA\404hz-launcher\catalogo.json"
  RMDir /r "$LOCALAPPDATA\404hz-launcher\apps"
  RMDir "$LOCALAPPDATA\404hz-launcher"
  Delete "$SMPROGRAMS\Ivi Olivos Launcher.lnk"
  Delete "$DESKTOP\Ivi Olivos Launcher.lnk"
  DeleteRegKey HKCU "${QUITAR}"
  DeleteRegKey HKCU "Software\IviOlivosLauncher"
SectionEnd
