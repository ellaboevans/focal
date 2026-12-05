# ADR-003: macOS overlay placement: order below the focused window by default, cut-out mask as fallback

- **Status**: Accepted (S2, S4): hybrid, order-below by default, cut-out mask as fallback
- **Date**: 2026-12-05

## Context
The focused window must stay sharp while everything else is blurred. Without Accessibility, a process cannot reliably insert its window between another app's windows. Reports say ordering relative to another process's window number is unsupported or unreliable [06 §6.2]. Monocle needs no Accessibility, and its changelog mentions "screen bounds", several sharp same-app windows, and visible Stage Manager strips, all consistent with masking [06].

## Options considered
1. **Cut-out mask.** One overlay per display, above normal windows and below the menu bar, Dock and pop-up menus. Holes are cut at the bounds of the windows in the clear set, from the CoreGraphics window list. Pros: no permissions; supports any number of holes (groups, app-wide); deterministic. Cons: geometry must be tracked by polling; rounded corners must be approximated; floating panels of the focused app outside its window need explicit handling.
2. **Order the overlay just below the focused window** (relative to its window number). Pros: no geometry tracking; menus and sheets automatically correct. Cons: cross-process ordering is reportedly unreliable; another app's window re-ordering can push it around.
3. **Accessibility-driven** (raise or observe windows through AX). Pros: precise, event-driven. Cons: needs the Accessibility permission, which is a trust barrier and goes against the zero-permission goal.

## Decision
Option 1 as the default. **Spike S4** checks option 2 on current macOS. If it works reliably it can become an optional alternative strategy, behind a flag, for single-hole cases. Option 3 becomes the opt-in "precision mode" for geometry events only (ADR-005), never required.

## Consequences
- The renderer needs a mask layer supporting a union of rounded rectangles plus a feathered edge (for Ambient gradient, ADR-012).
- All on-screen windows of the frontmost process at levels above normal (panels, popovers) are added to the clear set.
- Corner radius per macOS version must be measured (macOS 26 uses larger radii) and kept in a small lookup table.

## Revisit when
- Apple ships a public API for per-window effects or cross-app ordering, or spike S4 shows option 2 is robust.

## Update after spike S4 (2026-12-05)
Spike S4 found that option 2, ordering the overlay directly below another process's window, **works on macOS 27.2.1**. It applies in 8–16 ms in both directions, holds while windows move, and tracks real apps as focus changes. It also needs no drag tracking and keeps the window's exact shape. The proposed decision becomes a **hybrid**:
- **Default: order below** the focused window (Global) or each display's front window (Per-screen).
- **Cut-out mask** for App Groups whose windows aren't adjacent in z-order, and as an automatic fallback if an asynchronous order check fails.

See `spikes/s4-order-relative/RESULT.md`. The final decision is taken when Phase 0 ends.

## Phase 0 outcome (2026-12-05)
Final decision, replacing the original "Decision" above:
- **Default: order below.** Each display's overlay sits at the normal window level and is ordered directly below the focused window (Global mode), or below that display's front window (Per-screen mode), with `orderWindow:relativeTo:`. It applies in 8–16 ms. There is no drag tracking, and the window keeps its exact shape. Re-order on activation, window-order changes and Space changes, with a 4 Hz safety check (S4). Verified again in S9, including with a separate Settings process in front.
- **Fallback and add-on: cut-out mask** (S2: about 1 frame of lag, 1.8% CPU while dragging), for App Groups whose windows aren't adjacent in z-order, and automatically if the asynchronous order check fails.
- Never block the main thread after ordering: AppKit sends the order to the window server from the run loop (S4).
- Open: whether normal-level overlays show in Mission Control/Exposé (S4 manual check).
