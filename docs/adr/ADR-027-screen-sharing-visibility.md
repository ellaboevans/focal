# ADR-027: The overlay is visible to screen sharing and recording by default; optional per-session hiding

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
The Monocle developer cites video calls (hiding a cluttered desktop) and tutorial recording (viewers focus on one window) as real uses, which requires the overlay to **appear** in captures [01]. Some users may prefer the opposite (focus for themselves only, while viewers see everything).

## Decision
- Default: overlays are **captured** like normal windows.
- Option "Hide focus effect from screen captures": macOS uses the window sharing type "none"; Windows uses the "exclude from capture" display affinity. Windows Tier B always excludes its overlays from its *own* capture, which is a separate, internal concern.
- Optional automation: a "presenter profile" (Deep mode + strong blur) selectable through the URL or CLI from meeting-app scripts (P2).

## Consequences
- Behaviour of macOS sharing-type "none" with newer ScreenCaptureKit-based apps varies by app and OS version. Document observed behaviour after testing.

## Revisit when
- OS changes make capture exclusion unreliable.
