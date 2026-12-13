<p align="center"><img src="assets/icon-128.png" width="96" alt="RustFox"></p>

<h1 align="center">RustFox</h1>

<p align="center">A lightweight web browser written in Rust, built on the WebView2 (Chromium) engine, with Firefox's search engines.</p>

---

## Features

- **Lightweight**: RustFox itself is ~2 MB because it reuses the WebView2 (Chromium) engine already installed on Windows
- **Tabs**: drag to reorder, middle-click to close, `Ctrl+Shift+T` to reopen, session restore with lazy loading
- **Private tabs** (`Ctrl+Shift+N`): no history, no cookies kept
- **Address bar suggestions**: history, bookmarks and search-engine suggestions
- **Ad & tracker blocker**: ~47,000 domains ([StevenBlack/hosts](https://github.com/StevenBlack/hosts), MIT), YouTube video ads skipped, per-site toggle
- **Bookmarks, history, downloads** with progress, cancel, open and show in folder
- **Password manager**: saves logins when you sign in, fills them automatically, encrypted with Windows DPAPI; view, edit, generate, import/export CSV
- **Import** bookmarks and history from Chrome, Edge, Firefox, Brave, Opera and Opera GX
- **Bookmarks bar** (`Ctrl+Shift+B`)
- **Reader view** (`F9`), powered by Mozilla [Readability](https://github.com/mozilla/readability) (Apache-2.0)
- **Screenshots** of the visible area (`Ctrl+Shift+S`) or the full page, saved to Pictures\RustFox
- **Themes**: warm gray, black, night blue, light — with 5 accent colors
- **Memory saver**: inactive tabs are put to sleep, fewer processes, background services disabled
- **Zoom**, **find in page** (`Ctrl+F`), **full screen** (`F11`), developer tools (`F12`)
- **11 languages**: English, Français, Español, Deutsch, Italiano, Português, Русский, 中文, 日本語, हिन्दी, العربية (right-to-left)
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
| Reader view | `F9` |
| Screenshot | `Ctrl+Shift+S` |
| Bookmarks bar | `Ctrl+Shift+B` |

## Project layout

```
src/                 the browser (wry + tao)
  main.rs            window, tabs, commands
  pages.rs           internal pages (rustfox://history, bookmarks, downloads, settings)
  store.rs           settings, bookmarks, history, session (JSON in %LOCALAPPDATA%\RustFox)
  adblock.rs         ad blocker
  passwords.rs       password manager (DPAPI-encrypted vault, CSV import/export)
  importer.rs        import from other browsers
  theme.rs           color themes
  i18n.rs, i18n.json translations
  reader.js          reader view (with vendor/Readability.js)
  win.rs             Windows-only WebView2 features (downloads, blocking, screenshots, tab sleeping)
i18n/translations.py source of all translations → generates src/i18n.json
installer/           NSIS installer script
.github/workflows/   automatic Windows builds
```

## Building

Every push to `main` builds the Windows installer with GitHub Actions
(**Actions** tab → latest run → **RustFox-Setup** artifact).

Local build (Windows, with [Rust](https://rustup.rs) installed):

```bash
cargo build --release      # → target/release/rustfox.exe
```

The release profile uses `opt-level = 3`, fat LTO, `codegen-units = 1`, `panic = "abort"` and `strip`.

## Translations

All UI text is written in French in the source and translated at runtime. To add or fix a
translation, edit `i18n/translations.py` and run `python3 i18n/translations.py`.

## Licenses

- Reader view uses Mozilla Readability (Apache-2.0), see `src/vendor/Readability-LICENSE.md`.
- An experimental Servo engine version is kept in the `servo-experimental` branch.
- Block list: StevenBlack/hosts (MIT).
- `installer/WebView2Loader.dll` is redistributed from the Microsoft WebView2 SDK.
