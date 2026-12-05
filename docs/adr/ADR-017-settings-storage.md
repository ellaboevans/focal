# ADR-017: Settings in one human-editable, versioned TOML file with hot reload

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Monocle stores settings in standard user defaults plus a shared group container [06]. For a personal, cross-platform tool, an editable file that can be version-controlled (for example in a dotfiles repo) and shared between Mac and Windows is more useful.

## Options considered
1. Platform-native stores (macOS defaults / Windows registry). Native, but differs per OS and is hard to diff or sync.
2. JSON file. Universal, but no comments.
3. **TOML file**. Comments allowed, human-friendly, good Rust support.

## Decision
Option 3. Path: the platform's standard per-user config location (macOS Application Support; Windows %APPDATA%), in a `focal/` folder.
- A top-level **schema version** with forward migrations; unknown keys are kept but ignored (for older or newer builds).
- **Hot reload**: watch the file, then validate. If valid, apply. If invalid, keep the last good config and show the error in the tray tooltip and Settings.
- The settings UI writes atomically (temp file, then rename) and preserves comments where feasible.
- Platform-specific sections (`[macos]`, `[windows]`) let one file serve both machines.
- Runtime state (on/off, pinned windows) is **not** stored in the settings file. It goes in a separate small state file.

## Consequences
- The CLI can print the effective config, and validation errors give file positions.

## Revisit when
- Settings sync across machines becomes a goal (it could be file sync of this same file).
