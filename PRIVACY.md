# Privacy policy

<!-- Plain-text version shown by the installer: installer/privacy.txt. Change both together. -->

_Last updated: December 22, 2026. Applies to Lynxi 0.20.0 and later, until this page says otherwise._

**The Lynxi project collects nothing about you.** Lynxi has no account, no telemetry, no analytics and no
server of its own. Your browsing data stays on your PC.

A web browser does have to talk to other computers to work. This page lists every service Lynxi contacts
besides the sites you visit, what is sent, and how to turn it off. As with any connection, each service
also sees your IP address.

## On by default

| When | To | What is sent | How to turn it off |
|---|---|---|---|
| You type a search in the address bar (never in private tabs) | your search engine: [Google](https://policies.google.com/privacy) by default, or [Bing](https://www.microsoft.com/en-us/privacy/privacystatement), [DuckDuckGo](https://duckduckgo.com/privacy), [Qwant](https://help.qwant.com/hc/en-us/articles/51727570783761-Privacy-policy) | the text you type, as you type it, and your interface language (not to DuckDuckGo) | Settings → *Search engine suggestions* |
| You open a site | your secure DNS provider: [Quad9](https://quad9.net/privacy/policy) by default, or [Cloudflare](https://developers.cloudflare.com/1.1.1.1/privacy/public-dns-resolver/), [Mullvad](https://mullvad.net/en/help/no-logging-data-policy), [AdGuard](https://adguard-dns.io/en/privacy.html) | the site's domain name, encrypted. If the provider can't be reached, your connection's usual DNS is used | Settings → *Secure DNS* |
| Once a day | [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) (`raw.githubusercontent.com`), for the ad blocker's filter lists | the request and Lynxi's version number | Settings → *Block ads and trackers* |
| About every 8 hours | GitHub (`raw.githubusercontent.com`), for the lists of dangerous sites | the request and Lynxi's version number. Sites are compared with the lists **on your PC** | Settings → *Block dangerous sites* |
| Shortly after startup, then once a day | GitHub (`api.github.com`), to look for a new version | the request and Lynxi's version number. An update is downloaded only if you accept it | Settings → *Automatic updates* |

Starting with version 0.20.1, the installer shows this policy and lets you turn off search suggestions and
secure DNS before Lynxi first starts.

## Only when you ask for it

| When | To | What is sent |
|---|---|---|
| You click *Check* in Passwords | [Have I Been Pwned](https://haveibeenpwned.com/Privacy) (`api.pwnedpasswords.com`) | the first 5 characters of each password's SHA-1 hash, never the password |
| You ask to translate a page | [Google Translate](https://policies.google.com/privacy) | the page's address (Google then loads the page itself) |
| You first use *Download video* and agree, then at most once a day when you use it (or once an hour if a page can't be read) | GitHub, for yt-dlp, FFmpeg and Deno | the request. yt-dlp then connects to the site the video comes from |
| You install an extension | [Chrome Web Store](https://policies.google.com/privacy) (`clients2.google.com`) | the extension's ID and the browser engine's version |
| You open a *tab in another country* | the [Tor](https://www.torproject.org/about/privacy_policy/) network | that tab's traffic. The site sees the address of a Tor exit, not yours |
| You turn on Microsoft SmartScreen (off by default) | [Microsoft](https://www.microsoft.com/en-us/privacy/privacystatement) | information about the sites and files you open |
| You choose to report a problem on GitHub | GitHub | the report Lynxi shows you first: versions of Lynxi, Windows and WebView2, processor type, language and the last error. If you submit the issue, it is public |

Crash reports are never sent on their own.

## What stays on your PC

Bookmarks, history, cookies, open tabs, notes, settings and passwords are stored in
`%LOCALAPPDATA%\Lynxi`. Passwords and two-step verification keys are encrypted with Windows DPAPI. The
other files are protected by your Windows account but not encrypted by Lynxi. Private tabs keep no history
and no cookies.

- **Import from another browser**: happens only when you ask, and is read and written only on your PC. For
  site sign-ins (cookies), you choose the sites first. Cookies protected by app-bound encryption are not read.
- **Sync** (off by default): writes a file encrypted with your passphrase (AES-256-GCM) to a folder you
  choose. If that folder belongs to a service such as OneDrive or Dropbox, the service stores the encrypted
  file but can't read it.

On Linux and Mac (preview versions), this folder is `~/.local/share/lynxi` and only your user account can read it.
Passwords are encrypted with AES-256-GCM, with a key kept in the system keyring (or in a private file if there is no keyring).
On a Mac, cookies and site data are kept by WebKit in `~/Library/WebKit`.

You can delete this data in Lynxi at any time. The uninstaller also offers to delete all of it.

## Third-party components

- **Microsoft Edge WebView2** displays the pages. It is part of Windows or installed from Microsoft, and may
  send diagnostic data to Microsoft depending on your Windows settings (Settings → Privacy & security →
  Diagnostics & feedback). It also downloads its security components from Microsoft, such as the list of revoked
  certificates. See the [Microsoft Privacy Statement](https://www.microsoft.com/en-us/privacy/privacystatement).
- **WebKit** displays the pages on Mac (part of macOS) and Linux (WebKitGTK, installed with your system).
- **Sites and extensions** follow their own privacy policies.
- **GitHub** hosts the project and its downloads. It shows the maintainer only totals, such as downloads and page views.

## Changes and questions

Changes to this policy are made in this file, and its
[history](https://github.com/Spkyspp/lynxi/commits/main/PRIVACY.md) is public. For a question,
[open an issue](https://github.com/Spkyspp/lynxi/issues). For a security or privacy flaw, use the private
channel described in [SECURITY.md](SECURITY.md).
