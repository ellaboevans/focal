# 08: Feasibility and strategy

*Synthesis of files 01–07, 2026-12-08. Nothing in this folder has been run on a Linux machine. Where this file says "works", it means "the API exists in the source we read". The prototypes in file 09 are what turn that into fact.*

## 1. The answer in one paragraph

A Linux version of Focal is feasible, but it is not one port. Linux has no common way to do the five things Focal's design rests on, so each desktop needs its own "sensor and renderer", behind a shared Linux shell. Three of those are worth building: **KDE Plasma** (a KWin script plus a normal overlay window), **GNOME** (a small Shell extension driven by the Rust app), and **Hyprland and its relatives** (a layer-shell overlay with holes). X11 is a fourth and the weakest: placement works, but most X11 desktops have no blur to borrow. No route needs screen capture, and the capture fallback should be dropped: it shows a permanent "screen is being shared" indicator on GNOME and KDE.

## 2. The five deciding questions, per target

From file 01 §4. "Script", "extension" and "IPC" say who answers, since an ordinary client alone cannot.

| Target | 1. Window list, frames, order | 2. Overlay directly below a chosen window | 3. Live blur, no capture; radius and saturation | 4. Pointer and Shift | 5. Global hotkeys |
|---|---|---|---|---|---|
| **KDE Plasma 6.6+ (Wayland)** | Yes, KWin script loaded over D-Bus at runtime [04 §1–2] | **Likely**, script `constrain` + `raiseWindow`; untested by anyone [04 §5] | Blur yes, by protocol. **Radius and saturation are KWin's global settings** [04 §4] | Script `cursorPos`; Shift by a KDE protocol [04 §7] | KGlobalAccel over D-Bus, or the portal |
| **GNOME 46–51 (Wayland)** | Yes, extension [05 §2.1] | **Yes with upkeep**: own actor in the window group, re-inserted on every restack [05 §2.2] | Blur yes, radius yes. Saturation needs our own shader [05 §2.3] | Yes, extension | Yes, extension (`grab_accelerator`) |
| **Hyprland 0.57** | Yes by IPC, polled; order inferred [03 §3.1] | **No.** Holes on a top-layer surface instead | Blur yes if it samples windows, not just wallpaper (open). Radius global; no monochrome | Yes (`cursorpos`) | Yes, several routes |
| **SwayFX, niri, Wayfire, COSMIC** | Mostly, each with gaps [03 §5] | No. Holes | Varies: see 03 §5. niri blurs wallpaper only by default | Varies; none on niri | Config binding |
| **Sway, labwc, river** | Sway yes; labwc no | No. Holes | **No blur exists** | Unproven | Config binding |
| **X11: Cinnamon, Xfce, MATE** | Yes, freely [02 §1] | Yes, but a different method per window manager [02 §2] | **No blur** on Muffin, xfwm4, Marco. KWin and picom only, global strength [02 §4] | Yes, freely | Yes (`XGrabKey`) |
| **Any desktop, ordinary client only** | No | No | — | No | Portal on GNOME 48+, KDE, Hyprland only |

## 3. What each target can deliver

Feature parity with the Mac version, if the route in §2 holds up.

| Feature | KDE (script + overlay) | GNOME (bridge extension) | Hyprland (holes) | X11 without compositor blur |
|---|---|---|---|---|
| Everything but the front window blurred | Yes | Yes | Yes (open question 1 in 03) | **Tint only** |
| Blur strength slider | **No** (fixed at the user's KWin setting) | Yes | Changes the user's global blur | — |
| Monochrome | **No** | With our own shader | No | No |
| Tint, textures, alpha gradient, holes, cursor reveal, fades | Yes; whether the blur itself fades is open | Yes | Yes; blur switches in one frame | Yes |
| Graduated blur radius | No (alpha only, like Windows) | Only with our own blur | No | No |
| Menus and popups of the front window stay sharp | Yes (they are above the overlay) | Yes | **No**: blurred | Yes |
| Shake, Shift-peek, Corner Peek | Yes | Yes | Yes | Yes |
| Ignored apps, groups, pins, app-wide focus | Yes | Yes | Yes, with weaker z-order | Yes |
| Hides while a file is dragged | Unknown | Partly | Unknown | Yes |
| No prompt, no capture, no network | Yes | Yes (installing an extension is its own trust step) | Yes | Yes |
| Compiled code inside the compositor | None | None (JavaScript) | None | None |
| Upkeep | Low to medium | **High**: re-test every six months, four GNOME versions at once | Medium: Hyprland's interfaces move fast | Low |

Two honest consequences:

- **Only GNOME can match the Mac's blur slider and monochrome without touching the user's desktop-wide settings.** On KDE the full effect needs a compiled KWin effect, rebuilt for every KWin patch release [04 §3]. That is a later, optional package, not the first version.
- **Tiling compositors change the product.** Tiled windows do not overlap, so "blur what is behind" becomes "blur the tiles beside". Hyprland and SwayFX already dim inactive windows natively [07 §2.1].

## 4. Recommended architecture

    focal (Rust, one binary, as today)
    ├── focal-core                unchanged brain
    └── crates/linux
        ├── shell (every desktop) tray (ksni), settings window (Slint, shared with
        │                         Windows), socket + focal:// forwarding, autostart
        │                         file, paths, logind sleep/lock, portal Settings
        └── backends, chosen at start from the running session
            ├── kwin      loads a KWin script over D-Bus; owns an overlay window;
            │             asks KWin to blur behind it
            ├── gnome     talks D-Bus to the "Focal bridge" Shell extension, which
            │             observes and draws inside the shell
            ├── layer     wlr-layer-shell overlay with holes; Hyprland first
            └── x11       later, if at all

- **The shared shell is ordinary work and mostly exists.** `src/cli.rs` already speaks to a Unix socket. `settings_window.rs` has three Windows-only spots [06 §6]. Tray, URL scheme, autostart, sleep and lock, dark mode and accent colour all have prompt-free routes [06 §1–5].
- **Hotkeys: do not depend on the portal.** It exists on three desktops, lets the desktop choose the keys, and since xdg-desktop-portal 1.21 refuses an app with no registered ID [06 §1]. Use KGlobalAccel on KDE and the extension on GNOME. Everywhere else, document "bind a key to `focal toggle`", which works today with no prompt.
- **Drop screen capture as a fallback** [06 §1, §9]. Where the compositor cannot blur, Focal falls back to its existing blur-free look (tint, texture, holes), which the core already has (`Environment::adapt`).

## 5. Order of work

1. **Groundwork, independent of any desktop.** A Linux branch in the core's platform defaults (file 01 §3), XDG paths, Linux CI. Small, and worth doing even if the port waits.
2. **KDE Plasma first.** Largest share [07 §1], no compiled code, lowest upkeep, and the same design as macOS and Windows (overlay below the window), so the core needs no change.
3. **GNOME second.** Second largest, and the only route to the full effect. It costs the most to keep working.
4. **Hyprland third**, then SwayFX and niri from the same code. Decide after the prototype whether the popup defect is acceptable.
5. **X11 last, or never.** It serves Linux Mint and Xfce only, as a tint-and-holes version unless we write our own compositing. Muffin already has layer-shell code [05 §7], so Cinnamon may move to the layer backend on its own.

## 6. Changes the core needs

| Change | Why | For |
|---|---|---|
| A real Linux branch in `platform.rs`, `hotkey.rs`, `remote.rs` help, `settings.rs` default file | Today Linux inherits Mac defaults (file 01 §3) | All |
| XDG paths for settings, socket, log and lock | Convention; the socket belongs in `$XDG_RUNTIME_DIR` | All |
| `focal://` forwarding on Linux, as on Windows | `xdg-open` starts a second process; `main.rs` forwards only under `cfg!(windows)` | All |
| Holes and "below" named by window ID in the plan the adapter receives, not only by rectangle | The GNOME bridge and KWin script must follow a moving window frame by frame; rectangles sent over D-Bus trail it [05 §3] | GNOME, KDE |
| A way for the adapter to say what it can draw: adjustable radius, saturation, radius gradient | The settings window and `focal status` should not offer a slider that does nothing. Windows already bends this ("extra blur on top"). | All |
| Decide coordinate units: logical pixels | Wayland, KWin scripts and Mutter all report logical pixels; X11 reports physical | All |
| Hotkeys may be "not registered here" without it being an error | Compositors where the user binds `focal toggle` | Hyprland and friends |

## 7. Risks

| # | Risk | Likelihood | Impact | What to do |
|---|---|---|---|---|
| L1 | The KWin stacking recipe flickers, or KWin gives the overlay focus | Medium | High: it decides the KDE design | Prototype first (file 09, P1). Fallback: top-layer overlay with holes, which KWin supports well [04 §5] |
| L2 | GNOME's blur shows stale pixels along the front window's edge, or costs too much full-screen | Medium | High | Prototype P2. Fallback: own capture-and-blur shader inside the extension, as Blur my Shell does |
| L3 | A GNOME release breaks the extension | Certain, every six months | Medium | Keep the bridge small; test against GNOME's pre-releases |
| L4 | extensions.gnome.org rejects the bridge: it needs a companion app, and its rules say "Extensions must not be AI-generated" [05 §4] | Medium | Medium | Ask the reviewers early. Ship the extension in Focal's own packages meanwhile |
| L5 | Flathub rejects Focal: tray-only apps, host utilities, and no AI-assisted manifests [07 §3.3] | Medium | Low at first | Not the first channel. Tarball, AUR, `.deb`, `.rpm` first |
| L6 | The name. "Focal" is a Flathub app, a crate, an AUR command and Ubuntu 20.04's codename [07 §3.5] | Certain | Medium | Decide before any Linux package exists (ADR-029 already calls the name a placeholder) |
| L7 | KDE users expect the blur slider | High | Medium | Say so plainly in the settings window; offer the compiled effect later |
| L8 | KDE closes D-Bus script loading to outside apps | Low | High | KDE's own FAQ recommends a tool that relies on it [04 §2]. Watch release notes |
| L9 | No Linux hardware to test on | — | High before release | A VM on the Mac is enough for prototypes [07 §3.7]; a real machine before shipping |
| L10 | Demand for blur on Linux is unproven: dimming is built in, and no request for a HazeOver-like app was found [07 §1.6] | Unknown | Medium | Ship KDE alone first and see |
