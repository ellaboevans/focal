# ADR-035: An opt-in strip of the apps behind the blur, not window thumbnails

- **Status**: Accepted (tested by the owner on macOS)
- **Date**: 2026-12-09

## Context
A user asked for thumbnails of the windows behind the blur, listed at the top of it, so they can see what is there and switch to one. On macOS two facts decide what Focal can offer:
- **A window's picture needs Screen Recording.** `CGWindowListCreateImage` is obsolete from macOS 15, and ScreenCaptureKit needs the permission. Without the system picker it also brings the "bypass the system private window picker" alert back about once a month. Window titles need the same permission [06].
- **Raising one window of another app needs Accessibility.** Without it Focal can bring an app forward, but not choose which of its windows comes up.

ADR-009 makes "no Screen Recording, no Accessibility" the core promise, and ADR-004 already rejected screen capture for the product. What Focal does have without any permission is every window's owner, frame and stacking order (ADR-005), and each running app's name and icon.

## Options considered
1. **Real thumbnails, each raising its window.** What was asked for. Needs both permissions and a monthly alert, and makes Focal a window switcher.
2. **A strip of apps: icon, name, and a count when an app has several windows behind the blur.** A click brings the app forward. No permission. It cannot tell an app's windows apart or pick one.
3. **Thumbnails as a second opt-in that asks for the permissions**, on top of option 2. Allowed by ADR-009 (opt-in, explained), but it is a second code path to keep working across macOS releases.
4. **Nothing**: the Dock and the app switcher already do this.

## Decision
Option 2, off by default: `general.app_strip`, the switch "List the apps behind the blur" in More settings › Displays, and `focal app-strip on|off|toggle`.
- **What it lists** (`focal_core::strip::behind`): the apps with a window under a visible overlay and not in one of its holes, front to back, on every display. The app in front is left out, since it is in front already. Background helpers (apps without a Dock icon) are left out.
- **Where it goes** (`focal_core::strip::place`): one strip, on the display in use, or on another blurred display if the app in use is full screen. Centred along the top, or along the bottom if a sharp window is in the way. If both are taken, there is no strip.
- **How it is stacked**: its window is at the normal level directly below the window the overlay is below, so it is on the blur and never covers the window in use. It counts as one of our windows when overlay placement is checked (ADR-003).
- **Focus** (ADR-033): a non-activating panel that cannot become key. A click asks the app to activate with all its windows, as the Dock does. If macOS turns that down (cooperative activation), Focal opens the app instead, which always brings it forward.

## Consequences
- The zero-permission promise holds, and the feature works for every user who turns it on.
- Two windows of one app look the same in the strip (one chip, a count of 2), and a click brings the app's windows forward together.
- A window that fills the space between the menu bar and the Dock leaves no room, so there is no strip then. Little of the blur shows in that case either.
- The strip appears and goes at once; it does not fade with the blur.
- Windows and Linux have no strip. The setting is only written to the macOS settings file.

## Revisit when
- Users ask for real previews often enough to justify option 3.
- Apple offers window previews or per-window activation without a permission.
- The strip is wanted on Windows, where DWM thumbnails need no permission (ADR-006 option 3).

## Amendment: motion (2026-12-09)
The first build changed the strip in one jump. Switching apps changes the list two or three times in quick succession, so it looked shaky. Now every change moves (`Motion` in `crates/macos/src/panel/strip.rs`):
- **Showing and hiding.** The glass grows from a dot into a circle, then stretches to its width with a slight spring. The chips fade in from the middle out as the glass reaches them. Hiding reverses this, faster. The glass changes size rather than fading, because glass loses its blur below full opacity.
- **Switching.** Chips are kept by app: they glide to their new places, new ones rise in, and leaving ones float off. A clicked chip lights up at once. A new change starts from wherever the last one had got to.
- **Moving.** Between top and bottom, or to another display, the strip shrinks away and grows at the new place.
- **Steadiness.** When there is briefly nothing to list mid-switch, the strip waits 0.3 s before it goes. It stays at the bottom while it can, rather than jumping back to the top. One extra look at the window list 0.12 s after a click lets the strip settle sooner.
- **Cost.** It uses the panel's display-rate timer, which only runs during a change (about 0.25–0.6 s). Each step sets the frame and opacity of a few layer-backed views; nothing is laid out or redrawn.
- **Reduce Motion.** Every change goes straight to its end.

This replaces the consequence "The strip appears and goes at once".

## Amendment: Windows (2026-12-09)
The strip is on Windows too, with the same design: apps, not thumbnails, off by default, `general.app_strip`, the same switch (Settings › Displays) and command. Windows could show real previews without a permission (DWM thumbnails), but one design on both platforms came first; previews stay a possible later step, as "Revisit when" says.
- **Shared.** What is listed, where the strip goes and how it moves are in the core (`focal_core::strip`, `focal_core::strip::motion`), unit tested there. The Windows adapter only draws (`crates/windows/src/strip.rs`). The macOS strip keeps its own copy of the motion, written against AppKit views; moving it onto the shared timeline is left for later.
- **A click brings one window forward**, the app's nearest to the front, as a taskbar button does. Windows allows this without a permission; macOS can only bring the whole app.
- **Two windows.** One draws: the overlay's kind (click-through, compositor-drawn), as wide as the row the strip sits in, so nothing about it changes while the glass moves inside it. An invisible one over the glass takes the clicks. Both sit directly below the window in use, above the overlay, and neither activates (the Windows form of ADR-033).
- **Drawing.** The glass is the host backdrop (the system's blur) under a tint. Each chip is drawn once with Direct2D and DirectWrite into a Composition surface; moving and fading it is the compositor's work. Names come from the program's version resource ("Google Chrome"), icons from the program file.
- **Not yet verified.** This was written and type-checked on a Mac (`cargo clippy --target x86_64-pc-windows-msvc`). It had not run on Windows when this was written: the first run is the owner's test.

Known limits on Windows:
- Store apps that share a host process (`ApplicationFrameHost.exe`: Settings, Calculator) show as one entry with the host's icon.
- The strip sits centred along the top or bottom, so a maximised window, or windows snapped side by side, leave no room and there is no strip.
- Narrator cannot read the strip: it is drawn by the compositor and has no UI Automation tree yet. The taskbar and Alt-Tab remain the accessible way to switch.
- It will not show while the window in use runs as administrator (the blur pauses then too).

This replaces the consequence "Windows and Linux have no strip. The setting is only written to the macOS settings file": Linux has none.
