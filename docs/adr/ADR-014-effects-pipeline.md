# ADR-014: Effects pipeline order and normalised 0–100 parameter semantics

- **Status**: Accepted (S3) with amendments
- **Date**: 2026-12-05

## Context
Monocle exposes blur, grain, monochrome, tint opacity (each 0–100), tint presets or hex, blur-free mode, overlay opacity and fade timing [02, 04].

## Decision
**Order, bottom to top:** blur (material or Tier B) → saturation (monochrome) → tint → grain → mode mask (Ambient/Deep) → global overlay opacity.

**Parameter mapping** (user-facing 0–100, mapped to engine values with perceptual curves):
| Parameter | Mapping | Default |
|---|---|---|
| Blur | 0 = none (equivalent to blur-free); 100 = platform maximum; quadratic curve (fine control at low values) | 55 |
| Monochrome | 0 = full colour; 100 = saturation 0 | 0 (off) |
| Tint colour | presets: system accent, blue, purple, pink, red, orange, yellow, green, graphite, black; or hex | system accent |
| Tint opacity | linear 0–60% alpha (capped so content never becomes illegible) | 15 |
| Grain | 0–100 mapped to 0–8% noise opacity; **non-repeating** noise (large tile + random offset per display, avoiding Monocle's 1.1.1 stripe bug) | 0 |
| Overlay opacity | 0–100% | 100 |
| Fade duration | 0–1000 ms | 220 ms |

**Blur-free mode** is a separate boolean, not "blur = 0", so toggling it preserves the blur value.

**Light/Dark profiles**: an optional second parameter set, switched automatically with the system appearance (an idea taken from HazeOver and DeskBlur).

## Consequences
- The same numbers drive both platforms. Platform-specific limits (Windows Tier A fixed blur) are shown as disabled controls, not silently ignored.
- URL and CLI commands accept the same 0–100 values as Monocle's (doc 04).

## Revisit when
- Visual tuning after daily use.

## Phase 0 outcome (2026-12-05)
- **Blur 0–100 on macOS** maps to backdrop radius **0.5–80 pt** (quadratic). "0" is the 0.5 pt minimum, never radius 0 (ADR-004).
- **Monochrome 0–100** maps saturation from Apple's base (about 1.8–1.9) down to 0, so 0 keeps the stock vividness.
- **Tint** is always our own layer, with the material's `fill`/`tone` neutralised (S3), so tint 0 means no veil at all.
- Blur-free plus monochrome uses radius 0.5 with saturation 0, which matches the "dimmed grey" look (S3).
