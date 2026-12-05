# S4 result: ordering the overlay directly below another app's window

**Question:** instead of S2's cut-out mask, can the overlay sit at the normal window level and be ordered **directly below another process's window**? Does macOS honour it, and does the order hold? Old cocoa-dev reports (2013) said cross-app ordering was unreliable.

**Answer: yes, on macOS 27.2.1.** The order applies in **8–16 ms**, in both directions, past several windows from other processes. It holds while other windows move, and it tracks real apps as focus changes. One condition: AppKit only sends the re-order to the window server when the **main run loop turns**. Tested 2026-12-05, two displays, release build, Prohibited activation policy (ADR-033), no permissions.

## How the test works
- Overlays (one per screen) with the behind-window material at **normal level** (0). Same window-list reading as S2.
- `orderWindow:relativeTo:` with `Below` and the target's window number.
- **Self-test:** the spike launches **helper processes**, small copies of itself each showing one coloured, titled window. That gives real cross-process windows without touching the user's apps. After each step it reads the window stack (front to back) and checks the overlays are directly below the target.
- **Track:** keeps the overlays directly below the frontmost app's front window, re-checked every 250 ms.

## Findings

| Step | Result |
|---|---|
| Order the overlay **up**, directly below a newer window B from another process | ✅ Stack `B > overlay > A > …`, applied in **12–16 ms** |
| Order the overlay **down**, below the lowest other window (the terminal, past Chrome, B and A) | ✅ Stack `Chrome > B > A > terminal > overlay`, applied in **8 ms** |
| Holds while another process's window moves (3 checks over 3 s) | ✅ |
| Holds after a newer window opens on top | ✅ The new window appears above the overlay, so it's sharp, which is the right behaviour for new windows |
| Track real apps: terminal, then the user switching to Chrome | ✅ Re-ordered below each. **30/32** checks directly below the front window; the 2 misses were checks in the same tick as a focus change, before the re-order landed |
| Visual | ✅ The target window is sharp with its **real** corners and shadow. Windows under the overlay are blurred. The menu bar and Dock stay sharp. |

### Measurement gotcha (fixed, and worth remembering)
A first version busy-waited on the main thread after ordering and reported "never applied". AppKit sends window ordering to the window server from the **run loop**, so blocking the main thread stops it. Waiting while running the run loop in 1 ms slices gave the real figure (8–16 ms). In the product: never block the main thread after ordering, and verify the order asynchronously.

## Order-below (S4) versus cut-out mask (S2)

| | Cut-out mask (S2) | Order below (S4) |
|---|---|---|
| Lag while dragging | about 1 frame; trailing band | **none**: the window just moves, the overlay is under it |
| CPU while dragging | 1.8% (polling at 60 Hz) | **about 0**: no tracking needed |
| Window shape | approximated rounded rectangle | **exact** (corners, shadow, sheets, popovers, child windows) |
| Other windows of the focused app | blurred unless added as extra holes | sharp if they are above the overlay (macOS raises an app's windows together on activation) |
| App Groups (windows of two apps sharp) | union of holes (needs non-overlapping geometry) | ❌ only if the group's windows are adjacent in z-order; without Accessibility we cannot raise another app's windows |
| Windows on other displays | covered by that display's overlay | sharp if above the target in z-order; **per-screen overlays ordered under each display's front window** give per-screen mode naturally |
| Supported by Apple? | public APIs only | public API, but cross-process use is undocumented (worked here; regressions possible) |
| Overlay level | above normal windows | normal level: may show up in Mission Control/Exposé (manual check) |

## Recommendation → ADR-003 update
Use a **hybrid** renderer:
1. **Default: order below.** Order each display's overlay directly below the focused window (Global mode) or below that display's front window (Per-screen mode). No geometry tracking, so it's cheaper and has no drag lag.
2. **Fallback and add-on: cut-out mask** (S2), for App Groups whose windows aren't adjacent in z-order, and as a safety net. **Self-check:** after each re-order, verify asynchronously within about 100 ms that the overlays sit directly below the target. If ordering ever fails (for example, a future macOS change), switch to mask mode automatically.
3. Re-order on app activation, window ordering changes, and Space changes. Check the order at 4 Hz as a safety net (no drag polling).

## Manual checks (to run by hand)
`spikes/s4-order-relative/target/release/s4-order-relative track 30`. While it runs:
1. Click between apps. The newly focused window should come up sharp straight away.
2. Drag the focused window fast. No trailing band should appear (unlike S2).
3. Open Mission Control and press Cmd-Tab. Check whether the overlay shows up as a window; it is now at the normal level.
4. If you use Stage Manager, turn it on and switch stages.
