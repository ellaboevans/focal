# S2 result: macOS cut-out mask

**Question:** can we cut a rounded-rect hole in the blur overlay at the focused window (bounds from the window list, no permissions) and keep it in sync while the window moves, with at most 1 frame of visible lag and under 5% CPU while dragging?

**Answer: yes**, at 60 Hz polling. It also turned up one finding that changes the design: **the overlay process must use the Prohibited activation policy**, otherwise it steals focus (new ADR-033). Automated checks ran on 2026-12-05 on macOS 27.2.1 (two displays, release build). A manual drag test with a real window is still to do.

## How it works
- The S1 overlay (one window per screen, behind-window material). The visual-effect view's layer gets a `CAShapeLayer` mask: path = full screen rect + rounded rect at the target window, fill rule **even-odd**, so the hole is transparent. Path updates run inside a transaction with actions disabled (no implicit animation).
- Target = the front-most layer-0 on-screen window owned by the frontmost app's pid (`NSWorkspace.frontmostApplication`), read with `CGWindowListCopyWindowInfo` (on-screen only, excluding desktop elements). CG coordinates (top-left origin, y down) are converted to Cocoa coordinates with the primary display's height.
- Polling: every timer tick while a mouse button is down, otherwise every 250 ms.
- `--self-test` moves our own titled window in a circle (691 pt/s, a fast drag) and compares the bounds the window list reports with the window's real frame at each poll. `--list` prints the window list.

## Findings

### 1. The mask works on a behind-window material view ✅
The hole shows the focused window perfectly sharp, with rounded corners. A radius of 16 pt matches macOS 27 standard windows by eye. The menu bar and Dock stay sharp above the overlay. A visible "glow" appears around the hole, where the blur picks up the focused window's edge; Monocle reviewers mention the same look.

### 2. The overlay app stole focus until we used the Prohibited activation policy ⚠️ (design change)
Launched as a bare binary, an app with the **Accessory** policy still becomes the **frontmost application** at launch. It takes keyboard focus away from your app, and "the frontmost app's window" then means our own app, so nothing is found.

| Policy | Frontmost 1 s after launch | Hole found |
|---|---|---|
| Accessory | the spike itself ❌ | no |
| Accessory + `deactivate()` 50 ms after launch | the spike itself ❌ | no |
| **Prohibited** | the user's app (Ghostty) ✅ | yes |

Overlays still render under **Prohibited**, despite Apple's docs saying such apps "may not create windows". Screenshots of both displays confirm it. This also explains S1's empty menu bar: S1 used Accessory and had taken focus. See ADR-033.

### 3. Tracking lag: about 1 frame ✅
The window list reports a moving window's position **about one frame late**: a median of 10.8–11.7 pt behind, against 11.5 pt per 60 Hz frame. p95 is 16–22 pt (about 1.5–2 frames). Exact matches: 0, so it always trails by a frame. Screenshots during the self-test show it: a thin band of sharp background where the window just left, and a slightly blurred leading edge. Each run's maximum (about 214 pt) is the very first poll, before the window reached its circle; it isn't steady-state behaviour.

### 4. CPU ✅ at 60 Hz
Self-test, 10 s, release build. The control runs move the window without tracking:

| Poll rate | Moving the window only (harness) | With tracking | **Tracking cost** |
|---|---|---|---|
| 120 Hz | 11.8% | 17.4% | **5.6%** |
| 60 Hz | 11.0% | 12.8% | **1.8%** |

Idle (overlay on, nothing moving, 20 s, 60 Hz timer): **1.0% of one core** including startup, within ADR-024's 1.5%. Most of it is the timer waking at 60 Hz with nothing to do.

Polling at 120 Hz buys nothing: the window list only changes about 60 times per second (about 590 mask changes in 10 s at either rate).

### 5. Window-list query latency
A full list takes **p50 1–2 ms, p95 2.5–13 ms** of wall-clock time, depending on how busy WindowServer is. It is a synchronous round trip. Asking for **only the target window** (`OptionIncludingWindow`) was **not cheaper** (p50 1.6–4 ms), so the cost is the round trip, not the list size. On the main thread, a 13 ms stall can cost one of our own animation frames.

## ADR implications (to apply when Phase 0 ends)
- **ADR-003** confirmed: cut-out mask with even-odd fill. **Caveat:** with even-odd, overlapping holes cancel out. App Groups and app-wide focus (several holes) need a non-overlapping union path, or a different masking method. Open item for parity work.
- **ADR-005** amend:
  - Poll at **display rate (60 Hz)** while a mouse button is down, not 120 Hz.
  - Do window-list queries **off the main thread** and post results back.
  - Use activation notifications instead of the 250 ms poll for focus changes.
  - Optional enhancement: **pointer-predicted drags**. While a title-bar drag is under way, hole = start rect + pointer delta (pointer location is free and has no lag), corrected by the window list. That could remove the one-frame trail for moves (not resizes).
- **New ADR-033**: the overlay process uses the Prohibited activation policy. Open question for S9: Settings needs an activatable window, so either switch policy while Settings is open or run Settings in its own process.

## Testing notes (for doc 11)
- **zsh does not word-split `$var`**: `env $cfg` with `cfg="A=1 B=2"` sets one variable `A` to `"1 B=2"`. Use `env ${=cfg}`. This invalidated one round of results (the deactivate test and the first CPU table), which were re-run.
- `open -a <App>` brings an app to the front without any permission. Use it to set up "frontmost app" scenarios.

## Manual check (to run by hand)
`S2_HZ=60 spikes/s2-cutout-mask/target/release/s2-cutout-mask 30`. While it runs:
1. Drag the terminal window around quickly. The hole should follow with at most a thin trailing band.
2. Resize the window from a corner.
3. Click another app's window. The hole should move to it within about 250 ms.
4. Click the desktop. In this spike Finder becomes frontmost and a Finder window or nothing is cut out; desktop handling is not part of S2.
