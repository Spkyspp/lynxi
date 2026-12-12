; Installateur RustFox (NSIS)
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!define APP      "RustFox"
!define VERSION  "0.5.0"
!define EXE      "rustfox.exe"
!ifndef EXE_DIR
  !define EXE_DIR "..\target\release"   ; dossier de rustfox.exe (passé par la compilation)
!endif
!define UNINST   "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"
!define WV2GUID  "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${APP}"
OutFile "RustFox-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "Software\${APP}" "InstallDir"
RequestExecutionLevel user          ; pas besoin des droits administrateur
SetCompressor /SOLID lzma
BrandingText "${APP} ${VERSION}"

VIProductVersion "0.5.0.0"
VIAddVersionKey /LANG=1036 "ProductName" "${APP}"
VIAddVersionKey /LANG=1036 "FileDescription" "Installation de ${APP}"
VIAddVersionKey /LANG=1036 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "ProductVersion" "${VERSION}"

!define MUI_ICON   "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP   "sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_WELCOMEPAGE_TEXT "Cet assistant va installer ${APP}, un navigateur web léger écrit en Rust.$\r$\n$\r$\nCliquez sur Suivant pour continuer."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer ${APP}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

Section "${APP} (obligatoire)" SecMain
  SectionIn RO
  nsExec::Exec 'taskkill /F /IM ${EXE}'   ; ferme RustFox s'il est ouvert (mise à jour)
  nsExec::Exec 'taskkill /F /IM rustfox-servo.exe'
  SetOutPath "$INSTDIR"
  File "${EXE_DIR}\${EXE}"
  File "WebView2Loader.dll"
  File "..\assets\icon.ico"
  WriteUninstaller "$INSTDIR\Desinstaller.exe"

  WriteRegStr HKCU "Software\${APP}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "${APP}"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Desinstaller.exe"'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
SectionEnd

!ifdef SERVO_DIR
Section "Moteur Servo (expérimental, écrit en Rust)" SecServo
  SetOutPath "$INSTDIR"
  File /r "${SERVO_DIR}\*.*"
SectionEnd
!endif

Section "Raccourci sur le Bureau" SecDesktop
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icon.ico" 0
SectionEnd

Section "Raccourci dans le menu Démarrer" SecStart
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icon.ico" 0
SectionEnd

; Dépendance : le moteur Microsoft Edge WebView2 (déjà présent sur Windows 11
; et sur la quasi-totalité des Windows 10). S'il manque, on propose de l'installer.
Section "-WebView2"
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\${WV2GUID}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\${WV2GUID}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_YESNO|MB_ICONINFORMATION "${APP} a besoin de Microsoft Edge WebView2, qui n'est pas installé sur ce PC.$\r$\n$\r$\nOuvrir la page de téléchargement officielle de Microsoft ?" IDNO +2
      ExecShell "open" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
  ${EndIf}
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /IM ${EXE}'
  nsExec::Exec 'taskkill /F /IM rustfox-servo.exe'
  RMDir /r "$INSTDIR"
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST}"
  DeleteRegKey HKCU "Software\${APP}"
  MessageBox MB_YESNO "Supprimer aussi les données de navigation (historique, cookies, cache) ?" IDNO +2
    RMDir /r "$LOCALAPPDATA\${APP}"
SectionEnd
