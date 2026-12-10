# ADR-036: Updates through Sparkle, with gentle reminders

- **Status**: Accepted. Mac tested against a local feed on macOS 27.2; Windows (WinSparkle) type-checked, to be tested on Windows 11. Supersedes ADR-026's "no update checks".
- **Date**: 2026-12-10

## Context
ADR-026 dropped every network request, update checks included, and said to revisit that once Focal was given to other people. By 1.4.0 Focal had over fifty downloads on two platforms, and the only way to update was to notice a new version (Check for Updates opened the changelog in the browser, ADR-026's compromise from 1.2.0), download it and replace the app by hand. Most people never do, so most installs would stay on the version they first downloaded.

Every Mac app sold outside the App Store solves this the same way: it checks a small feed now and then, and when there is a newer version it shows a window with the release notes and an Install button. Sparkle is the standard framework for this (MIT licence, used by most of them), and WinSparkle is its counterpart on Windows, with the same feed format.

On Linux the package manager updates apps (AUR helpers, apt, dnf, Flatpak; see `docs/linux-research/07-landscape-and-shipping.md`). An app that replaced its own files would fight it, so Linux needs no updater.

Two things are particular to Focal:
- **It never activates** (ADR-033). A spike showed Sparkle's standard window opening hidden behind the app in use: Focal can't bring it forward.
- **It starts at login.** Sparkle's usual "Check for updates automatically?" window on the second launch would appear at login and take focus.

## Options considered
1. **Sparkle on the Mac, WinSparkle on Windows, the package managers on Linux.** Keeps the DMG and the Inno Setup installer, the download links and the install guides.
2. **Velopack on all three.** One Rust updater with delta updates, but it replaces the DMG and Inno Setup installer with its own formats, and on Linux it covers only AppImage, which the Linux plan doesn't use.
3. **Our own updater.** A download, a signature check and an app swap are exactly what Sparkle has had years to get right. Not worth writing again.

For showing an update, given ADR-033:
- **(a) Sparkle's gentle reminders**, as Sparkle recommends for menu-bar apps. A scheduled check that finds an update shows nothing; the app shows a reminder of its own. When the person opens it, the app becomes a normal (Accessory) app for the length of Sparkle's window, which then opens in front.
- **(b) A custom update window** in Focal's glass style. It would never take focus, but we would build and keep every update screen ourselves: notes, progress, errors, relaunch.

## Decision
Option 1 with (a).
- **Feed:** `https://tryfocal.elabo.me/appcast/macos.xml`, a static file in `site/appcast/`. Each item is added by `scripts/add-to-appcast.py` after the release is published, in the same change as its changelog entry. The notes in the update window come from that entry, without its Windows-only lines.
- **Signatures:** every update is signed twice, by the Developer ID (Apple's check) and by an Ed25519 key (Sparkle's). The private key stays in the release Mac's keychain (backed up outside the repo); the public key is in `packaging/sparkle-public-key.txt`. `release.sh` refuses to build if the two don't match. A build without the key could never update again.
- **Checks:** once a day, on by default, with no permission window (`SUEnableAutomaticChecks`). The `check_for_updates` setting (Settings › General, `focal auto-updates on|off`) turns them off. Nothing installs without a click: Sparkle's "install automatically" choice is not offered (`SUAllowsAutomaticUpdates` is false).
- **Reminder:** a dot on the menu-bar icon, "Update to Focal x.y.z…" in the menu, and a line in the icon's tooltip and VoiceOver value. Check for Updates (menu, More settings › About, `focal check-updates`) opens Sparkle's window in front, with the waiting update if there is one. Focal goes back to never activating when the window closes.
- **Without Sparkle** (a `cargo run` build, or `FOCAL_NO_SPARKLE=1`), Check for Updates still opens the changelog in the browser.
- **Windows** works the same way, with WinSparkle 0.9.4 and its own feed, `https://tryfocal.elabo.me/appcast/windows.xml`, signed with the same key. WinSparkle has no gentle reminders: its scheduled check always opens its window. So its automatic checks stay off, and Focal reads the feed itself once a day (one HTTPS GET through WinHTTP, 90 seconds after start and then daily, while `check_for_updates` is on). A newer version that wasn't skipped in WinSparkle's window puts a dot on the tray icon, "Update to Focal x.y.z…" in the menu and a line in the tooltip. A click opens WinSparkle's window, which shows the notes, downloads the installer, checks its signature and runs it with `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`; the installer quits Focal and starts it again. `WinSparkle.dll` (64-bit, downloaded at a pinned SHA-256 by `release-windows.ps1`) is installed next to `focal.exe` and loaded at run time; without it, Check for Updates opens the changelog. The settings window's switch lives in General, and its Check for Updates button asks the running Focal to check. `add-to-appcast.py`, on the Mac, downloads the published installer, checks it against its `.sha256`, signs it and adds it to the Windows feed, with the notes minus the lines that start "On the Mac".
- **Shared:** the feeds' addresses, the public key and reading a feed's newest version are in `focal_core::updates`; the setting is `general.check_for_updates` on both systems.
- **The framework** is downloaded at a pinned version and checked against its SHA-256 (`scripts/fetch-sparkle.sh`), embedded in `Contents/Frameworks` without the XPC services (Focal isn't sandboxed), signed with Focal's certificate, and loaded at run time.

## Consequences
- Focal now makes one network request a day: a GET of the feed, a few kilobytes, from tryfocal.elabo.me (Vercel). It sends no identifiers; Sparkle's system profile is off. Downloads come from GitHub releases. The site and README must say so from the first version with the updater: the home page's "Sent by Focal: 0 bytes" stops being true.
- Installs from 1.0.0 to 1.4.0 have no updater, so they need one last manual update. Check for Updates in those versions still opens the changelog, which offers it.
- While Sparkle's window is up, Focal is the app in front, so the blur pauses until it closes.
- A release now has one more step (the feed), in the PR that adds the changelog entry. Losing the private key would mean shipping a new public key by hand, so it must be backed up.
- Installs on Windows before the first version with WinSparkle need one manual update too.
- On Windows, while WinSparkle's window is up, it can be in front of the app in use; that only happens after a click.
- The Windows installer is signed for updates on the Mac (the key never leaves the keychain), after it's published, so a release is added to the Windows feed once its installer is on GitHub.

## Revisit when
- WinSparkle gains gentle reminders: Focal's own feed check could go.
- Linux ships: hide the setting there, or say that the package manager updates Focal.
