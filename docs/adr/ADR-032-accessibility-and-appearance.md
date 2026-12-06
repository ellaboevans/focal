# ADR-032: Respect system accessibility and appearance settings

- **Status**: Proposed (built on macOS on 2026-12-06; waiting on a manual check with Reduce Transparency on)
- **Date**: 2026-12-05

## Context
System materials render gray with Reduce Transparency [01]. DeskBlur detects this and suggests dim-only [05]. Users with vestibular sensitivities rely on Reduce Motion. HazeOver and DeskBlur keep separate light and dark settings [05].

## Decision
- **Reduce Transparency (macOS) / Transparency effects off (Windows)**: auto blur-free with tint. Settings explains why blur is unavailable.
- **Reduce Motion / animations off**: short cross-fades only (ADR-023).
- **Increase Contrast / high contrast themes**: raise the tint opacity floor slightly and disable grain, so the focused window's edges stay distinguishable.
- **Light/Dark**: optional separate effect profiles, switched automatically (ADR-014).
- The settings UI is keyboard-navigable and labelled for screen readers. Since ADR-034 that is the native glass panel; VoiceOver was checked on 2026-12-06.
- A **panic shortcut** (for example, pressing the toggle hotkey three times quickly) always forces Off and clears Peek and Suspended states.

## Consequences
- The environment watcher (ADR-021) must observe these settings live.

## Implementation (macOS)
- `focal_core::plan::Environment` holds Reduce Transparency and Increase Contrast. `Engine::plan` passes the effect through `Environment::adapt`, which leaves settings.toml alone:
  - Reduce Transparency: blur-free, tint opacity at least 0.3.
  - Increase Contrast: tint opacity at least 0.12, no texture.
- The app reads both at launch and again on `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`.
- While Reduce Transparency is on, the status reads "Tint is on: Reduce Transparency stops the blur". The panel's Blur slider is disabled, and More shows Blur-free on and locked, captioned "On while Reduce Transparency is on".
- Reduce Motion: the panel's page switches, open and close animations, and the segment thumb all change at once.
- Light/dark looks are built (below). Not built yet: the panic shortcut.

## Revisit when
- New OS accessibility settings affect compositing.

## Light/dark looks, built on macOS (2026-12-06)
- **Settings**: `general.dark_look` turns on a separate look for dark mode, `[dark]`, with the same keys as `[effect]`.
  - Turning it on copies the current look, so nothing changes until it's edited.
  - The file gets a `[dark]` table only once the dark look is in use. The gradient, gestures and everything else stay shared.
- **Drawing**: `Environment.dark` carries the system appearance. The adapter reads `NSApp.effectiveAppearance` at launch and again on `AppleInterfaceThemeChangedNotification`, which covers scheduled and automatic switches too. `Engine::plan` draws `[dark]`, with its own resolved tint, when `Settings::dark_look_in_use`.
- **Editing**: the panel, URLs and CLI edit `Settings::editing_view`, where `effect` is the look in use. `Settings::from_view` puts the edit back, so changes made in dark mode change only the dark look.
  - The Look card's switch, "A look for dark mode", is captioned with the look being edited.
  - `dark-look/on|off|toggle` works as a URL and CLI command.
  - The status JSON shows the look in use and `dark_look`.
