# ADR-031: Local-only structured logging and a diagnostics bundle

- **Status**: Accepted (design decision; no spike needed, revisit as stated below)
- **Date**: 2026-12-05

## Context
Overlay bugs (stuck overlays, the wrong window sharp, a display not blurred) are hard to reproduce. Monocle's Ideas/Issues button sends users to the developer [02]. We have no network (ADR-026).

## Decision
- Structured logs (level, timestamp, component) to a rotating file in the per-user log folder (5 × 2 MB). Default level: info. Debug can be toggled live through the CLI.
- Logged events: focus changes (app identity + window rectangles, **no titles**), rule outcomes, render plans (summarised), environment events, flag self-disables, timing of rebuilds.
- `focal diagnose` (CLI) writes a local bundle: recent logs, effective settings, display topology, OS version, and a timeline of the last 200 events.
- No screenshots in diagnostics by default.

## Consequences
- Window titles and screen contents are never logged. Logs contain app identifiers and geometry only.

## Revisit when
- Logs prove insufficient to diagnose a recurring bug.
