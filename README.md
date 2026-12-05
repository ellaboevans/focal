# Focal

Blur everything but the window in use, on macOS and Windows. ("Focal" is a working name.)

## Run it (macOS)

    ./scripts/install-app.sh      # build, sign and copy Focal.app to /Applications
    open /Applications/Focal.app

Or, without installing: `./scripts/build-app.sh && open build/Focal.app`, or a dev build in the terminal: `cargo build --workspace && ./target/debug/focal` (`FOCAL_LOG=debug` for detail). Build the workspace, not just `cargo run`, so the Settings window (`focal-settings`) sits next to `focal`.

Focal never takes focus and needs no permissions. It has no Dock icon; use the **◐ icon in the menu bar**: click to turn the blur on or off, right-click (or Control-click) for the menu.

| Shortcut | Action |
|---|---|
| ⌃⌥⌘F | Turn the blur on or off |
| ⌃⌥⌘E | Ignore the app in front (or stop ignoring it) |
| ⌃⌥⌘, | Open Settings |

- **Settings:** the Settings window (menu-bar icon → Settings…, or ⌃⌥⌘,) changes everything live. It is a separate app, `Focal Settings`, inside `Focal.app/Contents/Helpers`, because Focal itself never takes focus. Both read and write `~/Library/Application Support/Focal/settings.toml`, which you can still edit by hand (comments are kept); saved changes apply within a second.
- **Log:** `~/Library/Logs/Focal/focal.log`.

## Project

- Research, architecture and the plan: [docs/](docs/README.md)
- Decisions: [docs/adr/](docs/adr/README.md)
- Phase 0 prototypes: [spikes/](spikes/README.md)
- Code: `crates/core` (platform-neutral: settings, engine, planner), `crates/macos` (the macOS adapter), `crates/settings` (the Settings window, Slint), `src/` (the `focal` binary)
