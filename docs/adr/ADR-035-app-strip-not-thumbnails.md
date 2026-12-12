# ADR-035: An opt-in strip of the apps behind the blur, not window thumbnails

- **Status**: Accepted (tested by the owner on macOS). Amended 2026-12-12: on by default.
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
The strip now ships on Windows too, with the same design (`crates/windows/src/strip.rs`). The choice of model is unchanged, but two of the macOS limits don't apply there:
- **A click raises one window.** Windows needs no permission to bring a window forward. A click raises the app's window nearest the front behind the blur (`StripApp::window`), the way a taskbar click does. It uses `SetForegroundWindow`: Focal's process has just taken the click, so the foreground rules allow it. `SwitchToThisWindow` is the fallback.
- **Names.** Each app is named by its program's description ("Google Chrome"), as Task Manager shows it. Store apps all run in the Application Frame Host, so for those it is the window's title. Window titles need no permission on Windows.

How it is built:
- **Window and stacking.** A small non-activating tool window, ordered directly below the window in use, like the overlay (ADR-006). The overlay's placement check passes over the strip, so the two don't swap places on every observation. When the window in use runs as administrator, Windows won't order anything below it, so there is no strip (as there is no blur).
- **Drawing.** Windows.UI.Composition. The glass is the host backdrop under a tint, clipped to a pill whose size and corner radius follow the glass on the compositor (expression animations). Each chip's icon, name and count are drawn once with Direct2D and DirectWrite into a drawing surface; hover and the lit state are colour animations on a brush behind it.
- **Motion.** The same motions as on macOS, as Composition keyframe animations. These run on the system compositor, not Focal's thread, and a new one starts from wherever the last had got to. With Windows' animation effects off, every change goes straight to its end.
- **Clicks.** At rest the window has a rounded region, so only the pill takes clicks. During a motion the window is briefly a little wider than the pill.

Known gaps:
- Narrator reads the window's title ("Apps behind the blur: …"), but the chips are not separate UI Automation elements yet. There are no tooltips.
- Store apps (Settings, Calculator…) all run in one host process, so they share one chip, named and drawn after the one nearest the front.
- During a motion the window is a little wider than the pill, so for that moment a click just beside the pill lands on the strip and does nothing.

This replaces the consequence "Windows and Linux have no strip" for Windows. Linux still has none.

## Amendment: on by default (2026-12-12)
People who tried the strip asked for it to be on from the start: it needs no permission, and while it is off most people never find it. So `general.app_strip` now defaults to on, on macOS and Windows, and the settings file written on first run says `app_strip = true`. Linux has no strip, so it stays off there.
- **Existing installs keep their setting.** The first-run file has always written the key, so a file from before says `app_strip = false` whether or not anyone chose it, and Focal can't tell the two apart. Only new installs, and files with no `app_strip` line, get it on.
- Nothing else changes: it still hides when there is no room, and during a guest lock (ADR-038).

This replaces "off by default" in the Decision.
