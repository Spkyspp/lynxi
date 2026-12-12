<p align="center"><img src="assets/icon-128.png" width="96" alt="RustFox"></p>

<h1 align="center">RustFox</h1>

<p align="center">A lightweight web browser written in Rust, with two rendering engines and Firefox's search engines.</p>

---

## Features

- **Two rendering engines**
  - **WebView2** (default): the Microsoft Edge engine (Chromium), works with every site. RustFox itself is only ~2 MB because it reuses the engine already installed on Windows.
  - **Servo** (experimental): the web engine written in Rust, originally created by Mozilla ([servo.org](https://servo.org)). Lighter, but many sites still render incorrectly and video is not supported yet.
- **Tabs**: drag to reorder, middle-click to close, `Ctrl+Shift+T` to reopen, session restore with lazy loading
- **Private tabs** (`Ctrl+Shift+N`): no history, no cookies kept
- **Address bar suggestions**: history, bookmarks and search-engine suggestions
- **Ad & tracker blocker**: ~47,000 domains ([StevenBlack/hosts](https://github.com/StevenBlack/hosts), MIT), YouTube video ads skipped, per-site toggle
- **Bookmarks, history, downloads** with progress, cancel, open and show in folder
- **Passwords & autofill** (WebView2)
- **Memory saver**: inactive tabs are put to sleep, fewer processes, background services disabled
- **Zoom**, **find in page** (`Ctrl+F`), **full screen** (`F11`), developer tools (`F12`)
- **10 languages**: English, Français, Español, Deutsch, Italiano, Português, Русский, 中文, 日本語, हिन्दी
- Same search engines and search URLs as Firefox: Google, Bing, DuckDuckGo, Qwant, Wikipedia

## Keyboard shortcuts

| Action | Shortcut |
|---|---|
| New tab / private tab | `Ctrl+T` / `Ctrl+Shift+N` |
| Close / reopen tab | `Ctrl+W` / `Ctrl+Shift+T` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+1…9` |
| Address bar | `Ctrl+L` |
| Bookmark page / bookmarks / history / downloads | `Ctrl+D` / `Ctrl+B` / `Ctrl+H` / `Ctrl+J` |
| Zoom | `Ctrl +` / `Ctrl -` / `Ctrl 0`, `Ctrl` + mouse wheel |
| Find in page | `Ctrl+F` |
| Full screen | `F11` |

## Project layout

```
src/                 WebView2 browser (wry + tao)
  main.rs            window, tabs, commands
  pages.rs           internal pages (rustfox://history, bookmarks, downloads, settings)
  store.rs           settings, bookmarks, history, session (JSON in %LOCALAPPDATA%\RustFox)
  adblock.rs         ad blocker (shared with the Servo engine)
  i18n.rs, i18n.json translations (shared with the Servo engine)
  win.rs             Windows-only WebView2 features (downloads, blocking, autofill, tab sleeping)
servo-engine/        Servo browser (separate executable: rustfox-servo)
i18n/translations.py source of all translations → generates src/i18n.json
installer/           NSIS installer script
.github/workflows/   automatic Windows builds
```

## Building

Every push to `main` builds Windows binaries and the installer with GitHub Actions
(**Actions** tab → latest run → **RustFox-Setup** artifact). The Servo engine takes much longer
to build than the rest; if it fails, the installer is still produced without it.

Local build (Windows, with [Rust](https://rustup.rs) installed):

```bash
cargo build --release                       # WebView2 browser → target/release/rustfox.exe
cd servo-engine && cargo build --release    # Servo engine → servo-engine/target/release/rustfox-servo.exe
```

The release profile uses `opt-level = 3`, fat LTO, `codegen-units = 1`, `panic = "abort"` and `strip`.

## Translations

All UI text is written in French in the source and translated at runtime. To add or fix a
translation, edit `i18n/translations.py` and run `python3 i18n/translations.py`.

## Licenses

- Servo is licensed under MPL-2.0; `servo-engine/src/keyutils.rs` comes from servoshell (MPL-2.0).
- Block list: StevenBlack/hosts (MIT).
- `installer/WebView2Loader.dll` is redistributed from the Microsoft WebView2 SDK.
