# ADR-016: A single command bus fed by hotkeys, gestures, UI, a URL scheme and a CLI over local IPC (with state read-back)

- **Status**: Accepted. Built on macOS on 2026-12-06 (see Implementation). "No TCP port is opened" partly superseded by ADR-037 (an opt-in phone remote on the local network)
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

## Superseded by ADR-034 (2026-12-06)
Settings is now a panel inside the Focal process, so it no longer needs the IPC channel. The channel exists for the command line.

## Implementation (macOS, 2026-12-06)
- **Grammar**: `focal_core::remote::parse` is shared by URLs and the CLI. It parses Monocle's paths `toggle`, `on`, `off`, `ignore`, `unignore`, `ignore/toggle`, `blur/{pct}`, `grain/{pct}`, `grayscale/on|off|toggle|{pct}`, `tint/color/{preset|system|RRGGBB}`, `tint/opacity/{pct}`, `mode/ambient|deep|toggle`, `settings` and `quit`. It adds `blurfree/…`, `texture/{name}[/{pct}]`, `gradient/{edge|off}`, `peek/{seconds}`, `ignore/{bundle-id}`, `unignore/{bundle-id}` and `status`.
  - `reveal-all/on|off|toggle` (also `app-wide/…`) switches App-wide focus.
  - `display/…` and `check-updates` are refused by name.
  - `group/…` and `profile/…` wait for those features.
- **URL scheme**: `CFBundleURLTypes` registers `focal`. URLs arrive as `kAEGetURL` Apple events, with a handler registered before the app runs, so a URL that launches Focal is still handled. This works with `LSBackgroundOnly`.
- **Socket**: `~/Library/Application Support/Focal/focal.sock`, mode 0600.
  - It is replaced at launch; the single-instance lock makes that safe.
  - A thread accepts connections. Each request runs on the main thread (`dispatch_sync`), and the state after it is the reply.
  - The protocol is one JSON line each way: `{"command":"blur/40"}`, then `{"ok":true,"status":{…}}` or `{"ok":false,"error":"…"}`. `quit` replies before it exits.
- **CLI**: the `focal` binary run with arguments; with none it starts Focal.
  - `focal blur 40` joins its words with `/`.
  - `focal status` prints the JSON, and `focal get effect.blur` prints one value from it. Other commands print nothing on success.
  - It validates commands before connecting. Exit codes: 2 for a bad command, 1 when Focal isn't running or refuses.
  - `install-app.sh` links it into `~/.local/bin` when that folder is on PATH.
- **Deviation**: an unknown URL is logged, not shown as a notification, because Focal has no notifications yet.
- **Single instance**: a second launch with no arguments still exits on the lock; launching from a URL needs no forwarding, because LaunchServices sends the event to the running copy.
