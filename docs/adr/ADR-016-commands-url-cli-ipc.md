# ADR-016: A single command bus fed by hotkeys, gestures, UI, a URL scheme and a CLI over local IPC (with state read-back)

- **Status**: Accepted, with the Settings process as a required client
- **Date**: 2026-12-05

## Context
Monocle's automation is a fire-and-forget `monocle://` URL scheme with about 26 commands, consumed by Raycast, Shortcuts, AppleScript and the shell [04]. It cannot report state back.

## Decision
- **Command bus**: every input becomes a typed command with a source tag and is processed serially on the core thread.
- **URL scheme** `focal://` (placeholder), path-compatible with Monocle's grammar (`toggle`, `on`, `off`, `mode/...`, `ignore/...`, `blur/{0-100}`, `grain/...`, `grayscale/...`, `tint/color/...`, `tint/opacity/...`, `display/...`, `reveal-all/...`, `settings`, `quit`), plus our extensions (`blurfree/...`, `group/...`, `peek/{s}`, `profile/{name}`). An unknown command shows a brief notification and does nothing.
- **CLI**: the same executable with subcommands. It talks to the running instance over a **Unix domain socket** in the user's application-support directory (macOS) or a **per-user named pipe** with a restrictive ACL (Windows). Request/response is JSON; `status` returns the full state snapshot.
- **Single-instance**: the second launch forwards its URL or arguments to the first through the same IPC channel, then exits.
- **macOS Shortcuts / App Intents**: P2, later.

## Consequences
- Launchers (Raycast, PowerToys Run, Flow Launcher, AutoHotkey, Keyboard Maestro) work out of the box through the URL or CLI.
- IPC is local-only and per-user; no TCP port is opened.

## Revisit when
- We want a network-controllable mode, which is not planned.

## Phase 0 outcome (2026-12-05)
S9 put Settings in a separate process (ADR-033), so the IPC channel is **required**, not just for the CLI:
- Settings reads state, sends live-preview commands and receives changes over the same local socket.
- The overlay process launches the Settings helper and keeps running if Settings crashes.
