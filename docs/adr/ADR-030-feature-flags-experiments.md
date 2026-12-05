# ADR-030: Feature flags for experimental and fragile capabilities

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle shipped several "experimental" features (overlay opacity, Dock hiding, window transitions, same-app windows, GIF tool). Some were promoted and one was removed [03]. Our riskiest pieces (private macOS material tweaks, Windows Tier B, multi-window z-order raising) need kill switches.

## Decision
- An `[experimental]` section in the settings file and an "Experimental" settings tab, with each flag described.
- Flags at launch: `macos_material_tweaks` (default on, self-checking), `macos_order_relative` (off; ADR-003 option 2), `windows_tier_b` (off), `windows_raise_group_windows` (off; ADR-006), `win10_accent_policy` (off; unsupported), `hover_unblur` (off), `cursor_reveal` (on).
- A flag that self-disables after a failure records why in the log and shows it in Settings.

## Consequences
- Code paths for flagged features must be isolated, so turning them off returns exactly to the baseline behaviour.

## Revisit when
- A flag has been stable for about 3 months. Then remove the flag and keep the feature.
