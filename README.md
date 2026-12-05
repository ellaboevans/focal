# Focal

Blur everything but the window in use, on macOS and Windows. ("Focal" is a working name.)

## Run it (macOS)

    ./scripts/install-app.sh      # build, sign and copy Focal.app to /Applications
    open /Applications/Focal.app

Or, without installing: `./scripts/build-app.sh && open build/Focal.app`, or `cargo run` for a dev build in the terminal (`FOCAL_LOG=debug cargo run` for detail).

Focal never takes focus and needs no permissions. It has no Dock icon; use the **◐ icon in the menu bar**: click to turn the blur on or off, right-click (or Control-click) for the menu.

| Shortcut | Action |
|---|---|
| ⌃⌥⌘F | Turn the blur on or off |
| ⌃⌥⌘E | Ignore the app in front (or stop ignoring it) |
| ⌃⌥⌘, | Edit the settings |

- **Settings:** `~/Library/Application Support/Focal/settings.toml`, created on first run with every option explained. Saved changes apply within a second.
- **Log:** `~/Library/Logs/Focal/focal.log`.

## Project

- Research, architecture and the plan: [docs/](docs/README.md)
- Decisions: [docs/adr/](docs/adr/README.md)
- Phase 0 prototypes: [spikes/](spikes/README.md)
- Code: `crates/core` (platform-neutral: settings, engine, planner), `crates/macos` (the macOS adapter), `src/` (the `focal` binary)
