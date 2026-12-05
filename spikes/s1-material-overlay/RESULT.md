# S1 result: macOS material overlay

**Question:** does a click-through, all-Spaces overlay using the system behind-window material blur other apps' windows, with no permission prompt?

**Answer: yes**, on macOS 27.2.1 with two displays. Automated checks passed on 2026-12-05. The interactive checks below are still to do.

## Setup
- MacBook (built-in Retina, 1710×1112 pt at 2×) plus an external 1080p display (1920×1080 at 1×, offset 93 pt vertically). Dark mode. Reduce Transparency off.
- One borderless window per `NSScreen`, sized to that screen's frame. Not opaque, clear background, no shadow, ignores mouse events, floating level, collection behaviour = all Spaces + stationary + ignores cycle + full-screen auxiliary. The app's activation policy is Accessory (no Dock icon, never takes focus).
- The content view is an `NSVisualEffectView` with blending mode behind-window, material full-screen UI, state active.
- Run: `cargo run -- [seconds] [material]`. The spike exits by itself after the given number of seconds.

## Findings

| Check | Result | Evidence |
|---|---|---|
| Blurs other apps' windows | **Pass**: the window content underneath is unreadable and only shapes and colour remain | Before and during screenshots of both displays (kept out of git: they show the user's screen) |
| Both displays covered, mixed scale factors | **Pass**: both displays blurred | Screenshots; `overlays: 2` |
| No permission prompt from the spike | **Pass**: no real permission requests (zero with `preflight=no`) | Unified log for `tccd` during a spike-only run (below) |
| Menu bar stays above the overlay | **Pass** (as ADR-003 assumes) | The menu-bar strip is unaffected in the screenshot |
| System security prompts appear above the overlay | **Pass**: a TCC alert appeared on top of the blur | Screenshot of the external display |
| Click-through | *Manual check pending* | — |
| Follows Space switches; works over full-screen apps | *Manual check pending* | — |
| Does not appear in Mission Control or the window cycle | *Manual check pending* | — |

### Permission evidence
In a run without the screenshot harness, the TCC daemon logged only three silent checks, all `kTCCServiceListenEvent` (Input Monitoring) with `preflight=yes`. WindowServer made two when the spike connected, and AppKit made one at start-up. Every AppKit app gets these, and a silent check cannot show a prompt. There were no other requests.

In the control run with the screenshot harness, the log shows Screen Recording requests with `preflight=no`, attributed to the terminal (Ghostty) running `screencapture`. That is the "Ghostty is requesting to bypass the system private window picker…" alert seen during testing. It belongs to the test harness, not to the overlay.

## What this confirms
- **ADR-004 (baseline)**: the system material blurs other apps with zero permissions. Custom radius and saturation remain open for S3.
- **ADR-003**: an above-normal level keeps the menu bar, and system alerts, above the overlay. The cut-out itself is S2.
- **ADR-009**: the core effect needs no permissions.
- **ADR-013**: one window per screen built from the `NSScreen` frames works with mixed scales and offset arrangements.

## Observations for later
- The full-screen UI material in dark mode darkens heavily as well as blurring. The look needs tuning per material and appearance (S3 / ADR-014). The spike takes other materials as an argument for comparison.
- Testing gotchas, worth adding to doc 11:
  - In zsh, `log` is a shell built-in. Use `/usr/bin/log show …`, otherwise the query fails silently.
  - Any screenshot-based check makes the **terminal** ask for Screen Recording. Expect that prompt in tests; it says nothing about the product.
- Only macOS 27.2.1 has been tested. The doc 11 matrix (14.6, 15, 26) is still untested.

## Manual checks (to run by hand)
Run `spikes/s1-material-overlay/target/debug/s1-material-overlay 30` and, while the overlay is up:
1. Click a background window. It should come forward and receive the click (click-through).
2. Switch Spaces (Ctrl-←/→). The blur should still be there.
3. Make an app full-screen. The blur should cover it.
4. Open Mission Control and press Cmd-Tab. The overlay should not appear as a window.

## Addendum from S2 (2026-12-05)
The empty menu bar in S1's screenshot was not "the menu bar staying above the overlay". S1 used the Accessory activation policy, and S2 showed that such a process **becomes the frontmost app at launch and takes focus**, so the menu bar showed our menu-less app. The menu bar does stay above the overlay (S2 screenshots show the user's app's menus sharp), and overlays render fine under the Prohibited policy. See S2's RESULT and ADR-033.
