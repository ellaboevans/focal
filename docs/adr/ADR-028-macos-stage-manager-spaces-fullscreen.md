# ADR-028: macOS Stage Manager, Spaces and full-screen app handling

- **Status**: Proposed (waiting on the S1 manual checks: Spaces, full-screen, Mission Control, Stage Manager)
- **Date**: 2026-12-05

## Context
Monocle 3.5 auto-detects Stage Manager and keeps its strip visible; 3.5.1 adds "Blur Stage Manager" and fixes the strip on the right side. It detects "Displays have separate Spaces" [03]. DeskBlur turns blur off on first Stage Manager detection [05]. Stage Manager and Spaces state can be read from the window-manager and Spaces preference domains without permissions.

## Decision
- **Spaces**: overlays join all Spaces and full-screen Spaces (as auxiliary windows), so they follow every Space switch. On a Space change, re-plan (the frontmost window list changes).
- **"Displays have separate Spaces" off** (one Space spans displays): in this configuration, Per-screen mode still uses one overlay per display, but focus for non-key displays is computed from the shared window list. Monocle shipped a specific fix here; spike-test it.
- **Full-screen apps**: when the focused app is full-screen on a display, that display's overlay is hidden (nothing to blur). Other displays follow the normal rules.
- **Stage Manager on**: the strip region (left or right side, according to the Dock position) is a **clear region** by default. The "Blur Stage Manager strip" option removes it from the clear set. Detect toggling through preference-change notifications plus a 2 s poll fallback.
- **Mission Control / App Exposé**: these run above our level, so nothing is needed.

## Consequences
- The strip's width must be estimated (it changes with the display and the number of groups). Use a conservative fixed width per display size, refined by testing.

## Revisit when
- Apple changes Stage Manager's layout or exposes its geometry.
