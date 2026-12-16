# ADR-041: Saved looks, named sets of the look settings

- **Status**: Proposed (built on macOS and Windows in #78 and #80; run by the owner on both)
- **Date**: 2026-12-16

## Context
People set Focal up differently for reading, a film or a call, and moved several sliders each time they switched. ADR-027's "presenter profile" also needed a way to apply a whole set of look settings at once and put the old ones back. Both are the same thing: a named set of look settings.

## Options considered
1. **Profiles of the whole settings file.** Simple to store, but switching would also swap ignored apps, groups, pins and shortcuts, which people expect to stay put.
2. **Named looks holding only what changes how the blur looks and where it goes,** applied as an ordinary settings change.
3. **Looks that remember which one was applied** and track it as a mode. Moving a slider would then leave Focal "in" a look whose values no longer match.

## Decision
Option 2.
- **What a look holds:** `[effect]`, `[dark]` when dark mode has a look of its own, `[gradient]`, `displays.blur_on` and `chosen`, `rules.app_wide` and `general.app_strip`. Never ignored apps, groups, pins, shortcuts, Guest Lock's settings or `displays.mode`.
- **Applying a look** is a settings change like any other: it fades, is saved to the file and is refused during a guest lock.
- **The look in use** is the one whose values the settings match exactly. Nothing records which look was applied, so moving a slider clears the tick (not option 3).
- **Names** are trimmed, single-spaced, at most 40 characters and unique whatever their case. A hand-edited file is repaired, never trimmed: a clashing name is renamed ("warm 2"), out-of-range values are clamped, each with a warning in the log.
- **File.** `[[looks]]` tables with `[looks.effect]`, `[looks.gradient]` and `[looks.dark]` sub-tables using the main file's keys. The file version stays 1: older versions ignore the tables and keep them when they save (a test simulates this). Each look keeps its own table across updates and renames, so comments survive. Nothing is written until the first look is saved.
- **Shortcuts.** Optional, per look, in `[hotkeys] looks = { "Warm" = "ctrl+alt+cmd+1" }`. Refused if Focal, Guest Lock or another look has it, or if it is a known system shortcut (`hotkey::reserved`, per platform).
- **Built-in looks** (`looks::built_in()`) are listed first, never written to the file, refuse Update, Rename and Delete, and reserve their names. Presenter Mode's "Presenting" is the first (ADR-027).
- **Where:** a Looks submenu in the menu and tray (with Save Current Look…), a Saved Looks card in More settings on the Mac and a Saved looks page in Settings on Windows, a Looks tile in the Mac's panel, a card and a tile on the phone, `focal looks`, `focal look <name>`, `focal look save|update|delete|rename|shortcut …`, the same as `focal://look/…` URLs, and `look` and `looks` in `focal status`.
- **Focal ships with no looks.**

## Consequences
- Switching looks never touches what stays sharp, what is ignored or how Focal is controlled.
- A look applied and then nudged is no longer "in use"; saving it again (Update) is how to keep the change.
- Focal can't know when another app holds a look's shortcut; registration then fails quietly, as for Focal's own shortcuts.

## Revisit when
- People want looks to include rules (ignored apps, groups), or to switch looks automatically by app, time or screen.
