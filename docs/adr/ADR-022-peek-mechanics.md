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
