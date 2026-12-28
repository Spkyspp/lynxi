# Changelog

## [0.21.2]

### Lighter
- **Heavy sites use less memory**: about 65 to 80 MB less on YouTube and TikTok, with no extra work for the processor. In our tests, with Roblox, GitHub and YouTube open, Lynxi uses 567 MB and Edge 761 MB.
- **Hidden tabs go to sleep after 5 minutes instead of 10**, and wake up as soon as you click them. Sites you allowed to send notifications keep 10 minutes, and tabs playing sound never sleep. If you had chosen another delay in the settings, it doesn't change.

## [0.21.1]

### Fixes
- **Sharing Lynxi's window on Discord or OBS now includes its sound.** The web engine played it from a process too far from the window for these apps to find it.

## [0.21.0]

The biggest security update so far. We went through the serious flaws found in other browsers (Chrome, Edge, Firefox, Opera, Brave, Arc, password manager extensions…), checked each one in Lynxi, and fixed everything that applied.

### Your passwords and settings
- **Lynxi's own pages (passwords, settings, history…) are now completely separate from websites and extensions.** They run in their own engine profile where no extension is installed, so even an extension allowed on every site can't read them. *(Opera, 2024: extensions could reach the browser's private pages.)*
- **Websites can't open those pages any more**, not even with a link or a new tab.
- **Nothing written by a website can run as code in Lynxi's pages**: a trapped page title or bookmark name stays plain text.
- **Passwords are never filled in an invisible, tiny or transparent form**, nor in a secure page that would send them unencrypted. *(2025: this trick worked on most password manager extensions.)*
- **Password-stealing programs can't plug into Lynxi** through the engine's remote debugging settings any more. *(A common way to steal cookies from Chrome and Edge.)*
- **The Extensions page tells you which ones can read and change every website.**

### No more fake sites
- **Full screen: Lynxi now shows which site is in full screen** and how to leave, on top of the page. A site can no longer quietly draw a fake address bar. *(Chrome, Firefox and Safari all had this problem.)*
- **Very long site names always show their end**, the part that says who really owns the site, in the address bar, small windows and messages.
- **A permission request disappears when you change tab or page**, so you can't allow the wrong site by mistake.
- An empty small window filled in by a site now shows that site's name.

### Your home network and privacy
- **PDFs, icons and album covers can't be used to reach your router** or other devices at home, or a dangerous site. Each PDF now has its own key, and the viewer can't contact any other site.
- **More home addresses are protected**: IPv6 and names like `nas.local`.
- **A tab's icon comes from the engine itself**, so a site can no longer link your containers together through it.

### The web engine
- **Lynxi warns you when the web engine (WebView2) is too old** and has flaws already used by hackers, and when an update is waiting for a restart.
- **The list of stolen or cancelled security certificates is up to date again**: Lynxi was turning off the engine's component updates, which carry it.

### Fixes
- An extension the engine refuses is no longer loaded again and again in the background.

## [0.20.3]

A full review of Lynxi's code. This version also includes everything from 0.20.2 below.

### Security and privacy
- **Extensions allowed on every site no longer run their page scripts on Lynxi's own pages** (settings, passwords). Extensions you already have are covered too.
- **Links in an extension's window open in a tab**, where the ad blocker and the virus protection work.
- **Small windows opened by sites** now get HTTPS first, fingerprint protection and, from an "another country" (Tor) tab, that country's time zone. A link they open after their tab is closed stays private.
- **A saved password or code is only filled in if the page is still on its site** at that exact moment.
- **File paths and e-mail addresses typed in the address bar** are no longer sent to the search engine's suggestions, and a file path opens the file.
- A click made just as a message appears at the top of the window (*Allow…*) no longer presses its button by accident.
- More kinds of risky files ask before being kept.

### Fixes
- **Sync: a file created with a different security strength could become unreadable** ("wrong passphrase") after being saved again.
- **Address bar**: `192.168.1.1`, `nas.local` and other devices at home open over HTTP, `node.js` or `3.14` are searched, and `localhost…` is no longer confused with other words.
- **Changing tab while a video is full screen** no longer leaves the window without its tab bar.
- **Double-clicking an `http://` link** no longer makes Lynxi give up on HTTPS for that site.
- A page whose engine keeps crashing is no longer reopened forever.
- After WebView2 is restarted, another Lynxi window no longer jumps in front of the one you are using.
- The warning about a dangerous command copied by a site: *Put it back* works again.
- PDFs and pages opened with a `#…` in their address are recognised correctly.
- Downloads: no more failure when the server refuses extra connections at the end, and a video paused just as it finishes is shown as finished.
- Passwords exported from Bitwarden without `https://` are imported.
- Buttons in the message bar no longer miss clicks while a page is loading, and *Enter* no longer validates too early when typing Japanese or Chinese.
- *Back to safety*, renaming a profile, creating two profiles quickly, the connection page of "another country" tabs, network files and Google AMP links: small errors fixed.

## [0.20.2]

### Fixes
- **Closing a Google sign-in tab no longer turns the whole window gray.** Destroying the tab while its page was still working crashed Microsoft's WebView2 engine, which draws everything in Lynxi. The page is now left first, then the tab is destroyed.
- **If WebView2 stops for any other reason, Lynxi restarts it**, brings its windows back and reopens your tabs, instead of staying gray. A message lets you report the technical cause.

## [0.20.1]

### Privacy choices in the installer
- **The installer now shows the privacy policy**, then lets you turn off the two features that send data to other services while you browse: search suggestions (your search engine) and secure DNS (Quad9). Both can be changed later in Settings.
- If you already use Lynxi, nothing changes: your settings are kept, and automatic updates don't ask anything.
- The [privacy policy](https://github.com/Spkyspp/lynxi/blob/main/PRIVACY.md) and the [code signing policy](https://github.com/Spkyspp/lynxi/blob/main/CODE_SIGNING_POLICY.md) now have their own pages.

### Fixes
- **Installer text is readable again in every language**: accents were garbled in French, Spanish, German and Portuguese, and Russian, Chinese, Japanese, Hindi and Arabic could not be read at all.

## [0.20.0]

### Virus and scam protection
- **Dangerous sites are blocked.** Lynxi knows about 300,000 sites used for viruses, scams and password theft, and shows a warning page instead of opening them. Their scripts, frames and downloads are blocked on every other site too, including in private and "another country" (Tor) tabs. The list is updated every 8 hours and compared **on your PC**: the sites you visit are never sent to anyone. If it's a mistake, you can still continue.
- **Small windows opened by sites are now protected.** Sign-in windows and pop-ups used to open without the ad blocker and without asking before a program was downloaded. They now have the same protections as a tab, and their title always shows which site you are on.
- **Fake "I'm not a robot" traps are stopped.** Some pages copy a command and ask you to paste it into *Run* or a terminal, which installs a virus. Lynxi removes the command from the clipboard and warns you. One click puts it back if you know what it is.
- **Disguised programs are deleted**: a program saved as a picture, a PDF, a video or an archive is removed as soon as it is downloaded, and names like `movie.mp4.exe` get a much clearer warning. Office files with macros now ask before being kept.
- **Windows antivirus checks accelerated and video downloads** as well, like the other downloads.
- **Links that open risky Windows tools** (`ms-msdt:`, `search-ms:`, remote assistance…) are blocked. Discord, Steam, mail and other usual links still work.
- **Sites can't reach your router or other devices at home**, and can no longer ask for notifications before you click on the page (fake virus alerts use them).
- **Microsoft SmartScreen is available as an option** (off by default, because it tells Microsoft what you open).

All of this is in Settings → *Virus protection*, and the privacy report counts the dangerous sites blocked.

### Fixes
- **The ad blocker could stop working in a tab** after a link from that tab opened in a new tab or a small window, until the tab was closed. It now stays on.
- **HTTPS first, from the very first request**: a typed `http://` address could reach the site unencrypted before Lynxi switched it to HTTPS.
- The tab title no longer disappears when a page is reloaded.

This version also includes everything from 0.19.3 below.

## [0.19.3]

### Fixes
- **Right-click a video thumbnail to open it in a new tab.** When a preview was playing over the thumbnail, the right-click menu had no way to open the link. The menu now starts with *Open link in new tab* and *Open link in new window*, on every link and on video previews. The new tab stays private, in its container or in its "another country" (Tor) connection, like the tab it comes from.
- A thumbnail preview no longer pops out as a floating video when you change tab.
- Fix videos downloads.

## [0.19.2]

### Security review
The whole code was read again, line by line, looking for security holes and likely bugs. If you use "another country" (Tor) tabs, please update.

- **"Another country" tabs could show your real IP address** in three cases, all fixed: using *Duplicate tab* on one of them, opening the sound menu while one was playing (its cover image was loaded outside Tor), and a page built on purpose to misuse the PDF reader.
- **The address bar can no longer show another site's address.** When a page opened a link that Lynxi rewrites (tracking parameters removed, HTTP turned into HTTPS, PDF reader), the new address appeared before the new page did, so a dishonest page could stay on screen under a trusted address.
- **Pages can't pretend to be your keyboard.** A page could trigger some Lynxi shortcuts by itself (full screen, print, new tabs…). Lynxi now only accepts them from a real key press, mouse gesture or click.
- **Password filling is better protected**: a page can no longer intercept the internal message that asks Lynxi to fill in a password.
- **Two-step codes stay with their owner.** On hosting services where every user has a sub-domain (`you.github.io`, `someone-else.github.io`), a code saved for one is never offered to another.
- **The ad blocker and Global Privacy Control now cover embedded frames from other sites** (players, ads, widgets), which WebView2 did not report to Lynxi before.
- **More file types ask before being kept** (`.py`, `.rdp`, `.appinstaller`, `.iqy`, `.ps1xml` and others that can run code on your PC).
- PDFs opened from a network share are left to WebView2, extensions whose file doesn't carry the key of the extension you asked for are refused, and text removed from the page search index is really erased.

### Your data
- **Files survive a power cut**: settings, passwords, bookmarks and the sync file are fully written to disk before replacing the old ones.
- **A file that is busy for a moment is never taken for an empty one** (antivirus, backup, OneDrive still downloading): before, passwords, bookmarks or the sync file could have been overwritten.
- ***Clear browsing data* really clears everything**, containers included. It could do nothing, or clear only a container, depending on the first open tab.
- *Clear on exit* no longer deletes the video tools and the filter lists, and links clicked in other apps open in the running Lynxi again.
- **Uninstalling only removes Lynxi's own files.** If Lynxi was installed in a folder that contained other things, they used to be deleted too.

### Fixes
- A tab closed or put away while in a container reopens in the same container, with its sign-ins.
- Some sites that add their tracking parameters back made the page reload forever.
- The panic button works with several windows: the sound stays off until you come back.
- Changing country, clearing cookies of closed sites, and refreshing Lynxi's own pages now work across all windows, and "another country" tabs restart properly if Tor had stopped.
- Closing the last tab from the task manager no longer leaves an empty window.
- Some two-step keys (`otpauth://` links ending in `%3D`) were refused, and a malformed one could crash Lynxi.
- Editing a password so that it matches another one no longer creates a duplicate.

## [0.19.1]

### Tabs that wake up where you left them
- **A sleeping tab now reopens the right page.** On sites that change page without reloading (YouTube, and many other "single page" sites), Lynxi sometimes kept the old address: the address bar showed `https://www.youtube.com/` while a video was playing, and a tab that had been unloaded to save memory came back on the YouTube home page instead of the video. Lynxi now follows every address change these sites make.
- **Videos resume where you stopped them.** If a tab with a video (YouTube or any other site) is unloaded while asleep, coming back to it jumps the video back to the same moment, and it stays paused if you had paused it. This also works after restarting Lynxi. Short looping videos and live streams are left alone.

## [0.19.0]

### Bring your sign-ins with you
- **Import your site sign-ins (cookies) from another browser**: Settings → *Import from another browser* → *Site sign-ins*. Pick the browser, click *Show sites…*, untick the sites you don't want, then *Import sign-ins*: you stay signed in to those sites in Lynxi without typing your passwords again. Works with Edge, Brave, Opera, Opera GX, Vivaldi, Firefox, Waterfox, LibreWolf, Floorp, Zen and the other browsers Lynxi already imports bookmarks from.
- **Close the other browser first** (its cookie file is locked while it runs). Lynxi tells you if it is still open.
- **Built to be safe:**
  - nothing is imported without you: you see the list of sites first and choose which ones to bring over;
  - Lynxi only reads the browsers of *your* Windows account, with the key Windows keeps for you (DPAPI). Cookies that a browser locks to itself with *app-bound encryption* (recent Google Chrome) are **not** forced open: Lynxi would need administrator rights or to break into Chrome, like spyware does. Lynxi tells you how many were left behind; you sign in once on those sites;
  - every cookie is checked before it is added (expired, malformed, wrong domain or `__Host-` / `__Secure-` rules: dropped), and for recent Chromium browsers Lynxi checks that each cookie really belongs to the site it is stored for;
  - the copy of the cookie file is made in a new private temporary folder, overwritten with zeros and deleted right after reading, even if something goes wrong. Cookie values are wiped from memory once added, never written to a log and never synced;
  - imported sign-ins go into your normal Lynxi profile only, never into private windows or containers.

If you are updating from 0.17, this version also includes everything from 0.18.0 (taskbar menu, putting detached tabs back).

## [0.18.0]

### Taskbar menu
- **Right-click Lynxi in the taskbar** for *New tab*, *New window* and *New private window*, like Opera GX. It works whether Lynxi is already open or not, and when Lynxi is pinned to the taskbar. The entries follow the language chosen in Lynxi (and open the profile you were using).

### Put a tab back
- **Drag a tab back into a window.** After dragging a tab out into its own window, grab that tab again and drop the small window on the tab bar of another Lynxi window: the tab goes back into it and the small window closes. The tab bar you can drop on lights up while you drag.
- The same works straight from a tab: drag a tab out of one window and drop it on the tab bar of another window to move it there.
- **Tab menu → Move to window "…"** (right-click on a tab) does the same without dragging.
- Dragging a tab sideways out of the window (not only up or down) now detaches it too, so it can reach a window placed next to it.

## [0.17.0]

The big update. Lots of new features, all tucked away so the interface stays as simple as before: most of them live in the new **Page tools** menu (☰ menu), in the **command palette** (`F2`) or in Settings, and nothing new shows up until you need it.

### Ad blocker: real filter lists
- **The blocker now uses the same filter lists as uBlock Origin and Brave**: EasyList (ads), EasyPrivacy (trackers), uBlock Origin filters and a list for your language (Liste FR, EasyList China, AdGuard German / Russian / Japanese / Spanish-Portuguese), on top of the existing domain list. uBlock Origin's privacy list and Fanboy's Annoyances (pop-ups, social widgets) can be turned on in Settings → Ad blocker. Together that is about 160,000 rules, matched with Brave's [adblock-rust](https://github.com/brave/adblock-rust) engine.
- **Empty ad boxes are hidden too** (cosmetic filtering): the blank spaces and "Advertisement" frames left behind by blocked ads disappear.
- **Lists update by themselves** once a day in the background, with an *Update now* button. The compiled lists are cached, so start-up stays instant.
- **Hide an element** (Page tools): click anything on a page (a banner, a "subscribe" box, a sticky video…) and it is hidden for good on that site. Your rules are listed under Settings → Ad blocker → *My filters*, where you can edit them or add your own in uBlock Origin syntax.
- The per-site toggle on the shield still turns everything off for a site.

### Privacy
- **Clean links**: tracking parameters (`utm_…`, `fbclid`, `gclid`, Amazon and YouTube share tags…) are removed from addresses before the page loads, and Google / Facebook / other redirect links take you straight to the real site. AMP pages open as the normal page. The privacy report counts the cleaned links. *Copy clean link* is in the page tools.
- **Autoplay**: videos with sound no longer start on their own (muted autoplay is allowed by default). Settings → Permissions lets you choose *Allow*, *Muted only* or *Block*.
- **Panic button** (assign a shortcut in Settings → Shortcuts, or use the palette): mutes every tab, pauses every video and minimizes all windows at once.

### Pages and reading
- **Save page** (`Ctrl+S`): saves the page as a complete web page, an HTML file or a single MHT file. Sites that use `Ctrl+S` themselves (Google Docs, editors…) keep it.
- **QR code** of the page (Page tools): scan it with your phone to open the page there.
- **Read aloud**: the reader view has a 🔊 button that reads the article with the Windows voices, highlighting each paragraph as it goes.
- **Always use reader view on a site** (Page tools): articles from that site open directly in reader view.

### Tabs
- **Command palette** (`F2`): type to find any command or any tab (open, synced from your other PC, or tidied away) and run it with Enter.
- **Rename a tab** (right-click on the tab): give a tab your own title, kept across restarts.
- **Tidy old tabs** (Settings → Performance, off by default): tabs you haven't looked at for 12 hours, 1 day, 3 days or a week are put away. They stay one click away in the tab search and the palette.
- **What's playing**: when a tab plays music or a video, a ♫ button appears in the toolbar with the title and play / pause / previous / next buttons, without switching tabs.

### Passwords
- **Two-step verification codes (2FA)**: add the key a site gives you when you turn on two-step verification, and Lynxi shows the 6-digit code with its countdown and fills it in for you. Keys are encrypted with your passwords, synced with them and included in CSV import/export (Bitwarden-compatible `totp` column).

### Sync
- **History, reading list and notes now sync** between your PCs too (Settings → Sync, can be turned off). Deleted entries stay deleted everywhere.
- **Send a tab to your other PC** (right-click on a tab): it opens there at the next sync.
- **Tabs open on your other PCs** show up in the tab search and the palette.

### New
- **Notes** in the side panel: a simple notepad that saves itself as you type (and syncs).
- **Search the text of visited pages** (Settings → History, off by default): the history search also finds pages by words in their content, not just their title. The index stays on your PC and is deleted with the history.
- **Screen filters** (Settings → Personalization): warmer light for the evening, grayscale to cut distractions, or stronger contrast, applied to every page.
- **Battery saver** (on by default): on a laptop running on battery, inactive tabs go to sleep after 2 minutes.

## [0.16.1]

### Fixed: freezes
- **Lynxi no longer freezes on pages full of ads.** Every blocked ad, every title change and every bit of download progress used to redraw the whole tab bar right away. On streaming sites (dozens of blocked ads per page) or with a download running, that could keep the window busy for seconds. Updates are now grouped (at most about 40 per second) and only the tabs that actually changed are redrawn.
- **No more disk writes on every page title change.** Sites that keep changing their title (unread counters, music players, timers…) made Lynxi save the history and the open tabs to disk each time, inside the window. These saves are now grouped (at most once every 2 seconds) and written in the background, so a slow disk or the antivirus can no longer freeze the window. Everything is still saved when Lynxi closes.
- Tab previews (hover over a tab) are captured with faster encoding.

### Improved: tab bar
- **Lots of tabs no longer overflow** under the window buttons. Tabs shrink down to their icon (the open tab keeps its × button), then the bar scrolls: use the mouse wheel over the tabs, and a fade shows on the side where tabs are hidden. The open tab always stays visible.
- **Easier to grab the window:** there is always free space next to the + button to move the window (or double-click to maximize), even with many tabs. With a single tab, dragging the tab moves the window.
- **Animated tab dragging:** the tab you drag now lifts above the others and follows the mouse, and the other tabs slide aside to make room. When you drop it, it settles into place. The bar also scrolls when you drag a tab to its edge.
- Opening and closing tabs is animated, and closing several tabs in a row with the × button (or middle click) keeps the tabs the same size until the mouse leaves the bar, so the next × is right under the mouse.
- Tab icons no longer flicker when a page changes its title or finishes loading.

### Fixed
- The tab you click is highlighted right away, not only when you release the mouse button.
- The maximize / restore button now updates when the window is maximized or restored another way (double-click on the bar, Windows+↑, dragging to the top of the screen).
- Narrow tabs now hide their title again when the window is resized (before, only after the next tab change).
- Ctrl+F now puts the cursor in the find bar the first time it opens.

## [0.16.0]

### Ad blocker: much stronger on streaming and download sites
- **About 136,000 blocked domains instead of 47,000.** The list now combines an up-to-date StevenBlack list with 1Hosts Lite, plus the ad networks behind the pop-unders, intrusive banners and fake "click Allow" notifications of streaming and download sites (ExoClick, TrafficStars, TrafficJunky, JuicyAds, Adsterra, PopAds, PopCash, Monetag/PropellerAds, Clickadu, HilltopAds, Galaksion, RollerAds…). Everyday sites and services (Google sign-in, captchas, payment pages, CDNs, YouTube…) are checked by tests and never blocked.
- **Pop-unders are blocked.** A page can no longer open an ad in a new tab or window when you click somewhere on it. Empty tabs opened by a page (which always stayed blank in Lynxi) are no longer opened either.
- **Forced redirects to ads are blocked.** When a page tries to send the tab to an ad site by itself (the "tab-under" trick: the video opens in a new tab while your tab turns into an ad), the tab stays where it is. Addresses you type, bookmarks, Back/Forward and Reload are never blocked, and affiliate or newsletter links you click still work.
- Every blocked pop-up or redirect counts on the shield in the address bar. If a link on a site no longer opens, click the shield to turn the blocker off for that site.
- The block list loads in the background at start-up, so the first page doesn't wait for it.

### Checked
- Security and bug review: no known vulnerability in Lynxi's dependencies (RustSec database), Clippy and all tests pass on Windows and Linux.

## [0.15.2]

### Security
- **Tab titles and video titles could take control of Lynxi.** A web page whose title contained `</script>` could run its own code inside the tab search (Ctrl+Shift+A) or a right-click menu (for example the "Download video" menu with a crafted video title), with the same rights as Lynxi's own interface, including opening files on the computer. Text coming from websites is now always escaped before it is put in Lynxi's menus.
- Lynxi's interface (tab bar, menus, side panel…) now only accepts commands from its own built-in pages. Before, any page that was not a regular website (for example an extension page) was trusted too.
- Links or files dragged onto the tab bar, the sidebar or a menu are now ignored: before, a dropped link could replace the tab bar with the dropped page.
- **Hidden tabs can no longer open pop-ups or new tabs.** With "Floating video" on, Lynxi briefly lets the tab you leave act as if you had clicked it (so its video can go into a small window). A page could use that moment to open ads or other pages. Pages can also no longer replace the floating-video functions.
- A hidden tab asking for a permission (camera, location, notifications…) is now refused silently. Before, Lynxi switched to that tab, so any background site could jump in front of the page you were reading.
- Video downloads: a site can no longer make Lynxi save a video as a program (`.exe`, `.hta`…). Only real video and audio file types are accepted.
- Bookmarks, history and the New tab page only open web links (`http`/`https`): a `javascript:` link can no longer run inside Lynxi's internal pages.
- Updates: the installer is now downloaded into a new folder with a random name, so no other program can place files next to it beforehand.

### Fixed
- Sync: a bookmark or password added or deleted while a sync was running is no longer lost.
- Passwords: syncing no longer renumbers every saved password, which could make the Passwords page or the security check edit or point to the wrong account until the page was reloaded.
- The "go to tab" shortcut no longer crashes with tab number 0.
- Video downloads: if Windows cannot create the process group for yt-dlp or FFmpeg, the program is stopped right away instead of being left running.

## [0.15.1]

### Fixed
- Privacy: addresses typed in the address bar ("https://...", "lynxi://...", "site.com/page") are no longer sent to the search engine for suggestions. Only real searches are.
- Passwords: the "Site" field example is no longer in French in other languages.

## [0.15.0]

### Security: signed updates
- **Updates are now signed** with the maintainer's offline Ed25519 key. Lynxi only installs an update whose signature matches the key built into it, so even someone who took over the GitHub account could not push a fake update. Updating from 0.14.x works as usual.

### Improved: clearer errors, crash reports you control, friendlier first run
- **Error messages you can understand**, in all 11 languages: instead of technical text like "os error 112" or "http status: 404", Lynxi now says what happened and what to do ("The disk is full: free up some space, then try again."). This covers downloads, video downloads, extensions, imports, sync and updates. The technical detail is kept in brackets when the cause is unknown.
- Downloads handled by WebView2 now say why they failed (no space, access denied, connection lost, blocked by Windows…) instead of just "Download failed".
- **New "Report a problem" section** in Settings: it shows the exact report (Lynxi, Windows and WebView2 versions, language, last crash) so you can read it before anything leaves your computer, with "Copy report" and "Report on GitHub" buttons. Nothing is ever sent automatically.
- After a crash, "Report the problem" now opens that report first instead of going straight to GitHub.
- Welcome page: no more emojis, the "Import from…" line is translated, and you can make Lynxi your default browser right from the first run.

### Fixed
- Video downloads no longer fail on titles that Windows cannot use as file names: reserved names ("CON", "NUL", "COM1"...) and very long titles made of emoji.

### Development
- Automatic checks on Windows for every change and before every release draft: Clippy, all tests, version numbers in sync, and a start-up test of the built browser. A release draft is only created if they all pass.
- New tests for downloads: titles with accents, symbols and emoji, a file name already taken, connections cut in the middle, and a full multi-connection video download.

## [0.14.3]

### Improved: faster video downloads, segmented progress bar
- **Videos are now downloaded over several connections at once** (like regular accelerated downloads): Lynxi downloads the picture and the sound itself, each split into pieces fetched in parallel (the number of connections from Settings → Downloads), then joins them with FFmpeg, without re-encoding. Before, yt-dlp used a single connection. Requests to YouTube are kept to 10 MB each so YouTube doesn't slow them down.
- If a site refuses this (expired link, protected stream, HLS/DASH formats…), yt-dlp takes over automatically, as before.
- Paused video downloads resume where they stopped, even after closing Lynxi: Lynxi reads the page again to get fresh links and keeps the pieces already downloaded.
- **Segmented progress bar** on the Downloads page: one block per connection, so you can see every piece moving, for accelerated downloads and videos.
- Private tabs and "Accelerated downloads" turned off in Settings keep the single-connection download.

## [0.14.2]

### Fixed
- **Video downloads failing at the end with "[lynxi-pp] MoveFiles"** when the video title has accented or special characters (for example "CONNAÎT"). The video was downloaded, but Windows reported its file name in its local encoding and Lynxi lost track of it. yt-dlp now talks to Lynxi in UTF-8, Lynxi no longer stops reading at an unreadable character, and it finds the finished file by its video ID as a fallback. A video that failed this way can simply be retried: it won't be downloaded again.
- Error messages for video downloads now show yt-dlp's real error instead of an internal progress line.

## [0.14.1]

### Fixed
- **"This page is a playlist" on a single YouTube video**: Lynxi now reads the page address at the moment you click (YouTube changes the address without reloading the page), and a video opened from a playlist or a mix (`&list=…`) downloads just that video.

### Improved: video downloads are easier to find
- A **Download** button now appears when you hover over a video, in the top-right corner of the player. One click shows the list of qualities.
- The **Downloads page** has a new field: paste a video link (YouTube…) and click **Download video**.
- The ⋮ menu entry **Download video** is still there.

## [0.14.0]

### Added: high-quality video downloads (idea from Prism)
- **Download the video of the page you're on**: ⋮ menu → **Download video** (you can also give it a keyboard shortcut in Settings). Works on YouTube and the [thousands of sites supported by yt-dlp](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md).
- **Pick the quality** from a list: up to 4K/8K, 60 fps and HDR when the video has them, with the codec (AV1, VP9, H.264) and the estimated size of each choice, or **audio only (MP3)**.
- Picture and sound are downloaded separately in the best quality and joined into a single MP4 file (MKV when the formats don't fit in an MP4).
- Video downloads appear on the Downloads page with progress and speed, and can be **paused and resumed, even after closing Lynxi**. The speed limit from Settings → Downloads applies to them too.

### Security and privacy
- Lynxi uses three free programs for this: [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense), [FFmpeg](https://ffmpeg.org) (gyan.dev "essentials" build, GPL) and [Deno](https://deno.com) (MIT, the sandboxed JavaScript engine yt-dlp needs for YouTube). They are **not** included in the installer: they are downloaded only the first time you use the feature, after you say yes (about 185 MB), from their authors' official GitHub pages.
- **Every program is checked before it runs**:
  - yt-dlp: the list of checksums of each release must carry a valid **signature from the yt-dlp developers' OpenPGP key** (built into Lynxi), and the program must match the signed SHA-256 checksum. New versions (YouTube changes often) are picked up at most once a day, and only with a good signature.
  - FFmpeg and Deno: exact version pinned in Lynxi with its SHA-256 checksum (updated together with Lynxi).
  - At the first use in each session, the installed programs are checked again; a modified program is deleted and never started.
- yt-dlp runs without any configuration file, plugin or self-update, uses only Lynxi's own Deno, never receives your cookies or passwords, and only gets web addresses (http/https) of the tab you're on.
- yt-dlp and everything it starts run in a Windows job object: cancelling a download or closing Lynxi stops them all.
- Not available in "other country" (Tor) tabs, because yt-dlp would not go through Tor. From a private tab, the download is not kept in the Downloads list after closing.
- Downloaded videos keep Windows' "from the Internet" mark.

Thanks to the [Prism Download Manager](https://github.com/FortoGraphy/prism-download-manager) project (MIT license), whose video downloader inspired this feature.

## [0.13.1]

### Security and privacy (new audit)
- **Saved passwords are no longer filled in on their own when a page loads.** Lynxi now fills your login only after you click or type in the username or password field. Before, any script on the page (an ad, a tracker, or a hacked site) could read a password the moment it was filled in. A page can no longer ask Lynxi to fill a password by itself either.
- Restarting a download from the Downloads page now stays in the mode it came from: a download from an "other country" (Tor) tab is never restarted outside Tor (which would have shown your real IP address), and a download from a private tab restarts in a private tab.
- "Start over" and "Retry" only reload real web addresses (never `data:`, `file:` or other local pages).
- Accelerated downloads now send the same `Referer` as the browser itself: the full page address only to the same site, just the site name to another site, and nothing when going from https to http. The full address of the page is also no longer written to disk next to a paused download.
- Accelerated downloads follow the browser's cookie rules: "SameSite=Strict" cookies are only sent when the download starts from the same site, and "Secure" cookies never over http.
- Lynxi's internal pages are never revealed to download servers.
- The secret key that protects Lynxi's internal pages now comes straight from the system's secure random generator.

## [0.13.0]

### Added: accelerated download manager (ideas from Prism)
- **Much faster downloads**: large files (4 MB and up) are split into pieces downloaded at the same time over several connections (8 by default, up to 16). When a connection finishes, it helps the slowest one by taking half of its remaining piece, so every connection keeps working until the last byte.
- **Pause and resume** for all downloads, and accelerated downloads even resume **after closing Lynxi**, right where they stopped. Lynxi checks that the file hasn't changed on the server before resuming.
- A dropped connection no longer makes a download fail: Lynxi retries on its own, and an interrupted regular download is shown as "paused" instead of "failed".
- The Downloads page shows the **speed**, **time left** and **number of connections**, with Pause, Resume and Start over buttons.
- New settings in Settings → Downloads: turn acceleration on or off, number of connections (2, 4, 8 or 16) and a **speed limit**.
- If a server refuses extra connections, Lynxi uses fewer instead of failing; if it doesn't support split downloads, the regular download continues as before.

### Security and privacy
- Programs (.exe, .msi, scripts…) still wait for "Keep" or "Delete" before downloading, accelerated or not.
- "Other country" (Tor) tabs and private tabs never use accelerated downloads: everything still goes through Tor, and nothing is kept on disk for resuming.
- Site cookies are only sent to that site (never to another site the download redirects to), are never written to disk, and a redirect from https to http is refused.
- Downloaded files keep Windows' "from the Internet" mark (SmartScreen, Office Protected View).

Thanks to the [Prism Download Manager](https://github.com/FortoGraphy/prism-download-manager) project (MIT license), whose ideas were rewritten for Lynxi.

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
