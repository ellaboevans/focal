# ADR-013: One overlay per display; Per-screen (default) and Global modes; full rebuild on topology change

- **Status**: Accepted (S1, S4)
- **Date**: 2026-12-05

## Context
Multi-display is Monocle's most bug-prone area: external-monitor fixes in 1.1, Global mode removed in 3.0 and restored in 3.5, the "only one display blurs" bug fixed in 3.5, and hot-plug rebuild added in 3.5 [03]. HazeOver adds "dim displays without keyboard focus" [05]. DeskBlur remembers per-display choices [05].

## Decision
- **Always one overlay per physical display.** Never one giant window spanning displays (spanning breaks with mixed DPI and separate Spaces).
- **Per-screen mode (default)**: each display keeps *its own* front-most eligible window sharp. The display with keyboard focus uses the actual focused window; other displays use their top-most normal window.
- **Global mode**: only the truly focused window is sharp. Every other display is fully covered.
- **Unfocused-display option**: on displays without keyboard focus, apply a stronger, "dimmed" profile (HazeOver-style).
- **Per-display overrides**: enabled/disabled and an effect profile, keyed by a stable display identifier (vendor, model and serial when available; otherwise the name plus resolution).
- **Topology change** (connect, disconnect, resolution change, arrangement change, DPI change, lid close): suspend, destroy all overlays, enumerate, recreate, resume (ADR-021).

## Consequences
- Display identity storage must tolerate identifiers changing across ports and docks (fuzzy-match fallback).
- Tests cover 1–3 displays and mixed scales (doc 11).

## Revisit when
- Per-screen focus heuristics pick the "wrong" window on secondary displays too often.

## Phase 0 outcome (2026-12-05)
One borderless overlay per `NSScreen` works with mixed scale factors and offset arrangements (S1). Per-screen mode falls out of order-below naturally: order each display's overlay below that display's front window (S4). Topology rebuild is untested and is Phase 1 work.
