# ADR-018: Menu-bar / tray icon as the primary UI, with state icons and a configurable click action

- **Status**: Accepted (S9) with amendments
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

## Phase 0 outcome (2026-12-05)
- macOS: the app is **Prohibited**, not Accessory (ADR-033). Its status item works there (S9). The item is drawn by the system outside our process and follows the active display's menu bar.
- **Settings** is a separate helper app. While it is open, it has its own menu bar, and a Dock icon unless it is made Accessory.
- **Left-click toggles, right-click opens the menu** is not tested yet: S9 attached the menu to the item, so every click opens the menu. Phase 1 must handle the button action itself and pop up the menu on right-click or Control-click.
