# Traductions de l'interface de Lynxi.
# Chaque entrée : le texte français (la clé) et sa traduction dans chaque langue.
# Pour régénérer src/i18n.json :  python3 i18n/translations.py
# {0}, {1}… sont remplacés par des nombres ou des noms.

import json, os

LANGS = [
    ("fr", "Français"), ("en", "English"), ("es", "Español"), ("de", "Deutsch"), ("it", "Italiano"),
    ("pt", "Português"), ("ru", "Русский"), ("zh", "中文（简体）"), ("ja", "日本語"), ("hi", "हिन्दी"),
    ("ar", "العربية"),
]

# Ordre des colonnes : en, es, de, it, pt, ru, zh, ja, hi
T = {
# ----- Barre d'outils -----
"Nouvel onglet": ["New tab", "Nueva pestaña", "Neuer Tab", "Nuova scheda", "Nova aba", "Новая вкладка", "新标签页", "新しいタブ", "नया टैब"],
"Nouvel onglet (Ctrl+T)": ["New tab (Ctrl+T)", "Nueva pestaña (Ctrl+T)", "Neuer Tab (Strg+T)", "Nuova scheda (Ctrl+T)", "Nova aba (Ctrl+T)", "Новая вкладка (Ctrl+T)", "新标签页 (Ctrl+T)", "新しいタブ (Ctrl+T)", "नया टैब (Ctrl+T)"],
"Précédent (Alt+←)": ["Back (Alt+←)", "Atrás (Alt+←)", "Zurück (Alt+←)", "Indietro (Alt+←)", "Voltar (Alt+←)", "Назад (Alt+←)", "后退 (Alt+←)", "戻る (Alt+←)", "पीछे (Alt+←)"],
"Suivant (Alt+→)": ["Forward (Alt+→)", "Adelante (Alt+→)", "Vorwärts (Alt+→)", "Avanti (Alt+→)", "Avançar (Alt+→)", "Вперёд (Alt+→)", "前进 (Alt+→)", "進む (Alt+→)", "आगे (Alt+→)"],
"Actualiser (F5)": ["Reload (F5)", "Recargar (F5)", "Neu laden (F5)", "Ricarica (F5)", "Recarregar (F5)", "Обновить (F5)", "重新加载 (F5)", "再読み込み (F5)", "पुनः लोड करें (F5)"],
"Accueil (Alt+Début)": ["Home (Alt+Home)", "Inicio (Alt+Inicio)", "Startseite (Alt+Pos1)", "Pagina iniziale (Alt+Home)", "Página inicial (Alt+Home)", "Домой (Alt+Home)", "主页 (Alt+Home)", "ホーム (Alt+Home)", "होम (Alt+Home)"],
"Accueil": ["Home", "Inicio", "Startseite", "Pagina iniziale", "Página inicial", "Домой", "主页", "ホーム", "होम"],
"Onglet privé : rien n'est enregistré": ["Private tab: nothing is saved", "Pestaña privada: no se guarda nada", "Privater Tab: nichts wird gespeichert", "Scheda privata: non viene salvato nulla", "Aba privada: nada é salvo", "Приватная вкладка: ничего не сохраняется", "隐私标签页：不保存任何内容", "プライベートタブ：何も保存されません", "निजी टैब: कुछ भी सहेजा नहीं जाता"],
"Rechercher ou saisir une adresse": ["Search or enter address", "Buscar o escribir una dirección", "Suchen oder Adresse eingeben", "Cerca o inserisci un indirizzo", "Pesquisar ou digitar um endereço", "Введите запрос или адрес", "搜索或输入网址", "検索またはアドレスを入力", "खोजें या पता दर्ज करें"],
"Navigation privée : rechercher ou saisir une adresse": ["Private browsing: search or enter address", "Navegación privada: buscar o escribir una dirección", "Privates Surfen: suchen oder Adresse eingeben", "Navigazione privata: cerca o inserisci un indirizzo", "Navegação privada: pesquisar ou digitar um endereço", "Приватный просмотр: введите запрос или адрес", "隐私浏览：搜索或输入网址", "プライベートブラウジング：検索またはアドレスを入力", "निजी ब्राउज़िंग: खोजें या पता दर्ज करें"],
"Réinitialiser le zoom (Ctrl+0)": ["Reset zoom (Ctrl+0)", "Restablecer zoom (Ctrl+0)", "Zoom zurücksetzen (Strg+0)", "Reimposta zoom (Ctrl+0)", "Redefinir zoom (Ctrl+0)", "Сбросить масштаб (Ctrl+0)", "重置缩放 (Ctrl+0)", "ズームをリセット (Ctrl+0)", "ज़ूम रीसेट करें (Ctrl+0)"],
"Bloqueur de pubs": ["Ad blocker", "Bloqueador de anuncios", "Werbeblocker", "Blocco pubblicità", "Bloqueador de anúncios", "Блокировщик рекламы", "广告拦截", "広告ブロッカー", "विज्ञापन अवरोधक"],
"Ajouter aux favoris (Ctrl+D)": ["Bookmark this page (Ctrl+D)", "Añadir a marcadores (Ctrl+D)", "Lesezeichen hinzufügen (Strg+D)", "Aggiungi ai segnalibri (Ctrl+D)", "Adicionar aos favoritos (Ctrl+D)", "Добавить в закладки (Ctrl+D)", "添加书签 (Ctrl+D)", "ブックマークに追加 (Ctrl+D)", "बुकमार्क करें (Ctrl+D)"],
"Retirer des favoris (Ctrl+D)": ["Remove bookmark (Ctrl+D)", "Quitar de marcadores (Ctrl+D)", "Lesezeichen entfernen (Strg+D)", "Rimuovi dai segnalibri (Ctrl+D)", "Remover dos favoritos (Ctrl+D)", "Удалить из закладок (Ctrl+D)", "移除书签 (Ctrl+D)", "ブックマークを削除 (Ctrl+D)", "बुकमार्क हटाएँ (Ctrl+D)"],
"Favori (Ctrl+D)": ["Bookmark (Ctrl+D)", "Marcador (Ctrl+D)", "Lesezeichen (Strg+D)", "Segnalibro (Ctrl+D)", "Favorito (Ctrl+D)", "Закладка (Ctrl+D)", "书签 (Ctrl+D)", "ブックマーク (Ctrl+D)", "बुकमार्क (Ctrl+D)"],
"Moteur de recherche": ["Search engine", "Motor de búsqueda", "Suchmaschine", "Motore di ricerca", "Mecanismo de pesquisa", "Поисковая система", "搜索引擎", "検索エンジン", "सर्च इंजन"],
"Favoris (Ctrl+B)": ["Bookmarks (Ctrl+B)", "Marcadores (Ctrl+B)", "Lesezeichen (Strg+B)", "Segnalibri (Ctrl+B)", "Favoritos (Ctrl+B)", "Закладки (Ctrl+B)", "书签 (Ctrl+B)", "ブックマーク (Ctrl+B)", "बुकमार्क (Ctrl+B)"],
"Historique (Ctrl+H)": ["History (Ctrl+H)", "Historial (Ctrl+H)", "Verlauf (Strg+H)", "Cronologia (Ctrl+H)", "Histórico (Ctrl+H)", "История (Ctrl+H)", "历史记录 (Ctrl+H)", "履歴 (Ctrl+H)", "इतिहास (Ctrl+H)"],
"Téléchargements (Ctrl+J)": ["Downloads (Ctrl+J)", "Descargas (Ctrl+J)", "Downloads (Strg+J)", "Download (Ctrl+J)", "Downloads (Ctrl+J)", "Загрузки (Ctrl+J)", "下载 (Ctrl+J)", "ダウンロード (Ctrl+J)", "डाउनलोड (Ctrl+J)"],
"Téléchargements : {0} en cours (Ctrl+J)": ["Downloads: {0} in progress (Ctrl+J)", "Descargas: {0} en curso (Ctrl+J)", "Downloads: {0} laufen (Strg+J)", "Download: {0} in corso (Ctrl+J)", "Downloads: {0} em andamento (Ctrl+J)", "Загрузки: выполняется {0} (Ctrl+J)", "下载：{0} 个进行中 (Ctrl+J)", "ダウンロード：{0} 件進行中 (Ctrl+J)", "डाउनलोड: {0} जारी (Ctrl+J)"],
"Nouvel onglet privé (Ctrl+Maj+N)": ["New private tab (Ctrl+Shift+N)", "Nueva pestaña privada (Ctrl+Mayús+N)", "Neuer privater Tab (Strg+Umschalt+N)", "Nuova scheda privata (Ctrl+Maiusc+N)", "Nova aba privada (Ctrl+Shift+N)", "Новая приватная вкладка (Ctrl+Shift+N)", "新建隐私标签页 (Ctrl+Shift+N)", "新しいプライベートタブ (Ctrl+Shift+N)", "नया निजी टैब (Ctrl+Shift+N)"],
"Plein écran (F11)": ["Full screen (F11)", "Pantalla completa (F11)", "Vollbild (F11)", "Schermo intero (F11)", "Tela cheia (F11)", "Полный экран (F11)", "全屏 (F11)", "全画面表示 (F11)", "पूर्ण स्क्रीन (F11)"],
"Ouvrir le menu": ["Open menu", "Abrir menú", "Menü öffnen", "Apri il menu", "Abrir menu", "Открыть меню", "打开菜单", "メニューを開く", "मेनू खोलें"],
"Rechercher dans la page": ["Find in page", "Buscar en la página", "Auf der Seite suchen", "Trova nella pagina", "Localizar na página", "Найти на странице", "在页面中查找", "ページ内を検索", "पेज में खोजें"],
"Précédent (Maj+Entrée)": ["Previous (Shift+Enter)", "Anterior (Mayús+Intro)", "Vorheriges (Umschalt+Eingabe)", "Precedente (Maiusc+Invio)", "Anterior (Shift+Enter)", "Предыдущее (Shift+Enter)", "上一个 (Shift+Enter)", "前へ (Shift+Enter)", "पिछला (Shift+Enter)"],
"Suivant (Entrée)": ["Next (Enter)", "Siguiente (Intro)", "Nächstes (Eingabe)", "Successivo (Invio)", "Próximo (Enter)", "Следующее (Enter)", "下一个 (Enter)", "次へ (Enter)", "अगला (Enter)"],
"Fermer (Échap)": ["Close (Esc)", "Cerrar (Esc)", "Schließen (Esc)", "Chiudi (Esc)", "Fechar (Esc)", "Закрыть (Esc)", "关闭 (Esc)", "閉じる (Esc)", "बंद करें (Esc)"],
"Fermer l'onglet (Ctrl+W)": ["Close tab (Ctrl+W)", "Cerrar pestaña (Ctrl+W)", "Tab schließen (Strg+W)", "Chiudi scheda (Ctrl+W)", "Fechar aba (Ctrl+W)", "Закрыть вкладку (Ctrl+W)", "关闭标签页 (Ctrl+W)", "タブを閉じる (Ctrl+W)", "टैब बंद करें (Ctrl+W)"],
"Fermer (Ctrl+W)": ["Close (Ctrl+W)", "Cerrar (Ctrl+W)", "Schließen (Strg+W)", "Chiudi (Ctrl+W)", "Fechar (Ctrl+W)", "Закрыть (Ctrl+W)", "关闭 (Ctrl+W)", "閉じる (Ctrl+W)", "बंद करें (Ctrl+W)"],
"Aucun résultat": ["No results", "Sin resultados", "Keine Treffer", "Nessun risultato", "Nenhum resultado", "Ничего не найдено", "无结果", "見つかりません", "कोई परिणाम नहीं"],
"Arrêter le chargement": ["Stop loading", "Detener la carga", "Laden abbrechen", "Interrompi caricamento", "Parar carregamento", "Остановить загрузку", "停止加载", "読み込みを中止", "लोड करना रोकें"],
"Bloqueur actif : {0} pubs et traqueurs bloqués sur cette page. Cliquer pour le désactiver sur ce site.": [
  "Blocker on: {0} ads and trackers blocked on this page. Click to turn it off for this site.",
  "Bloqueador activo: {0} anuncios y rastreadores bloqueados en esta página. Haz clic para desactivarlo en este sitio.",
  "Blocker aktiv: {0} Werbungen und Tracker auf dieser Seite blockiert. Klicken, um ihn für diese Website zu deaktivieren.",
  "Blocco attivo: {0} annunci e tracker bloccati in questa pagina. Fai clic per disattivarlo su questo sito.",
  "Bloqueador ativo: {0} anúncios e rastreadores bloqueados nesta página. Clique para desativá-lo neste site.",
  "Блокировщик включён: на этой странице заблокировано {0} объявлений и трекеров. Нажмите, чтобы отключить его для этого сайта.",
  "拦截已开启：本页已拦截 {0} 个广告和跟踪器。点击可在此网站上关闭。",
  "ブロッカー有効：このページで {0} 件の広告とトラッカーをブロックしました。クリックするとこのサイトで無効になります。",
  "अवरोधक चालू: इस पेज पर {0} विज्ञापन और ट्रैकर ब्लॉक किए गए। इस साइट के लिए बंद करने हेतु क्लिक करें।"],
"Bloqueur désactivé sur ce site. Cliquer pour le réactiver.": ["Blocker off for this site. Click to turn it back on.", "Bloqueador desactivado en este sitio. Haz clic para reactivarlo.", "Blocker für diese Website deaktiviert. Klicken, um ihn wieder zu aktivieren.", "Blocco disattivato su questo sito. Fai clic per riattivarlo.", "Bloqueador desativado neste site. Clique para reativá-lo.", "Блокировщик отключён для этого сайта. Нажмите, чтобы включить снова.", "已在此网站上关闭拦截。点击重新开启。", "このサイトではブロッカーが無効です。クリックすると再び有効になります。", "इस साइट के लिए अवरोधक बंद है। फिर से चालू करने हेतु क्लिक करें।"],
# ----- Menu -----
"Zoom arrière (Ctrl -)": ["Zoom out (Ctrl -)", "Alejar (Ctrl -)", "Verkleinern (Strg -)", "Riduci (Ctrl -)", "Diminuir zoom (Ctrl -)", "Уменьшить (Ctrl -)", "缩小 (Ctrl -)", "縮小 (Ctrl -)", "ज़ूम आउट (Ctrl -)"],
"Réinitialiser (Ctrl 0)": ["Reset (Ctrl 0)", "Restablecer (Ctrl 0)", "Zurücksetzen (Strg 0)", "Reimposta (Ctrl 0)", "Redefinir (Ctrl 0)", "Сбросить (Ctrl 0)", "重置 (Ctrl 0)", "リセット (Ctrl 0)", "रीसेट (Ctrl 0)"],
"Zoom avant (Ctrl +)": ["Zoom in (Ctrl +)", "Acercar (Ctrl +)", "Vergrößern (Strg +)", "Ingrandisci (Ctrl +)", "Aumentar zoom (Ctrl +)", "Увеличить (Ctrl +)", "放大 (Ctrl +)", "拡大 (Ctrl +)", "ज़ूम इन (Ctrl +)"],
"Nouvel onglet privé": ["New private tab", "Nueva pestaña privada", "Neuer privater Tab", "Nuova scheda privata", "Nova aba privada", "Новая приватная вкладка", "新建隐私标签页", "新しいプライベートタブ", "नया निजी टैब"],
"Ctrl+Maj+N": ["Ctrl+Shift+N", "Ctrl+Mayús+N", "Strg+Umschalt+N", "Ctrl+Maiusc+N", "Ctrl+Shift+N", "Ctrl+Shift+N", "Ctrl+Shift+N", "Ctrl+Shift+N", "Ctrl+Shift+N"],
"Favoris": ["Bookmarks", "Marcadores", "Lesezeichen", "Segnalibri", "Favoritos", "Закладки", "书签", "ブックマーク", "बुकमार्क"],
"Historique": ["History", "Historial", "Verlauf", "Cronologia", "Histórico", "История", "历史记录", "履歴", "इतिहास"],
"Téléchargements": ["Downloads", "Descargas", "Downloads", "Download", "Downloads", "Загрузки", "下载", "ダウンロード", "डाउनलोड"],
"Zoom": ["Zoom", "Zoom", "Zoom", "Zoom", "Zoom", "Масштаб", "缩放", "ズーム", "ज़ूम"],
"Imprimer…": ["Print…", "Imprimir…", "Drucken…", "Stampa…", "Imprimir…", "Печать…", "打印…", "印刷…", "प्रिंट करें…"],
"Outils de développement": ["Developer tools", "Herramientas de desarrollo", "Entwicklerwerkzeuge", "Strumenti di sviluppo", "Ferramentas do desenvolvedor", "Инструменты разработчика", "开发者工具", "開発者ツール", "डेवलपर टूल"],
"Ouvrir avec Servo (expérimental)": ["Open with Servo (experimental)", "Abrir con Servo (experimental)", "Mit Servo öffnen (experimentell)", "Apri con Servo (sperimentale)", "Abrir com Servo (experimental)", "Открыть в Servo (экспериментально)", "用 Servo 打开（实验性）", "Servo で開く（試験版）", "Servo से खोलें (प्रायोगिक)"],
"Paramètres": ["Settings", "Ajustes", "Einstellungen", "Impostazioni", "Configurações", "Настройки", "设置", "設定", "सेटिंग्स"],
"Quitter": ["Quit", "Salir", "Beenden", "Esci", "Sair", "Выход", "退出", "終了", "बाहर निकलें"],
# ----- Pages : historique, favoris, téléchargements -----
"Rechercher dans l'historique": ["Search history", "Buscar en el historial", "Verlauf durchsuchen", "Cerca nella cronologia", "Pesquisar no histórico", "Поиск в истории", "搜索历史记录", "履歴を検索", "इतिहास में खोजें"],
"Rechercher dans les favoris": ["Search bookmarks", "Buscar en marcadores", "Lesezeichen durchsuchen", "Cerca nei segnalibri", "Pesquisar nos favoritos", "Поиск в закладках", "搜索书签", "ブックマークを検索", "बुकमार्क में खोजें"],
"Supprimer": ["Delete", "Eliminar", "Löschen", "Elimina", "Excluir", "Удалить", "删除", "削除", "हटाएँ"],
"Retirer des favoris": ["Remove bookmark", "Quitar de marcadores", "Lesezeichen entfernen", "Rimuovi dai segnalibri", "Remover dos favoritos", "Удалить из закладок", "移除书签", "ブックマークを削除", "बुकमार्क हटाएँ"],
"Effacer tout l'historique": ["Clear all history", "Borrar todo el historial", "Gesamten Verlauf löschen", "Cancella tutta la cronologia", "Limpar todo o histórico", "Очистить всю историю", "清除全部历史记录", "履歴をすべて消去", "पूरा इतिहास मिटाएँ"],
"Effacer la liste": ["Clear list", "Borrar la lista", "Liste leeren", "Cancella elenco", "Limpar lista", "Очистить список", "清空列表", "リストを消去", "सूची मिटाएँ"],
"Annuler": ["Cancel", "Cancelar", "Abbrechen", "Annulla", "Cancelar", "Отмена", "取消", "キャンセル", "रद्द करें"],
"Ouvrir": ["Open", "Abrir", "Öffnen", "Apri", "Abrir", "Открыть", "打开", "開く", "खोलें"],
"Afficher dans le dossier": ["Show in folder", "Mostrar en la carpeta", "Im Ordner anzeigen", "Mostra nella cartella", "Mostrar na pasta", "Показать в папке", "在文件夹中显示", "フォルダーに表示", "फ़ोल्डर में दिखाएँ"],
"Réessayer": ["Retry", "Reintentar", "Erneut versuchen", "Riprova", "Tentar novamente", "Повторить", "重试", "再試行", "पुनः प्रयास करें"],
"Aucun téléchargement": ["No downloads", "No hay descargas", "Keine Downloads", "Nessun download", "Nenhum download", "Нет загрузок", "没有下载", "ダウンロードはありません", "कोई डाउनलोड नहीं"],
"Annulé": ["Canceled", "Cancelado", "Abgebrochen", "Annullato", "Cancelado", "Отменено", "已取消", "キャンセル済み", "रद्द किया गया"],
"Échec du téléchargement": ["Download failed", "Error en la descarga", "Download fehlgeschlagen", "Download non riuscito", "Falha no download", "Ошибка загрузки", "下载失败", "ダウンロードに失敗しました", "डाउनलोड विफल"],
"{0} sur {1} · {2} %": ["{0} of {1} · {2}%", "{0} de {1} · {2} %", "{0} von {1} · {2} %", "{0} di {1} · {2}%", "{0} de {1} · {2}%", "{0} из {1} · {2} %", "{0} / {1} · {2}%", "{0} / {1} · {2}%", "{1} में से {0} · {2}%"],
"{0} téléchargés": ["{0} downloaded", "{0} descargados", "{0} heruntergeladen", "{0} scaricati", "{0} baixados", "Загружено {0}", "已下载 {0}", "{0} ダウンロード済み", "{0} डाउनलोड हुआ"],
"o": ["B", "B", "B", "B", "B", "Б", "B", "B", "B"],
"Ko": ["KB", "KB", "KB", "KB", "KB", "КБ", "KB", "KB", "KB"],
"Mo": ["MB", "MB", "MB", "MB", "MB", "МБ", "MB", "MB", "MB"],
"Go": ["GB", "GB", "GB", "GB", "GB", "ГБ", "GB", "GB", "GB"],
"To": ["TB", "TB", "TB", "TB", "TB", "ТБ", "TB", "TB", "TB"],
"Aujourd'hui": ["Today", "Hoy", "Heute", "Oggi", "Hoje", "Сегодня", "今天", "今日", "आज"],
"Hier": ["Yesterday", "Ayer", "Gestern", "Ieri", "Ontem", "Вчера", "昨天", "昨日", "कल"],
"Ton historique est vide": ["Your history is empty", "Tu historial está vacío", "Dein Verlauf ist leer", "La cronologia è vuota", "Seu histórico está vazio", "История пуста", "历史记录为空", "履歴はありません", "आपका इतिहास खाली है"],
"Aucun favori pour l'instant. Clique sur ☆ dans la barre d'adresse pour en ajouter.": ["No bookmarks yet. Click ☆ in the address bar to add one.", "Aún no hay marcadores. Haz clic en ☆ en la barra de direcciones para añadir uno.", "Noch keine Lesezeichen. Klicke in der Adressleiste auf ☆, um eines hinzuzufügen.", "Ancora nessun segnalibro. Fai clic su ☆ nella barra degli indirizzi per aggiungerne uno.", "Nenhum favorito ainda. Clique em ☆ na barra de endereços para adicionar.", "Закладок пока нет. Нажмите ☆ в адресной строке, чтобы добавить.", "还没有书签。点击地址栏中的 ☆ 添加。", "ブックマークはまだありません。アドレスバーの ☆ をクリックして追加できます。", "अभी कोई बुकमार्क नहीं। जोड़ने के लिए पता बार में ☆ पर क्लिक करें।"],
"Clique sur ☆ dans la barre d'adresse pour ajouter des favoris ici.": ["Click ☆ in the address bar to add bookmarks here.", "Haz clic en ☆ en la barra de direcciones para añadir marcadores aquí.", "Klicke in der Adressleiste auf ☆, um hier Lesezeichen hinzuzufügen.", "Fai clic su ☆ nella barra degli indirizzi per aggiungere segnalibri qui.", "Clique em ☆ na barra de endereços para adicionar favoritos aqui.", "Нажмите ☆ в адресной строке, чтобы добавить закладки сюда.", "点击地址栏中的 ☆ 即可在此添加书签。", "アドレスバーの ☆ をクリックすると、ここにブックマークが追加されます。", "यहाँ बुकमार्क जोड़ने के लिए पता बार में ☆ पर क्लिक करें।"],
"Ctrl+T nouvel onglet · Ctrl+Maj+N onglet privé": ["Ctrl+T new tab · Ctrl+Shift+N private tab", "Ctrl+T nueva pestaña · Ctrl+Mayús+N pestaña privada", "Strg+T neuer Tab · Strg+Umschalt+N privater Tab", "Ctrl+T nuova scheda · Ctrl+Maiusc+N scheda privata", "Ctrl+T nova aba · Ctrl+Shift+N aba privada", "Ctrl+T новая вкладка · Ctrl+Shift+N приватная вкладка", "Ctrl+T 新标签页 · Ctrl+Shift+N 隐私标签页", "Ctrl+T 新しいタブ · Ctrl+Shift+N プライベートタブ", "Ctrl+T नया टैब · Ctrl+Shift+N निजी टैब"],
"Rechercher avec {0}": ["Search with {0}", "Buscar con {0}", "Mit {0} suchen", "Cerca con {0}", "Pesquisar com {0}", "Искать в {0}", "使用 {0} 搜索", "{0} で検索", "{0} से खोजें"],
"Rechercher avec {0} ou saisir une adresse": ["Search with {0} or enter address", "Buscar con {0} o escribir una dirección", "Mit {0} suchen oder Adresse eingeben", "Cerca con {0} o inserisci un indirizzo", "Pesquisar com {0} ou digitar um endereço", "Искать в {0} или ввести адрес", "使用 {0} 搜索或输入网址", "{0} で検索またはアドレスを入力", "{0} से खोजें या पता दर्ज करें"],
"Aller à cette adresse": ["Go to this address", "Ir a esta dirección", "Diese Adresse öffnen", "Vai a questo indirizzo", "Ir para este endereço", "Перейти по адресу", "转到此网址", "このアドレスに移動", "इस पते पर जाएँ"],
"Cliquer encore pour confirmer": ["Click again to confirm", "Haz clic de nuevo para confirmar", "Zum Bestätigen erneut klicken", "Fai di nuovo clic per confermare", "Clique novamente para confirmar", "Нажмите ещё раз для подтверждения", "再次点击以确认", "もう一度クリックして確定", "पुष्टि के लिए फिर से क्लिक करें"],
# ----- Paramètres -----
"Langue": ["Language", "Idioma", "Sprache", "Lingua", "Idioma", "Язык", "语言", "言語", "भाषा"],
"Langue de l'interface. « Automatique » suit la langue de Windows.": ["Interface language. \"Automatic\" follows the Windows language.", "Idioma de la interfaz. «Automático» usa el idioma de Windows.", "Sprache der Oberfläche. „Automatisch“ folgt der Windows-Sprache.", "Lingua dell'interfaccia. «Automatica» segue la lingua di Windows.", "Idioma da interface. \"Automático\" segue o idioma do Windows.", "Язык интерфейса. «Автоматически» — как в Windows.", "界面语言。“自动”跟随 Windows 语言。", "表示言語。「自動」は Windows の言語に従います。", "इंटरफ़ेस की भाषा। \"स्वचालित\" Windows की भाषा का पालन करता है।"],
"Automatique": ["Automatic", "Automático", "Automatisch", "Automatica", "Automático", "Автоматически", "自动", "自動", "स्वचालित"],
"Moteur d'affichage": ["Rendering engine", "Motor de renderizado", "Darstellungs-Engine", "Motore di rendering", "Motor de renderização", "Движок отображения", "渲染引擎", "レンダリングエンジン", "रेंडरिंग इंजन"],
"Moteur": ["Engine", "Motor", "Engine", "Motore", "Motor", "Движок", "引擎", "エンジン", "इंजन"],
"WebView2 : le moteur de Microsoft Edge (Chromium), compatible avec tous les sites.": ["WebView2: the Microsoft Edge engine (Chromium), works with every site.", "WebView2: el motor de Microsoft Edge (Chromium), compatible con todos los sitios.", "WebView2: die Engine von Microsoft Edge (Chromium), mit allen Websites kompatibel.", "WebView2: il motore di Microsoft Edge (Chromium), compatibile con tutti i siti.", "WebView2: o motor do Microsoft Edge (Chromium), compatível com todos os sites.", "WebView2: движок Microsoft Edge (Chromium), совместим со всеми сайтами.", "WebView2：Microsoft Edge 的引擎（Chromium），兼容所有网站。", "WebView2：Microsoft Edge のエンジン（Chromium）。すべてのサイトに対応。", "WebView2: Microsoft Edge का इंजन (Chromium), सभी साइटों के साथ काम करता है।"],
"Servo : moteur écrit en Rust, créé à l'origine par Mozilla. Plus léger, mais expérimental : beaucoup de sites s'affichent mal et les vidéos ne sont pas encore prises en charge.": [
  "Servo: an engine written in Rust, originally created by Mozilla. Lighter, but experimental: many sites display incorrectly and videos are not supported yet.",
  "Servo: un motor escrito en Rust, creado originalmente por Mozilla. Más ligero, pero experimental: muchos sitios se ven mal y los vídeos aún no son compatibles.",
  "Servo: eine in Rust geschriebene Engine, ursprünglich von Mozilla entwickelt. Leichter, aber experimentell: Viele Websites werden fehlerhaft angezeigt und Videos werden noch nicht unterstützt.",
  "Servo: un motore scritto in Rust, creato originariamente da Mozilla. Più leggero, ma sperimentale: molti siti non vengono visualizzati correttamente e i video non sono ancora supportati.",
  "Servo: um motor escrito em Rust, criado originalmente pela Mozilla. Mais leve, mas experimental: muitos sites aparecem com erros e vídeos ainda não são suportados.",
  "Servo: движок на Rust, изначально созданный Mozilla. Легче, но экспериментальный: многие сайты отображаются неправильно, видео пока не поддерживается.",
  "Servo：用 Rust 编写的引擎，最初由 Mozilla 创建。更轻量，但仍属实验性：许多网站显示异常，暂不支持视频。",
  "Servo：Rust で書かれたエンジンで、元は Mozilla が開発。軽量ですが試験版です。多くのサイトが正しく表示されず、動画にはまだ対応していません。",
  "Servo: Rust में लिखा गया इंजन, जिसे मूल रूप से Mozilla ने बनाया। हल्का, लेकिन प्रायोगिक: कई साइटें ठीक से नहीं दिखतीं और वीडियो अभी समर्थित नहीं हैं।"],
"Le moteur Servo n'est pas installé (relance l'installateur et coche « Moteur Servo »).": ["The Servo engine is not installed (run the installer again and tick \"Servo engine\").", "El motor Servo no está instalado (vuelve a ejecutar el instalador y marca «Motor Servo»).", "Die Servo-Engine ist nicht installiert (starte das Installationsprogramm erneut und wähle „Servo-Engine“).", "Il motore Servo non è installato (riavvia il programma di installazione e seleziona «Motore Servo»).", "O motor Servo não está instalado (execute o instalador novamente e marque \"Motor Servo\").", "Движок Servo не установлен (запустите установщик снова и отметьте «Движок Servo»).", "未安装 Servo 引擎（请重新运行安装程序并勾选“Servo 引擎”）。", "Servo エンジンがインストールされていません（インストーラーを再実行し「Servo エンジン」を選択してください）。", "Servo इंजन इंस्टॉल नहीं है (इंस्टॉलर फिर से चलाएँ और \"Servo इंजन\" चुनें)।"],
"Servo (expérimental)": ["Servo (experimental)", "Servo (experimental)", "Servo (experimentell)", "Servo (sperimentale)", "Servo (experimental)", "Servo (экспериментально)", "Servo（实验性）", "Servo（試験版）", "Servo (प्रायोगिक)"],
"Recherche": ["Search", "Búsqueda", "Suche", "Ricerca", "Pesquisa", "Поиск", "搜索", "検索", "खोज"],
"Utilisé par la barre d'adresse et la page Nouvel onglet.": ["Used by the address bar and the New tab page.", "Lo usan la barra de direcciones y la página Nueva pestaña.", "Wird von der Adressleiste und der Seite „Neuer Tab“ verwendet.", "Usato dalla barra degli indirizzi e dalla pagina Nuova scheda.", "Usado pela barra de endereços e pela página Nova aba.", "Используется адресной строкой и новой вкладкой.", "用于地址栏和新标签页。", "アドレスバーと新しいタブで使用します。", "पता बार और नया टैब पेज द्वारा उपयोग किया जाता है।"],
"Performances et mémoire": ["Performance and memory", "Rendimiento y memoria", "Leistung und Speicher", "Prestazioni e memoria", "Desempenho e memória", "Производительность и память", "性能与内存", "パフォーマンスとメモリ", "प्रदर्शन और मेमोरी"],
"Mettre en veille les onglets inactifs": ["Put inactive tabs to sleep", "Suspender las pestañas inactivas", "Inaktive Tabs in den Ruhezustand versetzen", "Sospendi le schede inattive", "Suspender abas inativas", "Усыплять неактивные вкладки", "让不活动的标签页休眠", "使っていないタブをスリープ", "निष्क्रिय टैब को स्लीप करें"],
"Un onglet que tu ne regardes pas est mis en pause pour libérer de la mémoire. Il se réveille dès que tu cliques dessus. Les onglets qui jouent du son ne sont jamais mis en veille.": [
  "A tab you are not looking at is paused to free memory. It wakes up as soon as you click it. Tabs playing sound are never put to sleep.",
  "Una pestaña que no estás viendo se pausa para liberar memoria. Se reactiva en cuanto haces clic en ella. Las pestañas que reproducen sonido nunca se suspenden.",
  "Ein Tab, den du nicht ansiehst, wird pausiert, um Speicher freizugeben. Er wacht auf, sobald du ihn anklickst. Tabs, die Ton abspielen, werden nie pausiert.",
  "Una scheda che non stai guardando viene messa in pausa per liberare memoria. Si riattiva appena ci fai clic. Le schede che riproducono audio non vengono mai sospese.",
  "Uma aba que você não está vendo é pausada para liberar memória. Ela volta assim que você clica nela. Abas que tocam som nunca são suspensas.",
  "Вкладка, которую вы не смотрите, приостанавливается, чтобы освободить память. Она проснётся, как только вы на неё нажмёте. Вкладки, воспроизводящие звук, не усыпляются.",
  "不在查看的标签页会暂停以释放内存，点击后立即恢复。正在播放声音的标签页不会休眠。",
  "表示していないタブは一時停止してメモリを解放します。クリックするとすぐに再開します。音声を再生中のタブはスリープしません。",
  "जो टैब आप नहीं देख रहे, उसे मेमोरी बचाने के लिए रोका जाता है। क्लिक करते ही वह फिर चालू हो जाता है। आवाज़ चला रहे टैब कभी स्लीप नहीं होते।"],
"Économie de mémoire": ["Memory saver", "Ahorro de memoria", "Speichersparmodus", "Risparmio memoria", "Economia de memória", "Экономия памяти", "内存节省", "メモリセーバー", "मेमोरी सेवर"],
"Regroupe les onglets dans moins de processus et coupe les services en arrière-plan. Prend effet au prochain démarrage de Lynxi.": [
  "Groups tabs into fewer processes and turns off background services. Takes effect the next time Lynxi starts.",
  "Agrupa las pestañas en menos procesos y desactiva los servicios en segundo plano. Se aplica la próxima vez que se inicie Lynxi.",
  "Fasst Tabs in weniger Prozessen zusammen und deaktiviert Hintergrunddienste. Wirkt beim nächsten Start von Lynxi.",
  "Raggruppa le schede in meno processi e disattiva i servizi in background. Ha effetto al prossimo avvio di Lynxi.",
  "Agrupa as abas em menos processos e desliga serviços em segundo plano. Vale a partir da próxima vez que o Lynxi abrir.",
  "Объединяет вкладки в меньшее число процессов и отключает фоновые службы. Вступит в силу при следующем запуске Lynxi.",
  "将标签页合并到更少的进程中并关闭后台服务。下次启动 Lynxi 时生效。",
  "タブを少ないプロセスにまとめ、バックグラウンドのサービスを停止します。次回 Lynxi の起動時に有効になります。",
  "टैब को कम प्रोसेस में समूहित करता है और बैकग्राउंड सेवाएँ बंद करता है। Lynxi के अगली बार शुरू होने पर लागू होता है।"],
"Démarrage et barre d'adresse": ["Startup and address bar", "Inicio y barra de direcciones", "Start und Adressleiste", "Avvio e barra degli indirizzi", "Inicialização e barra de endereços", "Запуск и адресная строка", "启动与地址栏", "起動とアドレスバー", "स्टार्टअप और पता बार"],
"Rouvrir les onglets de la dernière fois": ["Reopen tabs from last time", "Reabrir las pestañas de la última vez", "Tabs der letzten Sitzung wieder öffnen", "Riapri le schede dell'ultima volta", "Reabrir as abas da última vez", "Восстанавливать вкладки прошлого сеанса", "重新打开上次的标签页", "前回のタブを再度開く", "पिछली बार के टैब फिर से खोलें"],
"Les onglets se rechargent seulement quand tu cliques dessus, pour un démarrage rapide. Ctrl+Maj+T rouvre le dernier onglet fermé.": [
  "Tabs reload only when you click them, for a fast startup. Ctrl+Shift+T reopens the last closed tab.",
  "Las pestañas se recargan solo cuando haces clic en ellas, para un inicio rápido. Ctrl+Mayús+T reabre la última pestaña cerrada.",
  "Tabs werden erst beim Anklicken neu geladen, für einen schnellen Start. Strg+Umschalt+T öffnet den zuletzt geschlossenen Tab wieder.",
  "Le schede si ricaricano solo quando ci fai clic, per un avvio rapido. Ctrl+Maiusc+T riapre l'ultima scheda chiusa.",
  "As abas só recarregam quando você clica nelas, para uma inicialização rápida. Ctrl+Shift+T reabre a última aba fechada.",
  "Вкладки загружаются, только когда вы на них нажимаете, — для быстрого запуска. Ctrl+Shift+T снова открывает последнюю закрытую вкладку.",
  "标签页仅在点击时重新加载，启动更快。Ctrl+Shift+T 可重新打开最近关闭的标签页。",
  "高速起動のため、タブはクリックしたときにだけ読み込まれます。Ctrl+Shift+T で最後に閉じたタブを開き直せます。",
  "तेज़ स्टार्टअप के लिए टैब तभी लोड होते हैं जब आप उन पर क्लिक करते हैं। Ctrl+Shift+T आखिरी बंद टैब फिर से खोलता है।"],
"Suggestions du moteur de recherche": ["Search engine suggestions", "Sugerencias del motor de búsqueda", "Suchvorschläge", "Suggerimenti del motore di ricerca", "Sugestões do mecanismo de pesquisa", "Подсказки поисковой системы", "搜索引擎建议", "検索候補", "सर्च इंजन सुझाव"],
"Propose des recherches pendant que tu tapes. Ce que tu tapes est envoyé au moteur choisi (jamais dans un onglet privé).": [
  "Suggests searches as you type. What you type is sent to the chosen engine (never in a private tab).",
  "Sugiere búsquedas mientras escribes. Lo que escribes se envía al motor elegido (nunca en una pestaña privada).",
  "Schlägt beim Tippen Suchen vor. Deine Eingabe wird an die gewählte Suchmaschine gesendet (nie in einem privaten Tab).",
  "Suggerisce ricerche mentre scrivi. Ciò che scrivi viene inviato al motore scelto (mai in una scheda privata).",
  "Sugere pesquisas enquanto você digita. O que você digita é enviado ao mecanismo escolhido (nunca em uma aba privada).",
  "Предлагает запросы во время ввода. Введённый текст отправляется выбранной поисковой системе (никогда в приватной вкладке).",
  "输入时提供搜索建议。输入的内容会发送到所选搜索引擎（隐私标签页中从不发送）。",
  "入力中に検索候補を表示します。入力内容は選択した検索エンジンに送信されます（プライベートタブでは送信されません）。",
  "टाइप करते समय खोज सुझाता है। आप जो टाइप करते हैं वह चुने गए इंजन को भेजा जाता है (निजी टैब में कभी नहीं)।"],
"Bloqueur de pubs et de traqueurs": ["Ad and tracker blocker", "Bloqueador de anuncios y rastreadores", "Werbe- und Tracker-Blocker", "Blocco di pubblicità e tracker", "Bloqueador de anúncios e rastreadores", "Блокировщик рекламы и трекеров", "广告与跟踪器拦截", "広告・トラッカーブロッカー", "विज्ञापन और ट्रैकर अवरोधक"],
"Bloquer les pubs et les traqueurs": ["Block ads and trackers", "Bloquear anuncios y rastreadores", "Werbung und Tracker blockieren", "Blocca pubblicità e tracker", "Bloquear anúncios e rastreadores", "Блокировать рекламу и трекеры", "拦截广告和跟踪器", "広告とトラッカーをブロック", "विज्ञापन और ट्रैकर ब्लॉक करें"],
"Environ 47 000 domaines de pub, de pistage et de logiciels malveillants (liste StevenBlack). Sur YouTube, les pubs vidéo sont sautées automatiquement.": [
  "About 47,000 ad, tracking and malware domains (StevenBlack list). On YouTube, video ads are skipped automatically.",
  "Unos 47 000 dominios de publicidad, rastreo y malware (lista StevenBlack). En YouTube, los anuncios de vídeo se saltan automáticamente.",
  "Etwa 47.000 Werbe-, Tracking- und Malware-Domains (StevenBlack-Liste). Auf YouTube werden Videowerbungen automatisch übersprungen.",
  "Circa 47.000 domini di pubblicità, tracciamento e malware (elenco StevenBlack). Su YouTube gli annunci video vengono saltati automaticamente.",
  "Cerca de 47.000 domínios de anúncios, rastreamento e malware (lista StevenBlack). No YouTube, os anúncios em vídeo são pulados automaticamente.",
  "Около 47 000 доменов рекламы, слежки и вредоносных программ (список StevenBlack). На YouTube видеореклама пропускается автоматически.",
  "约 47,000 个广告、跟踪和恶意软件域名（StevenBlack 列表）。在 YouTube 上会自动跳过视频广告。",
  "広告・追跡・マルウェアの約 47,000 ドメイン（StevenBlack リスト）。YouTube では動画広告を自動でスキップします。",
  "लगभग 47,000 विज्ञापन, ट्रैकिंग और मैलवेयर डोमेन (StevenBlack सूची)। YouTube पर वीडियो विज्ञापन अपने आप छोड़ दिए जाते हैं।"],
"Sites où le bloqueur est désactivé": ["Sites where the blocker is off", "Sitios con el bloqueador desactivado", "Websites, auf denen der Blocker aus ist", "Siti in cui il blocco è disattivato", "Sites com o bloqueador desativado", "Сайты, где блокировщик отключён", "已关闭拦截的网站", "ブロッカーを無効にしたサイト", "वे साइटें जहाँ अवरोधक बंद है"],
"Aucun. Clique sur le bouclier dans la barre d'adresse pour le désactiver sur un site.": ["None. Click the shield in the address bar to turn it off for a site.", "Ninguno. Haz clic en el escudo de la barra de direcciones para desactivarlo en un sitio.", "Keine. Klicke auf das Schild in der Adressleiste, um ihn für eine Website zu deaktivieren.", "Nessuno. Fai clic sullo scudo nella barra degli indirizzi per disattivarlo su un sito.", "Nenhum. Clique no escudo na barra de endereços para desativá-lo em um site.", "Нет. Нажмите на щит в адресной строке, чтобы отключить его для сайта.", "无。点击地址栏中的盾牌图标即可对某网站关闭。", "なし。アドレスバーの盾アイコンをクリックするとサイトごとに無効にできます。", "कोई नहीं। किसी साइट के लिए बंद करने हेतु पता बार में ढाल पर क्लिक करें।"],
"Réactiver le bloqueur sur ce site": ["Turn the blocker back on for this site", "Reactivar el bloqueador en este sitio", "Blocker für diese Website wieder aktivieren", "Riattiva il blocco su questo sito", "Reativar o bloqueador neste site", "Снова включить блокировщик для этого сайта", "在此网站上重新开启拦截", "このサイトでブロッカーを再び有効にする", "इस साइट के लिए अवरोधक फिर से चालू करें"],
"Mots de passe et formulaires": ["Passwords and forms", "Contraseñas y formularios", "Passwörter und Formulare", "Password e moduli", "Senhas e formulários", "Пароли и формы", "密码和表单", "パスワードとフォーム", "पासवर्ड और फ़ॉर्म"],
"Proposer d'enregistrer les mots de passe": ["Offer to save passwords", "Ofrecer guardar contraseñas", "Speichern von Passwörtern anbieten", "Proponi di salvare le password", "Oferecer para salvar senhas", "Предлагать сохранять пароли", "提示保存密码", "パスワードの保存を確認する", "पासवर्ड सहेजने का सुझाव दें"],
"Ils sont chiffrés par Windows dans ton profil Lynxi et remplis automatiquement à la connexion.": ["They are encrypted by Windows in your Lynxi profile and filled in automatically when you sign in.", "Windows las cifra en tu perfil de Lynxi y se rellenan automáticamente al iniciar sesión.", "Sie werden von Windows in deinem Lynxi-Profil verschlüsselt und bei der Anmeldung automatisch ausgefüllt.", "Vengono crittografate da Windows nel tuo profilo Lynxi e compilate automaticamente all'accesso.", "Elas são criptografadas pelo Windows no seu perfil do Lynxi e preenchidas automaticamente ao entrar.", "Они шифруются Windows в вашем профиле Lynxi и подставляются автоматически при входе.", "密码由 Windows 加密保存在你的 Lynxi 配置文件中，登录时自动填写。", "パスワードは Windows によって Lynxi のプロファイル内で暗号化され、ログイン時に自動入力されます。", "ये Windows द्वारा आपकी Lynxi प्रोफ़ाइल में एन्क्रिप्ट किए जाते हैं और साइन इन करते समय अपने आप भरे जाते हैं।"],
"Remplissage automatique des formulaires": ["Autofill forms", "Autocompletar formularios", "Formulare automatisch ausfüllen", "Compilazione automatica dei moduli", "Preenchimento automático de formulários", "Автозаполнение форм", "自动填写表单", "フォームの自動入力", "फ़ॉर्म अपने आप भरें"],
"Nom, adresse, e-mail, téléphone…": ["Name, address, email, phone…", "Nombre, dirección, correo, teléfono…", "Name, Adresse, E-Mail, Telefon…", "Nome, indirizzo, e-mail, telefono…", "Nome, endereço, e-mail, telefone…", "Имя, адрес, эл. почта, телефон…", "姓名、地址、电子邮件、电话…", "名前、住所、メール、電話番号…", "नाम, पता, ईमेल, फ़ोन…"],
"Effacer ce qui est enregistré": ["Clear saved data", "Borrar lo guardado", "Gespeicherte Daten löschen", "Cancella i dati salvati", "Limpar dados salvos", "Удалить сохранённое", "清除已保存的内容", "保存済みの内容を消去", "सहेजा गया डेटा मिटाएँ"],
"Le moteur WebView2 ne permet pas d'afficher la liste des mots de passe, seulement de les effacer.": ["The WebView2 engine cannot list saved passwords, only clear them.", "El motor WebView2 no permite ver la lista de contraseñas, solo borrarlas.", "Die WebView2-Engine kann gespeicherte Passwörter nicht auflisten, nur löschen.", "Il motore WebView2 non permette di elencare le password, solo di cancellarle.", "O motor WebView2 não permite listar as senhas, apenas apagá-las.", "Движок WebView2 не умеет показывать список паролей, только удалять их.", "WebView2 引擎无法列出已保存的密码，只能清除。", "WebView2 エンジンでは保存済みパスワードを一覧表示できず、消去のみ可能です。", "WebView2 इंजन सहेजे गए पासवर्ड की सूची नहीं दिखा सकता, केवल उन्हें मिटा सकता है।"],
"Effacer les mots de passe": ["Clear passwords", "Borrar contraseñas", "Passwörter löschen", "Cancella password", "Limpar senhas", "Удалить пароли", "清除密码", "パスワードを消去", "पासवर्ड मिटाएँ"],
"Effacer les formulaires": ["Clear form data", "Borrar formularios", "Formulardaten löschen", "Cancella moduli", "Limpar formulários", "Удалить данные форм", "清除表单数据", "フォームデータを消去", "फ़ॉर्म डेटा मिटाएँ"],
"Mots de passe effacés": ["Passwords cleared", "Contraseñas borradas", "Passwörter gelöscht", "Password cancellate", "Senhas apagadas", "Пароли удалены", "密码已清除", "パスワードを消去しました", "पासवर्ड मिटा दिए गए"],
"Formulaires effacés": ["Form data cleared", "Formularios borrados", "Formulardaten gelöscht", "Moduli cancellati", "Formulários apagados", "Данные форм удалены", "表单数据已清除", "フォームデータを消去しました", "फ़ॉर्म डेटा मिटा दिया गया"],
"Vie privée": ["Privacy", "Privacidad", "Datenschutz", "Privacy", "Privacidade", "Конфиденциальность", "隐私", "プライバシー", "गोपनीयता"],
"Historique et favoris": ["History and bookmarks", "Historial y marcadores", "Verlauf und Lesezeichen", "Cronologia e segnalibri", "Histórico e favoritos", "История и закладки", "历史记录和书签", "履歴とブックマーク", "इतिहास और बुकमार्क"],
"{0} pages dans l'historique, {1} favoris.": ["{0} pages in history, {1} bookmarks.", "{0} páginas en el historial, {1} marcadores.", "{0} Seiten im Verlauf, {1} Lesezeichen.", "{0} pagine nella cronologia, {1} segnalibri.", "{0} páginas no histórico, {1} favoritos.", "Страниц в истории: {0}, закладок: {1}.", "历史记录中有 {0} 个页面，{1} 个书签。", "履歴に {0} ページ、ブックマーク {1} 件。", "इतिहास में {0} पेज, {1} बुकमार्क।"],
"Gérer l'historique": ["Manage history", "Gestionar historial", "Verlauf verwalten", "Gestisci cronologia", "Gerenciar histórico", "Управление историей", "管理历史记录", "履歴を管理", "इतिहास प्रबंधित करें"],
"Cookies et données des sites": ["Cookies and site data", "Cookies y datos de sitios", "Cookies und Website-Daten", "Cookie e dati dei siti", "Cookies e dados de sites", "Файлы cookie и данные сайтов", "Cookie 和网站数据", "Cookie とサイトデータ", "कुकी और साइट डेटा"],
"Te déconnecte de tous les sites et vide le cache.": ["Signs you out of all sites and clears the cache.", "Cierra tu sesión en todos los sitios y vacía la caché.", "Meldet dich von allen Websites ab und leert den Cache.", "Esce da tutti i siti e svuota la cache.", "Desconecta você de todos os sites e limpa o cache.", "Выход со всех сайтов и очистка кэша.", "退出所有网站并清空缓存。", "すべてのサイトからログアウトし、キャッシュを消去します。", "सभी साइटों से साइन आउट करता है और कैश साफ़ करता है।"],
"Effacer les données": ["Clear data", "Borrar datos", "Daten löschen", "Cancella dati", "Limpar dados", "Очистить данные", "清除数据", "データを消去", "डेटा मिटाएँ"],
"Données effacées": ["Data cleared", "Datos borrados", "Daten gelöscht", "Dati cancellati", "Dados apagados", "Данные удалены", "数据已清除", "データを消去しました", "डेटा मिटा दिया गया"],
"À propos": ["About", "Acerca de", "Über", "Informazioni", "Sobre", "О программе", "关于", "このアプリについて", "परिचय"],
"— navigateur léger écrit en Rust, moteur d'affichage Microsoft Edge WebView2, moteurs de recherche de Firefox. Liste de blocage : StevenBlack/hosts (licence MIT).": [
  "— a lightweight browser written in Rust, Microsoft Edge WebView2 rendering engine, Firefox search engines. Block list: StevenBlack/hosts (MIT license).",
  "— navegador ligero escrito en Rust, motor de renderizado Microsoft Edge WebView2, motores de búsqueda de Firefox. Lista de bloqueo: StevenBlack/hosts (licencia MIT).",
  "— leichter Browser in Rust, Darstellungs-Engine Microsoft Edge WebView2, Suchmaschinen von Firefox. Sperrliste: StevenBlack/hosts (MIT-Lizenz).",
  "— browser leggero scritto in Rust, motore di rendering Microsoft Edge WebView2, motori di ricerca di Firefox. Elenco di blocco: StevenBlack/hosts (licenza MIT).",
  "— navegador leve escrito em Rust, motor de renderização Microsoft Edge WebView2, mecanismos de pesquisa do Firefox. Lista de bloqueio: StevenBlack/hosts (licença MIT).",
  "— лёгкий браузер на Rust, движок отображения Microsoft Edge WebView2, поисковые системы Firefox. Список блокировки: StevenBlack/hosts (лицензия MIT).",
  "— 用 Rust 编写的轻量浏览器，使用 Microsoft Edge WebView2 渲染引擎和 Firefox 的搜索引擎。拦截列表：StevenBlack/hosts（MIT 许可证）。",
  "— Rust で書かれた軽量ブラウザー。レンダリングエンジンは Microsoft Edge WebView2、検索エンジンは Firefox と同じ。ブロックリスト：StevenBlack/hosts（MIT ライセンス）。",
  "— Rust में लिखा गया हल्का ब्राउज़र, Microsoft Edge WebView2 रेंडरिंग इंजन, Firefox के सर्च इंजन। ब्लॉक सूची: StevenBlack/hosts (MIT लाइसेंस)।"],
"Enregistré": ["Saved", "Guardado", "Gespeichert", "Salvato", "Salvo", "Сохранено", "已保存", "保存しました", "सहेजा गया"],
"Jamais": ["Never", "Nunca", "Nie", "Mai", "Nunca", "Никогда", "从不", "しない", "कभी नहीं"],
"Après 5 minutes": ["After 5 minutes", "Tras 5 minutos", "Nach 5 Minuten", "Dopo 5 minuti", "Após 5 minutos", "Через 5 минут", "5 分钟后", "5 分後", "5 मिनट बाद"],
"Après 10 minutes": ["After 10 minutes", "Tras 10 minutos", "Nach 10 Minuten", "Dopo 10 minuti", "Após 10 minutos", "Через 10 минут", "10 分钟后", "10 分後", "10 मिनट बाद"],
"Après 30 minutes": ["After 30 minutes", "Tras 30 minutos", "Nach 30 Minuten", "Dopo 30 minuti", "Após 30 minutos", "Через 30 минут", "30 分钟后", "30 分後", "30 मिनट बाद"],
"Après 1 heure": ["After 1 hour", "Tras 1 hora", "Nach 1 Stunde", "Dopo 1 ora", "Após 1 hora", "Через 1 час", "1 小时后", "1 時間後", "1 घंटे बाद"],
# ----- Version Servo -----
"Moteur Servo, écrit en Rust : expérimental": ["Servo engine, written in Rust: experimental", "Motor Servo, escrito en Rust: experimental", "Servo-Engine, in Rust geschrieben: experimentell", "Motore Servo, scritto in Rust: sperimentale", "Motor Servo, escrito em Rust: experimental", "Движок Servo на Rust: экспериментальный", "Servo 引擎，用 Rust 编写：实验性", "Rust で書かれた Servo エンジン：試験版", "Servo इंजन, Rust में लिखा: प्रायोगिक"],
"Revenir au moteur WebView2 (compatible avec tous les sites)": ["Switch back to the WebView2 engine (works with every site)", "Volver al motor WebView2 (compatible con todos los sitios)", "Zur WebView2-Engine zurückkehren (mit allen Websites kompatibel)", "Torna al motore WebView2 (compatibile con tutti i siti)", "Voltar ao motor WebView2 (compatível com todos os sites)", "Вернуться к движку WebView2 (совместим со всеми сайтами)", "切换回 WebView2 引擎（兼容所有网站）", "WebView2 エンジンに戻す（すべてのサイトに対応）", "WebView2 इंजन पर वापस जाएँ (सभी साइटों के साथ काम करता है)"],
"Passer à WebView2": ["Switch to WebView2", "Cambiar a WebView2", "Zu WebView2 wechseln", "Passa a WebView2", "Mudar para WebView2", "Перейти на WebView2", "切换到 WebView2", "WebView2 に切り替え", "WebView2 पर जाएँ"],
"Moteur Servo (expérimental)": ["Servo engine (experimental)", "Motor Servo (experimental)", "Servo-Engine (experimentell)", "Motore Servo (sperimentale)", "Motor Servo (experimental)", "Движок Servo (экспериментальный)", "Servo 引擎（实验性）", "Servo エンジン（試験版）", "Servo इंजन (प्रायोगिक)"],
}

COLS = ["en", "es", "de", "it", "pt", "ru", "zh", "ja", "hi", "ar"]

# Textes qui ne sont plus utilisés (ancien moteur Servo, ancien réglage WebView2).
OBSOLETE = {"Ouvrir avec Servo (expérimental)", "Moteur d'affichage", "Moteur", "Servo (expérimental)",
    "Moteur Servo, écrit en Rust : expérimental", "Revenir au moteur WebView2 (compatible avec tous les sites)",
    "Passer à WebView2", "Moteur Servo (expérimental)", "Favori (Ctrl+D)", "Fermer (Ctrl+W)",
    "Rechercher avec {0} ou saisir une adresse", "Effacer ce qui est enregistré", "Effacer les mots de passe",
    "Mots de passe effacés", "Accueil",
    "Le moteur WebView2 ne permet pas d'afficher la liste des mots de passe, seulement de les effacer."}

def build():
    import sys
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from extra import AR, NEW
    table = {}
    for fr, tr in T.items():
        if fr in OBSOLETE or fr.startswith(("WebView2 :", "Servo :", "Le moteur Servo")):
            continue
        assert fr in AR, "arabe manquant : " + fr
        table[fr] = tr + [AR[fr]]
    table.update(NEW)
    from v07 import V07
    table.update(V07)
    from v08 import V08
    table.update(V08)
    from v09 import V09
    table.update(V09)
    from v10 import V10
    table.update(V10)
    out = {"languages": LANGS, "strings": {code: {} for code, _ in LANGS}}
    for fr, tr in table.items():
        assert len(tr) == len(COLS), fr
        for code, text in zip(COLS, tr):
            out["strings"][code][fr] = text
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "..", "src", "i18n.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, separators=(",", ":"))
    print(f"{len(table)} textes × {len(LANGS)} langues")

if __name__ == "__main__":
    build()
