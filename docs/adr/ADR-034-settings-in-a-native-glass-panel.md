# ADR-034: Settings live in a native glass panel in the overlay process

- **Status**: Accepted
- **Date**: 2026-12-06
- **Supersedes**: ADR-019. It also amends ADR-033's "Settings as a separate helper app".

## Context
ADR-019 put settings in a separate Slint app (`Focal Settings.app`, inside Focal.app), and ADR-033 kept that app out of the overlay process, because that process must never activate. In use, a whole window for settings felt heavy next to the quick, glanceable controls of Control Center and similar menu-bar apps, and the owner asked for something "more modern and glassmorphic". Two facts made an in-process panel possible:
- A borderless `NSPanel` with the non-activating style can become key, so its sliders draw active, Escape closes it and a local key monitor can record shortcuts. The process keeps the Prohibited policy, so it never becomes frontmost and the app in front keeps focus.
- macOS 26 offers `NSGlassEffectView` (Liquid Glass), with the popover material as a fallback on 14–25.

## Options considered
1. **Keep the Slint window.** Already built, and cross-platform. But it's a separate app with its own process, Dock presence and focus, it doesn't look like the OS, and it adds about 18 minutes to a cold build.
2. **A native glass panel in the overlay process (AppKit, objc2).** Control-Center-like quick controls, plus a "More settings" page in the same glass for everything else. Mac-only UI code.
3. **SwiftUI in a helper.** Native look, but it needs a Swift toolchain and interop, and it's still a separate process.

## Decision
Option 2. Clicking the menu-bar iris opens a non-activating glass panel of tiles (`crates/macos/src/panel/`). "More settings…" turns the same glass into a page with every option. `settings.toml` stays the source of truth. The Slint crate (`crates/settings`) and the helper app are removed.

## Consequences
- One process, and Focal never takes focus, not even for settings.
- Builds are faster and the app is smaller: there's no Slint, winit or femtovg.
- The panel's accessibility is Focal's job: VoiceOver roles, Reduce Motion and Increase Contrast (`panel/ax.rs`, ADR-032).
- Windows needs its own settings UI (a tray flyout in WinUI or Win32). Slint remains an option there, but it's no longer shared code.

## Revisit when
- A Windows build needs settings UI. Decide then between a native flyout and a cross-platform toolkit.
- macOS stops letting a non-activating panel become key.
