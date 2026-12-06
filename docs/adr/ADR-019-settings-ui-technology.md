# ADR-019: Settings window in a cross-platform Rust UI toolkit (Slint), separate from the overlay layer

- **Status**: Superseded by ADR-034 (2026-12-06): settings moved to a native glass panel, and the Slint crate was removed
- **Date**: 2026-12-05

## Context
The settings window is ordinary UI: sliders, pickers, shortcut recorder, app lists, colour picker. It is opened rarely and has no compositor tricks. Monocle invests in a "native macOS feel" [03]. For a personal tool, one UI implementation matters more than pixel-perfect native looks.

## Options considered
1. **Native per platform** (AppKit/SwiftUI and WinUI). Best look, but written twice and needs Swift/C# interop.
2. **Slint**: declarative Rust UI with native-like styles (Cupertino and Fluent); compiled; small runtime.
3. **egui**: immediate mode; fastest to build; non-native look.
4. **A webview window just for settings** (for example, a WebView2/WKWebView host). Familiar web UI, but adds a web runtime and IPC.

## Decision
Option 2 (Slint), with platform styles. Fall back to option 3 (egui) if spike S9 finds blockers (for example, IME, accessibility, or window management problems on either OS).

## Consequences
- The settings UI talks to the core only through the command bus and settings store, so swapping toolkits later stays cheap.
- Some native affordances (the macOS app picker or a system colour panel) may use small native calls from the adapters.

## Revisit when
- Toolkit friction exceeds the cost of two native UIs.

## Update after spike S9 (2026-12-05)
A mock Settings window in Slint 1.19 (`spikes/settings-slint`), run as a separate process (ADR-033 option b), measured on macOS 27.2.1:
- **Size:** 12.3 MB release binary (stripped, thin LTO, default features).
- **Start-up:** 0.33–0.38 s from launch to window (warm), 0.7–2.2 s on the first launch of a new binary.
- **Memory:** 33 MB physical footprint (femtovg), or 23 MB with the software renderer.
- **Build time:** 17.7 min cold, about 24 s incremental.
- **Look:** the default style is visibly non-native on macOS; `cupertino` is close to native.

Amendments:
- Choose the style per platform at build time: `cupertino` on macOS, `fluent` on Windows (`slint-build` per target).
- Add the `#[edition]` attribute that Slint 1.19 asks for.
- Consider the software renderer for Settings (lower memory).
- IME, VoiceOver and a shortcut-recorder control are still to check when the real UI is built. egui stays the fallback.
