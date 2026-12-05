# S3 result: macOS blur radius and saturation

**Question:** can the system material's internal blur radius and saturation be changed, so we get custom blur strength and monochrome without screen capture? Do the changes survive appearance and material changes?

**Answer: yes, with one requirement.** macOS rebuilds the material's backdrop layer on appearance and material changes and restores its defaults, so our values must be **re-applied after every rebuild**. A re-apply takes about 0.2 ms. Tested 2026-12-05 on macOS 27.2.1, full-screen UI material, release build, Prohibited activation policy (ADR-033).

## What's inside the material (layer dump)

    NSViewBackingLayer "NSVisualEffectView"
    └─ CALayer "kCUIVariantFullScreenUIMaterial"
       ├─ CABackdropLayer "backdrop"
       │    filters: sdrNormalize
       │             gaussianBlur   inputRadius = 30, inputNormalizeEdges = 1, inputQuality = default, ...
       │             colorSaturate  inputAmount = 1.8 (dark) / 1.9 (light)
       ├─ CALayer "fill"   background: grey 0.157 at 50% alpha   ← the heavy darkening seen in S1
       ├─ CALayer "tone"   background: grey 0.095, compositing filter lightenBlendMode
       └─ CAChameleonLayer "Chameleon"  opacity 0.05

Run `s3-blur-radius-saturation dump [material]` to print this tree on another macOS version.

## How values are set
Public key-value coding on the backdrop layer, `setValue:forKeyPath:`:
- `filters.gaussianBlur.inputRadius` sets the blur radius (points)
- `filters.colorSaturate.inputAmount` sets saturation (0 = monochrome, 1 = original, Apple default 1.8–1.9)
- `fill` and `tone` layer **opacity** removes the material's own darkening, so tint can be entirely ours.

The methods are public, but the layer names, filter names and keys are **undocumented internals**. That is the risk ADR-004 anticipated.

## Findings

| Check | Result |
|---|---|
| Radius and saturation can be written and read back | ✅ Values stick (unchanged 0.8 s later) |
| Visible effect | ✅ Radius 4 = light blur; 30 = default; 80 = near-uniform; saturation 0 = full monochrome (screenshots) |
| Blur-free monochrome (radius 0.5, saturation 0) | ✅ Background stays readable but grey, the "classic dimmed" look of Monocle's blur-free mode |
| Remove the material's darkening (fill/tone opacity 0) | ✅ Pure blur in true colour, no grey veil |
| Survives an **appearance change** (dark ↔ light) | ❌ The backdrop layer is **replaced** (new object) and defaults return (radius 30, saturation 1.9 light) |
| Survives a **material change** | ❌ Replaced again, defaults again |
| Re-apply after a rebuild | ✅ A watchdog that compares the backdrop layer's identity every 250 ms re-applied in **about 0.2 ms**. Values then survived both the appearance flip and the material change. |
| Menu bar and Dock unaffected | ✅ |

Screenshots of these runs are kept out of git because they show the user's screen.

## What this confirms or changes
- **ADR-004** confirmed: the "public material + internal filter tweak" option works and needs no permissions. Implementation requirements:
  1. **Self-check** at start-up and after each rebuild: the `backdrop` layer and both filters must exist. Otherwise disable the advanced module (fallback: stock material + our tint), as ADR-004 says.
  2. **Re-apply on rebuild.** The product should hook rebuilds **synchronously**, not with a 250 ms poll, which could show the stock look for up to a quarter-second. The hook can be a view subclass reacting to appearance changes and layout, or observing the material layer's sublayers. Keep a slow watchdog as a safety net.
  3. Keep a radius **≥ 0.5** for blur-free mode. Radius exactly 0 was not tested; terminals report a "0 disables blur permanently" bug with a different private call. Blur-free can also hide the backdrop layer instead.
- **ADR-014** refinements:
  - Neutralise the material's `fill`/`tone` layers and draw our own tint layer, so every material looks the same and tint is fully ours.
  - Map monochrome 0–100 to saturation from Apple's base (about 1.8) down to 0, so the default look stays as vivid as stock.
  - Effective radius range to expose: about 0.5–80 pt.
- **ADR-032**: a light/dark switch triggers a rebuild, so it is one of the events the re-apply hook must cover.

## Not covered here (later work)
- GPU cost by radius (larger radii cost more). Measure in the performance pass (ADR-024).
- Spaces switching and Reduce Transparency with tweaked values: manual check, below.
- Other materials (HUD, menu, under-window) and older macOS (14.6, 15, 26): `dump` shows whether the same structure exists.

## Manual check (to run by hand)
`S3_WATCH=1 spikes/s3-blur-radius-saturation/target/release/s3-blur-radius-saturation set 12 0`. The overlay lasts about 3.5 s on the display with the focused window. Within that time:
1. Switch Spaces. The grey 12 pt blur should persist.
2. Optional: turn on Reduce Transparency first (System Settings → Accessibility → Display) and run it. Expect a flat grey; this is the fallback case for ADR-032.
