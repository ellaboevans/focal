<p align="center">
  <img src="assets/icon/variants/1-iris.png" width="128" alt="Focal icon: a painted iris, sharp in a blurred world">
</p>

# Focal

Blur everything but the window in use, on your Mac. Windows is coming soon. ("Focal" is a working name.)

**[Download Focal for Mac](https://github.com/ellaboevans/focal/releases/latest/download/Focal.dmg)** (macOS 14 or later, Apple silicon and Intel). Open Focal.dmg and drag Focal into Applications. It's signed and notarized, so it opens without a warning. To build it yourself instead, see [Run it on your Mac](#run-it-on-your-mac).

![Focal: the glass quick panel under the menu-bar iris, with System Settings sharp in front and everything behind it under a graduated blur with film grain, deepening towards the bottom](assets/screenshot.png)

## What it does

- **Keeps your window sharp:** everything behind the window you're using is blurred, tinted or turned monochrome. Each display keeps its own front window sharp.
- **Graduated blur:** blur only part of the screen, deepest at one edge and fading out as far as you choose. The blur radius itself changes across the screen, with no double image.
- **A look for dark mode (optional):** give dark mode its own blur, tint and texture; Focal switches with the system appearance. Changes you make apply to the look in use.
- **Textures:** film grain, frosted glass, or mist (fogged glass with condensation droplets).
- **Smooth:** the blur fades in and out, and crossfades when you switch windows. Or have it sweep on and off from the pointer, as a soft circle that grows across every display (More settings › Turning on and off, or `focal reveal cursor`). With Reduce Motion on, it always fades.
- **Corner Peek (optional):** push the pointer into a screen corner you choose to see behind the blur; it comes back when you move away. The panel warns if macOS already has a Hot Corner there.
- **Shake to toggle:** shake the pointer to turn the blur on or off. Hold Shift and shake to peek behind it for two seconds, or for as long as you hold Shift.
- **App-wide focus (optional):** keep every window of the app you're using sharp, not just its front one. Other apps' windows on top of them stay blurred.
- **Click the desktop to see it:** a click on bare desktop clears the blur until you pick a window again. (Finder is ignored by default, which already leaves the desktop clear; remove it in More settings to keep Finder's windows focused too.)
- **Hides while you drag a file:** the blur fades out as soon as a drag with files starts (from Finder, Mail, Photos…), so you can see where to drop it, and comes back when you let go.
- **Stays out of the way:** it never takes focus and needs no permissions. Ignored apps (Finder by default) turn the blur off while they're in front.
- **Scriptable:** a `focal://` URL scheme and a `focal` command that reports the state as JSON, for Raycast, Shortcuts, Keyboard Maestro or the shell.
- **Accessible:** VoiceOver reads every control. Focal follows Reduce Motion, and switches to a tint when Reduce Transparency is on.

## The icon

Every concept is "something sharp in a blurred world", drawn by `assets/icon/make_icons.py` (procedural, no source images). The iris is the app icon. Its simplified form is the menu-bar glyph (on, off, paused) and the Settings logo. The other concepts are kept in `assets/icon/variants/` (see `sheet.png`).

## Run it on your Mac

You need macOS 14 or later and Rust 1.89 or later (`rustup`), plus the Xcode Command Line Tools (`xcode-select --install`). The build scripts check for both: if either is missing or Rust is too old, they offer to install or update it (`--yes` to agree without being asked, for example in CI).

    git clone https://github.com/ellaboevans/focal.git && cd focal
    ./scripts/install-app.sh      # build, sign and copy Focal.app to /Applications (restarts it if running)
    open /Applications/Focal.app

Or, without installing: `./scripts/build-app.sh && open build/Focal.app`. For a build in the terminal, run `cargo run --release` (`FOCAL_LOG=debug` for detail).

Focal never takes focus and needs no permissions. It has no Dock icon; use the **iris in the menu bar**. Click it for the quick panel: glass tiles to turn the blur on or off, ignore the app in front, set the blur, tint and texture, and switch shake, monochrome and the gradient. The Pinned and Groups tiles show how many of each you have and open them in More settings. Changes apply as you make them; Escape or a click elsewhere closes it, and your app keeps focus throughout. Right-click (or Control-click) for the menu.

| Shortcut | Action |
|---|---|
| ⌃⌥⌘F | Turn the blur on or off |
| ⌃⌥⌘E | Ignore the app in front (or stop ignoring it) |
| ⌃⌥⌘, | Open Settings |
| ⌃⌥⌘P | Pin the window in front so it stays sharp (or unpin it) |

- **Settings:** More settings… in the panel (or ⌃⌥⌘,, or Settings… in the menu) shows every option in the same glass: look and tint colour, gradient, texture, displays, gestures, general, ignored apps (add any running app), app groups, shortcuts (click one and type the new keys; Delete clears, Escape cancels), and the settings file and log. Everything is saved to `~/Library/Application Support/Focal/settings.toml`, which you can still edit by hand (comments are kept); saved changes apply within a second.
- **Side by side:** to keep two windows sharp at once, put their apps in an **app group** (More settings › App groups): while one of them is in front, the others' front windows stay sharp too. Or **pin** one window (⌃⌥⌘P, or Pin This Window in the menu): it stays sharp whatever app you use, until you unpin it or quit Focal. More settings › Pinned windows lists them, each with Unpin, and **Pin a window…** picks any window on screen to pin.
- **Updates:** Focal makes no network requests, so it never checks for updates itself. **Check for Updates…** in the menu, or in More settings › About, opens [the changelog](https://tryfocal.elabo.me/changelog) in your browser with your version, and the page says whether a newer one is out.
- **Log:** `~/Library/Logs/Focal/focal.log`.

### Automation

`install-app.sh` links the `focal` command into `~/.local/bin` if that folder is on your PATH; otherwise it prints the `ln` command to run. The command sends to the running Focal:

    focal status                  # the state, as JSON
    focal get effect.blur         # one value from it
    focal toggle                  # or on, off
    focal blur 40                 # blur strength, 0 to 100
    focal tint color red          # accent, a preset, or hex: ff8800
    focal texture frost 60        # none, grain, frost or mist, with a strength
    focal mode deep               # ambient (gradient) or deep (everywhere)
    focal peek 3                  # see behind the blur for 3 seconds
    focal app-wide on             # every window of the app in use stays sharp
    focal pin                     # keep the window in front sharp (unpin, pin toggle, unpin all)
    focal help                    # everything else

The same commands work as URLs, with `/` between words: `open focal://blur/40`, `open focal://tint/color/red`. A URL starts Focal if it isn't running. The paths match Monocle's, so launcher commands made for it work after you change the scheme.

## Windows: coming soon

Focal for Windows 11 (22H2 or later) is planned but not built yet. Its design is in [docs/07-windows-feasibility.md](docs/07-windows-feasibility.md) and [ADR-007](docs/adr/ADR-007-windows-blur-and-min-os.md), and it is Phase 2 of the [roadmap](docs/09-roadmap.md).

## Project

- Contributions are welcome: see the [contributing guide](CONTRIBUTING.md) for
  setup, the fork and pull request flow, and project conventions.
- License: [MIT](LICENSE).
- Research, architecture and the plan: [docs/](docs/README.md)
- Decisions: [docs/adr/](docs/adr/README.md)
- Releases: [docs/releasing.md](docs/releasing.md) explains how `scripts/release.sh` builds the signed, notarized Focal.dmg
- Phase 0 prototypes: [spikes/](spikes/README.md)
- Code: `crates/core` (platform-neutral: settings, engine, planner), `crates/macos` (the macOS adapter, including the glass panel), `src/` (the `focal` binary, which is also the command line)
