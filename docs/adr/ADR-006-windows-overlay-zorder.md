# ADR-006: Windows overlay placement by z-order insertion directly below the foreground window

- **Status**: Proposed (confirm in spike S5)
- **Date**: 2026-12-05

## Context
Win32 supports positioning a top-level window immediately after (below) any other top-level window in z-order, across processes, without special rights. PowerDimmer's overlay design (layered, click-through, no-activate, maximised per monitor) is proven [05]. With z-order insertion, the foreground window and everything above it (its menus, tooltips, topmost windows, taskbar, Start) stay sharp automatically [07].

## Options considered
1. **Z-order insertion below the foreground window.** Pros: no geometry tracking; menus and dialogs correct; moving and resizing is free. Cons: must re-insert on every foreground change; other apps raising themselves can briefly appear above.
2. **Topmost overlay with cut-out region** (the macOS approach). Pros: identical logic to Mac. Cons: requires location-change tracking; menus and popups outside the window bounds get blurred; topmost conflicts.
3. **DWM thumbnail recomposition** (draw a live copy of the focused window above a full blur). Pros: full control. Cons: complex; input passthrough issues; DPI issues.

## Decision
Option 1 for the single-window case. For **multiple clear windows** (App Groups, app-wide focus, pinned windows): place the overlay below the **lowest** window in the clear set, and raise the other clear windows above it without activating them. If raising is undesirable (it changes the user's window stacking), fall back to option 2's cut-out regions for those extra windows only (flagged, ADR-030).

## Consequences
- Overlay windows are **non-topmost**, tool windows (not in Alt-Tab or the taskbar), layered, transparent to input, and never activated.
- A debounced (about 16 ms) re-stack runs on each foreground event; re-asserting is idempotent.
- When the foreground is the Explorer desktop, the taskbar or Start, the overlay is hidden (desktop focus).

## Revisit when
- Spike S5 finds z-order instability with a common app class (for example, UWP frame hosts or elevated windows).
