# ADR-009: Zero-permission core; every elevated capability is opt-in and explained

- **Status**: Accepted (S1–S4, S8, S9: no permission prompts)
- **Date**: 2026-12-05

## Context
Monocle's headline trust feature is "no Screen Recording, no Accessibility" [01, 06]. It asks for Automation only for Dock/menu-bar hiding. HazeOver makes Accessibility optional for accuracy [05].

## Decision
| Capability | macOS permission | Windows equivalent | Default |
|---|---|---|---|
| Core blur, tint, rules, gestures, hotkeys | None | None | On |
| Precision tracking (ADR-005) | Accessibility | n/a | Off |
| Dock/menu-bar auto-hide (ADR-020) | Automation (System Events) | None (app-bar message) | Off |
| Tier B effects (ADR-007) | n/a | None formally; screen pixels are read in-process | Off |
| Advanced macOS material tweaks (ADR-004) | None (private API) | n/a | On, self-checking |

Each opt-in shows a one-screen explanation: what it enables, what is accessed, and that nothing leaves the machine.

## Consequences
- The app must work fully with every opt-in declined.
- No network entitlement or capability is needed at all (ADR-026).

## Revisit when
- An OS update adds a prompt to an API we rely on (for example, if macOS starts gating window-list bounds).

## Phase 0 outcome (2026-12-05)
Across S1–S4, S8 and S9, the unified log showed only the silent `preflight=yes` Input Monitoring checks that every AppKit app makes. The only prompts seen came from the test harness's screenshots, attributed to the terminal. The core (blur, cut-out, ordering, backdrop tweaks, pointer polling, status item, a separate Settings process) needs no permission.
