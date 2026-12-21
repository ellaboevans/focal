# Focal changelog

> What's new in each version of Focal, newest first. The page: https://tryfocal.elabo.me/changelog

The current version is 1.10.0. From 1.5.0, Focal updates itself:
choose **Update to Focal x.y.z…** in its menu when the icon shows a dot.

## 1.10.0: Focus sessions, and an experimental onlooker guard

Released 21 December 2026.

Turn the blur on for a set time and let it end by itself, and try a guard that hides your screen while someone else is looking. On 1.5.0 or later, choose **Update to Focal 1.10.0…** in Focal's menu.

### New

- **Focus sessions.** Turn the blur on for 15, 25 or 50 minutes, or choose **Custom…** for up to 8 hours. When the time is up, the blur fades back to how you had it, a soft sound plays and **Focus session done** shows. Choose **Focus for** in Focal's menu, use your phone, run `focal focus 25` or open a `focal://focus/25` link. During a session the menu shows the minutes left, with **End Session** under it, and turning the blur off asks once whether to end the session. With saved looks, you can pick one to show during sessions; your own look comes back afterwards. The time counts while the computer sleeps. Nothing about a session is saved: no stats, history or streaks.
- **On the Mac,** the menu-bar icon sits in a thin ring that empties as the time goes, and can show the minutes beside it. The quick panel has a **Focus** tile, **Focus session done** shows in a small glass card under the icon, and the sound and minutes are in More settings › Focus Sessions.
- **On Windows,** **Focus for** is in the tray menu. The tray icon's tooltip shows the minutes left, and the icon can show them as a small tag. **Focus session done** shows as a notification, and the sound and minutes are in Settings › Saved looks.

### Experimental

- **Onlooker guard.** With your permission, Focal watches the built-in camera and hides everything while a second face is in view, as Hide Everything does, with **Someone else is looking** at the top of each screen. The screen shows again a few seconds after only you are left, or when you press Hide Everything's shortcut. Frames are looked at on your computer, in memory, and never stored, sent or logged. It's off by default and can't be turned on from a link or your phone. It's experimental: it can miss someone or hide the screen when nobody is there, and it may change or go away in a later version. Turn it on in the Experimental settings or with `focal guard on`.
- **On the Mac,** it's in More settings › Experimental, and macOS asks for camera access the first time you turn it on, never before. The closest face counts as yours, and an option watches only on battery power.
- **On Windows,** it's in Settings › Experimental. There's no prompt: Windows' camera privacy setting decides, and the tray menu says if the camera is refused. Windows can't tell which way a face is turned, so every face in view counts, someone walking past included.

### Improved

- Guest Lock's time limit now counts the time the computer is asleep, so a lock ends when it says, even if the computer slept in between.

### Fixed

- **On Windows,** Focal now notices when a laptop with Modern Standby goes to sleep and wakes, so the blur is set up again properly on waking, and a focus session that ended during sleep ends quietly.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.10.0) · [Every change since 1.9.0](https://github.com/ellaboevans/focal/compare/v1.9.0...v1.10.0)

## 1.9.0: Hide part of a window, and keep the blur out of recordings

Released 19 December 2026.

Keep a list of chats or an inbox blurred in any app, and keep Focal's blur out of your screenshots, recordings and screen shares. On 1.5.0 or later, choose **Update to Focal 1.9.0…** in Focal's menu.

### New

- **Hide part of a window.** Draw a box over part of an app's window, such as a list of chats, an inbox or an account name, and that part stays blurred whenever the app's windows are on screen, with the blur on or off. Choose **Hide Part of This Window…** in Focal's menu, drag a box over each part, then press **Done**. Boxes are kept per app and follow the window as it moves and resizes; a window in front still covers them, and clicks go through. Only the app and where each box is are saved, never what was under it. You can give it a shortcut, and the command line has `focal hide-part`, `focal hidden list` and `focal hidden clear`.
- **Keep the blur out of recordings and shares.** Turn off **Show in recordings and shares**, and screenshots, screen recordings and screen shares see your screen without Focal's blur, while you still see it. It's on by default, so nothing changes unless you turn it off. Presenter Mode, Hide Everything and Guest Lock always show the blur in captures, as they're there to keep the screen private. It's in Settings › Displays (More settings on the Mac), on your phone, and in the command line (`focal capture hide`).
- **On the Mac,** Hide Part of This Window is also in the quick panel, and More settings › Hidden Parts lists the boxes by app, with Remove, Remove all and Show outlines. Mission Control still shows hidden parts sharp.
- **On Windows,** Hide Part of This Window… is in the tray menu, and Settings › Apps › Hidden parts lists the boxes by app, with Remove, Remove all and Show outlines. Boxes are kept per program, so Microsoft Store apps share one set.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.9.0) · [Every change since 1.8.1](https://github.com/ellaboevans/focal/compare/v1.8.1...v1.9.0)

## 1.8.1: A steadier blur

Released 17 December 2026.

The blur now appears in place, with no shake. On 1.5.0 or later, choose **Update to Focal 1.8.1…** in Focal's menu.

### Fixed

- The blur no longer shakes before it settles when it turns on or moves to another window. The system's window animation was playing across the whole screen; Focal's windows now appear without it.
- **On Windows,** switching windows no longer makes the blur dip and come back lighter for a moment. The blur stays put, and the window you left blurs gradually.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.8.1) · [Every change since 1.8.0](https://github.com/ellaboevans/focal/compare/v1.8.0...v1.8.1)

## 1.8.0: Hide everything, saved looks and Presenter Mode

Released 16 December 2026.

Hide the whole screen with one key, switch between looks you've saved, and share your screen without showing what's behind your window. On 1.5.0 or later, choose **Update to Focal 1.8.0…** in Focal's menu.

### New

- **Hide Everything.** One shortcut blurs the whole screen at once, the window you're using included, for when someone walks up behind you: `⌃⌥⌘H` on the Mac, `Ctrl+Alt+Shift+H` on Windows. The same shortcut brings it back, with no password. It's also in Focal's menu, on the phone's Focus tab and in the command line (`focal curtain on`). Peeking, shaking and clicking the desktop don't open it, and it's never saved: Focal always starts with it down.
- **Saved looks.** Save the blur, tint, texture, gradient, which screens to blur and app-wide focus under a name, such as "Reading" or "Movie night", and switch between them in one click. Find them in the **Looks** menu, More settings › Saved Looks on the Mac, Settings › Saved looks on Windows, and your phone's Look tab. Each look can have its own shortcut, and `focal look "Movie night"` applies one.
- **Presenter Mode.** One switch makes your screen safe to share: a strong blur over everything but the window you're using, on every screen, without the list of apps. While it's on, nothing uncovers the screen. Peek, shake, clicking the desktop, dragging a file and ignored apps all leave the blur in place, and the blur can't be turned off until Presenter Mode is. Turning it off puts back exactly the settings you had, even after a restart. It's in Focal's menu, on your phone and in the command line (`focal present on`), and you can give it a shortcut.
- **On the Mac,** Hide Everything and Presenter Mode each have a tile in the panel, and the menu-bar icon shows a small screen while you present. Mission Control, which would show every window sharp, is covered while either is on. Presenter Mode can also run a shortcut from the Shortcuts app when it starts or ends, to turn on Do Not Disturb, say (More settings › Presenter Mode).
- **On Windows,** Hide Everything also covers the taskbar and full-screen windows, while the tray menu stays usable to bring everything back. While either is on, Task View can't show every window: Win+Tab is blocked, and Task View opened from the taskbar or a swipe closes again after a brief flash. Presenter Mode has a switch on the Saved looks page in Settings.

### Fixed

- When a Guest Lock ends, the blur now fades out as it was, instead of turning weaker first.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.8.0) · [Every change since 1.7.0](https://github.com/ellaboevans/focal/compare/v1.7.0...v1.8.0)

## 1.7.0: Choose your screens, and a Guest Lock that holds the page

Released 15 December 2026.

Blur only the screens you want, and lend a browser without lending the rest of it. On 1.5.0 or later, choose **Update to Focal 1.7.0…** in Focal's menu.

### New

- **Choose which screens Focal blurs.** With more than one screen, **Blur on** in Settings › Displays (More settings on the Mac) offers **All screens**, as before; **Screen in use**, only the screen with the window you're using, so the blur follows you; or **I choose**, with a switch for each screen. Focal remembers your screens when you unplug them. Your phone's Displays card has the same choices, and so does the command line: `focal screens all`, `active` or `chosen`, and `focal screen 2 off`.
- **Guest Lock keeps a browser on its page.** A locked browser's tabs and toolbar stay in view, but clicking a tab, **+**, the address bar or the menu asks for you. A link that opens a new window opens under the blur. **Strict** also blocks the shortcuts that leave the page: the address bar, other tabs, back and forward, history, downloads, bookmarks, saving, printing and developer tools. Find, zoom, reload, copy and paste and full screen still work.
- **On the Mac,** this holds Chrome, Edge, Brave, Safari, Firefox, Opera, Vivaldi and Arc. When Focal has Accessibility (Strict asks for it), it finds exactly where the page starts, sidebars and vertical tabs included; without it, it covers a band along the top, tall enough for a bookmarks bar. The browser's menus in the menu bar still work.
- **On Windows,** this holds Chrome, Edge and Brave. Their tab strip and toolbar are covered, but not a side panel beside the page. A new window of the browser is minimised and asks for Windows Hello. **Strict** also blocks `Alt` and `F10`, which open the browser's menu.

### Fixed

- **On the Mac,** during a Guest Lock, clicking the top of a locked window, such as a browser's tabs or the edge of a second locked window behind the first, asked for your password.
- **On Windows,** pinned windows looked usable during a Guest Lock, but clicking one asked for Windows Hello. They now work, as on the Mac.
- **On Windows,** when Guest Lock's time limit runs out, a notification now says so, as on the Mac.
- **On Windows,** quitting Focal could hang after several Guest Locks, keeping its shortcuts and getting in the way of updates.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.7.0) · [Every change since 1.6.0](https://github.com/ellaboevans/focal/compare/v1.6.0...v1.7.0)

## 1.6.0: Guest Lock, and Focal from your phone

Released 12 December 2026.

Lend your computer without lending everything on it, and change Focal from your phone over your own Wi-Fi. On 1.5.0, choose **Update to Focal 1.6.0…** in Focal's menu.

### New

- **Guest Lock.** Lend your computer for a film or a game without lending everything on it. Press `⌃⌥⌘L` on the Mac or `Ctrl`+`Alt`+`Shift`+`L` on Windows, or choose **Lock to This Window** in the menu, to lock it to the window in front and your pinned windows. Everything else stays under the blur and can't be clicked. A click elsewhere, or another app coming forward, asks for you, and Cancel goes back to the locked window. Only you can unlock, at the computer: Focal never sees your password, fingerprint or PIN. **Strict** also blocks the shortcuts that switch apps, and a **time limit** blurs the locked windows too when it runs out. If Focal is stopped during a lock, the computer goes to its lock screen. It's a privacy lock for guests you trust, not a security boundary.
- **On the Mac,** you unlock with Touch ID or your password. In More settings › Guest Lock you can choose several windows, and **Open a Guest Window** for Chrome, Edge or Brave, so a guest can't reach the sites you're signed in to. Strict asks for Accessibility the first time you choose it; it's the only thing in Focal that does.
- **On Windows,** you unlock with Windows Hello (PIN, fingerprint or face), and Focal won't lock until it's set up, or to a window that runs as administrator. The taskbar stays in view but can't be used. Strict needs no permission: it blocks `Alt`+`Tab`, the Windows key and `Ctrl`+`Shift`+`Esc`, while `Win`+`L` still locks the PC, and signing back in ends the lock. If Focal is ended, its helper, **Focal Guest Lock guard** in Task Manager, locks the PC, and ending the helper does the same. `Ctrl`+`Alt`+`Del` always works, and a four-finger swipe can show another desktop for about a second before the lock comes back.
- **Control Focal from your phone (beta).** Turn on **Control from your phone** (More settings › Phone on the Mac, Settings › Phone on Windows), choose **Pair a phone…**, scan the code and click **Allow** when both screens show the same four digits. Your phone can then change the blur, the look, your apps and settings. Phone and computer talk directly over your own Wi-Fi, encrypted; nothing goes through the internet, and it's off until you turn it on. If the page doesn't open (Chrome on Android can't find `.local` names), choose **Use Address**.
- **On the Mac,** your phone can also start Guest Lock: choose the windows, Basic or Strict and a time limit, then **Lock Now**. It can lock your Mac but never unlock it.
- **On Windows,** the first time, **Allow through firewall…** adds one rule, for private networks only, after Windows' administrator prompt.

### Fixed

- **On Windows,** the icon in the notification area could disappear for good when Windows was slow to show it, and the log filled up.
- **On Windows,** Focal now tells Windows which versions it supports, so the updater sees Windows 11 instead of Windows 8 and is offered every update meant for it.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.6.0) · [Every change since 1.5.0](https://github.com/ellaboevans/focal/compare/v1.5.0...v1.6.0)

## 1.5.0: Focal updates itself

Released 10 December 2026.

Focal now checks for new versions once a day and installs them with one click. This is the last update you install by hand.

### New

- **Focal updates itself.** Once a day it checks for a new version by fetching one small file from tryfocal.elabo.me, and it sends nothing about you. When there's a new version, the icon in the menu bar or the notification area gets a dot and its menu offers **Update to Focal x.y.z…**, which shows what's new and installs it with one click, then starts Focal again. Nothing installs on its own. **Check for Updates…** checks straight away. To turn the daily check off, use **Check for updates automatically** under General in Focal's settings (More settings on the Mac), or `focal auto-updates off`.

### Fixed

- **On the Mac,** with the blur covering everything, dragging a window in Mission Control turned the screen into a flat, dark sheet. Focal now pauses the blur while Mission Control is open, so its windows stay clear, and `focal status` says `mission-control`.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.5.0) · [Every change since 1.4.0](https://github.com/ellaboevans/focal/compare/v1.4.0...v1.5.0)

## 1.4.0: The apps behind the blur

Released 10 December 2026.

A strip on the blur lists the apps behind it, so you can switch to one without the blur getting in the way.

### New

- **The apps behind the blur, in a strip on it.** A slim glass strip lists each app with a window behind the blur, nearest first, with a count when it has several. Click one to switch to it: on the Mac the app comes forward with its windows, and on Windows its front window does. It's off by default. Turn it on in Settings › Displays › List the apps behind the blur (More settings on the Mac), or with `focal app-strip on`. It shows only where there's room beside the window you're using, so it stays hidden while that window fills the screen.

### Fixed

- A setting changed back to an earlier value, such as a switch turned off and on again in Settings, could be ignored until Focal restarted.
- **On Windows,** Focal starts again after a silent update. Every `focal` command gets its answer (about one in ten said "no answer from Focal" even though it ran), and `focal --version` works.
- The `focal` command passes on commands it doesn't know to Focal, so a command line older than the Focal running no longer refuses newer commands. `focal help` lists `app-strip`.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.4.0) · [Every change since 1.3.0](https://github.com/ellaboevans/focal/compare/v1.3.0...v1.4.0)

## 1.3.0: Focal for Windows (beta)

Released 7 December 2026.

Focal now runs on Windows 11 as a beta, with the same blur and almost everything the Mac version does.

### New

- **Focal for Windows 11** (version 22H2 or later), as a beta. It keeps the window you're using sharp on every display, with the blur strength, tint, monochrome, gradient, textures and a look for dark mode. It also has shake to toggle, Shift-shake to peek, Corner Peek, the sweep from the pointer, clicking the desktop to see it, and hiding the blur while you drag. App-wide focus, app groups, pinned windows and ignored apps work too.
- **On Windows,** Focal lives in the taskbar's notification area, and its settings open in a window. The shortcuts are `Ctrl` `Alt` `Shift` with F (blur on or off), E (ignore the app in front), P (pin a window) and comma (Settings). The `focal` command and `focal://` links work as on the Mac.
- **An installer for Windows,** Focal-Setup.exe. It installs for your account with no administrator rights and adds Focal to the Start menu. You can remove it from Installed apps, and your settings stay. It isn't code-signed yet, so Windows may warn you the first time: choose More info, then Run anyway. [The install guide](https://tryfocal.elabo.me/windows) shows each step.

### Improved

- On the Mac, the menu bar's status reads "Peeking behind the blur" while you peek, including a timed peek from `focal peek`.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.3.0) · [Every change since 1.2.0](https://github.com/ellaboevans/focal/compare/v1.2.0...v1.3.0)

## 1.2.0: Check for updates

Released 6 December 2026.

Focal can now tell you when a newer version is out, and it still never goes online.

### New

- **Check for Updates…** in the menu and in More settings › About. It opens this page in your browser with your version, and the page says whether a newer one is out, with a download button and the releases since yours marked. Focal itself still makes no network requests.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.2.0) · [Every change since 1.1.0](https://github.com/ellaboevans/focal/compare/v1.1.0...v1.2.0)

## 1.1.0: The first signed download

Released 6 December 2026.

Focal can now be downloaded and installed like any Mac app, and keeps more than one window sharp.

### New

- **A signed, notarized download.** One app for Apple silicon and Intel Macs, signed with an Apple Developer ID and notarized by Apple, so it opens without a warning. It comes in a disk image with an install window.
- **App groups.** Apps that share focus: while one is in front, the others' front windows stay sharp too. Set them up in More settings › App groups, or as `rules.groups` in settings.toml.
- **Pinned windows.** A pinned window stays sharp whatever app is in front, until you close it. Pin with `⌃⌥⌘P`, the menu, `focal pin` or More settings › Pinned windows.

### Improved

- Building from source offers to install Rust and the Xcode Command Line Tools when they're missing.

### Thanks

- [kodwo-essel](https://github.com/kodwo-essel), Focal's first contributor, for app groups and pinned windows.
- [Ransford Genesis](https://github.com/RansfordGenesis), for signing and notarizing the Mac download.

[Release on GitHub](https://github.com/ellaboevans/focal/releases/tag/v1.1.0) · [Every change since 1.0.0](https://github.com/ellaboevans/focal/compare/v1.0.0...v1.1.0)

## 1.0.0: Focal for Mac

Released 6 December 2026.

The first version: everything Focal set out to do on the Mac.

### Highlights

- **Your window, sharp.** Everything behind the window you're using is blurred, tinted or turned monochrome, with each display keeping its own front window sharp. Optional textures: film grain, frosted glass or mist.
- **Graduated blur.** Blur only part of the screen, deepest at one edge and fading out as far as you choose.
- **Smooth.** The blur fades in and out and crossfades between windows, or sweeps on and off from the pointer. With Reduce Motion it always fades.
- **The glass quick panel.** Click the iris in the menu bar for the everyday controls; More settings has every option.
- **A look for dark mode.** Dark mode can have its own blur, tint and texture.
- **Gestures.** Shake the pointer to turn the blur on or off, Shift-shake to peek behind it, or push into a screen corner (Corner Peek).
- **Stays out of the way.** App-wide focus, ignored apps, a click on the desktop to see it, and the blur hides while you drag a file.
- **Scriptable.** `focal://` links and a `focal` command that reports the state as JSON.
- **Accessible.** VoiceOver reads every control, and Focal follows Reduce Motion, Reduce Transparency and Increase Contrast.
- **Needs no permissions** and never takes focus.

1.0.0 had no download; it was built from source. Every feature in it is in 1.1.0.

[Source at 1.0.0](https://github.com/ellaboevans/focal/tree/v1.0.0)
