# ADR-001: Native platform shells around a shared core (no cross-platform UI runtime for the overlay)

- **Status**: Accepted (macOS shell proven in S1–S4, S8, S9; Windows shell to be confirmed in S5–S7)
- **Date**: 2026-12-05

## Context
The product's value is in **OS compositor integration**: behind-window blur materials on macOS, DWM backdrops and z-order on Windows, click-through non-activating windows, all-Spaces behaviour, and window-list and foreground hooks [06, 07]. Its logic (modes, rules, gestures, commands, settings) is identical across platforms. Monocle itself is a native AppKit app with a hacked visual-effect view [06].

## Options considered
1. **Electron / Tauri / Flutter for everything.** Pros: one UI codebase. Cons: their windows are not built for compositor-material overlays; a webview per display costs memory; you end up writing native plugins for every important piece anyway; idle cost is higher (Monocle's idle budget is about 1.8% CPU).
2. **Two fully separate native apps** (Swift + C#). Pros: best platform fit; mature UI kits. Cons: logic is duplicated twice (state machine, rules, gestures, URL parser, settings migration), and behaviour drifts.
3. **Shared platform-neutral core + thin native adapters per OS.** Pros: one implementation of the behaviour, testable without an OS; adapters stay small. Cons: needs an FFI or single-language strategy (ADR-002); two adapter codebases to maintain.

## Decision
Option 3. The core owns behaviour. Adapters only observe the OS and render overlays.

## Consequences
- The core must expose a narrow, data-only interface: a stream of events in (focus, displays, input, environment) and render plans out [08 §8.3].
- Overlay code is written twice, by design.
- The settings UI is a separate decision (ADR-019).

## Revisit when
- One platform is dropped, or a cross-platform toolkit gains first-class support for compositor backdrops on click-through overlay windows.

## Phase 0 outcome (2026-12-05)
The macOS adapter needs, and has now exercised in objc2, every piece:
- overlay windows and materials
- the window list
- cross-process ordering
- backdrop-filter key-value coding
- a status item and menu
- process launch

The shared core stays platform-free (S8's detector is already a pure Rust module with unit tests). Windows (windows-rs tray and overlay) is confirmed in S5–S7.
