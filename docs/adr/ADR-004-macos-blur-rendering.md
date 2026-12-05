# ADR-004: macOS blur through the system behind-window material; custom radius and saturation as a flagged advanced module

- **Status**: Accepted (S1, S3) with amendments
- **Date**: 2026-12-05

## Context
Monocle states that macOS draws the blur and that no Screen Recording permission is needed. Its developer says custom blur strength came from "hacking NSVisualEffectView" because Apple doesn't expose it [06]. Reduce Transparency makes system materials render gray [01]. Terminals (iTerm2, Alacritty, par-term) use a private window-server call to set a window background blur radius, with a known bug where radius 0 disables blur permanently [12].

## Options considered
1. **Public behind-window material only.** Pros: fully supported; zero permission; GPU-composited. Cons: fixed blur look; no grayscale.
2. **Public material + private tweak of its internal backdrop filters** (blur radius, saturation). Pros: Monocle-equivalent control; still no permissions. Cons: undocumented; may break on macOS updates.
3. **Private window-server blur-radius call on our transparent overlay window.** Pros: a single call; used by well-known terminals. Cons: private; radius only (no saturation); the radius-0 bug.
4. **ScreenCaptureKit + Core Image.** Pros: unlimited effects. Cons: Screen Recording permission and its recurring confirmation prompts; latency; power; the overlay must be excluded from capture. Contradicts the core value.

## Decision
- **Baseline** (always available): option 1.
- **Advanced effects module** (feature-flagged, default on, auto-disables itself if a self-check fails): option 2 for radius and saturation. Option 3 is kept as a secondary fallback for radius only (never set radius 0; use blur-free mode instead).
- Option 4 is rejected for the product. It may be used in internal test tooling only.

## Consequences
- **Self-check at start-up and after OS updates**: verify the expected internal layer and filter structure exists. If not, log it, disable the advanced module, and show "Custom blur unavailable on this macOS version" in Settings.
- Monochrome intensity maps to backdrop saturation (100% monochrome = saturation 0).
- **Blur-free mode** = keep the overlay but hide or disable the material; tint, grain and the desaturation path remain where possible. If desaturation is impossible without the material, blur-free monochrome uses a minimal-radius material (ADR-014).
- **Reduce Transparency on**: switch to blur-free automatically and tell the user why (ADR-024).

## Revisit when
- A macOS release breaks the module, or Apple exposes blur radius or vibrancy filter controls publicly.

## Phase 0 outcome (2026-12-05)
- Baseline confirmed: the behind-window material blurs other apps with **zero permission prompts** (S1).
- Advanced module confirmed: radius (0.5–80 pt) and saturation (0 = monochrome) are set through key-value coding on the material's `backdrop` layer filters `gaussianBlur.inputRadius` and `colorSaturate.inputAmount` (S3).
- **Amendments:**
  1. macOS **rebuilds the backdrop layer** on appearance and material changes and restores the defaults. Re-apply our values **synchronously** on rebuild (view hook), with a slow watchdog as a safety net. A re-apply costs about 0.2 ms.
  2. The self-check verifies that the `backdrop` layer and both filters exist; otherwise the module disables itself as decided.
  3. Neutralise the material's `fill`/`tone` layers (opacity 0) and draw our own tint, so the look is the same for every material and appearance.
  4. Never set radius 0. Blur-free uses radius 0.5 or hides the backdrop layer.
- Option 3 (the private window-server radius call) was not tested. It stays a documented fallback only.
- Untested: Reduce Transparency with the tweaks (ADR-032) and older macOS versions (doc 11 matrix).

## Phase 3 amendment (2026-12-05, spike S10)
A gradient (`[gradient]`) uses Core Animation's `variableBlur` filter in place of `gaussianBlur` on the same backdrop layer. Its radius follows a mask image, so the blur deepens towards an edge instead of blending blurred into sharp. While a gradient is on, the backdrop captures at full resolution (`scale` 1; stock is 0.125, which leaves the sharp end soft). The radius is cubic in the mask. The same risk applies as for the rest of this ADR: private filter types and keys, set through KVC. The same mitigation applies too: if `CAFilter` or `variableBlur` is missing, the gradient falls back to the alpha blend with one warning. See spikes/s10-variable-blur/RESULT.md.
