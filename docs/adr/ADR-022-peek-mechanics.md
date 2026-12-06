# ADR-022: Four peek mechanisms share one Peeking state. Modifier-shake, Corner Peek, hover-unblur and a peek hotkey

- **Status**: Accepted (S8: Shift read reliably at trigger time)
- **Date**: 2026-12-05

## Context
Monocle: Shift+shake peeks for at least 2 s and longer while Shift is held; Corner Peek flicks into a screen corner [02, 04]. DeskBlur: unblur on hover (pointer outside the active window) [05]. HazeOver: holding Fn while dragging disables dimming [05].

## Decision
All mechanisms emit `Peek(start, until-condition)`:
| Mechanism | Trigger | Ends when |
|---|---|---|
| Modifier-shake | Shake with the configured modifier held (default Shift) | min 2 s elapsed **and** the modifier is released |
| Corner Peek | Pointer enters a configured corner hot-zone (default 4×4 px) at speed, or dwells for 300 ms (configurable) | the pointer leaves the corner zone + 500 ms |
| Hover-unblur (off by default) | Pointer outside the clear region for longer than 400 ms | the pointer returns to the clear region |
| Peek hotkey | Hotkey pressed | the key is released (hold) or pressed again (latch, configurable) |

The **Peeking** state fades the overlay out with the fast-fade duration. It does not change "On", and it is never persisted.

## Consequences
- Corner zones must not clash with macOS Hot Corners. Settings warns if the same corner has a system Hot Corner assigned (readable from the Dock preferences).
- Hover-unblur conflicts with Ambient mode intuitions, so it is off by default.

## Revisit when
- Peeks trigger accidentally during normal use.

## Phase 0 outcome (2026-12-05)
S8 read the Shift state correctly at every detected shake, with no permission (`NSEvent.modifierFlags`). Corner Peek and hover-unblur are not spiked; they reuse the pointer sampling S8 measured.

## Phase 3 outcome (2026-12-05)
Shift-shake peek is built and shares the engine's suspension set as `Suspension::Peek`. The core `Gestures` type decides what a shake means. Shift held, with peeking on, suspends the blur. Releasing Shift resumes it once at least 2 s (`PEEK_MIN_MS`) have passed. A plain shake toggles the blur and ends any peek. A peek is ignored while the blur is off, so none is left behind. Corner Peek, hover-unblur and a peek hotkey are not built yet; they can reuse the same suspension.

## File drag, built on macOS (2026-12-06)
A file drag is a suspension like a peek: `Suspension::FileDrag` hides the overlay while Focal stays on. The setting is `gestures.hide_on_file_drag`, on by default, and in the panel it's More › Gestures › "Hide while dragging a file".
- **Detection, with no permission**: a global left-mouse-down monitor starts a 50 ms poll that runs only while the button is held.
  - A drag in any app writes to the shared drag pasteboard, so a new `changeCount` since the press means a drag began.
  - It counts as a file drag if the pasteboard types include `public.file-url` or a promised file (Photos, Mail).
- **End**: the drag ends when `NSEvent.pressedMouseButtons` shows the button up. That event isn't used because global monitors don't see the events of a drag session in progress.
- Window moves and text selection don't use the drag pasteboard, so they never trigger it.

## Corner Peek, built on macOS (2026-12-06)
- **Setting**: `gestures.corner_peek`, which takes `"off"`, `"top-left"`, `"top-right"`, `"bottom-left"` or `"bottom-right"`. It's off by default, because corners collide with the Apple menu and with Hot Corners.
  - Panel: More › Gestures › Corner Peek, an Off/↖/↗/↙/↘ pill; VoiceOver reads the arrows as corner names.
  - URL and CLI: `corner/…`.
- **Detection** (`focal_core::corner`): the existing pointer sampler, 120 Hz while moving and 15 Hz at rest, feeds `CornerPeek`.
  - The hot zone is 4 pt on each side of a corner the pointer stops at. Where displays meet, the pointer passes on to the next display, so those corners don't count.
  - Arriving faster than 1500 pt/s peeks at once (a flick). Resting there for 300 ms peeks too.
  - Leaving the zone for 500 ms ends the peek.
  - A drag into the corner doesn't count.
- **Suspension**: `Suspension::CornerPeek`, its own reason, so releasing Shift after a shake-peek can't end a corner peek. Toggling clears it, and it is ignored while the blur is off.
- **Hot Corners**: the panel reads `com.apple.dock` `wvous-*-corner` and `wvous-*-modifier`. If the chosen corner has a Hot Corner that needs no modifier, the caption turns orange: "A macOS Hot Corner is set here too".
