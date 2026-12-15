# Changelog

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
