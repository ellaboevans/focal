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
