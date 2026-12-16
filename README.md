<p align="center"><img src="assets/icon-128.png" width="96" alt="Lynxi"></p>

<h1 align="center">Lynxi</h1>

<h3 align="center"><i>Browse in peace. Lynxi's got your back.</i></h3>

<p align="center">A lightweight, privacy-focused web browser for Windows, written in Rust.<br>Ad &amp; tracker blocking, fingerprinting protection, containers, a built-in password manager and Opera GX-style customization — without being heavy.</p>

<p align="center"><b>⚠️ Beta</b> — Lynxi is young: expect a few bugs, and please <a href="../../issues">report them</a>.</p>

<p align="center"><img src="docs/screenshots/new-tab.png" width="820" alt="Lynxi's new tab page"></p>

---

## Lynxi vs. other browsers

<p align="center"><img src="docs/comparison-en.png" width="820" alt="Lynxi compared with Chrome, Edge, Firefox, Opera GX and Brave"><br><i>Built-in features out of the box, Windows desktop versions, December 2026. <a href="docs/comparison-fr.png">Version française</a>.</i></p>

---

## Installation

1. Download **Lynxi-Setup.exe** from the [latest release](../../releases).
2. Run it. Windows will probably show **"Windows protected your PC"**: click **More info**, then **Run anyway**. This warning appears because the installer isn't signed with a paid code-signing certificate — Lynxi is open source, and every installer is built publicly by [GitHub Actions](../../actions) from this repository.
3. That's it. Lynxi updates itself: once a day it checks for a new version and asks before installing it (you can turn this off in Settings → About).

**Requirements**: Windows 10 or 11 (64-bit) with Microsoft Edge WebView2, which is already installed on almost every PC (the installer offers to install it otherwise).

To make Lynxi your default browser: Settings → *Make default*, or Windows Settings → Apps → Default apps → Lynxi.

---

## Features

### Comfort
- **Chrome-style title bar**: tabs live in the window's title bar, with your own minimize / maximize / close buttons
- **Tabs**: drag to reorder, middle-click to close, `Ctrl+Shift+T` to reopen, session restore with lazy loading
- **Multiple windows** (`Ctrl+N`): drag a tab out of the tab strip to move it into its own window; all windows are restored next time
- **Default browser**: Lynxi registers itself with Windows (Settings → Apps → Default apps) and opens links from your other apps; a second launch hands its links to the running Lynxi instead of opening a copy
- **Tab search** (`⌄` button or `Ctrl+Shift+A`), **pinned tabs**, **colored tab groups** (rename, recolor, collapse)
- **Tab hover previews** with a thumbnail and the tab's memory use
- **Mute a tab** (🔊 icon or right-click), **vertical tabs** (option), **split view** (two tabs side by side)
- **Side panel**: keep sites open next to the page (ChatGPT, Discord, Spotify, WhatsApp… or any site)
- **Reading list**: save articles for later, available in the side panel
- **Tab in another country**: browse as if you were in the United States, the UK, Japan… to watch videos and sites blocked where you live. These tabs go through the [Tor](https://www.torproject.org) network (bundled with the installer), with the matching time zone, and keep nothing when closed
- **Profiles** (personal / work…): each one has its own bookmarks, history, passwords, cookies and extensions, in its own window
- **PDF viewer with annotations** (Mozilla [PDF.js](https://github.com/mozilla/pdf.js), Apache-2.0): highlight, write, draw, add images, sign and save
- **Picture-in-picture** (`Ctrl+Shift+P`), **page translation** (Google Translate, on demand)
- **Private tabs** (`Ctrl+Shift+N`): no history, no cookies kept
- **Address bar suggestions**: history, bookmarks and search-engine suggestions
- **Bookmarks, history, downloads** with progress, cancel, open and show in folder
- **Accelerated downloads** (ideas from [Prism Download Manager](https://github.com/FortoGraphy/prism-download-manager)): large files over up to 16 connections, pause/resume even after closing Lynxi, speed limit
- **Password manager**: saves logins when you sign in, fills them automatically, encrypted with Windows DPAPI; view, edit, import/export CSV
- **Strong password generator** offered right in sign-up forms (fills the password and its confirmation)
- **Password checkup**: leaked passwords (via [Have I Been Pwned](https://haveibeenpwned.com/Passwords) with k-anonymity — only the first 5 characters of the SHA-1 hash leave your PC), reused and weak passwords
- **Sync** of bookmarks and passwords between your PCs **without any server or account**: an AES-256-GCM encrypted file (key derived from your passphrase with PBKDF2) is placed in a folder you sync yourself (OneDrive, Google Drive, Dropbox, Syncthing, USB drive…)
- **Chrome extensions** (Manifest V3) from the Chrome Web Store: uBlock Origin Lite, Bitwarden, Dark Reader, SponsorBlock…
- **Import** bookmarks and history from Chrome, Edge, Firefox, Opera GX, Opera, Brave, Vivaldi, Chromium, Yandex, Thorium, Waterfox, LibreWolf, Floorp, Zen… or from an exported HTML bookmarks file (any browser)
- **Bookmarks bar** (`Ctrl+Shift+B`), **reader view** (`F9`, Mozilla [Readability](https://github.com/mozilla/readability), Apache-2.0)
- **Screenshots** of the visible area (`Ctrl+Shift+S`) or the full page, saved to Pictures\Lynxi
- **Themes**: warm gray, black, night blue, light — with 5 accent colors; site theme (light / dark / like Windows) and optional **forced dark mode**
- **Opera GX-style customization**: any accent and background color, new-tab wallpapers (gradients or your own picture, with dimming), square or rounded corners, interface fonts, interface sounds, and **mods** (custom CSS applied to every site)
- **Zoom remembered per site**, **find in page** (`Ctrl+F`), **full screen** (`F11`), developer tools (`F12`)
- **Customizable keyboard shortcuts** and **mouse gestures** (hold right-click and drag: ← back, → forward, ↑ new tab, ↓ close tab, ↑↓ reload)
- **Welcome page** on first launch
- **11 languages**: English, Français, Español, Deutsch, Italiano, Português, Русский, 中文, 日本語, हिन्दी, العربية (right-to-left); follows the Windows display language

### Privacy
- **Ad & tracker blocker**: ~47,000 domains ([StevenBlack/hosts](https://github.com/StevenBlack/hosts), MIT), YouTube video ads skipped, per-site toggle
- **Strict tracking prevention** (adjustable), **third-party cookies blocked**
- **HTTPS-only mode** with a fallback prompt for sites that don't support it
- **Secure DNS** (DNS over HTTPS): Quad9, Cloudflare, Mullvad or AdGuard
- **WebRTC IP leak protection**
- **Cookie banners rejected automatically** (OneTrust, Didomi, Cookiebot, Quantcast, Axeptio… and generic "Reject all" buttons)
- **Global Privacy Control** and Do Not Track sent to every site
- **Fingerprinting protection**: canvas and audio readouts get invisible per-site noise (different on each site and each session), the graphics card and hardware are reported as a common PC
- **Containers** (like Firefox Multi-Account Containers): Personal, Work, Banking, Shopping… each with its own cookies and logins, so you can be signed in to two accounts of the same site at once
- **Delete cookies of closed sites** (option): when the last tab of a site closes, its cookies and storage are cleared after a few seconds, except for the sites you choose to keep
- **Clear data on exit** (option)
- **Site permissions**: camera, microphone, location, notifications… asked in an info bar and remembered per site
- **Privacy report**: ads and trackers blocked, most blocked domains, pages upgraded to HTTPS, cookie banners rejected
- No telemetry: Edge background services, SmartScreen, sync, crash reports and component updates are turned off

### Performance
- **Lightweight**: Lynxi itself is ~5 MB because it reuses the WebView2 (Chromium) engine already installed on Windows
- **Memory saver**: inactive tabs are put to sleep, then fully **discarded** (0 MB) after a while; fewer processes
- **Memory limiter** (like Opera GX's RAM limiter): pick a maximum (1–8 GB) and the least recently used tabs are unloaded when Lynxi goes over it
- **Task manager** (`Shift+Esc`): memory used by each tab, extension and process
- The window only appears once the interface is ready (no white flash at startup)
- Same search engines and search URLs as Firefox: Google, Bing, DuckDuckGo, Qwant

## Screenshots

| Menu | Privacy settings |
|---|---|
| <img src="docs/screenshots/menu.png" width="230" alt="Lynxi's menu"> | <img src="docs/screenshots/privacy-settings.png" width="560" alt="Privacy settings"> |

<p align="center"><img src="docs/screenshots/task-manager.png" width="720" alt="Task manager"><br><i>The built-in task manager: memory used by each tab and process.</i></p>

## What Lynxi connects to

Lynxi has **no telemetry, no analytics and no account**. Besides the sites you visit, it only connects to:

| When | To | What is sent |
|---|---|---|
| You type in the address bar (*search suggestions*, can be turned off) | your search engine (Google by default, or Bing, DuckDuckGo, Qwant) | what you type |
| You visit a site | your secure DNS provider (Quad9 by default, or Cloudflare, Mullvad, AdGuard) | the site's domain name, encrypted |
| Once a day (*automatic updates*, can be turned off) | `api.github.com` (this repository's releases) | nothing but the request |
| You click *Check* in Passwords | `api.pwnedpasswords.com` (Have I Been Pwned) | the first 5 characters of each password's SHA-1 hash — never the password |
| You ask to translate a page | Google Translate | the page's address |
| You install an extension | the Chrome Web Store (`clients2.google.com`) | the extension's ID |
| You open a *tab in another country* | the Tor network | your traffic, through Tor |

The Microsoft Edge WebView2 engine itself may send diagnostic data to Microsoft depending on your Windows privacy settings (Settings → Privacy & security → Diagnostics & feedback).

Your bookmarks, history and passwords stay on your PC (passwords are encrypted with Windows DPAPI). Sync, if you turn it on, only writes an encrypted file to a folder you choose.

## Keyboard shortcuts

All shortcuts can be changed in **Settings → Keyboard shortcuts**.

| Action | Shortcut |
|---|---|
| New tab / private tab | `Ctrl+T` / `Ctrl+Shift+N` |
| Close / reopen tab | `Ctrl+W` / `Ctrl+Shift+T` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+1…9` |
| Search tabs | `Ctrl+Shift+A` |
| Address bar | `Ctrl+L` |
| Bookmark page / bookmarks / history / downloads | `Ctrl+D` / `Ctrl+B` / `Ctrl+H` / `Ctrl+J` |
| Zoom | `Ctrl +` / `Ctrl -` / `Ctrl 0`, `Ctrl` + mouse wheel |
| Find in page | `Ctrl+F` |
| Full screen | `F11` |
| Reader view | `F9` |
| Picture-in-picture | `Ctrl+Shift+P` |
| Screenshot | `Ctrl+Shift+S` |
| Bookmarks bar | `Ctrl+Shift+B` |
| Task manager | `Shift+Esc` |

## Project layout

```
src/                 the browser (wry + tao)
  main.rs            window, tabs, commands
  pages.rs           internal pages (lynxi://history, bookmarks, downloads, settings, privacy, extensions, tasks, welcome)
  store.rs           settings, bookmarks, history, session (JSON in %LOCALAPPDATA%\Lynxi)
  adblock.rs         ad blocker
  passwords.rs       password manager (DPAPI-encrypted vault, CSV import/export)
  importer.rs        import from other browsers
  accel.rs           accelerated downloads (multi-connection, pause/resume, speed limit)
  extensions.rs      Chrome extensions (CRX download and unpacking)
  sync.rs            encrypted folder sync (AES-256-GCM + PBKDF2)
  profiles.rs        profiles (one data folder and one window per profile)
  pdfviewer.rs       PDF viewer (PDF.js served from the executable)
  tor.rs             "tab in another country" (Tor with a chosen exit country)
  theme.rs           color themes
  i18n.rs            translations (read from i18n/translations.json)
  reader.js          reader view (with vendor/Readability.js)
  win.rs             Windows-only WebView2 features (downloads, blocking, permissions, extensions,
                     task manager, screenshots, tab sleeping)
  toolbar.html       title bar, tabs and navigation bar
  sidebar.html       vertical tabs
  menu.html, ctxmenu.html, tabsearch.html, suggest.html   popups
i18n/translations.json  every UI text with its translation in each language
installer/           NSIS installer script
.github/workflows/   automatic Windows builds
```

## Building

Every push to `main` builds the Windows installer with GitHub Actions
(**Actions** tab → latest run → **Lynxi-Setup** artifact).

Local build (Windows, with [Rust](https://rustup.rs) installed):

```bash
cargo build --release      # → target/release/lynxi.exe
```

The release profile uses `opt-level = 3`, fat LTO, `codegen-units = 1`, `panic = "abort"` and `strip`.

## Translations

All UI text is written in French in the source and translated at runtime. To add or fix a
translation, edit `i18n/translations.json`: each French text is followed by its translation in
every language (`en`, `es`, `de`, `it`, `pt`, `ru`, `zh`, `ja`, `hi`, `ar`). `cargo test` checks
that no translation is missing.

## License

Lynxi is licensed under the [Apache License 2.0](LICENSE): you can use, modify and redistribute it (including in your own forks and mods), as long as you keep the copyright and [NOTICE](NOTICE) and say which files you changed.

**Name and logo**: the Apache License does not grant any right to the "Lynxi" name or the Lynxi logo (section 6). Forks and mods are welcome, but must use a different name and logo so that nobody confuses them with the official Lynxi, which is only published from this repository.

### Third-party components

- Reader view uses Mozilla Readability (Apache-2.0), see `src/vendor/Readability-LICENSE.md`.
- Block list: StevenBlack/hosts (MIT).
- Country flags: [flag-icons](https://github.com/lipis/flag-icons) (MIT), see `assets/flags/LICENSE`.
- PDF viewer: Mozilla PDF.js (Apache-2.0), packaged in `assets/pdfjs.zip`.
- Tor (BSD-3-Clause, The Tor Project) is downloaded from torproject.org during the build and shipped with the installer.
- `installer/WebView2Loader.dll` is redistributed from the Microsoft WebView2 SDK.
