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

## Phase 3 outcome: Space switching (2026-12-05)
Overlays that joined every Space (`CanJoinAllSpaces | Stationary`) stayed still while Spaces slid. They kept their place in the window order, so they covered the incoming Space's windows and showed as a dark smudge until a fade removed them. Measurements:
- During a slide, macOS still reports the old Space as active, and the on-screen window list holds both Spaces' windows, moving sideways. App-activation and Space-change notifications arrive only after the slide ends.
- A window that does not join all Spaces stays on its own Space and slides with it. Hidden and shown again, it stays tied to that Space, unless it has `MoveToActiveSpace`, in which case it moves to the active Space about 17 ms later.
- Each Space has its own wallpaper window. During a slide the wallpapers sit off their display's origin.
- `NSWindow.isOnActiveSpace` is false on every display except the focused one, so it cannot say which display's Space changed.

Decision:
- Overlay windows use `MoveToActiveSpace | Stationary`. Each display keeps one overlay pair per Space it has blurred (`DisplaySpaces`).
- After a Space change, a display re-picks its pair if the current pair is missing from the on-screen window list. It takes the pair showing on that Space, else a hidden one, else a new one.
- The pairs left on other Spaces stay below their Space's front window, so going back slides in a correct blur. They are hidden when the blur goes off.
- While any wallpaper is off its display's origin (`focal_core::space_sliding`), observations change nothing. The compositor slides each Space's overlays, so a slide costs Focal no work.
