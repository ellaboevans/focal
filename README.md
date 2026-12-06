<p align="center">
  <img src="assets/icon/variants/1-iris.png" width="128" alt="Focal icon: a painted iris, sharp in a blurred world">
</p>

# Focal

Blur everything but the window in use, on macOS and Windows. ("Focal" is a working name.)

To install on your Mac, run `./scripts/install-app.sh`, then `open /Applications/Focal.app`.

![Focal: the Settings window over a graduated blur with film grain, sharp at the top and deepening towards the bottom](assets/screenshot.png)

## What it does

- **Keeps your window sharp:** everything behind the window you're using is blurred, tinted or turned monochrome. Each display keeps its own front window sharp.
- **Graduated blur:** blur only part of the screen, deepest at one edge and fading out as far as you choose. The blur radius itself changes across the screen, with no double image.
- **Textures:** film grain, frosted glass, or mist (fogged glass with condensation droplets).
- **Smooth:** the blur fades in and out, and crossfades when you switch windows.
- **Shake to toggle:** shake the pointer to turn the blur on or off. Hold Shift and shake to peek behind it for two seconds, or for as long as you hold Shift.
- **Stays out of the way:** it never takes focus and needs no permissions. Ignored apps (Finder by default) turn the blur off while they're in front.

## The icon

Every concept is "something sharp in a blurred world", drawn by `assets/icon/make_icons.py` (procedural, no source images). The iris is the app icon. Its simplified form is the menu-bar glyph (on, off, paused) and the Settings logo. The other concepts are kept in `assets/icon/variants/` (see `sheet.png`).

## Run it (macOS)

You need macOS 14 or later and Rust 1.89 or later (`rustup`), plus the Xcode Command Line Tools (`xcode-select --install`).

    ./scripts/install-app.sh      # build, sign and copy Focal.app to /Applications (restarts it if running)
    open /Applications/Focal.app

Or, without installing: `./scripts/build-app.sh && open build/Focal.app`. For a build in the terminal, run `cargo build --release --workspace && ./target/release/focal` (`FOCAL_LOG=debug` for detail). Build the whole workspace, not just `cargo run`, so the Settings window (`focal-settings`) sits next to `focal`.

Focal never takes focus and needs no permissions. It has no Dock icon; use the **◐ icon in the menu bar**: click to turn the blur on or off, right-click (or Control-click) for the menu.

| Shortcut | Action |
|---|---|
| ⌃⌥⌘F | Turn the blur on or off |
| ⌃⌥⌘E | Ignore the app in front (or stop ignoring it) |
| ⌃⌥⌘, | Open Settings |

- **Settings:** the Settings window (menu-bar icon → Settings…, or ⌃⌥⌘,) changes everything live. It is a separate app, `Focal Settings`, inside `Focal.app/Contents/Helpers`, because Focal itself never takes focus. Both read and write `~/Library/Application Support/Focal/settings.toml`, which you can still edit by hand (comments are kept); saved changes apply within a second.
- **Log:** `~/Library/Logs/Focal/focal.log`.

## Run it (Windows)

The Windows blur isn't built yet: it is Phase 2 of the [roadmap](docs/09-roadmap.md), with its design in [docs/07-windows-feasibility.md](docs/07-windows-feasibility.md) and [ADR-007](docs/adr/ADR-007-windows-blur-and-min-os.md). Until then, `focal.exe` starts, logs "the Windows adapter is not built yet" and exits. What you can already build and run on Windows is the platform-neutral core (settings, engine, planner, with its tests) and the Settings window. None of this has been tested on Windows yet.

You need:

- **Windows 11 22H2 or later**, the minimum for the planned blur (Windows 10 won't be supported).
- **Visual Studio Build Tools** with the "Desktop development with C++" workload, for the MSVC linker: `winget install Microsoft.VisualStudio.2022.BuildTools`, then add the workload in the Visual Studio Installer.
- **Rust 1.89 or later** through rustup, with the default `x86_64-pc-windows-msvc` toolchain (or `aarch64-pc-windows-msvc` on Arm): `winget install Rustlang.Rustup`.
- **Git**: `winget install Git.Git`.

Then, in PowerShell:

    git clone https://github.com/ellaboevans/focal.git
    cd focal
    cargo test --release -p focal-core              # the core's tests
    cargo build --release --workspace               # focal.exe and focal-settings.exe
    .\target\release\focal-settings.exe             # the Settings window

The Settings window reads and writes `%APPDATA%\Focal\settings.toml`, and every page works on that file. Three controls need the Windows adapter and do nothing yet: choosing an app to ignore, the list of running apps, and recording a shortcut. The log is `%LOCALAPPDATA%\Focal\focal.log`.

## Project

- Research, architecture and the plan: [docs/](docs/README.md)
- Decisions: [docs/adr/](docs/adr/README.md)
- Phase 0 prototypes: [spikes/](spikes/README.md)
- Code: `crates/core` (platform-neutral: settings, engine, planner), `crates/macos` (the macOS adapter), `crates/settings` (the Settings window, Slint), `src/` (the `focal` binary)
