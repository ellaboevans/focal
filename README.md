<p align="center">
  <img src="assets/icon/variants/1-iris.png" width="128" alt="Focal icon: a painted iris, sharp in a blurred world">
</p>

# Focal

Blur everything but the window in use, on your Mac or Windows PC. ("Focal" is a working name.)

**[Download Focal for Mac](https://github.com/ellaboevans/focal/releases/latest/download/Focal.dmg)** (macOS 14 or later, Apple silicon and Intel). Open Focal.dmg and drag Focal into Applications. It's signed and notarized, so it opens without a warning. To build it yourself instead, see [Run it on your Mac](#run-it-on-your-mac).

**[Download Focal for Windows](https://github.com/ellaboevans/focal/releases/latest/download/Focal-Setup.exe)** (beta, Windows 11 version 22H2 or later). Run Focal-Setup.exe: it installs for your account, with no administrator rights. The beta isn't code-signed yet, so your browser and Windows SmartScreen may warn you first: in SmartScreen's blue box, choose **More info**, then **Run anyway**. [The install guide](https://tryfocal.elabo.me/windows) shows each step with pictures. See [Windows](#windows) for how it differs from the Mac version.

![Focal: the glass quick panel under the menu-bar iris, with System Settings sharp in front and everything behind it under a graduated blur with film grain, deepening towards the bottom](assets/screenshot.png)

## What it does

- **Keeps your window sharp:** everything behind the window you're using is blurred, tinted or turned monochrome. Each display keeps its own front window sharp.
- **Graduated blur:** blur only part of the screen, deepest at one edge and fading out as far as you choose. The blur radius itself changes across the screen, with no double image.
- **A look for dark mode (optional):** give dark mode its own blur, tint and texture; Focal switches with the system appearance. Changes you make apply to the look in use.
- **Textures:** film grain, frosted glass, or mist (fogged glass with condensation droplets).
- **Smooth:** the blur fades in and out, and crossfades when you switch windows. Or have it sweep on and off from the pointer, as a soft circle that grows across every display (More settings › Turning on and off, or `focal reveal cursor`). With Reduce Motion on, it always fades.
- **Corner Peek (optional):** push the pointer into a screen corner you choose to see behind the blur; it comes back when you move away. The panel warns if macOS already has a Hot Corner there.
- **Shake to toggle:** shake the pointer to turn the blur on or off. Hold Shift and shake to peek behind it for two seconds, or for as long as you hold Shift.
- **App-wide focus (optional):** keep every window of the app you're using sharp, not just its front one. Other apps' windows on top of them stay blurred.
- **Click the desktop to see it:** a click on bare desktop clears the blur until you pick a window again. (Finder is ignored by default, which already leaves the desktop clear; remove it in More settings to keep Finder's windows focused too.)
- **Guest Lock:** hand your computer to someone for a film or a game and lock it to the windows you choose. Everything else stays under Focal's blur and can't be clicked, until you unlock with Touch ID or your password (Windows Hello on Windows). A privacy lock for guests you trust, not a security boundary.
- **Hide Everything:** one shortcut blurs the whole screen, the window you're using included, for when someone walks up behind you. The same shortcut brings it back.
- **Hide part of a window:** draw a box over part of an app's window (a sidebar of chats, an inbox, an account name) and it stays blurred whenever that app's windows show, with the blur on or off.
- **Blur out of recordings (optional):** keep Focal's blur out of screenshots, screen recordings and screen shares, so viewers see the whole screen while you keep your focus. On by default, as before: captures show what you see.
- **Presenter Mode:** one switch makes your screen safe to share. A strong blur covers everything but the window you're using, and nothing uncovers it (no peeking, no turning the blur off) until you switch it off, which puts your settings back as they were.
- **Onlooker guard (experimental):** with your permission, Focal watches the built-in camera and hides everything while a second face is in view, showing the screen again a few seconds after they've gone. Off by default; it asks for camera access only when you turn it on.
- **Saved looks:** save the blur, tint, texture, gradient and which screens to blur under a name, and switch between looks in one click.
- **Focus sessions:** turn the blur on for 15, 25 or 50 minutes, or as long as you like. When the time is up it fades back to how you had it, with a soft chime and a "Focus session done" card. No stats, no history, no streaks.
- **Hides while you drag a file:** the blur fades out as soon as a drag with files starts (from Finder, Mail, Photos…), so you can see where to drop it, and comes back when you let go.
- **Stays out of the way:** it never takes focus and needs no permissions (Guest Lock's optional Strict mode asks for Accessibility, and the experimental onlooker guard for the camera, each only when you turn it on). Ignored apps (Finder by default) turn the blur off while they're in front.
- **Scriptable:** a `focal://` URL scheme and a `focal` command that reports the state as JSON, for Raycast, Shortcuts, Keyboard Maestro or the shell.
- **Accessible:** VoiceOver reads every control. Focal follows Reduce Motion, and switches to a tint when Reduce Transparency is on.

## The icon

Every concept is "something sharp in a blurred world", drawn by `assets/icon/make_icons.py` (procedural, no source images). The iris is the app icon. Its simplified form is the menu-bar glyph (on, off, paused) and the Settings logo. The other concepts are kept in `assets/icon/variants/` (see `sheet.png`).

## Run it on your Mac

You need macOS 14 or later and Rust 1.95 or later (`rustup`), plus the Xcode Command Line Tools (`xcode-select --install`). The build scripts check for both: if either is missing or Rust is too old, they offer to install or update it (`--yes` to agree without being asked, for example in CI).

    git clone https://github.com/ellaboevans/focal.git && cd focal
    ./scripts/install-app.sh      # build, sign and copy Focal.app to /Applications (restarts it if running)
    open /Applications/Focal.app

Or, without installing: `./scripts/build-app.sh && open build/Focal.app`. For a build in the terminal, run `cargo run --release` (`FOCAL_LOG=debug` for detail).

Focal never takes focus and needs no permissions to blur. It has no Dock icon; use the **iris in the menu bar**. Click it for the quick panel: glass tiles to turn the blur on or off, ignore the app in front, set the blur, tint and texture, and switch shake, monochrome and the gradient. The Pinned and Groups tiles show how many of each you have and open them in More settings. Changes apply as you make them; Escape or a click elsewhere closes it, and your app keeps focus throughout. Right-click (or Control-click) for the menu.

| Shortcut | Action |
|---|---|
| ⌃⌥⌘F | Turn the blur on or off |
| ⌃⌥⌘E | Ignore the app in front (or stop ignoring it) |
| ⌃⌥⌘, | Open Settings |
| ⌃⌥⌘P | Pin the window in front so it stays sharp (or unpin it) |
| ⌃⌥⌘H | Hide everything (or show it again) |

- **Settings:** More settings… in the panel (or ⌃⌥⌘,, or Settings… in the menu) shows every option in the same glass: look and tint colour, gradient, texture, displays, gestures, general, ignored apps (add any running app), app groups, shortcuts (click one and type the new keys; Delete clears, Escape cancels), and the settings file and log. Everything is saved to `~/Library/Application Support/Focal/settings.toml`, which you can still edit by hand (comments are kept); saved changes apply within a second.
- **Side by side:** to keep two windows sharp at once, put their apps in an **app group** (More settings › App groups): while one of them is in front, the others' front windows stay sharp too. Or **pin** one window (⌃⌥⌘P, or Pin This Window in the menu): it stays sharp whatever app you use, until you unpin it or quit Focal. More settings › Pinned windows lists them, each with Unpin, and **Pin a window…** picks any window on screen to pin.
- **Guest Lock:** press ⌃⌥⌘L (or **Lock to This Window** in the menu) to lock the Mac to the window in front and your pinned windows. To choose the windows, click **Guest Lock** in the panel: **Add a window…** for each window a guest may use, then **Lock Now**. Everything else stays under your blur, and the Dock is dimmed and locked. Clicking anywhere but the locked windows, or swiping to another desktop, asks for Touch ID or your password; Cancel goes straight back to the locked windows. Another app that comes forward (from the keyboard or the menu bar) is sent away at once and asks the same; unlock, and you land in that app. The menu bar and Control Center still work. Click Focal's icon in the menu bar, or press ⌃⌥⌘L again, to unlock; Focal never sees your password or fingerprint. You can also lock the Mac (⌃⌘Q) and sign back in. In the same card:
  - **Strict** also blocks the keyboard shortcuts that switch apps, open Mission Control or Spotlight, or open something new in the locked app, and the trackpad swipes for them. It needs Accessibility, which macOS asks for the first time; it's the only thing in Focal that asks for it. When you run Focal from a terminal, macOS asks for the terminal instead; the card says which. A focused password field turns it off.
  - **Time limit:** when it runs out, the chosen windows are blurred too, until you unlock.
  - **Browsers:** a locked browser window stays on its page. Its tabs, toolbar and any sidebar stay in view but can't be used: clicking them asks for Touch ID or your password. A link that opens a new window opens under the blur. Strict also blocks the browser's shortcuts for the address bar, other tabs, back and forward, history, downloads, bookmarks and developer tools. Find, zoom, reload and full screen still work. This covers Chrome, Edge, Brave, Safari, Firefox, Opera, Vivaldi and Arc. When Focal has Accessibility it finds exactly where the page starts; without it, a band along the top of the window stands in, which also covers the top of the page (Arc keeps its controls in a sidebar, so it needs Accessibility). The browser's menus in the menu bar still work, as every locked app's do. The window is still signed in to your sites, so for Chrome, Edge and Brave, **Open a Guest Window** opens one with none of your accounts, and it takes the browser's place in the card.

  While locked, the URL scheme, the command line and paired phones can only read the state, and changes to the settings file wait. If Focal stops during a lock, the Mac goes to its lock screen. Guest Lock can't stop someone holding the power button, starting from another disk or coming in over SSH; for that, use a separate user account. Why and how: [ADR-038](docs/adr/ADR-038-guest-lock.md).
- **Hide Everything:** press ⌃⌥⌘H (or **Hide Everything** in the menu or the panel) and every screen is blurred at once, the window you're using and pinned windows included. Press it again (or **Show Everything**) to bring the screen back; there's no password, as it isn't a lock. While it's up, peeking, shaking, clicking the desktop and dragging a file don't open it, and Mission Control is covered. It isn't saved: Focal always starts with it down. The menu bar, the Dock and always-on-top windows (picture in picture, notifications) stay above it, and a window you click comes forward for a moment before the blur covers it again. Your phone and `focal curtain on|off|toggle` work too. Why and how: [ADR-040](docs/adr/ADR-040-privacy-curtain.md).
- **Hide part of a window:** choose **Hide Part of This Window** (in the menu or the panel; More settings › Shortcuts can give it a shortcut). Everything but the window in front dims: drag a box over each part to hide, press Delete to remove the box under the pointer, and Escape or **Done** to finish. Each box is a small patch of your look's blur, tint and texture (never lighter than a blur of 60), placed directly above that window, so a window in front of it still covers it, and clicks pass through to what is under it. It follows the window as it moves and resizes, every display frame and at the box's own size, and goes when the window does (minimised, hidden, another Space). Boxes are kept per app and tied to the window's nearest edges, so they survive a resize and apply to every window of that app. They show whether the blur is on or off: this is a privacy setting, not part of the focus effect. More settings › Hidden Parts lists them by app, with **Remove**, **Remove all** and **Show outlines**; `focal hidden list` prints them and `focal hidden clear` removes them. Only the app's bundle ID and each box's place are saved (as `[[hidden]]` in `settings.toml`): no titles, text or pictures. Good to know: a patch is a window of Focal's, so sharing your whole screen shows it, but sharing or capturing that one window does not; Mission Control shows windows without their patches; while a window moves, its patch can be a frame behind at a box's edge (a few points at an ordinary dragging speed); a window that opens, is brought forward with the keyboard, or moves without the mouse (tiled, zoomed, or moved by the app itself) can show a hidden part for about a tenth of a second before its patch is over it; always-on-top windows of the app aren't covered; and a `focal://` link can't remove hidden parts (the command line and More settings can). Why and how: [ADR-042](docs/adr/ADR-042-hide-part-of-window.md).
- **Saved looks:** set the look up for reading, a film or a call, then choose **Save Current Look…** (in the menu's **Looks** submenu, or More settings › Saved Looks) and name it. A look holds the blur, tint, texture, monochrome, the gradient, the dark-mode look, which screens to blur, app-wide focus and the app strip; never your ignored apps, groups, pins or shortcuts. Pick a look from the **Looks** menu, the panel's Looks tile, your phone or `focal look "Movie night"`, and it applies like any other change. The look whose settings match is ticked; move a slider and the tick goes. In More settings, each look's arrow opens its shortcut, **Update**, **Rename** and **Delete**. Why and how: [ADR-041](docs/adr/ADR-041-saved-looks.md).
- **The blur in recordings and shares:** by default screenshots, recordings and screen shares show the blur, as you see it. To keep it out of them, turn off **Show in recordings and shares** (More settings › Displays), use your phone, or run `focal capture hide` (`focal capture show` brings it back). Viewers then see the screen as if Focal weren't running, while you still see the blur; a share already running follows the switch within about 40 ms. Presenter Mode, Hide Everything and Guest Lock always show the blur in captures, whatever this says: they're there to keep the screen private, and a share would otherwise show what they cover. Hidden parts stay in captures too, and so does the cover over Mission Control. Focal leaves the blur out by marking its windows as not to be captured (a window's *sharing type*), which the capturing app has to respect; Apple doesn't promise every way of capturing does, on every macOS. On macOS 27.2.1 every way tested left the blur out: ⌘⇧3, ⌘⇧5 screenshots and recordings, QuickTime Player's screen recording, `screencapture`, Chrome sharing a screen (the way Google Meet does), and ScreenCaptureKit, the system capture that OBS, Zoom and Teams use. Zoom, OBS and a live Teams or Meet call weren't tested; if one shows the blur anyway, it captures in a way that ignores the sharing type. The results are in [ADR-027](docs/adr/ADR-027-screen-sharing-visibility.md).
- **Presenter Mode:** before you share your screen, turn on **Presenter Mode** (in the menu, the panel, your phone or `focal present on`; it can have a shortcut). It applies the built-in look **Presenting**: a blur of at least 80, fully opaque, over the whole of every screen, with no gradient and no app strip, keeping your tint and texture. While it's on, nothing uncovers the screen: Peek, Corner Peek, shake, clicking the desktop, dragging a file and ignored apps leave the blur where it is, the blur can't be turned off, and Mission Control is covered. The menu-bar icon shows a small screen. Turning it off puts back exactly the settings you had, even after a restart. In More settings › Presenter Mode, you can pick a shortcut from the Shortcuts app to run as presenting starts and another as it ends. Focal can't tell when a call app starts sharing, so turn it on yourself. Why and how: [ADR-027](docs/adr/ADR-027-screen-sharing-visibility.md).
- **Focus sessions:** choose **Focus for** in the menu (15, 25 or 50 minutes, or **Custom…**, up to 8 hours), the panel's **Focus** tile, your phone, `focal focus 25` or `open focal://focus/25`. The blur comes on; when the time is up it fades back to how it was before (on or off, and your look), a soft glass chime plays and a small glass card under the menu-bar icon says **Focus session done** (click it to put it away; it goes by itself after a few seconds). It's Focal's own card rather than a macOS notification: Focal never takes focus, and macOS doesn't let apps like that post notifications, so there's no permission to give. During a session the menu's first line says **Focusing · 18 min left**, with **End Session** under it, and Focal's menu-bar icon sits in a thin ring that empties as the time goes; More settings › Focus Sessions can also show the minutes next to the icon, and turn the chime off. Turning the blur off during a session (the shortcut, a shake, the menu or the panel) asks once, in a small glass card under the icon, whether to end it: **Keep Focusing** or **End Session** (it goes by itself after 10 seconds, as Keep Focusing). With saved looks, **Look During Sessions** in the Focus menus picks one to show during sessions; it's only drawn, never saved, so your own look is what comes back, and moving a slider mid-session shows your change instead. The time counts while the Mac sleeps: a session that ended while it was asleep ends quietly when it wakes, with no chime or card. Starting again during a session starts the time again. Sessions aren't available while presenting, and a guest lock holds them. Nothing about a session is saved, only those settings (`[focus]` in `settings.toml`); quitting Focal ends one. Why and how: [ADR-043](docs/adr/ADR-043-focus-sessions.md).
- **Onlooker guard (experimental):** turn on **Onlooker guard** in More settings › Experimental (or run `focal guard on`), and Focal watches the Mac's built-in camera. When a second face is in view for two frames in a row (about two-thirds of a second), it hides everything, exactly as Hide Everything does, with a small note at the top of each screen: **Someone else is looking**. Three seconds after only you are left, the screen shows again. Press Hide Everything's shortcut (⌃⌥⌘H) to show it sooner; the guard then rests for a minute. While it's on, Focal's menu says what it's doing (**Onlooker Guard: Watching · the camera light is on**), and choosing that turns it off. More settings › Experimental can count every face, not only those turned towards the screen, watch only on battery power, and change the frames and the seconds. `focal guard off` turns it off; `focal status` reports its state (`onlooker_guard`), never how many faces it sees. A `focal://` link can't turn it on, and your phone can't touch it.

  **Permission and privacy.** This is the one Focal feature that uses the camera. macOS asks for camera access the first time you turn the guard on, never before. If you say no, the guard says so (**No camera access**) and you can allow it later in System Settings › Privacy & Security › Camera. Only the Mac's own camera is used, never an iPhone's Continuity Camera or a webcam. Frames are looked at on your Mac, in memory, about three a second at 640×480, and are never stored, sent or logged. Focal still makes no network requests apart from the update check (and the phone remote, if you turn it on). The camera light is on while the guard watches. The camera is off while the displays sleep, the Mac is locked or the lid is closed, while you've hidden everything yourself, and during a guest lock.

  **What it costs and can't do.** On an M3 MacBook Air, watching used about 6.5% of one core for the camera and face detection and 4% in the system's camera service, with an energy impact of about 11, while a test program doing only this used about 160 MB of memory (spike S13). So it's off by default, and **Only on battery power** is there if you want it only when you're out. It sees only what the camera sees: someone beside you or out of frame isn't noticed. It can't tell who is who: the closest face counts as yours. Someone who walks past and glances at the screen counts; someone walking past in profile doesn't (unless you turn off **Only faces looking at the screen**). A photo or poster on the wall behind you counts at first, until it has been perfectly still for eight seconds; then it's ignored until it moves. In a dark room it may find fewer faces (not yet tried in a real one). Why and how: [ADR-044](docs/adr/ADR-044-onlooker-guard.md).
- **Which screens:** with more than one screen, **Blur on** (More settings › Displays) chooses where the blur goes. **All screens** is the default and works as before. **Screen in use** blurs only the screen with the window you're using, and the blur follows you to another screen. **I choose** lists your screens, each with a switch: leave the screen you're presenting on blurred and the one with your notes clear, say. Focal remembers a screen by its maker, model and serial number, so a screen you unplug is blurred again when you plug it back in. Your phone and `focal screens`/`focal screen` can change it too, and `focal status` lists your screens. Focal can't tell which screen a call app is sharing, so choose it yourself. Why and how: [ADR-039](docs/adr/ADR-039-choose-which-screens.md).
- **Apps behind the blur:** a small glass strip on the blur shows each app with a window behind it. It is on by default; turn it off with **List the apps behind the blur** (More settings › Displays) or `focal app-strip off`. Click one to bring that app forward. It lists apps rather than window previews because previews need Screen Recording access, which Focal never asks for. The strip sits above or below the window in use and is left out when that window leaves no room.
- **Updates:** from version 1.5.0, Focal checks once a day for a new version, on the Mac and on Windows. When there is one, its menu-bar or tray icon gets a dot and the menu offers **Update to Focal x.y.z…**, which shows what's new and installs it with one click. Nothing installs on its own. The check fetches one small file from tryfocal.elabo.me and sends nothing about you; turn it off in Settings › General, or with `focal auto-updates off`. **Check for Updates…** checks straight away. In versions up to 1.4.0, **Check for Updates…** opens [the changelog](https://tryfocal.elabo.me/changelog) in your browser with your version, and the page says whether a newer one is out.
- **Log:** `~/Library/Logs/Focal/focal.log`.

### Automation

`install-app.sh` links the `focal` command into `~/.local/bin` if that folder is on your PATH; otherwise it prints the `ln` command to run. The command sends to the running Focal:

    focal status                  # the state, as JSON
    focal get effect.blur         # one value from it
    focal toggle                  # or on, off
    focal blur 40                 # blur strength, 0 to 100
    focal tint color red          # accent, a preset, or hex: ff8800
    focal texture frost 60        # none, grain, frost or mist, with a strength
    focal mode deep               # ambient (gradient) or deep (everywhere)
    focal peek 3                  # see behind the blur for 3 seconds
    focal app-wide on             # every window of the app in use stays sharp
    focal app-strip on            # list the apps behind the blur in a strip on it
    focal screens active          # blur only the screen in use (all, active or chosen)
    focal screen 2 off            # leave screen 2 (from the left) alone; switches to chosen
    focal pin                     # keep the window in front sharp (unpin, pin toggle, unpin all)
    focal lock                    # Guest Lock to the window in front and the pinned windows
    focal curtain on              # hide everything (off, toggle)
    focal capture hide            # keep the blur out of screenshots, recordings and shares (show, toggle)
    focal hide-part               # draw boxes over the window in front that stay blurred (again to finish)
    focal hidden list             # the hidden parts, as JSON (hidden clear, hidden clear <bundle-id>)
    focal present on              # Presenter Mode (off, toggle)
    focal focus 25                # a focus session: the blur for 25 minutes (or 1h30), then back
    focal focus stop              # end it now
    focal guard on                # experimental: hide everything while a second face is in view (off)
    focal looks                   # the saved looks, as JSON
    focal look "Movie night"      # apply a look (look save, update, rename, delete, shortcut)
    focal check-updates           # look for a new version now (auto-updates off: no daily check)
    focal help                    # everything else

The same commands work as URLs, with `/` between words: `open focal://blur/40`, `open focal://tint/color/red`. A URL starts Focal if it isn't running. The paths match Monocle's, so launcher commands made for it work after you change the scheme.

### From your phone (beta)

Turn on **Control from your phone** in More settings › Phone (or `focal phone on`), choose **Pair a phone…**, and scan the code with your phone's camera. Check that both screens show the same four digits, then click **Allow**. If the page doesn't open (some browsers, such as Chrome on Android, can't find `.local` names), choose **Use Address** for a code that opens the computer's IP address instead.

The page that opens is a small app with everything the panel has, in four tabs, with the power button and the app in front (Pin and Ignore) always at the bottom:

- **Focus:** the blur's strength and state, Peek, the quick switches (monochrome, gradient, shake), and ways into texture, tint, pinned windows, app groups and **Guest Lock**.
- **Guest Lock** (Mac): choose the windows a guest can use, open a Guest window of Chrome, Edge or Brave, pick Basic or Strict and a time limit, and **Lock Now**. Your phone can lock your Mac but never unlock it: only you, at the Mac, can. While a lock is on, the phone shows that and waits.
- **Look:** a live picture of the blur, tint colour, monochrome, opacity, fade, blur-free, the dark-mode look, the gradient and the texture, each with Reset.
- **Apps:** what stays sharp, ignored apps, app groups and pinned windows (pin any window on screen).
- **Settings:** gestures, general, shortcuts, updates (**Check for Updates** checks from your phone; installing happens on the Mac), and **Add Focal to your Home Screen**, which gives it its own icon and a full-screen view.

Pair once. After that, opening Focal anywhere else on the phone (Safari from the camera's preview, the Home Screen icon) pairs itself with nothing to scan, as long as Focal was open on that phone in the last 10 minutes. It stays paired until you unpair the phone. If a new place shows the pairing steps, open Focal where it's working, come back and tap **Try again**.

It's dark, follows your phone's text size, and works with VoiceOver. It's off until you turn it on. Phone and Mac talk directly over your network, encrypted; nothing goes through the internet, and the phone needs to be on the same Wi-Fi. While it's on, Focal listens on port 7419 and answers only phones you allowed. A phone can't quit Focal or turn the remote off. Remove a phone in the same card on the Mac, or with **Forget this Mac** on the phone. How it works and why: [ADR-037](docs/adr/ADR-037-phone-remote-on-the-local-network.md).

**On Windows**, it's in Settings › Phone. The first time, click **Allow through firewall…** and approve Windows' administrator prompt: it adds one rule that lets phones reach Focal on its port, on private networks only. If Windows calls your home Wi-Fi a public network, the page links to network settings so you can make it private.

## Windows

Focal for Windows 11 (version 22H2 or later) is a beta. It has the same blur strength, tint, monochrome, gradient, textures and dark-mode look as the Mac version. It also has the same gestures (shake, Shift-shake, Corner Peek, the sweep from the pointer, clicking the desktop) and hides the blur while you drag. App-wide focus, app groups, pinned windows, ignored apps, the `focal` command and `focal://` links all work too.

How it differs from the Mac version:

- **Where it lives:** Focal's icon is in the taskbar's notification area (you may need to drag it out of the overflow ^). Click it to turn the blur on or off, or right-click it for the menu.
- **Settings** open in a window (Settings… in the menu, or the shortcut below) instead of the glass panel. They're saved to `%APPDATA%\Focal\settings.toml`, which you can edit by hand like the Mac's. The log is `%LOCALAPPDATA%\Focal\focal.log`.
- **File Explorer** is ignored by default, like Finder on the Mac.
- **Hiding while dragging** works for any drag that shows an image, not only files.
- Windows' own taskbar, Start, Alt-Tab and always-on-top windows stay above the blur.
- **Blur on** is in Settings › Displays. A laptop's own screen is listed as **Built-in display**.
- **Hide Everything** (Ctrl+Alt+Shift+H, or the tray menu) also covers the taskbar and full-screen windows; the tray menu stays above it, so **Show Everything** is always there. Start, Alt+Tab, notifications and Windows Hello prompts stay above it.
- **Hide Part of This Window…** is in the tray menu and in Settings › Apps › Hidden parts, which lists the boxes by app with **Remove**, **Remove all** and **Show outlines**; Settings › Shortcuts can give it a shortcut. In the drawing layer, Delete or Backspace removes the box under the pointer, and Escape, Return or **Done** finishes. Boxes are kept per program file (`olk.exe`, `ms-teams.exe`), as ignored apps are, so Store apps, which all run inside `ApplicationFrameHost.exe`, share one set of boxes. A box keeps its place when its window moves to a screen with different scaling.
- **The blur in recordings and shares:** the switch is in Settings › Displays. Focal marks its windows as excluded from capture, which Windows applies to every way of capturing tested: Print Screen, Win+Shift+S, the Snipping Tool recorder, Xbox Game Bar, Teams and Meet in Chrome sharing the screen. Zoom and OBS weren't tested.
- **Saved looks** have a page of their own in Settings, after Look. **Save Current Look…** in the tray's **Looks** submenu opens it.
- **Task View** shows every window sharp, above anything Focal can draw, so while presenting or with everything hidden, Win+Tab is blocked, and Task View opened from the taskbar button or a touchpad swipe is closed again, after a brief flash. Alt+Tab still works.
- **Presenter Mode** is in the tray menu, and has a switch at the top of Settings › Saved looks. There's no Shortcuts app to run, and the toggle shortcut is refused without a sound while it's on.
- **Onlooker guard (experimental)** is in Settings › Experimental, or `focal guard on`. It uses the front camera through Windows' own camera and face detection. There's no prompt: Windows' camera privacy setting decides. If **Let desktop apps access your camera** is off (Settings › Privacy & security › Camera), the guard can't watch and the tray menu says so. Windows' face detector can't tell which way a face is turned, so on Windows every face in view counts, someone walking past in profile included. The camera is off while the screen sleeps, the lid is closed, or the PC is locked or asleep. If a call already has the camera, the guard shares it. On a Core Ultra 7 laptop it used about 9% of one core and about 1 W of battery (spike S14). Windows 11's own onlooker detection needs a presence sensor; the laptop it was built on has none, so it isn't used yet.
- **Focus sessions:** **Focus for** is in the tray menu; during a session its first line says **Focusing · 18 min left**, with **End Session** under it, and the tray icon's tooltip has the minutes too. **Custom…** opens a small window to type the length. Turning the blur off during a session asks in a small window by the tray that never takes the keyboard. The sound is Windows' own *Notify Calendar* chime, and the notification is a tray notification. Settings › Saved looks has a **Focus sessions** card: the look to use during sessions (with saved looks), the sound, and **Show the minutes on the tray icon**, which draws them as a small tag on the icon. The time counts while the PC sleeps or hibernates.
- **Apps behind the blur** (Settings › Displays, on by default) works as on the Mac. A click raises that app's front window behind the blur, not all of its windows.
- **Guest Lock** locks the PC to the window in front and your pinned windows: press Ctrl+Alt+Shift+L, or choose **Lock to This Window** in the tray menu. The blur sits under the locked window, so it stays whole and sharp; everything else, the taskbar included, can't be clicked. A click elsewhere, an app that comes forward (it's minimised), or a swipe to another desktop asks for Windows Hello, and Cancel goes back. To unlock, press Ctrl+Alt+Shift+L again and confirm with Windows Hello; Win+L and signing back in also ends it. Focal won't lock until Windows Hello (a PIN, fingerprint or face) is set up, or when the window in front runs as administrator. Settings › Guest Lock has:
  - **Strict**, which also blocks Alt+Tab, the Windows key and its shortcuts, Ctrl+Shift+Esc, Alt+F4 and the app's new-window and close shortcuts. It needs no permission on Windows. Ctrl+Alt+Del still works, as Windows requires.
  - **Time limit:** when it runs out, the locked window is blurred too, until you unlock.

  If Focal is ended during a lock, its small helper, **Focal Guest Lock guard** in Task Manager, locks the PC; ending the helper does the same. One gap the Mac doesn't have: a four-finger swipe shows another desktop, or Task View, for about a second before Focal brings the lock back. A locked Chrome, Edge or Brave window stays on its page: its tab strip and toolbar can't be used, a new window of it asks for Windows Hello, and Strict also blocks the browser's own shortcuts for the address bar, other tabs, its menu, back and forward, history, downloads and developer tools. Find, zoom, reload and full screen still work. Choosing several windows, a Guest window for browsers and locking from your phone are Mac-only for now.

| Shortcut | Action |
|---|---|
| Ctrl+Alt+Shift+F | Turn the blur on or off |
| Ctrl+Alt+Shift+E | Ignore the app in front (or stop ignoring it) |
| Ctrl+Alt+Shift+, | Open Settings |
| Ctrl+Alt+Shift+P | Pin the window in front so it stays sharp (or unpin it) |
| Ctrl+Alt+Shift+H | Hide everything (or show it again) |
| Ctrl+Alt+Shift+L | Guest Lock to the window in front (or unlock, with Windows Hello) |

The installer puts the `focal` command on your PATH, so the [automation](#automation) commands work in a new terminal. For links, run `start focal://blur/40` in a terminal, or type `focal://blur/40` in Win+R. To uninstall, use Settings › Apps › Installed apps. That removes Focal, the command and the links, and keeps your settings.

### Build it on Windows

You need Rust 1.95 or later with the `x86_64-pc-windows-msvc` toolchain ([rustup](https://rustup.rs)), and Visual Studio Build Tools with the C++ workload and the Windows SDK. Run these on Windows itself, not inside WSL:

    git clone https://github.com/ellaboevans/focal.git
    cd focal
    cargo run --release

The first build takes a while, mostly for the settings window's UI toolkit. To build the installer as well, see [docs/releasing.md](docs/releasing.md#windows).

## Project

- Contributions are welcome: see the [contributing guide](CONTRIBUTING.md) for
  setup, the fork and pull request flow, and project conventions.
- License: [MIT](LICENSE).
- Research, architecture and the plan: [docs/](docs/README.md)
- Decisions: [docs/adr/](docs/adr/README.md)
- Releases: [docs/releasing.md](docs/releasing.md) explains how `scripts/release.sh` builds the signed, notarized Focal.dmg, and how `scripts/release-windows.ps1` builds Focal-Setup.exe
- Phase 0 prototypes: [spikes/](spikes/README.md)
- Code: `crates/core` (platform-neutral: settings, engine, planner), `crates/macos` (the macOS adapter, including the glass panel), `crates/windows` (the Windows adapter, including the settings window), `src/` (the `focal` binary, which is also the command line on macOS; on Windows it's `focal-cli`)
