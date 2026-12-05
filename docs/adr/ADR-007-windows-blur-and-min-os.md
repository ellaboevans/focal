# ADR-007: Windows blur in two tiers. Tier A uses DWM Acrylic (Windows 11 22H2+ minimum); Tier B is an opt-in capture renderer

- **Status**: Proposed (confirm in spikes S6 and S7)
- **Date**: 2026-12-05

## Context
The documented DWM system backdrop "transient window" (Desktop Acrylic) blurs the content behind a window, needs no capture, and is supported from Windows 11 build 22621. Its blur amount is fixed, Battery Saver disables it, and so does Transparency effects = off [07]. The Windows 10 route is an undocumented accent policy with widely reported drag lag. Custom radius and monochrome need a capture pipeline (Windows.Graphics.Capture + GPU effects), with the overlay excluded from capture [07 §7.3].

## Options considered
1. **Tier A only.** Simple and permission-free, but no custom radius or monochrome.
2. **Tier B only.** Full parity with Monocle's effects, but continuous capture cost and complexity on every machine.
3. **Tier A default + Tier B opt-in.**
4. **Support Windows 10** through the accent policy.

## Decision
Option 3. **Minimum OS: Windows 11 22H2.** The Windows 10 accent-policy path is **not supported** (Windows 10 is past end of support). It may exist as an unsupported experimental flag only if one of your machines needs it.

Effect availability:
- **Tier A**: blur (fixed), blur-free, tint, tint opacity, grain, overlay opacity, Ambient/Deep masks, transitions.
- **Tier B adds**: blur radius 0–100, monochrome and intensity, "true" gradient blur in Ambient mode.

## Consequences
- The settings UI greys out radius and monochrome unless Tier B is on, with an explanation.
- Tier B: downsample before blurring; only process frames when the capture reports a change; pause on battery if configured; exclude every overlay from capture.
- Automatic fallback to blur-free whenever Acrylic is unavailable (ADR-024).

## Revisit when
- Microsoft exposes backdrop parameters (blur amount, saturation) publicly, or Tier B cost turns out negligible (then it could become the default).
