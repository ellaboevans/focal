# ADR-023: Animations through the compositor (Core Animation / DirectComposition), respecting Reduce Motion

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle features: fade transition timing slider (1.1), window-to-window transitions (2.0), Reveal effect Fade or Cursor (fanning out from the cursor across displays, 3.5) [02].

## Decision
- All animations run as compositor-driven property animations (opacity, mask path, mask radius), never as per-frame CPU redraws.
- **Window-to-window**: animate the clear-region mask from the old rectangles to the new ones (macOS) or cross-fade the overlay (Windows Tier A, where z-order changes are instant). Duration = fade duration × 0.8.
- **Reveal Fade**: opacity 0 → 1.
- **Reveal Cursor**: a radial mask expanding from the cursor position. On multiple displays, start each display's animation with a delay proportional to its distance from the cursor (the "fan-out").
- **Reduce Motion** (macOS accessibility setting / Windows "Animation effects" off): use a short cross-fade (or none) instead of motion.

## Consequences
- Mask-path animations need the hole geometry to be expressed as paths, so the planner outputs geometry, not bitmaps.

## Implementation (macOS)
- `general.reveal = "fade" | "cursor"` in the settings file, the "Turning on and off" row in More settings, and `focal reveal fade|cursor` (also `focal://reveal/…`); the status reports `reveal`.
- Each overlay window's content view carries a radial `CAGradientLayer` as its layer mask: opaque inside a circle about the pointer, clear outside, with a 160 pt soft edge. Turning on grows the opaque circle; turning off grows a clear one. The mask is set each frame from the fader's level with implicit animations off, and removed once the level is 0 or 1.
- The sweep is used only for a show or hide on its own (`SlotView.alone`); a crossfade between windows still fades. A show or hide takes at least 0.55 s, so the sweep can be seen even with a short fade.
- **Fan-out:** instead of a delay per display, every display uses the same centre (the pointer, in global coordinates) and the same radius, which grows until it reaches the farthest corner of any display. A display far from the pointer is reached later on its own, and the edge crosses from one display to the next without a seam.
- Reduce Motion turns the sweep back into a fade.

## Revisit when
- GPU traces show animations blocking the compositor (dropped frames) on 5K/6K displays.
