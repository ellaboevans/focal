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

## Revisit when
- GPU traces show animations blocking the compositor (dropped frames) on 5K/6K displays.
