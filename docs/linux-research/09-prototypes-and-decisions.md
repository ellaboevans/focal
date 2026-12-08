# 09: Prototypes to run, and decisions to make

*2026-12-08. The project's own rule (docs/09-roadmap.md) is that a throwaway spike answers each risky question before product code is written. These are the Linux spikes. They follow on from S1–S10.*

## 1. Prototypes

Each answers one question, lives in `spikes/`, and ends with a short `RESULT.md`. P1–P3 decide the design of a backend. Run them before writing `crates/linux`.

| # | Prototype | Question | Passes when | Needs | Detail |
|---|---|---|---|---|---|
| **P1** | KWin stacking and blur | Can a KWin script, loaded over D-Bus, keep our overlay window directly below the active window, and does KWin blur behind it? | Front window always sharp across a 30-step script (Alt-Tab, dialogs, menus, full screen, keep-above, two monitors). No frame with the overlay on top. The overlay never takes focus. | Plasma 6.6 and 6.8 | 04, open questions 1–5 |
| **P2** | GNOME overlay actor | Can an extension keep a blurred actor directly below the focused window's actor? | As P1. No stale pixels along the front window's edge. GPU cost measured at radius 30 and 80. | GNOME 46 and 51 | 05 §9, questions 1–3 |
| **P3** | Hyprland top-layer blur | Does a top-layer surface with a blur region blur the windows beneath it, with holes that follow windows? | Blur shows windows, not only wallpaper. Hole lag measured while dragging a floating window. Popup behaviour recorded. | Hyprland 0.57 | 03 §7, questions 1–4 |
| P4 | Bridge latency | How long from a focus change inside the shell to the first frame drawn from the Rust app's plan, over D-Bus? | Under one frame at 60 Hz, on KDE and GNOME | After P1, P2 | 04 q6, 05 q8 |
| P5 | Blur fade | Does anything the client controls fade the compositor's blur (surface alpha, `wp-alpha-modifier`), or only the tint? | A 220 ms fade with no pop, or a written fallback | KDE, Hyprland | 04 q3, 03 q10 |
| P6 | GNOME saturation | Can one shader capture, blur and desaturate on GNOME 46 and 51 from one code base? | Monochrome works on both | After P2 | 05 q4 |
| P7 | Shell smoke test | Tray icon with three states, `focal://` forwarding, autostart file, sleep and lock signals, Slint settings window | All work on Plasma, GNOME (Ubuntu and Fedora) and Hyprland | Any | 06, open questions 7–9 |
| P8 | X11 placement | Does the overlay stay below a named window on Cinnamon and Xfce? | As P1 | Mint 22 or 27, Xubuntu | 02, open questions 1–3 |

P8 only matters if X11 is in scope (decision D4).

### Where to run them

- **A virtual machine on the Mac is enough for P1, P2, P4–P7.** UTM runs GNOME and Plasma Wayland sessions on Apple silicon through VirGL, by UTM's own notes [07 §3.7]; we have not tried it. Fedora KDE and Fedora Workstation together cover both desktops.
- **P3 may need real hardware.** Hyprland under VirGL in a VM was not checked. Any measurement of blur cost or of 120 Hz fades needs real hardware regardless [07 §3.7].
- **WSL on the Windows PC is not usable**: its display server is not one of the targets [07 §3.7].
- **CI** can run the X11 path under Xvfb and a headless sway or Mutter with software rendering, for placement and geometry tests only. Blur cost cannot be measured there.

## 2. Decisions for you

Each has a recommendation. None blocks the groundwork in §3.

| # | Decision | Recommendation | Why |
|---|---|---|---|
| **D1** | **The name on Linux.** "Focal" is already a Flathub app (`com.vargary.focal`), the `focal` crate, the command installed by AUR `focal-git`, and Ubuntu 20.04's codename. | Decide before the first Linux package. At the least the command and package need a distinct name; `me.elabo.Focal` is a valid app ID either way. | Confirmed on Flathub, crates.io and the AUR. ADR-029 already treats the name as a placeholder. |
| **D2** | **Is a KDE version without the blur slider and monochrome acceptable?** | Yes, as the first Linux release, stated plainly in the settings window. | The alternative is a compiled KWin effect rebuilt for every KWin patch release [04 §3]. Windows already ships with a blur floor. |
| **D3** | **GNOME: commit to an extension?** | Yes, after P2 passes, as the second target. Write to the extensions.gnome.org reviewers first. | It is the only route on GNOME [05 §1], and the review rules say extensions must not be AI-generated [05 §4]. Without that listing, the extension ships only in Focal's own packages. |
| **D4** | **Support X11 (Linux Mint, Xfce) at all?** | Not in the first year. Revisit when Cinnamon's Wayland session is the default. | No blur exists on those desktops, and the population is shrinking [02 §8]. |
| **D5** | **Tiling compositors: full overlay, or drive the compositor's own dimming?** | Decide after P3. | The overlay keeps textures, gradient and gestures but blurs popups; native dimming is exact but loses most of the look [03 §3]. |
| **D6** | **First packages.** | A tarball and an AUR `-bin` package, then `.deb` and `.rpm` from CI. Flathub later, with a hand-written manifest. | Flathub's rules on tray-only apps, host utilities and AI-assisted manifests [07 §3.3]. |
| **D7** | **Oldest versions supported.** | Plasma 6.6 (LTS), GNOME 46 (Ubuntu 24.04), glibc 2.35 (Ubuntu 22.04 build host). | `constrain` needs Plasma 6.5; GNOME 46 has the current blur property and Quick Settings [04 §0, 05 §9]. |
| **D8** | **A Linux test machine.** | A VM now. A real machine, ideally with two monitors at different scales, before any release. | [07 §3.7] |

## 3. Groundwork that can start now

None of this depends on a prototype or a decision above.

1. Add `ubuntu-latest` to `.github/workflows/ci.yml`. The workspace already compiles for Linux (file 01 §3), so this costs minutes and stops Mac assumptions spreading in the core.
2. Give the core a Linux branch: defaults, modifier names, hotkey display, help text, default settings file (the table in file 01 §3).
3. Move the Linux paths to the XDG directories.
4. Let `focal://` forwarding in `src/main.rs` run on Linux as well as Windows.
5. **Fix the declared minimum Rust version.** `Cargo.toml` says 1.89; `Cargo.lock` holds Slint 1.19.1, which needs 1.95. This affects the Windows build today, not only Linux [06 §8].

## 4. Rough size

One developer, part-time, as the roadmap assumes. These are guesses until P1–P3 are done.

| Step | Rough time |
|---|---|
| Groundwork (§3) | under a week |
| P1–P3, P7 | 2–3 weeks |
| Linux shell (tray, settings window, URL, autostart, events) | 2–3 weeks |
| KDE backend to a beta | 3–4 weeks |
| GNOME bridge extension and backend | 5–8 weeks, then a few days every six months |
| Hyprland backend | 3–4 weeks |

A KDE beta is about two to three months away at that pace. All three desktops are about six.
