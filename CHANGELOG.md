# Changelog

## [0.13.0]

### Nouveautés : gestionnaire de téléchargements accéléré (idées de Prism)
- **Téléchargements jusqu'à plusieurs fois plus rapides** : les gros fichiers (4 Mo et plus) sont découpés en morceaux téléchargés en même temps par plusieurs connexions (8 par défaut, jusqu'à 16). Quand une connexion a fini, elle aide la plus lente en prenant la moitié de son morceau, pour que toutes travaillent jusqu'au dernier octet.
- **Pause et reprise** pour tous les téléchargements, et même **après avoir fermé Lynxi** pour les téléchargements accélérés : ils reprennent là où ils s'étaient arrêtés. Lynxi vérifie que le fichier n'a pas changé sur le serveur avant de reprendre.
- Une coupure de connexion ne fait plus échouer le téléchargement : Lynxi réessaie tout seul, et un téléchargement normal interrompu passe « en pause » au lieu d'échouer.
- La page Téléchargements affiche la **vitesse**, le **temps restant** et le **nombre de connexions**, avec les boutons Pause, Reprendre et Recommencer.
- Nouveaux réglages dans Paramètres → Téléchargements : activer ou non l'accélération, nombre de connexions (2, 4, 8 ou 16) et **limite de vitesse**.
- Si un serveur refuse les connexions en plus, Lynxi en garde moins au lieu d'échouer ; s'il n'accepte pas le découpage, le téléchargement normal continue comme avant.

### Sécurité et vie privée
- Les programmes (.exe, .msi, scripts…) restent en attente de « Garder » ou « Supprimer » avant tout téléchargement, accéléré ou non.
- Les onglets « autre pays » (Tor) et les onglets privés n'utilisent jamais le téléchargement accéléré : tout continue de passer par Tor, et rien n'est gardé sur le disque pour une reprise.
- Les cookies du site ne sont envoyés qu'à ce site (jamais à un autre site vers lequel le téléchargement redirige), ne sont jamais écrits sur le disque, et une redirection de https vers http est refusée.
- Les fichiers téléchargés gardent la marque « venant d'Internet » de Windows (SmartScreen, mode protégé d'Office).

Merci au projet [Prism Download Manager](https://github.com/FortoGraphy/prism-download-manager) (licence MIT) dont les idées ont été réécrites pour Lynxi.

## [0.12.1]

### Security and privacy (full audit)
- Links opened from an "other country" tab (new tab, "open in new tab") now stay on Tor; before, they opened with your real IP address.
- Downloaded programs (.exe, .msi, scripts, shortcuts…) are held until you choose "Keep" or "Delete".
- A website can no longer open files from your PC, or data:/javascript: pages, in a new tab.
- A website can no longer flood you with new tabs, windows or print dialogs.
- Browser extensions and other websites can no longer read Lynxi's own pages or their data (passwords, history…).
- Lynxi's PDF viewer only opens PDF files from your PC, and PDFs from http:// sites are switched to https:// first when "HTTPS only" is on.
- Nothing from "other country" tabs is kept on disk between two launches.

## [0.12.0]

### Changed
- Mouse gestures are now off by default (turn them back on in Settings → Keyboard shortcuts → Mouse gestures).
- Video pop-out only works with real videos (films, series, anime, regular YouTube videos…). It no longer kicks in on TikTok, YouTube Shorts, Instagram/Facebook Reels and other feeds you scroll through, nor on vertical videos, looping clips and clips shorter than one minute.

### Security and privacy
- "Other country" tabs (Tor): PDFs are no longer downloaded by Lynxi outside of Tor (that could reveal your real IP address), your location can never be shared, and site permissions given in normal tabs no longer apply there.
- Private tabs: camera, microphone or location permissions given in a private tab are no longer remembered, and an "Allow" given in a normal tab must be confirmed again.
- Downloads made in a private tab are no longer kept in the downloads list after Lynxi closes.
- Lynxi's own pages (settings, passwords…) can no longer be shown inside another website, which could have tricked you into clicking a hidden button.
- Lynxi's tab bar and menus ignore commands coming from a website.
- Saved passwords are no longer filled in automatically on unencrypted (http://) pages, and a page can no longer intercept the autofill.
- Updates are only downloaded from Lynxi's official GitHub releases page.
- Sync files made with older settings are re-encrypted with the current strength.

### Fixed
- Settings: the side panel switch now shows its real state.
- A site asking for a permission while another request was waiting no longer leaves the first one stuck.

## [0.11.0]

### Added
- Video pop-out (like Opera GX): when you switch tabs, the playing video keeps going in a small always-on-top window that you can move anywhere on the screen and resize. Come back to the tab and the video returns to the page.
- A "Video pop-out" button appears at the top of videos when you hover over them, to send any video to the small window yourself.
- Settings → Appearance → Video pop-out turns both off.
- Tabs with a video in the small window are never put to sleep or unloaded.

## [0.10.1]

### Fixed
- Tab hover previews: thumbnails are now taken while the page is visible (they could be empty)
- The speaker icon on a tab only shows when the page plays sound (mute any tab from its right-click menu)
- Settings: theme and wallpaper swatches, and the interface sounds switch, are aligned again
- Ctrl+N works from web pages; side-panel sites keep their cookies with "delete cookies of closed sites"

### Added
- Import bookmarks and history from many more browsers: Opera GX (better detection), Opera Air, Vivaldi, Chromium, Yandex, Thorium, Cent Browser, Chrome/Edge Beta, Waterfox, LibreWolf, Floorp, Zen
- Import bookmarks from an HTML file exported by any browser
- Crash report: if Lynxi closes because of an error, it offers to report it on the next launch
- Search suggestions follow the interface language

### Removed
- Wikipedia as a search engine

## [0.10.0] - first public beta

Lynxi is a lightweight, privacy-focused web browser for Windows, written in Rust.

### Browsing
- Chrome-style tabs in the title bar: groups, pinned tabs, tab search, hover previews, mute, vertical tabs, split view
- Multiple windows (`Ctrl+N`); drag a tab out of the tab strip to move it to its own window
- Side panel (ChatGPT, Discord, Spotify, WhatsApp…), reading list, profiles
- PDF viewer with annotations, reader view, picture-in-picture, page translation, screenshots
- Mouse gestures and customizable keyboard shortcuts
- Can be set as the default browser; links from other apps open in the running Lynxi

### Privacy
- Ad & tracker blocker, strict tracking prevention, third-party cookies blocked
- HTTPS-only mode, secure DNS (DNS over HTTPS), WebRTC IP leak protection
- Cookie banners rejected automatically, Global Privacy Control
- Fingerprinting protection (canvas, audio, WebGL, hardware)
- Containers: separate cookies and logins (Personal, Work, Banking, Shopping…)
- Optional deletion of cookies when you close a site's last tab
- Tabs "in another country" through Tor
- Privacy report

### Passwords
- Password manager encrypted with Windows DPAPI, autofill, CSV import/export
- Strong password generator in sign-up forms
- Password checkup: leaked (Have I Been Pwned, k-anonymity), reused and weak passwords
- Encrypted sync through a folder of your choice (no server, no account)

### Customization
- Themes, any accent and background color, new-tab wallpapers, fonts, square or round corners, interface sounds, CSS mods (Opera GX style)
- 11 languages

### Performance
- Sleeping and discarded tabs, memory limiter (1–8 GB), task manager

### Updates
- Automatic updates: Lynxi checks once a day and asks before installing; the installer's SHA-256 is verified
