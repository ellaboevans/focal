# Focal guide

> Every feature, keyboard shortcut, `focal` command and setting in Focal, on Mac and Windows. Focal is a free, open-source app that blurs everything on your screen except the window you're using.

## Install

- **Mac:** download [Focal.dmg](https://github.com/ellaboevans/focal/releases/latest/download/Focal.dmg) (macOS 14 or later, Apple silicon and Intel), open it and drag Focal into Applications. It's signed and notarized, so it opens without a warning.
- **Windows (beta):** download [Focal-Setup.exe](https://github.com/ellaboevans/focal/releases/latest/download/Focal-Setup.exe) (Windows 11, version 22H2 or later) and run it. It installs for your account, with no administrator rights. The installer isn't code-signed yet, so your browser and Windows SmartScreen may warn you first: in SmartScreen's blue box, choose **More info**, then **Run anyway**. The [Windows install guide](https://tryfocal.elabo.me/windows.md) shows each step.
- **Build it yourself:** see the [README](https://github.com/ellaboevans/focal#readme).

## Where it lives

- **Mac:** the iris in the menu bar; there's no Dock icon. Click it for the quick panel: glass tiles to turn the blur on or off, ignore the app in front, set the blur, tint and texture, and switch shake, monochrome and the gradient. Right-click (or Control-click) for the menu. **More settings…** opens every option. Focal never takes focus: your app keeps it throughout.
- **Windows:** Focal's icon in the taskbar's notification area, by the clock (you may need to click ^ to find it, then drag it onto the taskbar). Click it to turn the blur on or off; right-click for the menu. Settings open in a window.

## Keyboard shortcuts

| Action | Mac | Windows |
|---|---|---|
| Turn the blur on or off | ⌃⌥⌘F | Ctrl+Alt+Shift+F |
| Ignore the app in front (or stop ignoring it) | ⌃⌥⌘E | Ctrl+Alt+Shift+E |
| Open Settings | ⌃⌥⌘, | Ctrl+Alt+Shift+, |
| Pin the window in front so it stays sharp (or unpin it) | ⌃⌥⌘P | Ctrl+Alt+Shift+P |
| Guest Lock to the window in front (or unlock) | ⌃⌥⌘L | Ctrl+Alt+Shift+L |
| Hide everything (or show it again) | ⌃⌥⌘H | Ctrl+Alt+Shift+H |

You can change every shortcut in Settings › Shortcuts. Presenter Mode, Hide Part of This Window and each saved look can have a shortcut too; none is set by default.

## Features

- **Keeps your window sharp.** Everything behind the window you're using is blurred, tinted or turned monochrome. Each display keeps its own front window sharp.
- **Graduated blur.** Blur only part of the screen, deepest at one edge and fading out as far as you choose.
- **A look for dark mode (optional).** Give dark mode its own blur, tint and texture; Focal switches with the system appearance.
- **Textures.** Film grain, frosted glass, or mist (fogged glass with condensation droplets).
- **Smooth.** The blur fades in and out, and crossfades when you switch windows. It can also sweep on and off from the pointer. With Reduce Motion on, it always fades.
- **Corner Peek (optional).** Push the pointer into a screen corner you choose to see behind the blur; it comes back when you move away.
- **Shake to toggle.** Shake the pointer to turn the blur on or off. Hold Shift and shake to peek behind it for two seconds, or for as long as you hold Shift.
- **App-wide focus (optional).** Keep every window of the app you're using sharp, not just its front one.
- **Click the desktop to see it.** A click on bare desktop clears the blur until you pick a window again.
- **Hides while you drag a file.** The blur fades out when a drag starts, so you can see where to drop, and comes back when you let go. On Windows this works for any drag that shows an image.
- **Two windows, sharp.** Put apps in an **app group** so their front windows stay sharp together, or **pin** one window so it stays sharp whatever app you use, until you unpin it or quit Focal.
- **Hide Everything.** One shortcut blurs the whole screen at once, the window you're using and pinned windows included, for when someone walks up behind you. The same shortcut, or **Show Everything** in the menu, brings it back; there's no password, as it isn't a lock. Peeking, shaking and clicking the desktop don't open it, and Focal always starts with it down. On the Mac the menu bar and the Dock stay above it; on Windows it also covers the taskbar and full-screen windows, but not Start, Alt+Tab or notifications.
- **Presenter Mode.** One switch makes the screen safe to share. It applies the built-in look **Presenting** (a strong, fully opaque blur over the whole of every screen, no gradient, no list of apps) and keeps the window you're using sharp. While it's on, nothing uncovers the screen: Peek, shake, clicking the desktop, dragging a file and ignored apps leave the blur in place, and the blur can't be turned off. Turning Presenter Mode off puts back exactly the settings from before, even after a restart. It's in Focal's menu, the Mac's panel, Windows' Settings › Saved looks page, the phone and `focal present on`. Mission Control (Mac) is covered while it or Hide Everything is on; on Windows, Win+Tab is blocked then, and Task View opened another way closes again after a brief flash. On the Mac, a shortcut from the Shortcuts app can run as presenting starts and ends (More settings › Presenter Mode). Focal can't detect that a call app is sharing, so turn it on yourself.
- **Hide part of a window.** Draw boxes over parts of an app's window (a list of chats, an inbox, an account name) and they stay blurred whenever that app's windows are on screen, with the blur on or off. Choose **Hide Part of This Window…** in Focal's menu (the panel on the Mac), drag a box over each part, press Delete to remove the box under the pointer, and **Done** to finish. Each box is a small patch of your blur placed directly above the window, so it follows the window as it moves and resizes, a window in front still covers it, and clicks go through it. Boxes are kept per app (per program on Windows) and only the app and each box's place are saved. More settings › Hidden Parts (Mac) or Settings › Apps › Hidden parts (Windows) lists them, with Remove, Remove all and Show outlines. Good to know: sharing a single window doesn't include its patches (sharing the whole screen does), on the Mac Mission Control shows hidden parts sharp, and a window that opens or moves without the mouse can show a hidden part for about a tenth of a second.
- **Recordings and shares.** By default, screenshots, recordings and screen shares show the blur, as you see it. Turn off **Show in recordings and shares** (Settings › Displays; More settings on the Mac), use your phone, or run `focal capture hide`, and they see the screen as if Focal weren't running, while you still see the blur. Presenter Mode, Hide Everything and Guest Lock always show the blur in captures. Tested with the system's screenshot and recording tools, Chrome sharing a screen, and Teams on Windows; Zoom and OBS haven't been tried.
- **Saved looks.** Save the look under a name and switch between looks in one click. A look holds the blur, tint, texture, monochrome, gradient, the dark-mode look, which screens to blur, app-wide focus and the app strip; never ignored apps, groups, pins or shortcuts. Save and pick them from the **Looks** menu, More settings › Saved Looks (Mac) or Settings › Saved looks (Windows), the phone's Look tab, or `focal look`. Each can have a shortcut.
- **Focus sessions.** Turn the blur on for a set time and let it go by itself. Choose **Focus for** in Focal's menu (15, 25 or 50 minutes, or **Custom…** up to 8 hours), the Mac panel's **Focus** tile, the phone, `focal focus 25` or a `focal://focus/25` link. When the time is up, the blur fades back to how it was before (on or off, and your look), a soft sound plays and **Focus session done** shows: in a small glass card under the menu-bar icon on the Mac (no permission needed), as a notification on Windows. During a session the menu says **Focusing · 18 min left**, with **End Session** under it. On the Mac, the menu-bar icon sits in a thin ring that empties as the time goes, and can show the minutes beside it; on Windows the tray icon's tooltip has them, and the icon can show them as a small tag. Turning the blur off during a session (the shortcut, a shake, the menu) asks once, in a small card that never takes the keyboard, whether to end it. With saved looks you can pick one to show during sessions (**Look During Sessions** in the Mac's Focus menus, or Settings › Saved looks on Windows); it's only drawn, never saved, so your own look is what comes back. The sound and the minutes by the icon are in More settings › Focus Sessions on the Mac and Settings › Saved looks on Windows. The time counts while the computer sleeps, and a session that ended while it slept ends quietly on waking. No stats, history or streaks: nothing about a session is saved, only its three settings (the look, the sound, the minutes by the icon).
- **Onlooker guard (experimental).** With your permission, Focal watches the built-in camera and hides everything while a second face is in view, as Hide Everything does, with a note at the top of each screen: **Someone else is looking**. The screen shows again three seconds after only you are left, or when you press Hide Everything's shortcut (the guard then rests a minute). Turn it on in More settings › Experimental on the Mac or Settings › Experimental on Windows, where it's explained, or with `focal guard on`; a link or your phone can't turn it on. macOS asks for camera access the first time, never before; on Windows there's no prompt, and Windows' camera privacy setting decides (the tray menu says if it's refused). The camera light is on while it watches; frames are looked at on your computer, in memory, and never stored, sent or logged. It costs about a tenth of one core and some battery (an option watches only on battery power), sees only what the camera sees, and can't tell who is who: the closest face counts as yours. A photo on the wall counts until it has been still for eight seconds. On Windows, the face detector can't tell which way a face is turned, so every face in view counts, someone walking past included.
- **Ignored apps.** Apps that turn the blur off while they're in front. Finder (Mac) and File Explorer (Windows) are ignored by default.
- **Which screens.** With more than one screen, **Blur on** in Settings › Displays (More settings on the Mac) chooses where the blur goes: **All screens** (the default), **Screen in use** (only the screen with the window you're using; the blur follows you), or **I choose**, with a switch for each screen. Focal remembers your screens when you unplug them. Guest Lock always covers every screen.
- **Apps behind the blur.** A small glass strip on the blur lists each app with a window behind it; click one to bring it forward. It lists apps rather than window previews, because previews would need Screen Recording access. Turn it off in Settings › Displays or with `focal app-strip off`.
- **Accessible.** VoiceOver and Narrator read every control. Focal follows Reduce Motion, and on the Mac switches to a tint when Reduce Transparency is on.

## Guest Lock

Hand your computer to someone for a film or a game and lock it to the windows you choose. Everything else stays under the blur and can't be clicked until you unlock. It's a privacy lock for guests you trust, not a security boundary: it can't stop someone holding the power button, starting from another disk or coming in over the network. For that, use a separate user account.

**On the Mac:** press ⌃⌥⌘L (or **Lock to This Window** in the menu) to lock to the window in front and your pinned windows. To choose several windows, click **Guest Lock** in the panel, **Add a window…** for each one, then **Lock Now**. Clicking anywhere else, swiping to another desktop or another app coming forward asks for Touch ID or your password; Cancel goes straight back. Unlock with the menu-bar icon or ⌃⌥⌘L. Focal never sees your password or fingerprint. If Focal stops during a lock, the Mac goes to its lock screen.

- **Strict** also blocks the shortcuts and trackpad swipes that switch apps or open Mission Control or Spotlight. It needs Accessibility permission, which macOS asks for the first time; it's the only feature in Focal that needs a permission.
- **Time limit:** when it runs out, the chosen windows are blurred too, until you unlock.
- **Browsers:** a locked browser window stays on its page. Its tabs, toolbar and any sidebar stay in view, but clicking them asks for Touch ID or your password; a link that opens a new window opens under the blur. This works for Chrome, Edge, Brave, Safari, Firefox, Opera, Vivaldi and Arc. With Accessibility on (Strict asks for it), Focal finds exactly where the page starts; without it, it covers a band along the top, tall enough for a bookmarks bar. Strict also blocks the shortcuts that leave the page (address bar, other tabs, back and forward, history, downloads, bookmarks, save, print, developer tools); find, zoom, reload, copy and paste and full screen still work. The browser's menus in the menu bar still work.
- **Guest windows:** for Chrome, Edge and Brave, **Open a Guest Window** opens one with none of your accounts, so a guest can't reach the sites you're signed in to.

**On Windows:** press Ctrl+Alt+Shift+L, or choose **Lock to This Window** in the tray menu. Unlock with Ctrl+Alt+Shift+L and Windows Hello (PIN, fingerprint or face); Focal won't lock until Windows Hello is set up, or to a window that runs as administrator. Win+L and signing back in also ends the lock. **Strict** blocks Alt+Tab, the Windows key and its shortcuts, Ctrl+Shift+Esc and Alt+F4, with no permission needed; Ctrl+Alt+Del always works. If Focal is ended during a lock, its helper, **Focal Guest Lock guard** in Task Manager, locks the PC. A locked Chrome, Edge or Brave window stays on its page, as on the Mac: clicking its tabs or toolbar asks for Windows Hello, a new window of it counts as outside the lock, and Strict also blocks the shortcuts that leave the page. A four-finger swipe can show another desktop for about a second before the lock comes back. Choosing several windows, Guest windows for browsers and locking from a phone are Mac-only for now.

## Control from your phone (beta)

Turn on **Control from your phone** (More settings › Phone on the Mac, Settings › Phone on Windows, or `focal phone on`), choose **Pair a phone…**, and scan the code with your phone's camera. Check that both screens show the same four digits, then click **Allow**. There's no app to install: the phone opens a web page served by Focal.

- The page has everything the panel has: the blur and Peek, the look (tint, texture, monochrome, gradient), your apps (what stays sharp, ignored apps, app groups, pinned windows) and settings. On the Mac it can also start Guest Lock, but never unlock it.
- Phone and computer talk directly over your own Wi-Fi, encrypted; nothing goes through the internet, and the phone must be on the same network. Focal listens on port 7419 and answers only phones you allowed. It's off until you turn it on.
- If the page doesn't open (Chrome on Android can't find `.local` names), choose **Use Address** for a code that opens the computer's IP address instead.
- On Windows, the first time, click **Allow through firewall…** and approve Windows' administrator prompt; it adds one rule for private networks only.

## Updates

From version 1.5.0, Focal checks once a day for a new version. When there is one, its menu-bar or tray icon gets a dot and the menu offers **Update to Focal x.y.z…**, which shows what's new and installs it with one click. Nothing installs on its own. **Check for Updates…** checks straight away. The check fetches one small file from tryfocal.elabo.me and sends nothing about you; turn it off in Settings › General, or with `focal auto-updates off`. Before 1.5.0, update by downloading and installing the newest version.

## The focal command and focal:// links

On Windows, the installer puts the `focal` command on your PATH, so it works in a new terminal. On the Mac, the command is Focal's own program: link it onto your PATH once with `ln -s /Applications/Focal.app/Contents/MacOS/focal /usr/local/bin/focal` (building from source with `scripts/install-app.sh` does this for you when `~/.local/bin` is on your PATH). It talks to the running Focal:

```
focal status                  # the state, as JSON
focal get effect.blur         # one value from it
focal toggle                  # or on, off
focal blur 40                 # blur strength, 0 to 100
focal tint color red          # accent, a preset, or hex: ff8800
focal texture frost 60        # none, grain, frost or mist, with a strength
focal mode deep               # ambient (gradient) or deep (everywhere)
focal peek 3                  # see behind the blur for 3 seconds
focal app-wide on             # every window of the app in use stays sharp
focal app-strip on            # list the apps behind the blur
focal screens active          # blur all screens, the screen in use, or the chosen ones
focal screen 2 off            # choose a screen by number, name or key (on, off, toggle)
focal pin                     # keep the window in front sharp (unpin, pin toggle, unpin all)
focal lock                    # Guest Lock to the window in front and the pinned windows
focal curtain on              # hide everything (off, toggle)
focal present on              # Presenter Mode (off, toggle)
focal focus 25                # a focus session: the blur for 25 minutes (or 1h30), then back
focal focus stop              # end the session now
focal guard on                # experimental, Mac: hide everything while a second face is in view (off)
focal hide-part               # draw boxes over the window in front that stay blurred (again to finish)
focal hidden list             # the hidden parts, as JSON (hidden clear removes them)
focal capture hide            # keep the blur out of screenshots, recordings and shares (show, toggle)
focal looks                   # the saved looks, as JSON
focal look "Movie night"      # apply a look
focal look save "Reading"     # save the current look (update, rename, delete, shortcut)
focal phone on                # turn on control from your phone
focal check-updates           # look for a new version now
focal auto-updates off        # stop the daily update check
focal help                    # everything else
```

The same commands work as links, with `/` between words: `open focal://blur/40` on a Mac; `start focal://blur/40` in a Windows terminal, or `focal://blur/40` in Win+R. A link starts Focal if it isn't running. They work from Raycast, Shortcuts, Keyboard Maestro, AutoHotkey, PowerShell or any shell.

## Settings and files

| | Mac | Windows |
|---|---|---|
| Settings file | `~/Library/Application Support/Focal/settings.toml` | `%APPDATA%\Focal\settings.toml` |
| Log | `~/Library/Logs/Focal/focal.log` | `%LOCALAPPDATA%\Focal\focal.log` |

You can edit the settings file by hand; comments are kept, and saved changes apply within a second.

## Privacy

- Focal never records your screen. It finds the window in front from public window information.
- It needs no permissions to blur. On the Mac, Guest Lock's optional Strict mode asks for Accessibility. The experimental onlooker guard uses the camera (macOS asks when you turn it on; on Windows, the camera privacy setting decides).
- The onlooker guard looks at camera frames on your computer, in memory, and never stores, sends or logs them, or how many faces it saw. The camera light is on while it watches.
- Its only network call is the daily update check, which sends nothing about you. Phone control, when you turn it on, stays on your own network.
- Hidden parts save only each app's ID and where its boxes are: no titles, text or pictures.
- There's no account and no analytics.

## Uninstall

- **Mac:** quit Focal from its menu, then move Focal from Applications to the Trash. To remove your settings too, delete `~/Library/Application Support/Focal`.
- **Windows:** Settings › Apps › Installed apps, find Focal, and choose Uninstall. That removes Focal, the command and the links, and keeps your settings file in case you come back.

## Help

- [Report a bug or ask for a feature](https://github.com/ellaboevans/focal/issues)
- [Contributing guide](https://github.com/ellaboevans/focal/blob/main/CONTRIBUTING.md)
- [Changelog](https://tryfocal.elabo.me/changelog.md)
