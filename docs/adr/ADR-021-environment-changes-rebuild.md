# ADR-021: Treat every environment change as "suspend → rebuild from state → resume"

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle's bug history is dominated by environment changes: sleep, wake and lock (fixed in 3.5); hot-plug (3.5); Spaces settings (3.5); Stage Manager (3.5/3.5.1); macOS 14 blur (1.0.2); hidden desktop icons (1.1) [03].

## Decision
An **environment watcher** in each adapter emits normalised events: display topology changed, DPI changed, Space or virtual desktop changed, sleep, wake, lock, unlock, appearance changed, Reduce Transparency or Transparency-effects changed, power source or Battery Saver changed, Stage Manager toggled, "separate Spaces" toggled, fullscreen-app or game state changed.

The core's reaction is uniform: **Suspended(rebuild)** → the adapter destroys all overlays → re-enumerates → recreates from the current settings and state → recomputes focus → resumes the prior state with a fade-in. Changes like appearance or power use a lighter "re-plan" without destroying windows.

## Consequences
- Overlays never hold state that can't be rebuilt from settings + state + focus.
- Rebuild must take under 150 ms so it is invisible after wake. It is debounced (bursts of display events after wake are common).

## Revisit when
- Rebuild flicker is noticeable on some hardware. Then we need incremental updates for specific events.
