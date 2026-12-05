# ADR-032: Respect system accessibility and appearance settings

- **Status**: Proposed (waiting on the Reduce Transparency checks from S1/S3)
- **Date**: 2026-12-05

## Context
System materials render gray with Reduce Transparency [01]. DeskBlur detects this and suggests dim-only [05]. Users with vestibular sensitivities rely on Reduce Motion. HazeOver and DeskBlur keep separate light and dark settings [05].

## Decision
- **Reduce Transparency (macOS) / Transparency effects off (Windows)**: auto blur-free with tint. Settings explains why blur is unavailable.
- **Reduce Motion / animations off**: short cross-fades only (ADR-023).
- **Increase Contrast / high contrast themes**: raise the tint opacity floor slightly and disable grain, so the focused window's edges stay distinguishable.
- **Light/Dark**: optional separate effect profiles, switched automatically (ADR-014).
- The settings UI is keyboard-navigable and labelled for screen readers (Slint accessibility support, verified in spike S9).
- A **panic shortcut** (for example, pressing the toggle hotkey three times quickly) always forces Off and clears Peek and Suspended states.

## Consequences
- The environment watcher (ADR-021) must observe these settings live.

## Revisit when
- New OS accessibility settings affect compositing.
