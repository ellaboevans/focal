# ADR-027: The overlay is visible to screen sharing and recording by default; optional per-session hiding

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
The Monocle developer cites video calls (hiding a cluttered desktop) and tutorial recording (viewers focus on one window) as real uses, which requires the overlay to **appear** in captures [01]. Some users may prefer the opposite (focus for themselves only, while viewers see everything).

## Decision
- Default: overlays are **captured** like normal windows.
- Option "Hide focus effect from screen captures": macOS uses the window sharing type "none"; Windows uses the "exclude from capture" display affinity. Windows Tier B always excludes its overlays from its *own* capture, which is a separate, internal concern.
- Optional automation: a "presenter profile" (Deep mode + strong blur) selectable through the URL or CLI from meeting-app scripts (P2).
  - **Built as Presenter Mode** (`crates/core/src/presenter.rs`): one manual switch (`focal present on|off|toggle`, `focal://present/toggle`, the menu, the panel, a phone) that applies the built-in, read-only look "Presenting" (a blur of at least 80 over the whole of every screen, no gradient, no app strip, with the tint and texture in use) and lets nothing uncover the screen while it is on: Peek, Corner Peek, shake-peek, the desktop click and a file drag do nothing; the blur can't be turned off (a shake, the toggle hotkey, the menu, a command or a phone are refused); an ignored app in front doesn't pause it; and with no window in use (the desktop clicked, an app with no window in front) every screen is covered. Turning it off puts back exactly the settings from before, which are kept in the settings file (`[presenter.before]`) so a restart in between changes nothing. On macOS a shortcut from the Shortcuts app can run as it starts and ends.
  - **Mission Control (macOS)** draws every window, sharp, over the blur. While presenting (and under the privacy curtain, ADR-040) it doesn't pause the blur: the plan asks for a cover (`Plan::cover_mission_control`), and the Mac puts one opaque window per display above it, at the screen saver's level, saying why and that Esc closes it. Clicks and keys pass through to Mission Control. The window list is read every 0.05 s while either is on, so the cover lands soon after Mission Control opens; its first frame or two can still show. **Task View (Windows)** is drawn above even topmost windows, so it can't be covered: while presenting or under the curtain the keyboard filter drops Win+Tab, and Task View opened from the taskbar or a swipe is closed with Esc as it comes to the front, after a brief flash (#85). Alt+Tab is left alone, as the usual way to switch windows while sharing.
  - **Not built: turning it on automatically** when the screen is shared. What could detect that is in [screen-sharing-detection-research.md](../screen-sharing-detection-research.md), as input for a spike.

## Consequences
- Behaviour of macOS sharing-type "none" with newer ScreenCaptureKit-based apps varies by app and OS version. Document observed behaviour after testing.

## Revisit when
- OS changes make capture exclusion unreliable.

## Update: the option is built and tested (2026-12-18)
The option is built, the other way up from how it is named above: **Show in recordings and shares** (`[displays] show_in_captures`, on by default, as before). Off, Focal's blur is left out of screenshots, recordings and screen shares while the screen still shows it. It is in More settings › Displays (Settings › Displays on Windows), on a phone, and `focal capture show|hide|toggle` (`focal://capture/hide`). `focal status` reports it under `captures`: the setting, whether captures show the blur now, and what keeps it in them. Built on macOS and Windows; Linux has no way to leave a window out, so the key is read as on there.

**Precedence** (`plan::capture`, tested in `plan`, `engine` and `status`). The setting decides, except while the blur keeps the screen private, when captures always show it:
- **Presenter Mode**: it is for sharing the screen, and leaving its blur out of the share would show the viewers what it hides.
- **The privacy curtain**: it is for when someone can see the screen, and someone can see a shared screen.
- **A guest lock**: a guest in a call in a locked browser can share the screen, and the call shows its own preview of the share.

The panel, a phone and the command line say when one of these overrules the setting ("Presenter Mode keeps it in them").

**Windows.** Each window that draws the blur takes the state as it is made, and the windows already made take it when it changes. That happens a handful of times a session, never per frame. The blur's windows are the overlays (the tint and texture are layers in them), the app strip, and Guest Lock's click catchers and Dock veils, which only exist during a lock, when captures show the blur anyway. Measured: a catcher darkens what is under it by 2 levels out of 255, so hiding it would gain nothing. Always captured, whatever the setting: the Mission Control cover, which only shows while presenting or under the curtain to keep a share private, and hidden-part patches (measured: a patch stays in a capture while the blur around it is left out). The panel, menus and the drawing layer are Focal's own controls, captured as any app's are.

**Tested on macOS 27.2.1** (Apple M3, built-in Retina display and an external 1080p display), with a debug build of this change. Method:
- **Probes:** two floating probe windows, a normal one and one with sharing type "none". They show that the capture worked and whether the path honours the sharing type.
- **The blur:** a fine black-and-white checker kept directly under Focal's blur. A capture shows it sharp when the blur is left out and grey when the blur is in it, a luminance spread of about 127 against 2–8.
- **Guards:** every capture was taken only once the probes, the checker and the blur were all on screen, and checked again after. Captures where the screen changed during the test were discarded and redone.

| Way of capturing | Setting off | Setting on | Off, Presenter Mode on | Off, curtain up |
|---|---|---|---|---|
| ScreenCaptureKit screenshot (`SCScreenshotManager`) | left out | shown | shown | shown |
| ScreenCaptureKit stream (`SCStream`, the display: what OBS, browsers, Zoom and Teams use) | left out | shown | shown | shown |
| `screencapture` | left out | shown | shown | shown |
| ⌘⇧3 (pressed for real) | left out | shown | | |
| ⌘⇧5, Capture Entire Screen | left out | shown | | |
| ⌘⇧5, Record Entire Screen (a frame of the recording) | left out | shown | | |
| QuickTime Player › New Screen Recording (it opens the ⌘⇧5 tool) | left out | shown | | |
| Chrome 159, `getDisplayMedia` sharing a screen (how Google Meet shares), live | left out | shown | shown | |
| `CGDisplayCreateImage`, `CGWindowListCreateImage` (older apps; unavailable to apps built with the current SDK) | left out | shown | shown | shown |

- **Every way honoured the sharing type:** none of them captured the probe window marked "none". Reports that newer capture APIs ignore it don't hold on this version for any way tested.
- **A share already running follows a switch:** measured on a live ScreenCaptureKit stream, frames read straight from its buffers, the blur left or came back 23–42 ms after Focal applied the change. The frames were about 0.1 s apart, and turning on Presenter Mode was as fast. Re-ordering the windows as well made it slower (about 280 ms), so Focal only sets the sharing type.
- **Not tested:**
  - a live Google Meet call, which needs an account and a call; Chrome's `getDisplayMedia` was tested instead;
  - Microsoft Teams 26246.1709 in a meeting; its main binary links ScreenCaptureKit;
  - Zoom and OBS, which weren't installed;
  - sharing a single window, which leaves out every other window's content anyway.

## Update: Windows (2026-12-18)
**How it works on Windows.** The windows of the blur get the display affinity "exclude from capture" (`SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`) when the setting is off and nothing overrules it, and `WDA_NONE` otherwise (`crates/windows/src/capture.rs`). The blur's windows are the overlays (the tint and texture are layers in them), the app strip, and Guest Lock's taskbar and toolbar catchers, which only exist during a lock, when captures show the blur anyway. Each takes the state when it is made, so overlays made again (a display added, the effect rebuilt) follow it. The windows already made take it when it changes, never per frame. Hidden-part patches are always captured. Settings, the tray menu and the drawing layer are Focal's own controls, captured as any app's are. Settings › Displays has the switch, under **Recordings and shares**. Its caption names Presenter Mode when that keeps the blur in; it can't know about Hide Everything or a lock, so it names all three.

**Tested on Windows 11** (a laptop with one built-in display, 1707×1067 at its scale), with a release build of this change:
- **Scripted:** a full-screen GDI capture (`Graphics.CopyFromScreen`) with a small window in front and the blur around it, measuring the mean difference between neighbouring pixels outside the window. Sharp means the blur was left out; smooth means it was in.

| Way of capturing | Setting off | Setting on | Off, Presenter Mode on | Off, Hide Everything up |
|---|---|---|---|---|
| GDI screen capture (`CopyFromScreen`, scripted) | left out (7.99), app strip too | shown (0.11) | shown (0.11) | shown (0.44) |
| Print Screen | left out | | | |
| Win+Shift+S (Snipping Tool screenshot) | left out | | | |
| Snipping Tool's screen recorder | left out | | | |
| Xbox Game Bar | left out | | | |
| Microsoft Teams, sharing the screen | left out | | | |
| Google Meet in Chrome, sharing the entire screen | left out | | | |

- **Tested by hand with the setting off only:** Print Screen through Meet. The blur didn't show in any of them. With the setting on, and with Presenter Mode or Hide Everything overruling it, only the scripted capture was checked.
- **Not tested:** Zoom and OBS (window or display capture), which weren't installed; a Guest Lock while capturing; a display with a different scale.

## Revisit when (added)
- A new major macOS: run the same tests again. If a way of capturing starts to show windows marked "none", say so in the README.
- A new Windows 11 feature update: run the same tests again. If a way of capturing starts to show windows excluded from capture, say so in the README.
