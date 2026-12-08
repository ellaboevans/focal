# Focal for Linux: research

Prepared 8 December 2026, against the code at `c48ed6a` (v1.3.0). Research only: this folder contains no code, and nothing here has been run on a Linux machine.

## Summary

**A Linux version is feasible, as three desktop-specific backends behind one shared Linux shell. It is not one port.**

- Linux is now a Wayland desktop. GNOME 50 (March 2026) and KDE Plasma 6.8 (October 2026) have no X11 session. Wayland, by design, tells an ordinary app nothing about other apps' windows and gives it no place between them.
- Each desktop offers its own way round:
  - **KDE Plasma:** a KWin script, loaded at runtime, reports the windows and keeps Focal's overlay below the active one. KWin blurs behind the overlay. No compiled plugin, no prompt. The blur strength and monochrome are KWin's global settings, so those two controls would not work.
  - **GNOME:** a small Shell extension, driven by the Rust app over D-Bus, observes and draws inside the shell. It is the only route on GNOME and the only one that can match the Mac's full effect. It must be re-tested every six months.
  - **Hyprland and relatives:** an overlay on the top layer with holes cut for the sharp windows. A front window's menus would be blurred.
- **X11** (Linux Mint, Xfce) is the weakest target: placing the overlay works, but those desktops have no blur.
- **Screen capture is not a fallback.** GNOME and KDE show a permanent "screen is being shared" indicator, which breaks Focal's promise.
- Nothing on Linux today does what Focal does. Dimming inactive windows is built into several compositors; real blur of everything but the front window is not.
- Start with KDE Plasma. Three prototypes (file 09) decide the rest.

## Read in this order

| File | Contents |
|---|---|
| `08-feasibility-and-strategy.md` | **Start here.** The five deciding questions per desktop, what each can deliver, the architecture, the order of work, risks |
| `09-prototypes-and-decisions.md` | The prototypes to run, eight decisions for you with recommendations, groundwork that can start now, rough size |
| `01-what-linux-must-provide.md` | What the core asks of an OS, item by item, read from the source; what the code does on Linux today |
| `02-x11.md` | The X11 path, and how long X11 still matters |
| `03-wayland-protocols-and-wlroots.md` | What Wayland allows; Hyprland, Sway, SwayFX, niri, river, labwc, Wayfire, COSMIC |
| `04-kde-plasma.md` | KWin scripts, effects, blur protocols, three architectures compared |
| `05-gnome.md` | Mutter, the extension route, Blur my Shell, review rules, upkeep |
| `06-portals-plumbing-and-crates.md` | Portals, tray, sleep and lock, URL scheme, paths, the settings window, Rust crates |
| `07-landscape-and-shipping.md` | Who uses what, what already exists, the name collision, packaging, testing |

## How far to trust this

Files 02–07 were each researched separately from primary sources (specifications, compositor source code, release notes), then cross-checked. They use the labels from `docs/README.md`:

- **Confirmed**: read in a primary source.
- **Corroborated**: secondary sources agree.
- **Inferred**: an engineering inference. Treat it as a hypothesis for a prototype.

The two claims the whole plan leans on are both **Inferred**: that the KWin script recipe keeps an overlay cleanly below the active window, and that GNOME's blur is clean and affordable full-screen. The APIs exist; nobody was found using them this way. Prototypes P1 and P2 settle them.

### Checked a second time

These were re-read at the source on 2026-12-08, independently of the file that reports them:

| Claim | Where checked | Result |
|---|---|---|
| The workspace compiles for Linux | `cargo check --target x86_64-unknown-linux-gnu --workspace --locked` | Passes; the binary exits at start |
| The core's tests pass | `cargo test -p focal-core` on macOS, which takes the same branches as Linux | 102 pass, 1 ignored. **Not run on Linux itself.** |
| Plasma 6.8, 14 October 2026, retires X11 sessions | kde.org announcement | Confirmed |
| GNOME 50 released 18 March 2026 | release.gnome.org/50 | Confirmed |
| KWin scripts have `stackingOrder`, `cursorPos`, `raiseWindow`, and `constrain` since 6.5 | KWin `v6.8.4`, `src/scripting/workspace_wrapper.h` | Confirmed |
| KWin implements `ext-background-effect-v1` | KWin `v6.8.4`, `src/wayland_server.cpp` | Confirmed |
| That protocol carries only a blur region | Protocol XML (mirror): one request, `set_blur_region` | Confirmed |
| Mutter implements it from 51, not 50 | Mutter `src/meson.build` at tags 50.0 and 51.0 | Confirmed |
| Mutter lets an extension add actors to the window group but does not keep them in order | Comment in `sync_actor_stacking`, Mutter 51.0 | Confirmed |
| Slint 1.19.1 needs Rust 1.95; the workspace declares 1.89 | crates.io API, `Cargo.lock` | Confirmed |
| A Flathub app is named Focal; the `focal` crate and AUR `focal-git` exist | Flathub, crates.io and AUR APIs | Confirmed |
| Arch package statistics for November 2026 | pkgstats API, 33,571 machines | Confirmed |
| Flathub rules on tray-only apps, host utilities and AI content | docs.flathub.org requirements page | Confirmed |
| "Extensions must not be AI-generated" | gjs.guide review guidelines | Confirmed |

Everything else stands as its own file labels it. Each file ends with its open questions and a numbered source list.

### Known gaps

- gitlab.freedesktop.org blocked automated reading, so some protocol and X.Org texts were read from mirrors or not at all (noted in 02 and 03).
- Desktop share figures are estimates from biased samples (07 §1).
- Linux Mint 27's default session, tray support on the smaller desktops, and file-drag detection on Wayland rest on secondary sources or are unverified.
- Hyprland material online is largely out of date: its configuration moved to Lua in 0.55 (03 §3.1).
