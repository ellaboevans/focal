<p align="center">
  <img src="assets/icon/variants/1-iris.png" width="128" alt="Focal icon: a painted iris, sharp in a blurred world">
</p>

# Focal

Blur everything but the window in use, on your Mac. Windows is coming soon. ("Focal" is a working name.)

To install on your Mac, run `./scripts/install-app.sh`, then `open /Applications/Focal.app`.

![Focal: the glass quick panel under the menu-bar iris, with System Settings sharp in front and everything behind it under a graduated blur with film grain, deepening towards the bottom](assets/screenshot.png)

## What it does

- **Keeps your window sharp:** everything behind the window you're using is blurred, tinted or turned monochrome. Each display keeps its own front window sharp.
- **Graduated blur:** blur only part of the screen, deepest at one edge and fading out as far as you choose. The blur radius itself changes across the screen, with no double image.
- **Textures:** film grain, frosted glass, or mist (fogged glass with condensation droplets).
- **Smooth:** the blur fades in and out, and crossfades when you switch windows.
- **Shake to toggle:** shake the pointer to turn the blur on or off. Hold Shift and shake to peek behind it for two seconds, or for as long as you hold Shift.
- **Stays out of the way:** it never takes focus and needs no permissions. Ignored apps (Finder by default) turn the blur off while they're in front.

## The icon

Every concept is "something sharp in a blurred world", drawn by `assets/icon/make_icons.py` (procedural, no source images). The iris is the app icon. Its simplified form is the menu-bar glyph (on, off, paused) and the Settings logo. The other concepts are kept in `assets/icon/variants/` (see `sheet.png`).

## Run it on your Mac

You need macOS 14 or later and Rust 1.89 or later (`rustup`), plus the Xcode Command Line Tools (`xcode-select --install`).

    git clone https://github.com/ellaboevans/focal.git && cd focal
    ./scripts/install-app.sh      # build, sign and copy Focal.app to /Applications (restarts it if running)
    open /Applications/Focal.app

Or, without installing: `./scripts/build-app.sh && open build/Focal.app`. For a build in the terminal, run `cargo build --release --workspace && ./target/release/focal` (`FOCAL_LOG=debug` for detail). Build the whole workspace, not just `cargo run`, so the Settings window (`focal-settings`) sits next to `focal`.

Focal never takes focus and needs no permissions. It has no Dock icon; use the **iris in the menu bar**. Click it for the quick panel: glass tiles to turn the blur on or off, ignore the app in front, set the blur, tint and texture, and switch shake, monochrome and the gradient. Changes apply as you make them; Escape or a click elsewhere closes it, and your app keeps focus throughout. Right-click (or Control-click) for the menu.

| Shortcut | Action |
|---|---|
| ⌃⌥⌘F | Turn the blur on or off |
| ⌃⌥⌘E | Ignore the app in front (or stop ignoring it) |
| ⌃⌥⌘, | Open Settings |

- **Settings:** More settings… in the panel (or ⌃⌥⌘,, or Settings… in the menu) shows every option in the same glass: look and tint colour, gradient, texture, displays, gestures, general, ignored apps (add any running app), shortcuts (click one and type the new keys; Delete clears, Escape cancels), and the settings file and log. Everything is saved to `~/Library/Application Support/Focal/settings.toml`, which you can still edit by hand (comments are kept); saved changes apply within a second.
- **Log:** `~/Library/Logs/Focal/focal.log`.

## Windows: coming soon

Focal for Windows 11 (22H2 or later) is planned but not built yet. Its design is in [docs/07-windows-feasibility.md](docs/07-windows-feasibility.md) and [ADR-007](docs/adr/ADR-007-windows-blur-and-min-os.md), and it is Phase 2 of the [roadmap](docs/09-roadmap.md).

## Project

- Research, architecture and the plan: [docs/](docs/README.md)
- Decisions: [docs/adr/](docs/adr/README.md)
- Phase 0 prototypes: [spikes/](spikes/README.md)
- Code: `crates/core` (platform-neutral: settings, engine, planner), `crates/macos` (the macOS adapter), `crates/settings` (the Settings window, Slint), `src/` (the `focal` binary)
