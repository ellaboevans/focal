# S10 result: true graduated blur on macOS

**Question:** can the overlay's blur get stronger towards one screen edge, with the **radius** changing across the screen, instead of an alpha mask blending blurred into sharp? The blend shows a faint sharp copy of the background over the blur.

**Answer: yes.** Core Animation's `variableBlur` filter works on the behind-window material's backdrop layer. Its radius follows a mask image. It needs two adjustments: the background captured at full resolution, and a cubic radius curve. Automated checks ran on 2026-12-05 on macOS 27.2.1 (two displays, release build).

## How it works
- The S1 overlay at a floating level over the primary display. The material's backdrop layer has three filters: `sdrNormalize`, `gaussianBlur`, `colorSaturate`.
- `CAFilter filterWithType:"variableBlur"` (listed among 44 filter types) gets `inputRadius`, `inputMaskImage` (a `CGImage` whose alpha is the share of the radius) and `inputNormalizeEdges = true`. It replaces `gaussianBlur` in the backdrop's `filters` array, and the other filters stay.
- The material doesn't restore its own filters: the list is still ours 1.5 s later. The app re-applies it when the backdrop layer is rebuilt, as for S3.
- The mask image is a thin strip, stretched over the layer. Its rows run top to bottom, as on screen.
- Measurement (`sharp.py`, in the session scratchpad): the gradient energy of the luminance per tenth of the screen height, on a strip that contains only desktop, divided by the same band with no overlay. 1 = as sharp as without Focal, 0 = no detail left.

## Findings

### 1. The filter works, and it really is graduated ✅
The radius changes smoothly across the screen with no double image. The mask is read the right way up (rows top to bottom).

### 2. The material captures at 1/8 resolution ⚠️
The backdrop's `scale` is **0.125**. Under a uniform blur this can't be seen. Under a gradient, the "sharp" end is soft. Setting `scale` through KVC works:

| Variable blur, radius 30, cubic curve | top band | 2nd | 3rd |
|---|---|---|---|
| scale 0.125 (stock) | 0.43 | 0.25 | 0.25 |
| scale 0.25 | 0.51 | 0.39 | 0.38 |
| scale 0.5 | 0.65 | 0.63 | 0.54 |
| **scale 1** | **0.95** | **0.95** | **0.73** |

The app uses scale 1, and only while a gradient is on.

### 3. The radius needs a cubic curve ✅
A small radius already hides detail. With radius ∝ mask, the screen looks fully blurred a third of the way in. Radius share = (mask alpha)³ gives a ramp that reads as even (powers 1, 2, 3 and 4 were compared).

### 4. The app keeps an alpha mask, boosted ✅
The tint, texture and monochrome must fade out too, but the backdrop's saturation and the tint layer don't follow the blur mask. In the app the view's alpha mask stays, with its alpha ×3 capped at 1: it is opaque wherever the radius is above about 4% of the full radius, so blending happens only where the blur is nil anyway. The tint and texture get the plain gradient as their own masks. With the plain (unboosted) mask, the measured sharpness of the lower half was 0.2–0.5: the double image. Boosted:

| Bottom gradient, reach 100, softness 100, blur 70 | 1 (top) | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 (bottom) |
|---|---|---|---|---|---|---|---|---|---|---|
| Alpha blend only (before) | 0.98 | 0.94 | 0.83 | 0.71 | 0.58 | 0.45 | 0.31 | 0.19 | 0.09 | 0.04 |
| **Graduated (app)** | **1.00** | **0.99** | **0.79** | **0.32** | **0.14** | **0.10** | **0.03** | **0.03** | **0.02** | **0.02** |

### 5. Cost: not measured ⚠️
WindowServer CPU was too noisy to compare: it measured 20–50% with no overlay at all, because of other activity on screen. Nothing suggested a constant extra cost, but GPU use at scale 1 with a large radius hasn't been measured. Check Activity Monitor's GPU history with a gradient on, while scrolling and playing video behind it.

## ADR implications
- **ADR-004** amended: graduated blur uses `variableBlur` on the same backdrop layer, with the same KVC approach, risk and self-check. Without it (no `CAFilter` or no `variableBlur`), the gradient falls back to the alpha blend and logs one warning.
- **ADR-012** (Ambient falloff): the same filter could drive a radius falloff around the focused window, using a mask image with a soft hole instead of an edge strip.

## Testing notes
- `NSScreen.mainScreen` is the screen with **keyboard focus**, not the primary one. Use `NSScreen.screens[0]` to match `screencapture -D1`.
- When measuring, keep the strip clear of windows that sit above the overlay (they stay sharp).
