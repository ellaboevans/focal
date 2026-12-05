# ADR-024: Explicit performance and power budget with automatic degradation

- **Status**: Proposed (waiting on S7 and the Phase 1 performance pass)
- **Date**: 2026-12-05

## Context
Monocle: about 1.8% CPU idle with blur on (M3); 0% when off; higher than dimmers when switching; GPU issues before 3.0; two performance rewrites (3.0 and 3.5) [01, 03]. Windows Acrylic is disabled by Battery Saver [07]. Large live blurs on 4K–6K displays are GPU-expensive.

## Decision
**Budget** (measured on Apple Silicon M-series and a mid-range Windows laptop):
| Situation | CPU (avg) | GPU | Memory |
|---|---|---|---|
| Off | 0% (no timers, no sampling except shake if enabled: < 0.2%) | 0 | < 40 MB |
| On, idle | < 1.5% | negligible beyond compositor | < 80 MB |
| On, switching every 2 s | < 5% | no dropped frames at 60 Hz | — |
| Tier B on, idle | < 3% | < 8% on iGPU at 4K | < 200 MB |

**Automatic degradation ladder** (each step configurable):
1. On battery: Tier B → Tier A (Windows); reduce the geometry polling rate (Mac).
2. Low Power Mode / Battery Saver: blur → blur-free (tint only).
3. Reduce Transparency / Transparency effects off: blur-free, with a tray explanation.
4. Thermal pressure (macOS thermal state serious or critical): blur-free until it is nominal again.

**Tooling**: a local-only performance HUD (frame times, poll rate, CPU %) toggled from the Advanced settings, for tuning.

## Consequences
- Every feature PR (even a personal one) runs the 10-minute idle and switching benchmarks from doc 11.

## Revisit when
- Budgets are routinely exceeded on your actual machines.
