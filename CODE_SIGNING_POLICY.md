# Code signing policy

> **Status (December 22, 2026):** Lynxi is applying to the [SignPath Foundation](https://signpath.org)
> program. It has not been accepted yet, and **no published release carries a SignPath Foundation
> certificate so far**. The policy below applies from the first release signed through the program.

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

## Team roles

| Role | Members |
|---|---|
| Authors (committers) | [Spkyspp](https://github.com/Spkyspp) |
| Reviewers | [Spkyspp](https://github.com/Spkyspp) |
| Approvers | [Spkyspp](https://github.com/Spkyspp) |

- Changes proposed by anyone else are reviewed by a reviewer before they are merged.
- Every signing request is approved by hand by an approver, one release at a time.
- Part of the code is written with the AI assistant Claude Code, at the maintainer's request and under the
  maintainer's responsibility. An AI assistant is not a team member and can't approve a signing request.

## What gets signed

Only programs built from this repository by
[GitHub Actions](https://github.com/Spkyspp/lynxi/actions): `lynxi.exe`, the installer
(`Lynxi-Setup.exe`) and its uninstaller.

Third-party programs are never signed as Lynxi. The installer includes `tor.exe` (The Tor Project) and
`WebView2Loader.dll` (Microsoft) as their authors publish them. See [NOTICE](NOTICE).

## Update signature

Separately from the Windows certificate, each update carries an Ed25519 signature made with the
maintainer's offline key. Lynxi refuses to install an update without it. See [SECURITY.md](SECURITY.md).

## Privacy policy

Lynxi collects no data for its developers. Some features, a few of them on by default, contact other
services: the [privacy policy](PRIVACY.md) lists each one, what is sent and how to turn it off, including
for third-party components.

## Reporting a problem

If a signed file looks suspicious, report it privately as described in [SECURITY.md](SECURITY.md). You can
also write to SignPath at support@signpath.io.
