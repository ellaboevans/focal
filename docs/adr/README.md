# Architecture Decision Records: index

ADRs start as **Proposed** and move to **Accepted** once the Phase 0 spikes (see `../09-roadmap.md`) confirm them. ADR-000 describes the format.

**Phase 0 status (2026-12-05):** the macOS spikes are complete.
- **Accepted:** 26 ADRs. 14 were confirmed by spikes, with what changed recorded in a "Phase 0 outcome" section (or, for 019 and 033, an "Update after spike" section). 12 are design decisions that no spike tests.
- **Proposed:** 7. Five wait on the Windows spikes (006, 007, 008, 024, 025). Two wait on manual macOS checks (028 Spaces/full-screen, 032 Reduce Transparency, which is built and needs a check with the setting on).

| # | Title | Area | Depends on spike | Status |
|---|---|---|---|---|
| 000 | Template and conventions | Process | — | — |
| 001 | Native platform shells around a shared core | Architecture | S9 | Accepted |
| 002 | Rust for the core and both adapters | Technology | S9 | Accepted |
| 003 | macOS overlay placement: order below by default, cut-out mask as fallback | macOS rendering | S2, S4 | Accepted |
| 004 | macOS blur through system material; advanced radius/saturation module | macOS rendering | S1, S3 | Accepted |
| 005 | macOS focus tracking without Accessibility (opt-in precision mode) | macOS observation | S2 | Accepted |
| 006 | Windows overlay z-order insertion below foreground | Windows rendering | S5 | Proposed |
| 007 | Windows blur tiers (Acrylic / capture) and Windows 11 22H2 minimum | Windows rendering | S6, S7 | Proposed |
| 008 | Windows focus tracking with WinEvent hooks | Windows observation | S5 | Proposed |
| 009 | Zero-permission core; opt-in capabilities | Security/privacy | — | Accepted |
| 010 | Cursor-shake detection algorithm | Input | S8 | Accepted |
| 011 | Global hotkeys via OS registration | Input | — | Accepted |
| 012 | Focus modes: Ambient (falloff) and Deep | Behaviour | — | Accepted |
| 013 | Multi-display model and topology rebuild | Behaviour | — | Accepted |
| 014 | Effects pipeline order and 0–100 parameter semantics | Rendering | — | Accepted |
| 015 | Rules engine precedence (Ignore > Pin > Group > App-wide) | Behaviour | — | Accepted |
| 016 | Command bus, URL scheme, CLI over local IPC | Automation | — | Accepted |
| 017 | Settings in a versioned, hot-reloaded TOML file | Data | — | Accepted |
| 018 | Menu-bar/tray UX and state icons | UI | — | Accepted |
| 019 | Settings window in Slint (fallback egui) | UI technology | S9 (done on macOS) | Superseded by 034 |
| 020 | Optional Dock/menu-bar/taskbar auto-hide, always restored | Environment | — | Accepted |
| 021 | Environment changes: suspend → rebuild → resume | Reliability | — | Accepted |
| 022 | Peek mechanisms sharing one state | Behaviour | S8 | Accepted |
| 023 | Compositor-driven animations, Reduce Motion aware | Rendering | — | Accepted |
| 024 | Performance and power budget with a degradation ladder | Performance | S7 | Proposed |
| 025 | Personal distribution and signing | Delivery | S7 | Proposed |
| 026 | No network, licensing, telemetry or auto-update | Privacy | — | Accepted (update checks superseded by 036) |
| 027 | Overlay visible to screen sharing by default | Behaviour | — | Accepted (the option to leave it out built on macOS and Windows, tested on macOS 27.2.1 and Windows 11) |
| 028 | macOS Stage Manager, Spaces, full-screen handling | macOS | S1 | Proposed |
| 029 | Own name, icon and code: functional equivalence only | Legal/IP | — | Accepted |
| 030 | Feature flags for experimental and fragile features | Process | — | Accepted |
| 031 | Local-only logging and diagnostics | Operations | — | Accepted |
| 032 | Respect accessibility and appearance settings | Accessibility | S9 | Proposed |
| 033 | The overlay process never activates (Prohibited activation policy) | macOS | S2 (done), S9 (done: separate Settings process) | Accepted (Settings part superseded by 034) |
| 034 | Settings live in a native glass panel in the overlay process | macOS UI | — | Accepted |
| 035 | An opt-in strip of the apps behind the blur, not window thumbnails | macOS UI | — | Accepted (amended: on by default) |
| 036 | Updates through Sparkle, with gentle reminders | Delivery | Local feed test | Accepted (Mac; supersedes 026's "no update checks") |
| 037 | Control from a phone on the same network, paired by QR code | Inputs | Real phones | Proposed (Mac built; partly supersedes 016) |
| 038 | Guest Lock: a privacy lock for trusted guests, not a security boundary | Inputs / rendering | S11 (guest-lock) | Proposed (Mac Basic lock built; amends 003, 005, 009, 016, 037) |
| 039 | Choose which screens Focal blurs | Product | — | Proposed |
| 040 | A privacy curtain that hides everything with one shortcut | Product | — | Proposed |
| 041 | Saved looks, named sets of the look settings | Product | — | Proposed |
| 042 | Hide part of a window | Product | — | Proposed |
| 043 | Focus sessions, the blur on for a set time | Product | — | Proposed (amends 038: its time limit counts sleep) |
| 044 | An experimental onlooker guard, from the built-in camera | Product / privacy | S13 (onlooker-guard), S14 (onlooker-guard-windows) | Proposed (experimental, ADR-030; macOS and Windows) |

## Decision map (how the ADRs relate)
- **Foundation**: 001 → 002 → 019.
- **macOS rendering path**: 003 + 004 + 005 + 028 + 033.
- **Windows rendering path**: 006 + 007 + 008.
- **Shared behaviour**: 012, 013, 014, 015, 022, 023 feed the render planner described in `../08-architecture.md`.
- **Inputs**: 010, 011, 016, 018, 037 feed the command bus.
- **Guest Lock**: 038, on 003 (overlays), 009 (permissions), 016 and 037 (commands refused during a lock), 033.
- **Displays**: 039, on 013 (what stays sharp) and 038 (a lock blurs every screen).
- **Privacy**: 040 (the curtain, drawn as 038 draws a lock with nothing locked), 041 (saved looks), 042 (hidden parts, patches ordered above a window as 038's catchers are) and 027 (Presenter Mode, a built-in look; leaving the blur out of captures, which the privacy modes overrule).
- **Cross-cutting**: 009, 020, 021, 024, 026, 027, 030, 031, 032.
- **macOS UI**: 034, 035 (the strip follows 009 and 033).
- **Delivery and legal**: 025, 029, 036 (updates; replaces part of 026).
