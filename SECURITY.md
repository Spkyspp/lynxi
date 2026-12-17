# Security policy

## Reporting a vulnerability

Please **do not open a public issue** for a security problem.

Report it privately instead: go to the **Security** tab of this repository and click **Report a vulnerability**. Describe what you found and, if you can, how to reproduce it.

You'll get an answer as soon as possible. Once a fix is released, you'll be credited in the release notes (unless you'd rather stay anonymous).

## Supported versions

Only the latest release gets security fixes. Lynxi updates itself, so keep automatic updates turned on (Settings → About).

Updates are only installed if they carry an Ed25519 signature from the maintainer's offline key (kept off GitHub), covering both the installer's SHA-256 and the version number. A compromised GitHub account or release page cannot push an update that Lynxi will accept.

## Scope

Lynxi displays web pages with Microsoft Edge WebView2. Vulnerabilities in WebView2 / Chromium itself should be reported to Microsoft; WebView2 is updated by Windows independently of Lynxi.
