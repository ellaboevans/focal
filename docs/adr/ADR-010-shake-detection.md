# ADR-010: Cursor-shake detection by counting direction reversals within a time window, tuned against recorded pointer traces

- **Status**: Accepted (S8) with amended defaults; soak test pending
- **Date**: 2026-12-05

## Context
Shake-to-toggle is Monocle's signature activation (3.0). It needed two follow-up releases for sensitivity (3.0.1 improvements and modifiers; 3.0.2 slider). Users asked for adjustable sensitivity, and each shake action (toggle, peek) can be disabled separately (3.5) [03]. Pointer position can be read without permissions on both OSes.

## Options considered
1. **Velocity-magnitude threshold.** Simple, but triggers on fast flicks.
2. **Direction-reversal counting**: count sign changes of horizontal (and optionally vertical) velocity, where each segment travels at least a minimum distance at a minimum speed, and N reversals fall within a window T. This matches how "shake to locate pointer" behaves.
3. **ML classifier on traces.** Overkill.

## Decision
Option 2.
- Sample the pointer at about 120 Hz while the app is running and the shake gesture is enabled (pause sampling when the pointer is idle).
- Defaults (starting points, finalised in S8): **4 reversals within 600 ms**; each segment at least 40 logical px; peak speed at least 1,200 px/s; vertical drift under 60% of horizontal travel.
- **Sensitivity 1–10** scales the thresholds (higher sensitivity means fewer reversals, shorter segments, lower speed).
- **Cooldown** of 700 ms after a trigger. A trigger is ignored while a mouse button is held (window drags, drawing).
- **Modifier at trigger time** chooses the action: none = toggle, Shift = peek (configurable). Each action can be Off.
- **Per-app gesture suppression list** (for example, games and drawing apps).

## Consequences
- A trace recorder and replayer (doc 11) is part of the dev tooling, and the detector is a pure function over samples, so it can be unit-tested.
- Retina and mixed-DPI setups: thresholds are in logical points (Mac) or DPI-normalised pixels (Windows).

## Revisit when
- False positives exceed 1 per hour in daily use, or detection misses more than 1 in 20 intended shakes.

## Phase 0 outcome (2026-12-05)
Replace the starting defaults above with the S8 values (`spikes/shake-detector/RESULT.md`):
- **Strokes:** between turning points with 4 pt hysteresis, on **both axes**.
- **Sensitivity 5 (default):**
  - 3 reversals (4 strokes)
  - stroke ≥ 61 pt and peak speed ≥ 1,378 pt/s
  - stroke ≤ 339 ms
  - window 778 ms
  - sensitivity 1–10 interpolates linearly from stroke 90 → 25 pt, speed 2000 → 600 pt/s, duration 250 → 450 ms and window 600 → 1000 ms (`Config::for_sensitivity`)
  - drift ≤ 0.6
- **Crisp fast path:** 3 strokes, each ≤ 200 ms and ≥ 150 pt.
- **Re-arm after 0.8 s of quiet** replaces the fixed 700 ms cooldown, so a 3 s shake fires once.
- Settings warns that sensitivity 8+ can trigger in normal use.

Measured: effectively 11/12 shakes, 0 false triggers, about 0.5 s latency.

**Pending:** a 30–60 min soak test (the "≤ 1 false trigger per hour" target) and a mouse recording.

## Phase 3 outcome (2026-12-05)
Built in `focal_core::shake` with the S8 values above. The detector and its 12 trace tests were ported unchanged. On macOS the overlay process polls `NSEvent.mouseLocation`, `pressedMouseButtons` and `modifierFlags`, which needs no permission. It polls at 120 Hz while the pointer moves and at 15 Hz once it has been still for a moment, and stops when both gesture actions are off. A held mouse button resets the detector, so drags never trigger it. In use, the sampling adds about 0.45% of one core while the pointer moves. A per-app suppression list (games, drawing apps) is not built yet.
