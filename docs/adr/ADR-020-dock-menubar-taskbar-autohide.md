# ADR-020: Optional auto-hide of the Dock/menu bar (macOS) and taskbar (Windows) during focus, always restored

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle can auto-hide the Dock and menu bar in focus mode (experimental in 1.1, improved in 3.5). It is the only feature that needs a permission (Automation) [02, 06]. These system UI elements sit above the overlay, so they stay sharp and distracting.

## Options considered
1. **Change the system auto-hide preferences** (Dock and menu bar through System Events on macOS; the taskbar app-bar auto-hide state on Windows), and restore them afterwards.
2. **Cover them with our overlay** at a higher window level. They are still interactive underneath, but blurred. On macOS the menu bar and Dock levels are higher than normal; covering them conflicts with "click-through" expectations and with system security UI.
3. Presentation options that hide the Dock and menu bar. These only work while *our* app is active, so they are useless for an agent overlay.

## Decision
Option 1, opt-in, off by default.
- Record the user's **original** settings before changing anything. Restore them on focus-off, on quit, on crash-recovery at next launch (a persisted "dirty" flag), and on uninstall instructions.
- macOS: prompt for Automation (System Events) with a clear explanation.
- Windows: use the documented app-bar state message for the taskbar. No permission needed.

## Consequences
- This setting really changes a system preference, so a crash between change and restore leaves it changed until next launch. The dirty flag handles that.
- Animations of the Dock and taskbar hiding are system-controlled.

## Revisit when
- macOS offers a per-app, non-persistent way to hide the menu bar for agents.
