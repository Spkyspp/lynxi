; Installateur Lynxi (NSIS)
; Garder ce fichier en UTF-8 avec BOM : sans elle, makensis sous Windows abîme les accents et les autres alphabets.
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"

!define APP      "Lynxi"
!define VERSION  "0.20.1"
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

VIProductVersion "0.20.1.0"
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
; Politique de confidentialité (résumé en texte de PRIVACY.md : modifier les deux ensemble), puis les choix.
!define MUI_PAGE_HEADER_TEXT "$(TxtPolicyTitle)"
!define MUI_PAGE_HEADER_SUBTEXT "$(TxtPolicySub)"
!define MUI_LICENSEPAGE_TEXT_TOP "$(TxtPolicyTop)"
!define MUI_LICENSEPAGE_TEXT_BOTTOM "$(TxtPolicyBottom)"
!define MUI_LICENSEPAGE_BUTTON "$(^NextBtn)"
!insertmacro MUI_PAGE_LICENSE "privacy.txt"
Page custom ChoicesPage ChoicesLeave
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

!insertmacro TXT TxtPolicyTitle "Politique de confidentialité" "Privacy policy" "Política de privacidad" "Datenschutzerklärung" "Informativa sulla privacy" "Política de privacidade" "Политика конфиденциальности" "隐私政策" "プライバシーポリシー" "गोपनीयता नीति" "سياسة الخصوصية"
!insertmacro TXT TxtPolicySub \
  "Ce que ${APP} envoie, à qui, et comment le désactiver." \
  "What ${APP} sends, to whom, and how to turn it off." \
  "Qué envía ${APP}, a quién y cómo desactivarlo." \
  "Was ${APP} sendet, an wen und wie man es abschaltet." \
  "Cosa invia ${APP}, a chi e come disattivarlo." \
  "O que o ${APP} envia, para quem e como desativar." \
  "Что ${APP} отправляет, кому и как это отключить." \
  "${APP} 会发送什么、发送给谁，以及如何关闭。" \
  "${APP} が何をどこへ送信するか、そして無効にする方法。" \
  "${APP} क्या भेजता है, किसे भेजता है और इसे कैसे बंद करें।" \
  "ما الذي يرسله ${APP} وإلى من وكيفية إيقافه."
!insertmacro TXT TxtPolicyTop "Texte en anglais. Fais défiler pour tout lire." "Scroll down to read all of it." "Texto en inglés. Desplázate para leerlo todo." "Text auf Englisch. Scrolle, um alles zu lesen." "Testo in inglese. Scorri per leggerlo tutto." "Texto em inglês. Role para ler tudo." "Текст на английском. Прокрутите, чтобы прочитать полностью." "文本为英文。向下滚动可阅读全文。" "英語の文章です。スクロールするとすべて読めます。" "पाठ अंग्रेज़ी में है। पूरा पढ़ने के लिए नीचे स्क्रॉल करें।" "النص بالإنجليزية. مرّر لأسفل لقراءته كاملًا."
!insertmacro TXT TxtPolicyBottom \
  "${APP} n'a ni compte, ni télémétrie, ni serveur. Clique sur Suivant pour continuer." \
  "${APP} has no account, no telemetry and no server. Click Next to continue." \
  "${APP} no tiene cuenta, telemetría ni servidor. Haz clic en Siguiente para continuar." \
  "${APP} hat kein Konto, keine Telemetrie und keinen Server. Klicke auf Weiter, um fortzufahren." \
  "${APP} non ha account, telemetria né server. Fai clic su Avanti per continuare." \
  "O ${APP} não tem conta, telemetria nem servidor. Clique em Avançar para continuar." \
  "У ${APP} нет учётной записи, телеметрии и сервера. Нажмите «Далее», чтобы продолжить." \
  "${APP} 没有账户、遥测或服务器。点击“下一步”继续。" \
  "${APP} にはアカウントもテレメトリもサーバーもありません。「次へ」をクリックして続行してください。" \
  "${APP} में कोई खाता, टेलीमेट्री या सर्वर नहीं है। जारी रखने के लिए आगे पर क्लिक करें।" \
  "لا يملك ${APP} حسابًا ولا قياسًا عن بُعد ولا خادمًا. انقر على التالي للمتابعة."
!insertmacro TXT TxtChoiceTitle "Tes choix de confidentialité" "Your privacy choices" "Tus opciones de privacidad" "Deine Datenschutzoptionen" "Le tue scelte sulla privacy" "Suas opções de privacidade" "Ваши настройки конфиденциальности" "你的隐私选项" "プライバシーの選択" "आपके गोपनीयता विकल्प" "خيارات الخصوصية"
!insertmacro TXT TxtChoiceSub \
  "Tu peux les changer à tout moment dans les paramètres de ${APP}." \
  "You can change them at any time in ${APP}'s settings." \
  "Puedes cambiarlas en cualquier momento en los ajustes de ${APP}." \
  "Du kannst sie jederzeit in den Einstellungen von ${APP} ändern." \
  "Puoi cambiarle in qualsiasi momento nelle impostazioni di ${APP}." \
  "Você pode alterá-las a qualquer momento nas configurações do ${APP}." \
  "Их можно изменить в любой момент в настройках ${APP}." \
  "你可以随时在 ${APP} 的设置中更改。" \
  "${APP} の設定でいつでも変更できます。" \
  "आप इन्हें ${APP} की सेटिंग में कभी भी बदल सकते हैं।" \
  "يمكنك تغييرها في أي وقت من إعدادات ${APP}."
!insertmacro TXT TxtChoiceIntro \
  "Ces deux fonctions envoient des données à d'autres services pendant que tu navigues. Décoche celles que tu ne veux pas." \
  "These two features send data to other services while you browse. Untick the ones you don't want." \
  "Estas dos funciones envían datos a otros servicios mientras navegas. Desmarca las que no quieras." \
  "Diese beiden Funktionen senden beim Surfen Daten an andere Dienste. Entferne das Häkchen bei denen, die du nicht möchtest." \
  "Queste due funzioni inviano dati ad altri servizi mentre navighi. Togli la spunta a quelle che non vuoi." \
  "Estes dois recursos enviam dados a outros serviços enquanto você navega. Desmarque os que não quiser." \
  "Эти две функции отправляют данные другим службам во время работы. Снимите флажки с тех, которые вам не нужны." \
  "以下两项功能会在你浏览时向其他服务发送数据。取消勾选你不需要的功能。" \
  "次の 2 つの機能は、閲覧中に他のサービスへデータを送信します。不要なもののチェックを外してください。" \
  "ये दो सुविधाएँ ब्राउज़ करते समय दूसरी सेवाओं को डेटा भेजती हैं। जो नहीं चाहिए उनका निशान हटा दें।" \
  "ترسل هاتان الميزتان بيانات إلى خدمات أخرى أثناء التصفح. ألغِ تحديد ما لا تريده."
!insertmacro TXT TxtChoiceSuggest \
  "Suggestions de recherche : ce que tu tapes dans la barre d'adresse est envoyé à ton moteur de recherche (Google par défaut)." \
  "Search suggestions: what you type in the address bar is sent to your search engine (Google by default)." \
  "Sugerencias de búsqueda: lo que escribes en la barra de direcciones se envía a tu buscador (Google por defecto)." \
  "Suchvorschläge: Was du in die Adressleiste eingibst, wird an deine Suchmaschine gesendet (standardmäßig Google)." \
  "Suggerimenti di ricerca: ciò che digiti nella barra degli indirizzi viene inviato al tuo motore di ricerca (Google per impostazione predefinita)." \
  "Sugestões de pesquisa: o que você digita na barra de endereço é enviado ao seu mecanismo de busca (Google por padrão)." \
  "Поисковые подсказки: текст из адресной строки отправляется вашей поисковой системе (по умолчанию Google)." \
  "搜索建议：你在地址栏中输入的内容会发送给你的搜索引擎（默认为 Google）。" \
  "検索候補：アドレスバーに入力した内容が検索エンジン（既定は Google）に送信されます。" \
  "खोज सुझाव: पता बार में आप जो लिखते हैं, वह आपके सर्च इंजन (डिफ़ॉल्ट रूप से Google) को भेजा जाता है।" \
  "اقتراحات البحث: يُرسل ما تكتبه في شريط العنوان إلى محرك البحث (Google افتراضيًا)."
!insertmacro TXT TxtChoiceDns \
  "DNS sécurisé : le nom des sites que tu ouvres est envoyé, chiffré, à Quad9. Sans lui, c'est le DNS habituel de ta connexion qui le reçoit." \
  "Secure DNS: the names of the sites you open are sent, encrypted, to Quad9. Without it, your connection's usual DNS receives them." \
  "DNS seguro: los nombres de los sitios que abres se envían cifrados a Quad9. Sin él, los recibe el DNS habitual de tu conexión." \
  "Sicheres DNS: Die Namen der geöffneten Websites werden verschlüsselt an Quad9 gesendet. Sonst erhält sie das übliche DNS deiner Verbindung." \
  "DNS sicuro: i nomi dei siti che apri vengono inviati, cifrati, a Quad9. Senza, li riceve il DNS abituale della tua connessione." \
  "DNS seguro: os nomes dos sites que você abre são enviados, criptografados, ao Quad9. Sem ele, o DNS habitual da sua conexão os recebe." \
  "Безопасный DNS: имена открываемых сайтов отправляются в Quad9 в зашифрованном виде. Без него их получает обычный DNS вашего подключения." \
  "安全 DNS：你打开的网站域名会加密发送给 Quad9。关闭后，由你的网络连接原本使用的 DNS 接收。" \
  "セキュア DNS：開いたサイトのドメイン名が暗号化されて Quad9 に送信されます。オフの場合は、接続の通常の DNS に送信されます。" \
  "सुरक्षित DNS: आप जो साइटें खोलते हैं, उनके नाम एन्क्रिप्ट होकर Quad9 को भेजे जाते हैं। इसके बिना, वे आपके कनेक्शन के सामान्य DNS को मिलते हैं।" \
  "DNS الآمن: تُرسل أسماء المواقع التي تفتحها مشفّرة إلى Quad9. وبدونه يستلمها DNS المعتاد لاتصالك."
!insertmacro TXT TxtChoiceNote \
  "${APP} télécharge aussi ses listes de blocage et cherche ses mises à jour sur GitHub, sans rien envoyer sur ta navigation." \
  "${APP} also downloads its block lists and checks for updates on GitHub, without sending anything about your browsing." \
  "${APP} también descarga sus listas de bloqueo y busca actualizaciones en GitHub, sin enviar nada sobre tu navegación." \
  "${APP} lädt außerdem seine Sperrlisten von GitHub und sucht dort nach Updates, ohne etwas über dein Surfen zu senden." \
  "${APP} scarica anche le liste di blocco e cerca gli aggiornamenti su GitHub, senza inviare nulla sulla tua navigazione." \
  "O ${APP} também baixa suas listas de bloqueio e procura atualizações no GitHub, sem enviar nada sobre sua navegação." \
  "${APP} также загружает списки блокировки и проверяет обновления на GitHub, не отправляя ничего о посещённых сайтах." \
  "${APP} 还会从 GitHub 下载拦截列表并检查更新，不会发送任何浏览信息。" \
  "${APP} は GitHub からブロックリストを取得し、更新も確認しますが、閲覧に関する情報は送信しません。" \
  "${APP} अपनी ब्लॉक सूचियाँ भी GitHub से डाउनलोड करता है और अपडेट जाँचता है, पर आपकी ब्राउज़िंग के बारे में कुछ नहीं भेजता।" \
  "ينزّل ${APP} أيضًا قوائم الحظر ويبحث عن التحديثات على GitHub دون إرسال أي شيء عن تصفحك."

; ----- Choix de confidentialité (première installation) -----
; Notés dans le registre ; Lynxi les lit tant qu'un profil n'a pas encore de réglages enregistrés (store.rs).
; Déjà utilisé sur ce PC : la page est sautée, les réglages de Lynxi restent tels quels. Une mise à jour
; silencieuse n'affiche aucune page et n'écrit rien non plus.
Var Suggest
Var SecureDns
Var ChoicesMade
Var SuggestBox
Var SecureDnsBox

Function ChoicesPage
  ${If} ${FileExists} "$LOCALAPPDATA\${APP}\profil\settings.json"
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$(TxtChoiceTitle)" "$(TxtChoiceSub)"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  nsDialogs::SetRTL $(^RTL)
  ${NSD_CreateLabel} 0 0 100% 20u "$(TxtChoiceIntro)"
  Pop $0
  ${NSD_CreateCheckbox} 0 26u 100% 28u "$(TxtChoiceSuggest)"
  Pop $SuggestBox
  ${NSD_SetState} $SuggestBox $Suggest
  ${NSD_CreateCheckbox} 0 60u 100% 28u "$(TxtChoiceDns)"
  Pop $SecureDnsBox
  ${NSD_SetState} $SecureDnsBox $SecureDns
  ${NSD_CreateLabel} 0 98u 100% 28u "$(TxtChoiceNote)"
  Pop $0
  nsDialogs::Show
FunctionEnd

Function ChoicesLeave
  ${NSD_GetState} $SuggestBox $Suggest
  ${NSD_GetState} $SecureDnsBox $SecureDns
  StrCpy $ChoicesMade 1
FunctionEnd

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
  StrCpy $Suggest 1
  StrCpy $SecureDns 1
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
  ${If} $ChoicesMade == 1
    WriteRegDWORD HKCU "Software\${APP}" "SearchSuggestions" $Suggest
    WriteRegDWORD HKCU "Software\${APP}" "SecureDns" $SecureDns
  ${EndIf}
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
