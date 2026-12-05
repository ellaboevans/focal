# ADR-019: Settings window in a cross-platform Rust UI toolkit (Slint), separate from the overlay layer

- **Status**: Proposed (confirm in spike S9)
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
