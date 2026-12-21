; Installateur Lynxi (NSIS)
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!define APP      "Lynxi"
!define VERSION  "0.19.2"
!define EXE      "lynxi.exe"
!ifndef EXE_DIR
  !define EXE_DIR "..\target\release"   ; dossier de lynxi.exe (passé par la compilation)
!endif
!define UNINST   "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"
!define WV2GUID  "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "${APP}"
OutFile "Lynxi-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "Software\${APP}" "InstallDir"
RequestExecutionLevel user          ; pas besoin des droits administrateur
ManifestDPIAware true               ; texte net sur les écrans à haute résolution
SetCompressor /SOLID lzma
BrandingText "${APP} ${VERSION}"

VIProductVersion "0.19.2.0"
VIAddVersionKey /LANG=1036 "ProductName" "${APP}"
VIAddVersionKey /LANG=1036 "FileDescription" "Installation de ${APP}"
VIAddVersionKey /LANG=1036 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "CompanyName" "Spkyspp"
VIAddVersionKey /LANG=1036 "LegalCopyright" "Copyright 2026 Spkyspp — Apache-2.0"
VIAddVersionKey /LANG=1036 "InternalName" "Lynxi-Setup"
VIAddVersionKey /LANG=1036 "OriginalFilename" "Lynxi-Setup.exe"
VIAddVersionKey /LANG=1036 "Comments" "https://github.com/Spkyspp/lynxi"

!define MUI_ICON   "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP   "sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_LANGDLL_ALLLANGUAGES
!define MUI_WELCOMEPAGE_TEXT "$(TxtWelcome)"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "$(TxtRun)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "Italian"
!insertmacro MUI_LANGUAGE "PortugueseBR"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Hindi"
!insertmacro MUI_LANGUAGE "Arabic"
!insertmacro MUI_RESERVEFILE_LANGDLL

; ----- Textes de l'installateur dans chaque langue -----
!macro TXT NAME FR EN ES DE IT PT RU ZH JA HI AR
  LangString ${NAME} ${LANG_FRENCH} "${FR}"
  LangString ${NAME} ${LANG_ENGLISH} "${EN}"
  LangString ${NAME} ${LANG_SPANISH} "${ES}"
  LangString ${NAME} ${LANG_GERMAN} "${DE}"
  LangString ${NAME} ${LANG_ITALIAN} "${IT}"
  LangString ${NAME} ${LANG_PORTUGUESEBR} "${PT}"
  LangString ${NAME} ${LANG_RUSSIAN} "${RU}"
  LangString ${NAME} ${LANG_SIMPCHINESE} "${ZH}"
  LangString ${NAME} ${LANG_JAPANESE} "${JA}"
  LangString ${NAME} ${LANG_HINDI} "${HI}"
  LangString ${NAME} ${LANG_ARABIC} "${AR}"
!macroend
!insertmacro TXT TxtWelcome \
  "Cet assistant va installer ${APP}, un navigateur web léger écrit en Rust.$\r$\n$\r$\nCliquez sur Suivant pour continuer." \
  "This wizard will install ${APP}, a lightweight web browser written in Rust.$\r$\n$\r$\nClick Next to continue." \
  "Este asistente instalará ${APP}, un navegador web ligero escrito en Rust.$\r$\n$\r$\nHaz clic en Siguiente para continuar." \
  "Dieser Assistent installiert ${APP}, einen leichten, in Rust geschriebenen Webbrowser.$\r$\n$\r$\nKlicke auf Weiter, um fortzufahren." \
  "Questa procedura installerà ${APP}, un browser web leggero scritto in Rust.$\r$\n$\r$\nFai clic su Avanti per continuare." \
  "Este assistente instalará o ${APP}, um navegador leve escrito em Rust.$\r$\n$\r$\nClique em Avançar para continuar." \
  "Мастер установит ${APP} — лёгкий веб-браузер, написанный на Rust.$\r$\n$\r$\nНажмите «Далее», чтобы продолжить." \
  "此向导将安装 ${APP}，一款用 Rust 编写的轻量网页浏览器。$\r$\n$\r$\n点击“下一步”继续。" \
  "このウィザードは、Rust で書かれた軽量ウェブブラウザー ${APP} をインストールします。$\r$\n$\r$\n「次へ」をクリックして続行してください。" \
  "यह विज़ार्ड ${APP} इंस्टॉल करेगा, जो Rust में लिखा गया एक हल्का वेब ब्राउज़र है।$\r$\n$\r$\nजारी रखने के लिए आगे पर क्लिक करें।" \
  "سيثبّت هذا المعالج ${APP}، وهو متصفح ويب خفيف مكتوب بلغة Rust.$\r$\n$\r$\nانقر على التالي للمتابعة."
!insertmacro TXT TxtRun "Lancer ${APP}" "Launch ${APP}" "Abrir ${APP}" "${APP} starten" "Avvia ${APP}" "Abrir o ${APP}" "Запустить ${APP}" "启动 ${APP}" "${APP} を起動" "${APP} शुरू करें" "تشغيل ${APP}"
!insertmacro TXT SecMainName "${APP} (obligatoire)" "${APP} (required)" "${APP} (obligatorio)" "${APP} (erforderlich)" "${APP} (obbligatorio)" "${APP} (obrigatório)" "${APP} (обязательно)" "${APP}（必需）" "${APP}（必須）" "${APP} (आवश्यक)" "${APP} (مطلوب)"
!insertmacro TXT SecDesktopName "Raccourci sur le Bureau" "Desktop shortcut" "Acceso directo en el escritorio" "Desktop-Verknüpfung" "Collegamento sul desktop" "Atalho na área de trabalho" "Ярлык на рабочем столе" "桌面快捷方式" "デスクトップのショートカット" "डेस्कटॉप शॉर्टकट" "اختصار على سطح المكتب"
!insertmacro TXT SecStartName "Raccourci dans le menu Démarrer" "Start menu shortcut" "Acceso directo en el menú Inicio" "Startmenü-Verknüpfung" "Collegamento nel menu Start" "Atalho no menu Iniciar" "Ярлык в меню «Пуск»" "开始菜单快捷方式" "スタートメニューのショートカット" "स्टार्ट मेनू शॉर्टकट" "اختصار في قائمة ابدأ"
!insertmacro TXT TxtWebView2 \
  "${APP} a besoin de Microsoft Edge WebView2, qui n'est pas installé sur ce PC.$\r$\n$\r$\nOuvrir la page de téléchargement officielle de Microsoft ?" \
  "${APP} needs Microsoft Edge WebView2, which is not installed on this PC.$\r$\n$\r$\nOpen Microsoft's official download page?" \
  "${APP} necesita Microsoft Edge WebView2, que no está instalado en este PC.$\r$\n$\r$\n¿Abrir la página oficial de descarga de Microsoft?" \
  "${APP} benötigt Microsoft Edge WebView2, das auf diesem PC nicht installiert ist.$\r$\n$\r$\nOffizielle Download-Seite von Microsoft öffnen?" \
  "${APP} richiede Microsoft Edge WebView2, che non è installato su questo PC.$\r$\n$\r$\nAprire la pagina di download ufficiale di Microsoft?" \
  "O ${APP} precisa do Microsoft Edge WebView2, que não está instalado neste PC.$\r$\n$\r$\nAbrir a página oficial de download da Microsoft?" \
  "Для ${APP} нужен Microsoft Edge WebView2, который не установлен на этом ПК.$\r$\n$\r$\nОткрыть официальную страницу загрузки Microsoft?" \
  "${APP} 需要 Microsoft Edge WebView2，但此电脑尚未安装。$\r$\n$\r$\n打开 Microsoft 官方下载页面？" \
  "${APP} には Microsoft Edge WebView2 が必要ですが、この PC にはインストールされていません。$\r$\n$\r$\nMicrosoft の公式ダウンロードページを開きますか？" \
  "${APP} को Microsoft Edge WebView2 चाहिए, जो इस PC पर इंस्टॉल नहीं है।$\r$\n$\r$\nMicrosoft का आधिकारिक डाउनलोड पेज खोलें?" \
  "يحتاج ${APP} إلى Microsoft Edge WebView2 غير المثبّت على هذا الجهاز.$\r$\n$\r$\nهل تريد فتح صفحة التنزيل الرسمية من Microsoft؟"
!insertmacro TXT TxtDeleteData \
  "Supprimer aussi les données de navigation (historique, cookies, cache) ?" \
  "Also delete browsing data (history, cookies, cache)?" \
  "¿Eliminar también los datos de navegación (historial, cookies, caché)?" \
  "Auch die Browserdaten löschen (Verlauf, Cookies, Cache)?" \
  "Eliminare anche i dati di navigazione (cronologia, cookie, cache)?" \
  "Excluir também os dados de navegação (histórico, cookies, cache)?" \
  "Удалить также данные браузера (история, cookie, кэш)?" \
  "同时删除浏览数据（历史记录、Cookie、缓存）吗？" \
  "閲覧データ（履歴、Cookie、キャッシュ）も削除しますか？" \
  "ब्राउज़िंग डेटा (इतिहास, कुकी, कैश) भी हटाएँ?" \
  "هل تريد حذف بيانات التصفح أيضًا (السجل، ملفات تعريف الارتباط، ذاكرة التخزين المؤقت)؟"

!insertmacro TXT TxtRunning \
  "${APP} est ouvert. Ferme-le, puis clique sur Réessayer." \
  "${APP} is open. Close it, then click Retry." \
  "${APP} está abierto. Ciérralo y haz clic en Reintentar." \
  "${APP} ist geöffnet. Schließe es und klicke dann auf Wiederholen." \
  "${APP} è aperto. Chiudilo, poi fai clic su Riprova." \
  "O ${APP} está aberto. Feche-o e clique em Tentar novamente." \
  "${APP} открыт. Закройте его и нажмите «Повторить»." \
  "${APP} 正在运行。请关闭它，然后点击“重试”。" \
  "${APP} が開いています。閉じてから［再試行］をクリックしてください。" \
  "${APP} खुला है। इसे बंद करें, फिर पुनः प्रयास करें पर क्लिक करें।" \
  "${APP} مفتوح. أغلقه ثم انقر على إعادة المحاولة."

; Attend que Lynxi (et son Tor) soit fermé, sans jamais forcer sa fermeture :
; un programme en cours d'exécution ne peut pas être ouvert en écriture.
!macro WAIT_CLOSED UN
Function ${UN}WaitClosed
  StrCpy $1 0
  loop:
    ClearErrors
    IfFileExists "$INSTDIR\${EXE}" 0 +3
      FileOpen $0 "$INSTDIR\${EXE}" a
      FileClose $0
    IfFileExists "$INSTDIR\tor\tor.exe" 0 +3
      FileOpen $0 "$INSTDIR\tor\tor.exe" a
      FileClose $0
    IfErrors 0 done
    ; Mise à jour lancée par Lynxi : il est en train de se fermer, on patiente (20 s au plus).
    IfSilent 0 ask
      IntOp $1 $1 + 1
      IntCmp $1 40 done 0 done
      Sleep 500
      Goto loop
  ask:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(TxtRunning)" IDRETRY loop
    Abort
  done:
FunctionEnd
!macroend
!insertmacro WAIT_CLOSED ""
!insertmacro WAIT_CLOSED "un."

Function .onInit
  !insertmacro MUI_LANGDLL_DISPLAY
FunctionEnd

Function un.onInit
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

Section "$(SecMainName)" SecMain
  SectionIn RO
  Call WaitClosed   ; Lynxi doit être fermé (jamais fermé de force)


  SetOutPath "$INSTDIR"
  File "${EXE_DIR}\${EXE}"
  File "WebView2Loader.dll"
  ; Tor (Tor Project) pour les onglets « dans un autre pays »
  !ifdef TOR_DIR
    SetOutPath "$INSTDIR\tor"
    File /r /x pluggable_transports "${TOR_DIR}\tor\*.*"
    SetOutPath "$INSTDIR\tor\data"
    File "${TOR_DIR}\data\geoip"
    File "${TOR_DIR}\data\geoip6"
    SetOutPath "$INSTDIR"
  !endif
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

  ; Lynxi se déclare comme navigateur : il apparaît dans Paramètres > Applications > Applications par défaut.
  ; (Windows ne laisse aucune application se choisir elle-même : c'est l'utilisateur qui la choisit.)
  WriteRegStr HKCU "Software\Classes\LynxiURL" "" "Lynxi URL"
  WriteRegStr HKCU "Software\Classes\LynxiURL" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\LynxiURL\DefaultIcon" "" "$INSTDIR\icon.ico,0"
  WriteRegStr HKCU "Software\Classes\LynxiURL\shell\open\command" "" '"$INSTDIR\${EXE}" --url "%1"'
  WriteRegStr HKCU "Software\Classes\LynxiHTML" "" "Document Lynxi"
  WriteRegStr HKCU "Software\Classes\LynxiHTML\DefaultIcon" "" "$INSTDIR\icon.ico,0"
  WriteRegStr HKCU "Software\Classes\LynxiHTML\shell\open\command" "" '"$INSTDIR\${EXE}" --url "%1"'
  !define CAPS "Software\Clients\StartMenuInternet\${APP}"
  WriteRegStr HKCU "${CAPS}" "" "${APP}"
  WriteRegStr HKCU "${CAPS}\DefaultIcon" "" "$INSTDIR\icon.ico,0"
  WriteRegStr HKCU "${CAPS}\shell\open\command" "" '"$INSTDIR\${EXE}"'
  WriteRegStr HKCU "${CAPS}\Capabilities" "ApplicationName" "${APP}"
  WriteRegStr HKCU "${CAPS}\Capabilities" "ApplicationDescription" "Fast, private web browser"
  WriteRegStr HKCU "${CAPS}\Capabilities" "ApplicationIcon" "$INSTDIR\icon.ico,0"
  WriteRegStr HKCU "${CAPS}\Capabilities\StartMenu" "StartMenuInternet" "${APP}"
  WriteRegStr HKCU "${CAPS}\Capabilities\URLAssociations" "http" "LynxiURL"
  WriteRegStr HKCU "${CAPS}\Capabilities\URLAssociations" "https" "LynxiURL"
  !macro LYNXI_FILE EXT
    WriteRegStr HKCU "${CAPS}\Capabilities\FileAssociations" "${EXT}" "LynxiHTML"
    WriteRegStr HKCU "Software\Classes\${EXT}\OpenWithProgids" "LynxiHTML" ""
  !macroend
  !insertmacro LYNXI_FILE ".htm"
  !insertmacro LYNXI_FILE ".html"
  !insertmacro LYNXI_FILE ".shtml"
  !insertmacro LYNXI_FILE ".xhtml"
  !insertmacro LYNXI_FILE ".svg"
  !insertmacro LYNXI_FILE ".pdf"
  WriteRegStr HKCU "Software\RegisteredApplications" "${APP}" "${CAPS}\Capabilities"
  ; Mise à jour lancée par Lynxi (installation silencieuse) : on le relance une fois installé.
  IfSilent 0 +2
    Exec '"$INSTDIR\${EXE}"'
SectionEnd

Section "$(SecDesktopName)" SecDesktop
  IfSilent +2   ; mise à jour : on ne recrée pas un raccourci que tu aurais supprimé
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\icon.ico" 0
SectionEnd

Section "$(SecStartName)" SecStart
  IfSilent +2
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
    MessageBox MB_YESNO|MB_ICONINFORMATION "$(TxtWebView2)" IDNO +2
      ExecShell "open" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
  ${EndIf}
SectionEnd

Section "Uninstall"
  Call un.WaitClosed
  ; Seulement les fichiers de Lynxi : le dossier d'installation est au choix de l'utilisateur, il peut contenir autre chose.
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\Desinstaller.exe"
  RMDir /r "$INSTDIR\tor"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST}"
  DeleteRegKey HKCU "Software\${APP}"
  DeleteRegKey HKCU "Software\Classes\LynxiURL"
  DeleteRegKey HKCU "Software\Classes\LynxiHTML"
  DeleteRegKey HKCU "Software\Clients\StartMenuInternet\${APP}"
  DeleteRegValue HKCU "Software\RegisteredApplications" "${APP}"
  !macro LYNXI_UNFILE EXT
    DeleteRegValue HKCU "Software\Classes\${EXT}\OpenWithProgids" "LynxiHTML"
  !macroend
  !insertmacro LYNXI_UNFILE ".htm"
  !insertmacro LYNXI_UNFILE ".html"
  !insertmacro LYNXI_UNFILE ".shtml"
  !insertmacro LYNXI_UNFILE ".xhtml"
  !insertmacro LYNXI_UNFILE ".svg"
  !insertmacro LYNXI_UNFILE ".pdf"
  MessageBox MB_YESNO "$(TxtDeleteData)" IDNO +2
    RMDir /r "$LOCALAPPDATA\${APP}"
SectionEnd
