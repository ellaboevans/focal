# ADR-011: Global hotkeys through OS hotkey registration (no keyboard monitoring)

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle ships rebindable shortcuts: ⌃⌥⌘F toggle, ⌃⌥⌘M mode, ⌃⌥⌘E ignore, ⌃⌥⌘C controls, plus a Settings shortcut. F1–F12 are allowed, and shortcuts can be cleared [04]. Global keyboard monitoring on macOS needs Input Monitoring or Accessibility; hotkey registration does not.

## Decision
- macOS: Carbon event hot-key registration (no permission). Windows: system hotkey registration (no permission).
- **Hold-to-peek**: register the peek hotkey, then poll modifier and key state while it is held, to detect release.
- **Conflict handling**: if registration fails (the combination is taken), show a non-blocking warning and an "unassigned" state in Settings.
- **Defaults**: see doc 04 §4.4. All rebindable, all clearable, F-keys allowed.

## Consequences
- No keystroke data is ever observed beyond our own registered combinations.
- The settings UI needs a shortcut-recorder control (ADR-019).

## Revisit when
- We need key sequences (chords) that registration can't express.
