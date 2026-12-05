# ADR-005: macOS focus tracking through workspace notifications and the window list; Accessibility only as opt-in "precision mode"

- **Status**: Accepted (S2, S4) with amendments
- **Date**: 2026-12-05

## Context
Without Accessibility, a process can know the **frontmost app** (workspace activation notifications) and read the **on-screen window list** with bounds, owner PID, layer and front-to-back order. Window titles need Screen Recording, but we don't need them. There are no move or resize notifications for other apps' windows without AX. HazeOver offers optional "control your Mac" permission to improve accuracy and speed [05].

## Options considered
1. **Notifications + window-list polling** (adaptive rate). Pros: no permission. Cons: polling cost and latency during drags.
2. **Accessibility observers** (focused-window-changed, moved, resized). Pros: event-driven and precise. Cons: permission prompt and trust cost.
3. **Hybrid**: option 1 by default, option 2 when the user grants it.

## Decision
Option 3.
- **Default**: activation notification → read the window list → the front-most normal-layer window of the frontmost PID is "focused". Its on-screen siblings are candidates for app-wide focus.
- **Polling schedule**: about 60–120 Hz while any mouse button is down (window drags and resizes), and for 300 ms after focus changes. Otherwise event-driven, with a 1 Hz safety poll (0 Hz when the overlay is off).
- **Precision mode** (opt-in, Settings → Advanced): attach AX observers for the frontmost app's focused-window, moved and resized events, and replace polling.

## Consequences
- The window-list read must be cheap: filter on-screen windows only, and avoid per-window allocations in the hot path.
- Edge case: an app with no windows (all closed or minimised). Treat this as "desktop focus", which suspends the overlay (configurable), so the screen never ends up fully blurred.
- Edge case: windows on other Spaces don't appear in the on-screen list. That is correct.

## Revisit when
- Profiling shows polling over 1% CPU on average, or users of the build (you) keep seeing drag lag.

## Phase 0 outcome (2026-12-05)
- The window-list read works with no permission. Under the Prohibited policy (ADR-033) the frontmost app is never us.
- It is **not cheap enough for the main thread**: p50 1–2 ms, p95 up to 13 ms (S2). Run it on a background queue and hand the results to the main thread.
- With order-below as the default placement (ADR-003), **drag-time polling is only needed in mask mode**. Order-below needs activation events plus a 4 Hz safety check.
- Expect one tick of lag right after a focus change. S4 saw 2 of 32 checks land before the re-order.
