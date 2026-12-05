# ADR-008: Windows focus tracking with out-of-context WinEvent hooks

- **Status**: Proposed (waiting on S5)
- **Date**: 2026-12-05

## Context
WinEvent hooks deliver system-wide foreground, minimise/restore, location and destroy events to our own process (out-of-context), with no DLL injection, no admin rights and no anti-cheat triggers. PowerDimmer uses the location-change hook successfully [05].

## Options considered
1. **WinEvent hooks** (foreground; minimise start and end; object destroy; location change only for windows we track).
2. **Polling the foreground window.** Simple, but latency or CPU cost.
3. **In-context hooks (DLL injection, CBT hooks).** Powerful, but invasive, needs 32/64-bit DLLs, and is risky with games and anti-cheat.

## Decision
Option 1, plus a 1 Hz safety poll while the overlay is on (to recover from missed events), and 0 Hz while it is off.

## Consequences
- Hook callbacks only enqueue events; all logic runs on the core thread.
- The foreground window is normalised to its **root owner** (dialogs and owned windows map to their app). UWP frame-host windows are resolved to the hosted app's identity for rules (ADR-015).
- Cloaked windows (on other virtual desktops or suspended UWP) are ignored when choosing a fallback focus.

## Revisit when
- Missed-event bugs show up that the safety poll can't hide.
