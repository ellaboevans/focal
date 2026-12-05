# ADR-018: Menu-bar / tray icon as the primary UI, with state icons and a configurable click action

- **Status**: Proposed
- **Date**: 2026-12-05

## Context
Monocle is a menu-bar agent with state icons (on, off, Excluded, Gradient), a configurable left-click (toggle or settings), Control-click as right-click, and Shift-click to switch mode [02].

## Decision
- macOS: an agent (accessory) app with a status item and no Dock icon. Windows: a tray icon (notification area).
- **Icons**: Off, On-Deep, On-Ambient, Excluded (focused app ignored), Peeking, Suspended (warning badge, with a tooltip giving the reason, for example "Battery Saver: blur unavailable"). Monochrome template icons that adapt to light and dark.
- **Left-click**: configurable (toggle | open menu | open settings). Default: toggle.
- **Right-click / Control-click**: menu with On/Off, Mode, quick sliders (blur, tint opacity), "Ignore <current app>", "Add <current app> to group…", Display mode, Profiles, Settings…, Quit.
- **Shift-click**: switch mode.
- Optional floating **quick-controls HUD** (P2), our take on Monocle's "Toggle Controls" (⌃⌥⌘C).

## Consequences
- The Windows tray menu needs custom drawing for sliders. The P1 alternative is a small flyout window.

## Revisit when
- The macOS menu bar is auto-hidden by our own feature (ADR-020). Keep a hotkey for the menu in that case.
