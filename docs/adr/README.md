# Architecture Decision Records: index

All ADRs are **Proposed** until the Phase 0 spikes (see `../09-roadmap.md`) confirm them. ADR-000 describes the format.

| # | Title | Area | Depends on spike |
|---|---|---|---|
| 000 | Template and conventions | Process | — |
| 001 | Native platform shells around a shared core | Architecture | S9 |
| 002 | Rust for the core and both adapters | Technology | S9 |
| 003 | macOS overlay placement by cut-out mask (S4 update: hybrid, order-below by default) | macOS rendering | S2, S4 |
| 004 | macOS blur through system material; advanced radius/saturation module | macOS rendering | S1, S3 |
| 005 | macOS focus tracking without Accessibility (opt-in precision mode) | macOS observation | S2 |
| 006 | Windows overlay z-order insertion below foreground | Windows rendering | S5 |
| 007 | Windows blur tiers (Acrylic / capture) and Windows 11 22H2 minimum | Windows rendering | S6, S7 |
| 008 | Windows focus tracking with WinEvent hooks | Windows observation | S5 |
| 009 | Zero-permission core; opt-in capabilities | Security/privacy | — |
| 010 | Cursor-shake detection algorithm | Input | S8 |
| 011 | Global hotkeys via OS registration | Input | — |
| 012 | Focus modes: Ambient (falloff) and Deep | Behaviour | — |
| 013 | Multi-display model and topology rebuild | Behaviour | — |
| 014 | Effects pipeline order and 0–100 parameter semantics | Rendering | — |
| 015 | Rules engine precedence (Ignore > Pin > Group > App-wide) | Behaviour | — |
| 016 | Command bus, URL scheme, CLI over local IPC | Automation | — |
| 017 | Settings in a versioned, hot-reloaded TOML file | Data | — |
| 018 | Menu-bar/tray UX and state icons | UI | — |
| 019 | Settings window in Slint (fallback egui) | UI technology | S9 (done on macOS) |
| 020 | Optional Dock/menu-bar/taskbar auto-hide, always restored | Environment | — |
| 021 | Environment changes: suspend → rebuild → resume | Reliability | — |
| 022 | Peek mechanisms sharing one state | Behaviour | S8 |
| 023 | Compositor-driven animations, Reduce Motion aware | Rendering | — |
| 024 | Performance and power budget with a degradation ladder | Performance | S7 |
| 025 | Personal distribution and signing | Delivery | S7 |
| 026 | No network, licensing, telemetry or auto-update | Privacy | — |
| 027 | Overlay visible to screen sharing by default | Behaviour | — |
| 028 | macOS Stage Manager, Spaces, full-screen handling | macOS | S1 |
| 029 | Own name, icon and code: functional equivalence only | Legal/IP | — |
| 030 | Feature flags for experimental and fragile features | Process | — |
| 031 | Local-only logging and diagnostics | Operations | — |
| 032 | Respect accessibility and appearance settings | Accessibility | S9 |
| 033 | The overlay process never activates (Prohibited activation policy) | macOS | S2 (done), S9 (done: separate Settings process) |

## Decision map (how the ADRs relate)
- **Foundation**: 001 → 002 → 019.
- **macOS rendering path**: 003 + 004 + 005 + 028 + 033.
- **Windows rendering path**: 006 + 007 + 008.
- **Shared behaviour**: 012, 013, 014, 015, 022, 023 feed the render planner described in `../08-architecture.md`.
- **Inputs**: 010, 011, 016, 018 feed the command bus.
- **Cross-cutting**: 009, 020, 021, 024, 026, 027, 030, 031, 032.
- **Delivery and legal**: 025, 029.
