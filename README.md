<p align="center">
  <img src="docs/media/banner.png" width="900" alt="Lynxi — Browse in peace. Lynxi's got your back.">
</p>

<p align="center">
  <a href="https://github.com/Spkyspp/lynxi/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Spkyspp/lynxi?include_prereleases&style=flat-square&color=f47b20&label=release"></a>
  <a href="https://github.com/Spkyspp/lynxi/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/Spkyspp/lynxi/total?style=flat-square&color=f79a4a"></a>
  <a href="https://github.com/Spkyspp/lynxi/actions/workflows/windows.yml"><img alt="Windows build" src="https://img.shields.io/github/actions/workflow/status/Spkyspp/lynxi/windows.yml?branch=main&style=flat-square&label=build"></a>
  <a href="LICENSE"><img alt="Apache-2.0 License" src="https://img.shields.io/badge/license-Apache--2.0-2ecc71?style=flat-square"></a>
  <img alt="Windows 10 / 11" src="https://img.shields.io/badge/Windows-10%20·%2011-0078d4?style=flat-square">
  <img alt="Made with Rust" src="https://img.shields.io/badge/made%20with-Rust-b7410e?style=flat-square">
</p>

<p align="center">
  <a href="https://github.com/Spkyspp/lynxi/releases/latest"><b>Download</b></a> ·
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="PRIVACY.md">Privacy&nbsp;policy</a> ·
  <a href="#code-signing-policy">Code&nbsp;signing&nbsp;policy</a> ·
  <a href="#keyboard-shortcuts">Shortcuts</a> ·
  <a href="#building">Build&nbsp;it&nbsp;yourself</a> ·
  <a href="https://github.com/Spkyspp/lynxi/issues"><b>Report&nbsp;a&nbsp;bug</b></a>
</p>

<p align="center">
  <img src="docs/media/teaser.gif" width="860" alt="Lynxi in motion: new tab, privacy settings, task manager and accelerated downloads">
</p>

---

Lynxi is a **lightweight, privacy-focused web browser for Windows, written in Rust**. Ads and
trackers are blocked, fingerprinting is scrambled, cookie banners are rejected for you, and your
passwords never leave your PC — all in a ~5 MB app that reuses the WebView2 engine already on Windows,
with Opera GX-style customization on top.

Free, open source, no ads, no account, no telemetry.

> **Beta** — Lynxi is young: expect a few bugs, and please [report them](https://github.com/Spkyspp/lynxi/issues).

## Why Lynxi

| | |
|---|---|
| **Private by default** | The same filter lists as uBlock Origin and Brave (~160,000 rules) plus ~136,000 blocked ad & tracker domains, pop-unders and forced ad redirects stopped, tracking parameters stripped from links, third-party cookies off, HTTPS-only, secure DNS, WebRTC leak protection, Global Privacy Control. Nothing to set up. |
| **Virus and scam protection** | ~300,000 dangerous sites blocked with a list compared on your PC, programs disguised as documents deleted, fake "I'm not a robot" commands removed from the clipboard, and a question before keeping any program. |
| **Hard to fingerprint** | Canvas and audio readouts get invisible per-site noise and your hardware looks like a common PC, so sites can't follow you around. |
| **No more cookie banners** | OneTrust, Didomi, Cookiebot, Axeptio… and generic *Reject all* buttons are clicked for you. |
| **Containers & profiles** | Personal, Work, Banking… each with its own cookies, so you can be signed in to two accounts of the same site at once. |
| **Tab in another country** | Browse as if you were in the US, the UK, Japan… through the bundled Tor network, with nothing kept when the tab closes. |
| **Passwords built in** | Saves and fills logins, generates strong passwords, checks for leaks (k-anonymity), encrypted with Windows DPAPI. Sync between PCs **without any server**. |
| **Light on your PC** | ~5 MB app, sleeping and discarded tabs, a RAM limiter like Opera GX and a built-in task manager (`Shift+Esc`). |
| **Accelerated downloads** | Large files over up to 16 connections, pause/resume even after closing Lynxi, speed limit. Download videos from YouTube and thousands of sites in the quality you choose, or just the MP3. |
| **Switch without starting over** | Import your bookmarks, history and even your site sign-ins from Edge, Brave, Opera GX, Firefox and more, so you stay logged in. |
| **Make it yours** | Any accent and background color, wallpapers, fonts, interface sounds, mods (custom CSS), vertical tabs, split view, side panel. |
| **Chrome extensions** | Install Manifest V3 extensions from the Chrome Web Store: uBlock Origin Lite, Bitwarden, Dark Reader… |
| **Your language** | 11 languages including right-to-left Arabic; follows the Windows display language. |

## Lynxi vs. other browsers

<p align="center"><img src="docs/comparison-en.png" width="820" alt="Lynxi compared with Chrome, Edge, Firefox, Opera GX and Brave"><br><i>Built-in features out of the box, Windows desktop versions, December 2026. <a href="docs/comparison-fr.png">Version française</a>.</i></p>

## Download

1. Download **Lynxi-Setup.exe** from the **[latest release](https://github.com/Spkyspp/lynxi/releases/latest)**.
2. Run it. Windows will probably show **"Windows protected your PC"**: click **More info**, then **Run anyway**. This warning appears because the installer doesn't have a code-signing certificate yet (see the [code signing policy](#code-signing-policy)). Lynxi is open source, and every installer is built publicly by [GitHub Actions](https://github.com/Spkyspp/lynxi/actions) from this repository.
3. That's it. Lynxi updates itself: once a day it checks for a new version and asks before installing it (you can turn this off in Settings → About). Every update is signed with the maintainer's offline Ed25519 key, and Lynxi refuses any installer whose signature doesn't match.

**Requirements**: Windows 10 or 11 (64-bit) with Microsoft Edge WebView2, which is already installed on almost every PC (the installer offers to install it otherwise).

To make Lynxi your default browser: Settings → *Make default*, or Windows Settings → Apps → Default apps → Lynxi.

### Mac and Linux (preview)

Lynxi also runs on **macOS 14 or later** (Apple and Intel chips) and on **Linux** (WebKitGTK 4.1, 2.40 or later: Ubuntu 22.04, Debian 12, Fedora, Arch…).
There it uses the system's own engine, WebKit, instead of WebView2. These versions are not in the releases yet: GitHub builds
them in **Actions → Paquets Mac et Linux → Artifacts** (`Lynxi-mac.dmg`, `.deb` and `.tar.gz`).

What is different from Windows, because WebKit doesn't offer it:

- **No Chrome extensions**, no "clear cookies of closed sites", no forced dark mode, no RAM limiter.
- **Ads and trackers are blocked with the same lists, but not counted.** On the very first start, the lists need a few seconds to be prepared.
- **No secure DNS setting**: Lynxi uses the DNS of the system.
- **No automatic updates yet**, and no import of site sign-ins (bookmarks and history can be imported).
- **Mac**: no download progress or accelerated downloads. macOS asks for the permissions itself.
- **Mac**: the app isn't notarized by Apple. After the first refusal, open System Settings → Privacy & Security → *Open Anyway*.

### Code signing policy

Lynxi is applying to the SignPath Foundation program for open source projects. Current releases are **not signed with its certificate yet**. Once the project is accepted, releases will be signed under these terms:

> Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Authors, reviewers and approvers**: [Spkyspp](https://github.com/Spkyspp)
- **Privacy policy**: [PRIVACY.md](PRIVACY.md)
- **Full policy**: [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)

## Features

Click a category to expand it.

<details>
<summary><b>Comfort</b></summary>

- **Chrome-style title bar**: tabs live in the window's title bar, with your own minimize / maximize / close buttons
- **Tabs**: drag to reorder, middle-click to close, `Ctrl+Shift+T` to reopen, session restore with lazy loading
- **Multiple windows** (`Ctrl+N`): drag a tab out of the tab strip to move it into its own window, and drag it back onto another window's tab strip to put it back; all windows are restored next time
- **Taskbar menu**: right-click Lynxi in the taskbar for *New tab*, *New window* and *New private window*; right-click a tab → *Move to window* to send it to another window
- **Default browser**: Lynxi registers itself with Windows (Settings → Apps → Default apps) and opens links from your other apps; a second launch hands its links to the running Lynxi instead of opening a copy
- **Command palette** (`F2`): find any command or tab (open, on your other PC, or tidied away) by typing
- **Tab search** (`⌄` button or `Ctrl+Shift+A`), **rename a tab**, **tidy old tabs** automatically (option), **pinned tabs**, **colored tab groups** (rename, recolor, collapse)
- **Tab hover previews** with a thumbnail and the tab's memory use
- **What's playing**: a ♫ button controls the music or video playing in any tab (play / pause / next)
- **Mute a tab** (🔊 icon or right-click), **vertical tabs** (option), **split view** (two tabs side by side)
- **Side panel**: keep sites open next to the page (ChatGPT, Discord, Spotify, WhatsApp… or any site)
- **Reading list**: save articles for later, available in the side panel
- **Notes** in the side panel, saved as you type
- **Tab in another country**: browse as if you were in the United States, the UK, Japan… to watch videos and sites blocked where you live. These tabs go through the [Tor](https://www.torproject.org) network (bundled with the installer), with the matching time zone, and keep nothing when closed
- **Profiles** (personal / work…): each one has its own bookmarks, history, passwords, cookies and extensions, in its own window
- **PDF viewer with annotations** (Mozilla [PDF.js](https://github.com/mozilla/pdf.js), Apache-2.0): highlight, write, draw, add images, sign and save
- **Floating video** (option): when you switch tabs, the video keeps playing in a small window you can move and resize (TikTok, Shorts and other scrolling feeds are left alone)
- **Picture-in-picture** (`Ctrl+Shift+P`), **page translation** (Google Translate, on demand)
- **Private tabs** (`Ctrl+Shift+N`): no history, no cookies kept
- **Address bar suggestions**: history, bookmarks and search-engine suggestions
- **Bookmarks, history, downloads** with progress, cancel, open and show in folder
- **Accelerated downloads** (ideas from [Prism Download Manager](https://github.com/FortoGraphy/prism-download-manager)): large files over up to 16 connections, pause/resume even after closing Lynxi, speed limit
- **High-quality video downloads** (idea from Prism): YouTube and [thousands of other sites](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md), choose the quality (up to 4K/8K, 60 fps, HDR) or audio only (MP3). Uses [yt-dlp](https://github.com/yt-dlp/yt-dlp), FFmpeg and Deno, downloaded on first use and signature/checksum-verified before every run
- **Password manager**: saves logins when you sign in, fills them automatically, encrypted with Windows DPAPI; view, edit, import/export CSV
- **Two-step verification codes (2FA)**: Lynxi stores the site's key, shows the 6-digit code and fills it in
- **Strong password generator** offered right in sign-up forms (fills the password and its confirmation)
- **Password checkup**: leaked passwords (via [Have I Been Pwned](https://haveibeenpwned.com/Passwords) with k-anonymity — only the first 5 characters of the SHA-1 hash leave your PC), reused and weak passwords
- **Sync** of bookmarks, passwords, history, reading list and notes between your PCs, plus **send a tab to your other PC**, **without any server or account**: an AES-256-GCM encrypted file (key derived from your passphrase with PBKDF2) is placed in a folder you sync yourself (OneDrive, Google Drive, Dropbox, Syncthing, USB drive…)
- **Chrome extensions** (Manifest V3) from the Chrome Web Store: uBlock Origin Lite, Bitwarden, Dark Reader, SponsorBlock…
- **Import** bookmarks and history from Chrome, Edge, Firefox, Opera GX, Opera, Brave, Vivaldi, Chromium, Yandex, Thorium, Waterfox, LibreWolf, Floorp, Zen… or from an exported HTML bookmarks file (any browser)
- **Import your site sign-ins** (cookies) from Edge, Brave, Opera GX, Vivaldi, Firefox and others, so you don't have to log in again: you pick the sites first, every cookie is checked, and cookies that Chrome locks with app-bound encryption are never forced open
- **Bookmarks bar** (`Ctrl+Shift+B`), **reader view** (`F9`, Mozilla [Readability](https://github.com/mozilla/readability), Apache-2.0) with **read aloud** and an *always use reader view on this site* option
- **Page tools** (☰ menu): **save page** (`Ctrl+S`), **QR code** of the page, copy clean link, hide an element
- **Search the text of visited pages** from the history (option, the index stays on your PC)
- **Screenshots** of the visible area (`Ctrl+Shift+S`) or the full page, saved to Pictures\Lynxi
- **Themes**: warm gray, black, night blue, light — with 5 accent colors; site theme (light / dark / like Windows) optional **forced dark mode** and **screen filters** (warm light, grayscale, contrast)
- **Opera GX-style customization**: any accent and background color, new-tab wallpapers (gradients or your own picture, with dimming), square or rounded corners, interface fonts, interface sounds, and **mods** (custom CSS applied to every site)
- **Zoom remembered per site**, **find in page** (`Ctrl+F`), **full screen** (`F11`), developer tools (`F12`)
- **Customizable keyboard shortcuts** and **mouse gestures** (option, hold right-click and drag: ← back, → forward, ↑ new tab, ↓ close tab, ↑↓ reload)
- **Welcome page** on first launch
- **Clear error messages** in your language, and a **Report a problem** page that shows exactly what would be shared before anything leaves your PC (nothing is sent automatically)
- **11 languages**: English, Français, Español, Deutsch, Italiano, Português, Русский, 中文, 日本語, हिन्दी, العربية (right-to-left); follows the Windows display language

</details>

<details>
<summary><b>Privacy</b></summary>

- **Filter lists like uBlock Origin**: EasyList, EasyPrivacy, uBlock Origin filters and a list for your language, matched by Brave's [adblock-rust](https://github.com/brave/adblock-rust) engine (MPL-2.0), with empty ad boxes hidden, daily updates, **hide any element** with a click and your own filters
- **Ad & tracker domain list**: ~136,000 domains ([StevenBlack/hosts](https://github.com/StevenBlack/hosts), MIT, plus [1Hosts Lite](https://github.com/badmojr/1Hosts), MPL-2.0, and the pop-under ad networks of streaming sites), pop-under ad tabs and forced redirects to ads blocked, YouTube video ads skipped, per-site toggle
- **Clean links**: tracking parameters (`utm_…`, `fbclid`…) removed and redirect links skipped before the page loads
- **Autoplay control**: videos with sound don't start on their own (adjustable)
- **Panic button**: mutes everything, pauses videos and minimizes Lynxi at once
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
- **Virus and scam protection**: dangerous sites, scripts and downloads blocked ([HaGeZi's Threat Intelligence Feeds](https://github.com/hagezi/dns-blocklists) and uBlock Origin's badware list, compared locally), disguised programs deleted, trap commands removed from the clipboard, risky Windows links blocked, optional Microsoft SmartScreen
- No telemetry: Edge background services, SmartScreen (unless you turn it on), sync and crash reports are turned off (the engine still downloads its own security components from Microsoft, such as the list of revoked certificates)

</details>

<details>
<summary><b>Performance</b></summary>

- **Lightweight**: Lynxi itself is ~5 MB because it reuses the WebView2 (Chromium) engine already installed on Windows
- **Memory saver**: inactive tabs are put to sleep, then fully **discarded** (0 MB) after a while; fewer processes. A discarded tab comes back on the right page, and a video resumes at the moment you left it
- **Memory limiter** (like Opera GX's RAM limiter): pick a maximum (1–8 GB) and the least recently used tabs are unloaded when Lynxi goes over it
- **Battery saver**: on battery, inactive tabs sleep sooner
- **Task manager** (`Shift+Esc`): memory used by each tab, extension and process
- The window only appears once the interface is ready (no white flash at startup)
- Same search engines and search URLs as Firefox: Google, Bing, DuckDuckGo, Qwant

</details>

## Screenshots

<p align="center"><img src="docs/screenshots/new-tab.png" width="820" alt="Lynxi's new tab page"><br><i>The new tab page, with the count of ads and trackers blocked.</i></p>

| Menu | Privacy settings |
|---|---|
| <img src="docs/screenshots/menu.png" width="230" alt="Lynxi's menu"> | <img src="docs/screenshots/privacy-settings.png" width="560" alt="Privacy settings"> |

<p align="center"><img src="docs/screenshots/task-manager.png" width="720" alt="Task manager"><br><i>The built-in task manager: memory used by each tab and process.</i></p>

## What Lynxi connects to

Lynxi has **no telemetry, no analytics and no account**. Besides the sites you visit, it only connects to the services below. The [privacy policy](PRIVACY.md) has the details and how to turn each one off.

| When | To | What is sent |
|---|---|---|
| You type a search in the address bar, except in private tabs (*search suggestions*, can be turned off) | your search engine (Google by default, or Bing, DuckDuckGo, Qwant) | what you type |
| You visit a site | your secure DNS provider (Quad9 by default, or Cloudflare, Mullvad, AdGuard) | the site's domain name, encrypted |
| Once a day (*filter lists*, while the blocker is on) | `raw.githubusercontent.com` (EasyList, uBlock Origin and AdGuard lists on GitHub) | nothing but the request |
| About every 8 hours (*block dangerous sites*, can be turned off) | `raw.githubusercontent.com` (HaGeZi's and uBlock Origin's lists on GitHub) | nothing but the request; sites are compared on your PC |
| Once a day (*automatic updates*, can be turned off) | `api.github.com` (this repository's releases) | nothing but the request |
| You click *Check* in Passwords | `api.pwnedpasswords.com` (Have I Been Pwned) | the first 5 characters of each password's SHA-1 hash — never the password |
| You ask to translate a page | Google Translate | the page's address |
| You first use *Download video* (after you agree), then at most once a day | `github.com` (official releases of yt-dlp, FFmpeg and Deno) | nothing but the request; every program is checked against a signature or a pinned checksum before it runs |
| You install an extension | the Chrome Web Store (`clients2.google.com`) | the extension's ID |
| You open a *tab in another country* | the Tor network | your traffic, through Tor |
| You turn on *SmartScreen* (off by default) | Microsoft | information about the sites and files you open |
| You choose to report a problem | `github.com` | the report shown to you first |

The Microsoft Edge WebView2 engine itself may send diagnostic data to Microsoft depending on your Windows privacy settings (Settings → Privacy & security → Diagnostics & feedback).

Your bookmarks, history and passwords stay on your PC (passwords are encrypted with Windows DPAPI). The text index of visited pages (if you turn it on) and the 2FA keys never leave your PC except in the encrypted sync file. Sync, if you turn it on, only writes an encrypted file to a folder you choose.

## Keyboard shortcuts

<details>
<summary>Show all shortcuts</summary>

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
| Save page | `Ctrl+S` |
| Command palette | `F2` |
| Screenshot | `Ctrl+Shift+S` |
| Bookmarks bar | `Ctrl+Shift+B` |
| Task manager | `Shift+Esc` |

</details>

## Building

Every push to `main` runs Clippy and all tests, then builds the Windows installer with GitHub Actions
(**Actions** tab → latest run → **Lynxi-Setup** artifact). See [RELEASING.md](RELEASING.md) for how releases are signed and published.

Local build (Windows, with [Rust](https://rustup.rs) installed):

```bash
cargo build --release      # → target/release/lynxi.exe
```

On Linux, install `libwebkit2gtk-4.1-dev` first; `tools/package/linux.sh` and `tools/package/mac.sh` make the packages.

The release profile uses `opt-level = 3`, fat LTO, `codegen-units = 1`, `panic = "abort"` and `strip`.

<details>
<summary><b>Project layout</b></summary>

```
src/                 the browser (wry + tao)
  main.rs            window, tabs, commands
  pages.rs           internal pages (lynxi://history, bookmarks, downloads, settings, privacy, extensions, tasks, welcome)
  store.rs           settings, bookmarks, history, session (JSON in %LOCALAPPDATA%\Lynxi)
  adblock.rs         ad blocker (domain list)
  filters.rs         filter lists (adblock-rust) and hidden elements
  cleanurl.rs        tracking-parameter removal
  totp.rs            2FA codes (RFC 6238)
  fts.rs             full-text index of visited pages (SQLite FTS5)
  passwords.rs       password manager (DPAPI-encrypted vault, CSV import/export)
  importer.rs        import from other browsers
  cookies.rs         import of site sign-ins (cookies) from other browsers
  accel.rs           accelerated downloads (multi-connection, pause/resume, speed limit)
  video.rs           video downloads (yt-dlp, FFmpeg, Deno: downloaded on demand and verified)
  update.rs          automatic updates (SHA-256 + Ed25519 signature check)
  pwcheck.rs         password checkup (Have I Been Pwned, k-anonymity)
  suggest.rs         search suggestions
  instance.rs        single instance per profile (hands links to the running Lynxi)
  errors.rs          clear error messages
  crash.rs           crash report (shown to you, never sent automatically)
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
  native.rs          what Mac and Linux share; linux.rs (WebKitGTK) and mac.rs (WebKit) do the job of win.rs
  rules.rs           filter lists turned into WebKit content rules (Mac and Linux)
  secrets.rs         password encryption on Mac and Linux (AES-256-GCM, key in the system keyring)
  toolbar.html       title bar, tabs and navigation bar
  sidebar.html       vertical tabs
  sidepanel.html     side panel (sites, reading list, notes)
  menu.html, ctxmenu.html, tabsearch.html, suggest.html, hovercard.html   popups
i18n/translations.json  every UI text with its translation in each language
installer/           NSIS installer script
i18n/unix.json       texts that replace the ones about Windows on Mac and Linux
tools/package/       Mac and Linux packages
tools/blocklist/     regenerates the domain block list
tools/lynxi-sign/    signs release installers (offline key)
.github/workflows/   automatic Windows builds, checks and release drafts
```

</details>

## Translations

All UI text is written in French in the source and translated at runtime. To add or fix a
translation, edit `i18n/translations.json`: each French text is followed by its translation in
every language (`en`, `es`, `de`, `it`, `pt`, `ru`, `zh`, `ja`, `hi`, `ar`). `cargo test` checks
that no translation is missing.

## Credits

Lynxi stands on the shoulders of great open-source projects:

- **[Prism Download Manager](https://github.com/FortoGraphy/prism-download-manager)** (MIT, © Jan Sechovec and Prism contributors): Lynxi's accelerated downloads (multi-connection downloads, pause/resume, speed limit) are inspired by Prism's ideas and reimplemented in Rust in `src/accel.rs`, and its video downloader inspired `src/video.rs`. If you need a full-featured download manager, go check it out!
- **[wry](https://github.com/tauri-apps/wry)** and **[tao](https://github.com/tauri-apps/tao)** (Tauri): the webview and windowing libraries Lynxi is built on.
- **Microsoft Edge WebView2**: the Chromium engine; `installer/WebView2Loader.dll` is redistributed from the WebView2 SDK.
- **[Mozilla PDF.js](https://github.com/mozilla/pdf.js)** (Apache-2.0): the PDF viewer, packaged in `assets/pdfjs.zip`.
- **[Mozilla Readability](https://github.com/mozilla/readability)** (Apache-2.0): reader view, see `src/vendor/Readability-LICENSE.md`.
- **[StevenBlack/hosts](https://github.com/StevenBlack/hosts)** (MIT) and **[1Hosts Lite](https://github.com/badmojr/1Hosts)** (MPL-2.0): the ad & tracker block lists.
- **[adblock-rust](https://github.com/brave/adblock-rust)** (MPL-2.0, Brave Software): the filter-list engine. The lists themselves are downloaded from their authors: **[EasyList / EasyPrivacy / Fanboy / Liste FR / EasyList China](https://easylist.to)** (GPL-3.0 / CC BY-SA 3.0), **[uBlock Origin filters](https://github.com/uBlockOrigin/uAssets)** (GPL-3.0) and **[AdGuard filters](https://github.com/AdguardTeam/AdguardFilters)** (GPL-3.0).
- **[qrcode](https://github.com/kennytm/qrcode-rust)** (MIT / Apache-2.0): QR codes of pages.
- **[flag-icons](https://github.com/lipis/flag-icons)** (MIT): country flags, see `assets/flags/LICENSE`.
- **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** (Unlicense), **[FFmpeg](https://ffmpeg.org)** (GPL, gyan.dev build) and **[Deno](https://deno.com)** (MIT): video downloads. They are not shipped with Lynxi: they are downloaded from their official releases the first time you use the feature, verified, and run as separate programs.
- **[Tor](https://www.torproject.org)** (BSD-3-Clause, The Tor Project): downloaded from torproject.org during the build and shipped with the installer.
- **[Have I Been Pwned](https://haveibeenpwned.com/Passwords)**: the leaked-password check.

The full list of notices is in [NOTICE](NOTICE).

## License

Lynxi is licensed under the [Apache License 2.0](LICENSE): you can use, modify and redistribute it (including in your own forks and mods), as long as you keep the copyright and [NOTICE](NOTICE) and say which files you changed.

**Name and logo**: the Apache License does not grant any right to the "Lynxi" name or the Lynxi logo (section 6). Forks and mods are welcome, but must use a different name and logo so that nobody confuses them with the official Lynxi, which is only published from this repository.

<p align="center"><br><img src="assets/icon-64.png" width="40" alt=""><br><i>Browse in peace. Lynxi's got your back.</i></p>
