# ADR-027: The overlay is visible to screen sharing and recording by default; optional per-session hiding

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
The Monocle developer cites video calls (hiding a cluttered desktop) and tutorial recording (viewers focus on one window) as real uses, which requires the overlay to **appear** in captures [01]. Some users may prefer the opposite (focus for themselves only, while viewers see everything).

## Decision
- Default: overlays are **captured** like normal windows.
- Option "Hide focus effect from screen captures": macOS uses the window sharing type "none"; Windows uses the "exclude from capture" display affinity. Windows Tier B always excludes its overlays from its *own* capture, which is a separate, internal concern.
  - **Built on macOS** (2026-12-18) as `displays.show_in_captures` (on by default, which is how Focal always behaved): **Show in recordings and shares** in More settings › Displays, `focal capture show|hide|toggle`, `focal://capture/hide`, and the phone remote's Displays card. `focal status` reports the setting (`show_in_captures`) and whether the blur is in captures now (`captured`).
  - **What is marked.** With the setting off, every window of the focus effect gets `NSWindow.sharingType = .none`: the blur's overlays on every display and Space (the tint and texture are layers inside them), the app strip, and Guest Lock's click catchers and Dock veil. Each window marks itself as it is made and again when the answer changes (`crates/macos/src/capture.rs`), so one made later, for another Space or a new display, is never the odd one out.
  - **What is never marked.** Hidden parts (`[[hidden]]`) are a privacy setting and are always captured. So are the cover over Mission Control, Focal's panel and the drawing layer.
  - **Precedence, as a core rule** (`focal_core::capture::shown`, with tests): the blur is captured whatever the setting says while it is hiding something, that is in **Presenter Mode**, under the **privacy curtain** (ADR-040) and during a **guest lock** (ADR-038). Presenter Mode exists to make a shared screen safe. The other two were added for the same reason: "Hide Everything" that a recording still sees through, or a guest's screenshot showing what the lock covers, would be a leak. The setting itself is not touched, so nothing has to be put back afterwards.
  - **The click catchers.** They are only up during a lock, when the rule says "captured", so in practice they are never hidden. It would not matter to a capture either way: a catcher is black at 1% opacity, which darkens a pixel by at most 3 of 255 levels. The Dock veil (45% black) is visible, and follows the same rule.
  - **Not built: Windows.** The setting is not written to `settings.toml` there, the phone page does not show it, and `focal capture` answers that it is on the Mac only so far.
- Optional automation: a "presenter profile" (Deep mode + strong blur) selectable through the URL or CLI from meeting-app scripts (P2).
  - **Built as Presenter Mode** (`crates/core/src/presenter.rs`): one manual switch (`focal present on|off|toggle`, `focal://present/toggle`, the menu, the panel, a phone) that applies the built-in, read-only look "Presenting" (a blur of at least 80 over the whole of every screen, no gradient, no app strip, with the tint and texture in use) and lets nothing uncover the screen while it is on: Peek, Corner Peek, shake-peek, the desktop click and a file drag do nothing; the blur can't be turned off (a shake, the toggle hotkey, the menu, a command or a phone are refused); an ignored app in front doesn't pause it; and with no window in use (the desktop clicked, an app with no window in front) every screen is covered. Turning it off puts back exactly the settings from before, which are kept in the settings file (`[presenter.before]`) so a restart in between changes nothing. On macOS a shortcut from the Shortcuts app can run as it starts and ends.
  - **Mission Control (macOS)** draws every window, sharp, over the blur. While presenting (and under the privacy curtain, ADR-040) it doesn't pause the blur: the plan asks for a cover (`Plan::cover_mission_control`), and the Mac puts one opaque window per display above it, at the screen saver's level, saying why and that Esc closes it. Clicks and keys pass through to Mission Control. The window list is read every 0.05 s while either is on, so the cover lands soon after Mission Control opens; its first frame or two can still show. **Task View (Windows)** is drawn above even topmost windows, so it can't be covered: while presenting or under the curtain the keyboard filter drops Win+Tab, and Task View opened from the taskbar or a swipe is closed with Esc as it comes to the front, after a brief flash (#85). Alt+Tab is left alone, as the usual way to switch windows while sharing.
  - **Not built: turning it on automatically** when the screen is shared. What could detect that is in [screen-sharing-detection-research.md](../screen-sharing-detection-research.md), as input for a spike.

## Consequences
- Behaviour of macOS sharing-type "none" with newer ScreenCaptureKit-based apps varies by app and OS version. Document observed behaviour after testing.

## Tested: macOS 27.2.1 (26B131), Apple M3, two displays, 2026-12-18

Two tests, both scripted, both read from the captured pixels.

**1. Is `sharingType = .none` honoured at all?** A solid magenta test window at the ordinary window level, captured as part of the whole display, once as an ordinary window and once with `.none`:

| Capture path | Ordinary window | `.none` |
|---|---|---|
| `CGDisplayCreateImage` (the legacy call, gone from the SDK but still in the system) | in the capture | left out |
| ScreenCaptureKit `SCScreenshotManager` (a display, nothing excluded) | in the capture | left out |
| ScreenCaptureKit `SCStream` (a display, nothing excluded) | in the capture | left out |
| `screencapture -x` (the command-line screenshot tool) | in the capture | left out |
| `screencapture -v` (the command-line screen recorder) | in the capture | left out |

**2. Focal itself.** A release build with its real blur (blur 55, a magenta tint, the frost texture, the app strip) over the whole built-in display, captured through the same five paths. The figure is the share of the display's pixels with the tint's cast; 0.1% is what the desktop has without Focal.

| State | `captured` in `focal status` | Window server's sharing state of the overlay and the strip | All five paths |
|---|---|---|---|
| Blur on, setting on (the default) | true | read-only | 98.5% tinted: the blur is in the capture |
| After `focal capture hide` | false | none | 0.1%: the blur is left out |
| Setting still off, Presenter Mode on | true | read-only | 98.5%: in the capture |
| Presenter Mode off again | false | none | 0.1% (one path checked) |
| Setting off, Hide Everything on | true | read-only | 98.5% (one path checked) |
| After `focal capture show` | true | read-only | 98.5% (one path checked) |

The flag takes effect on windows that are already on screen, at once, in both directions. Focal's own reading of the window list is not affected: its windows are still listed, and it re-ordered its overlays no more often while they were hidden.

**So on this macOS, ScreenCaptureKit does honour `.none`** for a capture of a whole display, as do the legacy call and the system's own tools. The reports that newer capture APIs ignore it were not reproduced here.

**Not tested**, and not to be assumed from the above:

| What | Why not |
|---|---|
| ⌘⇧3 and the ⌘⇧5 toolbar, pressed by hand | The command-line tools above were run instead; keys were not pressed. |
| QuickTime Player's New Screen Recording | It could not be driven from the test session. |
| Google Meet in a Chromium browser | A Chrome (159) started by the test session would not start any screen share ("Could not start video source"), with or without Focal, so nothing was learnt. |
| Microsoft Teams | Needs a signed-in call. |
| Zoom, OBS | Not installed on the test Mac. |
| A guest lock's catchers and veil, live | Ending a lock needs Touch ID or the password. They are marked by the same code as the overlays. |
| A capture of one window or one app, rather than a display | Not tried. A capture of a single other app's window never included Focal's blur anyway. |
| Any other macOS version | Only 27.2.1. |

An app is free to capture some other way, or to ask ScreenCaptureKit for these windows by name, so each of these has to be looked at once before it is promised. The README says as much. To check one: `focal capture hide`, share or record the whole screen in that app with the blur on, and look at what it recorded; then `focal present on` and look again (the blur should be back).

## Revisit when
- OS changes make capture exclusion unreliable. Run both tests above again on each new macOS: the reports of ScreenCaptureKit ignoring `.none` suggest this can change between releases.
- One of the untested apps turns out to show the blur with the setting off: record it here, and say so in the README.
