# ADR-015: Rules engine with explicit precedence. Ignore > Pin > Group > App-wide > Default

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle has ignored apps (Finder by default), App Groups (apps sharing focus), and App-wide focus (all windows of the active app stay sharp) [02]. PowerDimmer pins individual windows [05]. DeskBlur has per-app intensity and exceptions [05].

## Decision
**App identity**: the macOS bundle identifier; on Windows, the AppUserModelID when available, otherwise the normalised executable path.

**Evaluation for the focused app A**, in order:
1. **Ignore**: if A is ignored → **bypass** (no overlay on A's display in Per-screen mode, or anywhere in Global mode).
2. **Desktop focus**: if the focus is the desktop (Finder desktop or Explorer desktop/taskbar) → suspend (configurable).
3. **Clear set**: start with the focused window.
4. **Pins**: add user-pinned windows (session-scoped, P2).
5. **Groups**: if A belongs to any group, add the front-most window of every other member app that is visible on the same display (or every visible window if app-wide focus is on).
6. **App-wide**: if on, add every visible window of A (and of group members).
7. **Per-app effect override**: if A has an effect profile, apply it to this plan.

**Defaults**: Finder (macOS) and the Explorer desktop shell (Windows) are ignored, matching Monocle's default.

## Consequences
- The rules engine is pure and table-tested.
- The settings UI has a "Rules" page: Ignored apps (multi-select picker), Groups (named lists), App-wide toggle, per-app overrides.

## Revisit when
- Groups need per-window rather than per-app membership.

## Desktop focus, built on macOS (2026-12-06)
Without Accessibility access, Focal can't ask Finder whether its desktop has focus. Instead it watches clicks:
- **Hit test**: a global mouse-down monitor needs no permission. On a left or right click, the adapter reads the window list off the main thread (`windowlist::hit_test`).
  - The click is a desktop click when no window at the normal level or above is under it; the wallpaper and desktop icons sit below that level.
  - A click on a normal window ends the desktop focus. A click on the menu bar, the Dock or a menu leaves it alone.
- **How long it lasts**: `focal_core::desktop::DesktopFocus` keeps the focus while Finder is in front with the same front window it had at the click. Pressing Cmd-N, cycling Finder windows or switching to another app ends it, and it doesn't come back. Finder gets two seconds to come to the front after the click.
- **Planner**: after the ignore rule, `Bypass::Desktop` hides the overlays. The status reads "Paused: showing the desktop".
- **Setting**: `gestures.reveal_desktop`, on by default. In the panel it's More › Gestures › "Click the desktop to see it".
- **Defaults**: Finder stays ignored by default, as in Monocle. With Finder ignored, its bypass comes first, so desktop focus only matters once Finder is removed from the list. It then lets Finder's own windows keep the blur behind them while a click on the desktop still clears it.
