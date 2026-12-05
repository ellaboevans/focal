# ADR-012: Two focus modes. Ambient is a feathered falloff from the clear region; Deep is a uniform full overlay

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle has Ambient ("gradient overlay", peripheral context) and Deep ("fullscreen overlay", complete immersion), switchable by shortcut, URL and possibly Shift-click [02, 04]. The exact gradient geometry is undocumented [10 Q1].

## Decision
- **Deep**: every non-clear pixel gets the full effect stack (blur, tint, grain, monochrome) at the configured strength.
- **Ambient**: the effect *strength* ramps from 0 at the edge of the clear region to full at a configurable **falloff distance** (default 25% of the display's shorter side), with an ease-in curve. This is implemented as a feathered mask over the effect layers. On macOS, use a soft-edged mask on the material and tint layers. On Windows Tier A, use an opacity gradient on the Acrylic overlay's visual (blur fades by opacity). On Tier B, use true variable blur.
- Switching modes animates the mask over the fade duration.

## Consequences
- Ambient on Tier A is a cross-fade between sharp and blurred, not a true progressive blur. That is visually acceptable, and Tier B can do it properly.
- One planner output covers both modes: falloff distance 0 means Deep.

## Revisit when
- After daily use, if Ambient feels wrong; the alternative is a screen-wide vignette independent of window position.
