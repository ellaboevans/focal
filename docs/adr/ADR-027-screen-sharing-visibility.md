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
