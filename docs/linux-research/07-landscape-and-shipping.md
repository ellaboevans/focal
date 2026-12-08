# 07: The Linux desktop today, what already exists, and how to ship

*Desk research, 2026-12-08. Every claim carries a label and a source number (see "Sources").*

- **Confirmed**: read in a primary source during this research (release notes, upstream docs, a package index's own API).
- **Corroborated**: secondary sources agree; the primary page was not read.
- **Inferred**: engineering inference. Treat as a hypothesis.

## Verdict

- Linux is now a Wayland desktop. GNOME 50 (March 2026) and KDE Plasma 6.8 (14 October 2026) have no X11 session at all. X11 survives as a *default* only on Linux Mint (Cinnamon), Xfce, MATE and the X11 window managers.
- Start with **KDE Plasma on Wayland**, then **GNOME on Wayland**. Third is a choice between **wlroots-style compositors (Hyprland, Sway, niri)** and **generic X11 (Cinnamon/Xfce + a compositor)**. The first reaches the developer audience; the second reaches Mint's large, less technical base.
- Dimming inactive windows is a solved, built-in feature on KDE, Hyprland, SwayFX and picom, and a small extension on GNOME. **Real blur of everything but the focused window is not offered anywhere as a product.** The only things found that blur inactive windows' *content* are two zero-star Hyprland plugins. Nothing works across desktops, and nothing has Focal's gestures, rules or command line.
- So the gap is real, but narrower than on Windows: Linux users who want "focus" already get a free dim in two clicks. Focal's case on Linux rests on blur quality, the cross-desktop story and the scripting.
- **The name is a problem.** `focal` is Ubuntu 20.04's codename, an existing Flathub app is called "Focal", the `focal` crate is taken, and an AUR package `focal-git` (a Hyprland screenshot tool) already installs a `focal` command. Decide the name before the first Linux package.
- Ship order: **tarball + AUR (`-bin`) first, then `.deb`/`.rpm` from CI, then Flathub.** Flathub is possible but has three policy risks (tray-only apps, companion shell extensions, and a ban on AI-written manifests). Snap is the worst fit.
- `ubuntu-latest` is now Ubuntu 26.04 with glibc 2.43. A release binary built there is likely to refuse to start on Debian 13, Ubuntu 24.04 or Ubuntu 22.04, which have older glibc. Pin the build's glibc.
- CI can test the X11 path and several headless Wayland compositors with software rendering. A Mac with UTM covers manual testing of GNOME and KDE. WSLg is not usable for this. A real Linux machine is needed before a release, not before a first prototype.

---

## Part 1. The Linux desktop in December 2026

### 1.1 Desktop share: the sources and what each is worth

No source measures desktop-environment share for Linux users as a whole. Each of these measures a slice.

| Source | What it counts | Date | Bias | Quality |
|---|---|---|---|---|
| Arch `pkgstats` [1] | Packages *installed* on Arch machines that opted in (33,571 machines) | Nov 2026 | Arch only; enthusiasts; installed is not the same as used; one machine can have several desktops | Good data, narrow population |
| Steam Hardware Survey [2] | Distro of Linux Steam clients (4.18% of Steam) | Nov 2026 | Gamers; handhelds; no desktop question | Good for distro mix among gamers |
| GamingOnLinux user statistics [3] | Self-reported desktop and session type, 589–680 registered users | read 2026-12-08 | Small, self-selected, gamers | Weak, but the only source with a direct desktop question |
| KDE opt-in telemetry [4][5] | Session type among Plasma users who enabled telemetry | Dec 2025, Jun 2026 | Opt-in; Plasma only | Good for Plasma's Wayland share only |
| Stack Overflow survey 2025 [6] | Developers' OS, multi-select | 2025 | Developers; no desktop question | Good for "which distros do developers use" |
| DistroWatch | Page hits on DistroWatch | — | **Not users.** Measures curiosity. | Do not use |
| Firefox telemetry | Wayland vs X11 | Last public figure found is from 2022 | — | Stale. Nothing recent found. |

**Arch pkgstats, November 2026 (Confirmed [1]).** Percent of reporting machines with the package installed:

| Package | % | Package | % |
|---|---|---|---|
| plasma-desktop | 41.2 | xfce4-session | 9.8 |
| hyprland | 20.8 | i3-wm | 9.6 |
| gnome-shell | 16.3 | picom | 9.3 |
| sway | 11.8 | cinnamon | 2.6 |
| niri | 8.2 | cosmic-session | 2.6 |
| labwc | 2.7 | lxqt-session | 2.0 |
| mate-session-manager | 1.1 | budgie-desktop | 0.5 |
| swayfx | 0.6 | wayfire | 0.6 |

On Arch, Hyprland is installed on more machines than GNOME, and Hyprland + Sway + niri together (about 41%, with overlap) match Plasma. This is the enthusiast end of Linux and it is where a developer tool finds its early users.

**Steam, November 2026 (Confirmed via [2], which reproduces Valve's table).** Share of Linux Steam users: SteamOS 21.7%, CachyOS 16.0%, "Other" 15.2%, Linux Mint 22.3 8.2%, Bazzite 7.7%, Arch 7.5%, Ubuntu 26.04.1 4.2%, Fedora 44 KDE 2.7%, Debian 13 2.0%, Nobara 44 KDE 1.7%, Fedora 44 Workstation 1.3%. SteamOS, CachyOS, Bazzite and Nobara all lead with Plasma (Inferred from their defaults). Gamers are KDE-heavy.

**GamingOnLinux users (Confirmed [3]).** KDE Plasma 60.9%, GNOME 15.7%, Cinnamon 6.7%, window manager only 6.5%, Xfce 3.8%, COSMIC 1.7%, MATE 1.3%. Session type: Wayland 80.8%, X11 19.2% (589 answers).

**Stack Overflow 2025 (Corroborated [6][7]; the survey page renders its numbers with scripts and I could not read them directly).** Personal use, multi-select: Ubuntu 27.8%, Debian 11.4%, Arch 9.7%, Fedora 5.8%. The 2026 survey's technology page was fetched and I found no operating-system or distro breakdown on it [8]. Developers lean towards Ubuntu and Debian, whose default desktop is GNOME.

### 1.2 A defensible table

These are my estimates, built from the sources above. Ranges are wide on purpose.

| Desktop | All Linux desktop users | Developers / enthusiasts | Confidence | Reasoning |
|---|---|---|---|---|
| KDE Plasma | 35–45% | 35–45% | Medium | Leads every enthusiast and gaming source [1][2][3]. Default on SteamOS, CachyOS, Bazzite, Kubuntu, Fedora KDE. |
| GNOME | 25–35% | 20–30% | Low–medium | Default on Ubuntu, Fedora Workstation, Debian, RHEL. Under-counted by Arch and gaming sources; supported by the Stack Overflow distro mix [6]. |
| Hyprland / Sway / niri / i3 and other WMs | 5–12% | 20–40% | Low (all users), medium (enthusiasts) | About 41% of Arch machines have one installed [1]; 6.5% "WM only" in [3]. |
| Cinnamon / Xfce / MATE | 12–20% | 5–12% | Low | Mint is 8.2% of Linux Steam users [2]; Cinnamon 6.7% and Xfce 3.8% in [3]. Mint's non-gaming base is likely larger, but nothing measures it. |
| COSMIC | 1–3% | 2–3% | Medium | 2.6% on Arch [1], 1.7% in [3]. One year old. |

Wayland share overall: **roughly 70–85% of sessions** (Inferred). Supporting figures: 80.8% in [3]; over 95% of Plasma 6.6 users and about 76% of all Plasma users including 5.27 [5]; GNOME 50+ is 100% by construction [9][10].

### 1.3 Wayland and X11 by distro

| Distro (version, date) | Desktop | Default session | X11 session available? | Label, source |
|---|---|---|---|---|
| Ubuntu 24.04 LTS | GNOME 46 | Wayland | Yes | Inferred from [11] (the X11 session was removed later) |
| Ubuntu 25.10 | GNOME 49 | Wayland | **No.** "The Ubuntu on X.org session is no longer available" | Confirmed [11] |
| Ubuntu 26.04 LTS | GNOME 50 | Wayland | **No** for GNOME. Other desktops can still start an X.org session. Nvidia "now fully support[s] Wayland". | Confirmed [12] |
| Ubuntu 26.10 (15 Oct 2026) | GNOME 51 | Wayland | No | Date and GNOME version Confirmed [13]; no-X11 Inferred from GNOME 50 |
| Kubuntu 26.04 | Plasma 6.6 (LTS) | Wayland | Installable (`plasma-session-x11`), not supported | Corroborated [14] |
| Fedora Workstation 43, 44 | GNOME 49, 50 | Wayland | **No.** GNOME X11 packages removed in Fedora 43 | Confirmed [15] |
| Fedora Workstation 45 (3 Nov 2026) | GNOME 51 | Wayland | No | Confirmed date and version [16] |
| Fedora KDE 40–45 | Plasma 6.x; 6.8 on F45 | Wayland | **No** since Fedora 40 | Confirmed [17]; Plasma 6.8 on F45 Corroborated [18] |
| Debian 13 "trixie" (9 Aug 2025) | GNOME 48, Plasma 6.3, Xfce 4.20, LXQt 2.1 | Wayland for GNOME | Yes (GNOME 48 and Plasma 6.3 still carry it) | Versions Confirmed [19][20]; session availability Inferred from upstream versions |
| Arch (rolling) | No default. Plasma 6.8.x, GNOME 51 | Wayland for both | No for GNOME and Plasma; yes for Xfce, i3, etc. | Inferred from upstream [9][21] |
| Linux Mint 22.x | Cinnamon 6.4–6.6 | **X11** | Wayland session was experimental | Corroborated [22] |
| Linux Mint 27 "Adrien" (beta Nov 2026, stable due Christmas) | Cinnamon 6.8, Ubuntu 26.04 base | **X11** remains default; Wayland "now fully supported" | Yes, both | "Fully supported" Confirmed [23][24]; X11-stays-default Corroborated [22] |
| openSUSE Tumbleweed / Leap 16 | Plasma, GNOME | Not verified | Not verified | See open questions |
| Pop!_OS 24.04 (11 Dec 2025), 26.04 (Nov 2026) | COSMIC Epoch 1 | Wayland | **No.** COSMIC is Wayland-only | Date Corroborated [25]; 26.04 date from Wikipedia only |
| SteamOS 3.8 (Jun 2026), 3.9 | Plasma 6.4 / 6.7 desktop mode | Wayland since 3.8 | X11 fallback in 3.8 | Corroborated [26] |
| elementary OS 8.1 (Dec 2025) | Pantheon | Wayland ("Secure Session") | Yes ("Classic Session") | Corroborated [27] |
| Zorin OS 18 (Oct 2025) | GNOME-based | Not verified | Not verified | The release post does not mention Wayland or X11 [28] |

Note the Mint naming: the release everyone called "Mint 23" during 2026 is published as **Linux Mint 27** (Confirmed [23]).

### 1.4 Desktops and their own plans

| Desktop | State | Label, source |
|---|---|---|
| GNOME | X11 session disabled by default at build time in 49 (Sep 2025), code removed in 50 (Mar 2026). Xwayland stays. | Plan Confirmed [10]; removal in 50 Corroborated [9] and consistent with [12] |
| KDE Plasma | 6.8, released 14 Oct 2026, is Wayland-only. 6.7 is the last with an X11 session, supported "into early 2027". KDE *apps* keep X11 support. | Confirmed [21][29] |
| Xfce | 4.20 (Dec 2024) is current stable. X11 by default. `xfwm4` stays X11-only. A new Wayland compositor, `xfwl4`, is "somewhat usable but not stable". Parity is not a 4.22 goal. | Confirmed [30] |
| Cinnamon | 6.8 supports Wayland fully; X11 stays default in Mint 27. | Confirmed [24] / Corroborated [22] |
| MATE | Wayland support unfinished and not default. | Corroborated [31] (weak source) |
| Budgie | 10.10 (Jan 2026) is Wayland-only, on labwc. | Corroborated [31] |
| LXQt | 2.x has a Wayland session on labwc, Wayfire or KWin; not default. | Corroborated [31] |
| COSMIC | Wayland-only, own compositor (`cosmic-comp`). | Corroborated [25] |

### 1.5 Where a port should start

By estimated users, the (desktop, session) pairs are:

1. **KDE Plasma, Wayland.** Largest single target. KWin has a scripting and effects API and a D-Bus interface, and it already ships a blur effect and a dim effect.
2. **GNOME, Wayland.** Second largest and the default on the distros developers name most. No X11 fallback exists, so everything must go through a Shell extension or portals.
3. **Hyprland / Sway / niri, Wayland.** Small overall, large among the developers who would hear about Focal first. These expose layer-shell and their own IPC. Windows mostly do not overlap, which changes what the product means there (see 1.6).
4. **Cinnamon and Xfce, X11.** The last large X11 population. Technically the easiest port (file 01 expects yes to four of the five hard questions on X11), but it is a shrinking target and blur there depends on which compositor is running.

X11 is therefore not a way to "cover Linux first". It covers Mint and Xfce only.

### 1.6 Who would want this

- **Evidence of demand for dimming: yes.** Compositors built it in (Part 2). GNOME extensions that dim or fade unfocused windows have 13,000–26,000 downloads each [32]. `flashfocus` has 755 stars [33]. niri users asked for it (discussion #2642, Oct 2025) [34]. Hyprland users asked for desaturation of inactive windows (issue #2563, closed as not planned) (Corroborated [35]).
- **Evidence of demand for blur specifically: thin.** Two small Hyprland plugins exist (Part 2). I found **no** forum or Reddit thread asking for "HazeOver for Linux" or a Monocle alternative. Two searches returned only macOS and Windows pages. Reddit itself was not searched directly, so absence here is weak evidence.
- **Tiling users** (Inferred): on a tiling layout no window covers another, so "blur what is behind" becomes "blur the tiles beside". That is a different effect, done per window by the compositor, not by an overlay below one window. Hyprland and SwayFX users already have dim and opacity settings. They are the audience most likely to try Focal and least likely to need it.
- **Best-fit user** (Inferred): a developer on Plasma or GNOME with floating, overlapping windows on a large or multiple displays. That is the same person as the Mac user.

---

## Part 2. What already exists

### 2.1 Compositor built-ins

| Where | What it does | How | Last release | Licence | Popularity |
|---|---|---|---|---|---|
| **KWin "Dim Inactive"** | Darkens every window but the active one. Strength 10–90% since Plasma 6.5. | Built-in effect, off by default; System Settings › Desktop Effects; `diminactiveEnabled` in `kwinrc` | Plasma 6.8, 14 Oct 2026 [21] | GPL | Ships to every Plasma user. Corroborated [36] |
| **Hyprland** | `dim_inactive`, `dim_strength`, `inactive_opacity`, and a `dim_around` window rule. Blur exists, but for what is *behind* transparent windows. | Config options under `decoration` | v0.57.2, 9 Nov 2026 [37] | BSD-3-Clause | 40.9k stars. Confirmed [38][37] |
| **SwayFX** | "Dim unfocused windows", blur (behind transparent windows), saturation. | Fork of Sway with effects | 0.6.1, 13 Nov 2026 [37] | MIT | 2.5k stars; 0.6% of Arch. Confirmed [39][1] |
| **Sway** | Nothing built in. | — | 1.12, 25 May 2026 [37] | MIT | 11.8% of Arch [1] |
| **picom** (X11) | `--inactive-dim`, `--inactive-opacity`, background blur, per-window rules. | Standalone X11 compositor for window managers | v13, 7 Feb 2026 [37] | MPL-2.0/MIT (not re-checked) | 4.8k stars; 9.3% of Arch. Confirmed [40][1] |
| **niri** | No dim. Workaround: a window rule `match is-focused=false` with `opacity`. | Window rules | v26.04, 25 Apr 2026 [37] | GPL-3.0 | 29.5k stars; 8.2% of Arch. Confirmed [34] |
| **Wayfire** | Plugin-based compositor with blur and opacity plugins. A dedicated dim-inactive plugin was not verified. | Plugins | v0.11.0, 27 Jul 2026 [37] | MIT | 3.1k stars |
| **COSMIC** | Nothing found. Not verified either way. | — | Epoch 1.x | GPL-3.0 | 850 stars (`cosmic-comp`) |
| **Compiz** | Historic. Not researched beyond one unrelated issue. | — | — | — | — |

### 2.2 GNOME extensions (Confirmed from extensions.gnome.org's own API [32])

| Extension | Effect | Newest Shell supported | Downloads |
|---|---|---|---|
| Dim Background Windows (#6313) | "Dim windows without focus" | 51 | 25,671 |
| Focus (#3924) | Transparent inactive windows | 50 | 15,947 |
| Transparent Windows (#9027) | Separate transparency for active and inactive | 50 | 15,663 |
| Focus on Active Window (#9037) | Border on active, dims inactive | 50 | 3,661 |
| Shade Inactive Windows Reborn (#10871) | Shade level, transition, app exclusion list | 51 | 539 |
| Windows Blur Effects (#891) | "Apply effects on windows in background" | **3.24 (dead)** | 105,690 |
| Blur my Shell (#3193) | Blurs Shell UI and what is behind transparent apps. Does not blur unfocused windows' content. | 51 | 6,181,144 |

The 105,690 downloads of the dead "Windows Blur Effects" are the best single sign that GNOME users once wanted blur on background windows and nothing current replaces it.

### 2.3 KWin add-ons

| Project | Effect | Notes |
|---|---|---|
| Better Blur DX (`xarblu/kwin-effects-better-blur-dx`) | Fork of Plasma's blur with "force blur" on any window. Blurs what is *behind* a transparent window. | v2.6.0, 13 Oct 2026; 765 stars [37] |
| `riqgonzalo/kwin-ventanas-inactivas` | Dims and makes unfocused windows transparent. Paired with Better Blur DX it gives a frosted look. | 0 stars; GPL-3.0; tested on Plasma 6.7.5. Corroborated [41] |
| `can1357/kde-blur` | Blur fork with animated inactive-window translucency | Corroborated [41] |

The frosted look these produce comes from making the inactive window see-through and blurring what is behind *it*. The inactive window's own content stays sharp, only faded. That is not Focal's effect. No store.kde.org listing was read; this table is from GitHub only.

### 2.4 Standalone tools and plugins

| Project | Effect | Desktops | Last release | Licence | Popularity |
|---|---|---|---|---|---|
| **flashfocus** | Flashes a window briefly when it gains focus | Sway and "all X based window managers"; on X11 needs a compositor such as picom | 2.9.0, 25 Feb 2026 | MIT | 755 stars. Confirmed [33] |
| **hyprdim** | Brief dim on focus change | Hyprland | not checked | GPL-3.0 | 62 stars [37] |
| **focusglass** (`dobrician/focusglass`) | Inactive windows go grayscale, darker, **frosted (content blurred)** and see-through, each 0–100 | Hyprland 0.56 with the Lua config (Omarchy plugin) | no tagged release | MIT | 0 stars. Confirmed [42] |
| **hyprblur** (`nnutter/hyprblur`) | Blurs windows that lose focus, after a delay; per-class rules | Hyprland plugin via `hyprpm` | not checked | MIT | 0 stars. Corroborated [35] |
| HazeOver, Monocle, DeskBlur, PowerDimmer and the rest of `05-competitive-landscape.md` | — | **No Linux build found.** AlternativeTo lists no Linux platform for HazeOver's alternatives. | — | — | Corroborated [43] |

### 2.5 Does anything deliver Focal's proposition?

**No (Inferred from everything above).**

| Focal feature | Closest thing on Linux today |
|---|---|
| Real blur of other windows' content | focusglass and hyprblur, Hyprland only, new and unproven |
| Blur radius from a slider, graduated blur | Nothing |
| Monochrome | focusglass (Hyprland); Hyprland itself declined it [35] |
| Tint, texture | Nothing |
| Dim only | KWin, Hyprland, SwayFX, picom, GNOME extensions. Free, built in. |
| Shake, Corner Peek, cursor reveal, click desktop | Nothing |
| Ignored apps, app groups, pins | Per-window rules in Hyprland, picom and niri (config-file syntax, per compositor); one GNOME extension has an exclusion list |
| Scriptable CLI with JSON state, URL scheme | Compositor-specific (`hyprctl`, `swaymsg`, `kwriteconfig6` + D-Bus) |
| Same behaviour on every desktop | Nothing. Every item above is tied to one compositor. |

**The gap:** blur as a finished product, with a settings UI, that behaves the same on Plasma and GNOME. **The risk:** on each desktop the free built-in dim is "good enough" for many people, and the two Hyprland plugins show that on a compositor with a plugin API, a per-window shader inside the compositor is the natural way to do this, not an overlay app. That points at the likely architecture for Focal on Linux as well: one core, and a small compositor-side piece per desktop.

---

## Part 3. Shipping and testing

### 3.1 What Focal needs from a package

From `01-what-linux-must-provide.md`: raw X11 access or Wayland protocols (layer-shell), session D-Bus calls to KWin or GNOME Shell, a Unix socket for the CLI, an autostart entry, a `focal://` handler, a `focal` command on PATH, and possibly a GNOME Shell extension or KWin script installed on the host. The app makes no network requests, so **the package manager is the only update channel.**

### 3.2 Formats

| Format | Who uses it | Can it work for Focal? | Effort | Updates |
|---|---|---|---|---|
| **Tarball + install script** | Everyone, as a fallback | Yes, fully. Script installs the binary, `.desktop` file (with `MimeType=x-scheme-handler/focal`), icon and autostart entry under `~/.local`. | Low | None. User re-runs it. |
| **AUR** (`<name>-bin`, `<name>-git`) | Arch, CachyOS, EndeavourOS, Manjaro: the Hyprland/niri crowd | Yes, fully. Unsandboxed. | Low: one `PKGBUILD` | AUR helpers; `-bin` needs a version bump per release (scriptable in CI) |
| **`.deb`** | Ubuntu, Debian, Mint, Pop!_OS, Zorin | Yes, fully. | Low with `cargo-deb`; an apt repo adds GPG key handling and hosting | Bare file: none. Apt repo: `apt upgrade`. |
| **`.rpm` / COPR** | Fedora, openSUSE | Yes, fully. COPR builds from source on Fedora's servers and gives a signed repo. | Low–medium | COPR: `dnf upgrade` |
| **Flatpak / Flathub** | Default app store on Fedora, Mint, Pop!_OS, SteamOS, Bazzite; the only route on immutable distros | Yes with broad permissions, and with policy risk. See 3.3. | High | Automatic. The best update story. |
| **AppImage** | Users who want one file | Runs, but nothing installs it. See 3.4. | Medium | None built in |
| **Nix (nixpkgs)** | NixOS; 2.1% in [3] | Yes. Builds from source. | Medium: a PR to nixpkgs, or a flake in the repo (low) | `nixos-rebuild` |
| **Snap** | Ubuntu | Poor fit. Strict confinement will not allow talking to KWin or GNOME Shell or installing host extensions. Classic confinement needs a store review that I did not manage to verify from Snapcraft's page [44]. | High | Automatic |
| **`cargo install` / `cargo binstall`** | Rust developers | Binary only: no `.desktop` file, handler or autostart. Needs a crate name, and `focal` is taken (3.5). | Low | `cargo install` again |
| **Homebrew on Linux** | Few desktop users | Formulae only on Linux; no desktop integration (Inferred). No `focal` formula or cask exists today [45]. | Low | `brew upgrade` |

### 3.3 Flatpak in detail

What the sandbox allows:

- `--socket=wayland` gives the compositor's socket; the client sees whatever globals the compositor offers it. `--socket=x11` gives the X server. Flathub's linter requires `--socket=fallback-x11` whenever `--socket=wayland` is present, and forbids `x11` and `fallback-x11` together (Confirmed [46][47]). **An app that needs real X11 on X11 sessions and Wayland on Wayland sessions fits `wayland` + `fallback-x11`.** Whether layer-shell works from inside the sandbox on each compositor was not tested (Inferred: yes, the socket is the same).
- `--talk-name=` for specific session-bus names is allowed and reviewed case by case. `--socket=session-bus` is never granted. Portal names must not be listed (Confirmed [46]).
- **Precedent (Confirmed, Flathub API [48]):**
  - `com.mattjakeman.ExtensionManager`: talks to `org.gnome.Shell.Extensions`, and has `--filesystem=~/.local/share/gnome-shell/extensions`.
  - `com.dec05eba.gpu_screen_recorder`: talks to `org.kde.KWin` **and** `org.gnome.Shell.Extensions`, with `--filesystem=host`.
  - `org.flameshot.Flameshot`, `com.github.hluk.copyq`: talk to `org.kde.StatusNotifierWatcher` for the tray icon.
- So the expectation "a Flatpak cannot install a GNOME extension or KWin plugin onto the host" is **not correct as a technical statement**. A Flatpak with a declared filesystem path and bus name can write an extension into the user's extensions folder and ask the Shell to enable it. Two published apps hold exactly those permissions. Whether reviewers would grant them to a *new* app is a separate question (see the risks below). What gpu-screen-recorder uses the two bus names for was not verified.
- Autostart: the Background portal's `RequestBackground` with `autostart` (Confirmed [49]). Global hotkeys: the GlobalShortcuts portal exists [50]; which desktops implement it belongs to the other research files.
- `focal://`: the exported `.desktop` file's `MimeType` line handles it (Inferred; standard Flatpak export).
- **CLI on PATH: not provided.** Flatpak exports a launcher named after the app ID, not `focal`. Users would run `flatpak run <app-id> status` or add an alias (Inferred). The socket must live where both sides can reach it, for example `$XDG_RUNTIME_DIR/app/<app-id>/` (Inferred).

Flathub policy risks (all Confirmed [47]):

1. "Applications that operate exclusively as tray applets will not be accepted." Focal has a settings window, which should count, but the listing must present it as an app with a window.
2. "Shell, window manager, desktop environment extensions will not be accepted." A companion GNOME extension cannot itself be on Flathub. It would go to extensions.gnome.org (its own review) or be written by the app at run time, as above.
3. "System utilities which are generally used on host will not be accepted." A reviewer could read Focal this way.
4. **"Flathub manifests must not contain AI-generated or AI-assisted content."** Other AI-written material must be disclosed and is judged at the reviewer's discretion. AI tools must not open the submission PR or write its commit messages or replies. If any part of Focal or its packaging was written with AI help, this needs a human-written manifest and an honest disclosure.
5. "Console software will not be accepted": the CLI alone would not qualify; the app does.

### 3.4 AppImage in detail

- An AppImage is a file. **Nothing registers the `.desktop` file, the URL handler or autostart.** The user does it, or a helper does: AppImageLauncher (still tagged `v3.0.0-beta-3`, Oct 2025, with continuous builds since) or `appimaged` from go-appimage (continuous builds) [37]. So `focal://` links and launch-at-login do not work out of the box. Focal could write its own `.desktop` and autostart files on first run (Inferred), which is what an install script does anyway.
- FUSE: AppImages built with the old runtime need `libfuse2`, which current Ubuntu does not install by default (`libfuse2t64` on 24.04) (Confirmed [51]). The current **type-2 static runtime** is linked statically with musl and "libfuse2 is no longer required on the target system" (Confirmed [52]). Use the current `appimagetool` (1.9.1 or continuous [37]), which embeds it.
- Verdict: fine as an extra download, weak as the main channel for an app that must integrate with the session.

### 3.5 Name collision: "focal"

| Where | Hit | Label, source |
|---|---|---|
| Ubuntu | `focal` is the 20.04 codename ("Focal Fossa"). It appears in apt sources lines, mirrors and Docker tags. Web searches for "focal linux" return Ubuntu 20.04. | Well known; file hit below Confirmed |
| Debian, file names | `/usr/share/debootstrap/scripts/focal` (the debootstrap script for Ubuntu 20.04). No `/usr/bin/focal`. | Confirmed [53] |
| Debian, package names | `focalinux-html`, `focalinux-text` (a Portuguese Linux guide). No package named `focal`. | Confirmed [53] |
| Ubuntu, package names | The search returned an empty page to my client. **Not verified.** | — |
| Fedora | No `rpms/focal` source package; no package matching `focal*`. | Confirmed [54] |
| Arch official repos | None. | Confirmed [55] |
| **AUR** | **`focal-git`**: "Rofi menu for capturing and copying screenshots or videos on hyprland / sway" (`iynaix/focal`, Rust, MIT, 26 stars). It provides a `focal` command. Also `focalboard-*`, `focaltech-spi-dkms`, `ubuntu-backgrounds-focal`. `focal-bin` and `focal` are free. | Confirmed [56][37] |
| nixpkgs | No `pkgs/by-name/fo/focal`; no "focal" in `all-packages.nix`. `iynaix/focal` is usually installed from its own flake (Inferred). | Confirmed [57] |
| **Flathub** | **`com.vargary.focal`, named "Focal"**: "Organize tasks & notes in a tree." Proprietary, actively released (2.11.1). | Confirmed [48] |
| Snap Store | No snap named `focal`. A graphics app named **"Focale"** exists. | Confirmed [58] |
| **crates.io** | **`focal` 0.2.8**: "Terminal focus library - focus terminal windows and multiplexer panes" (MIT/Apache-2.0, Jan 2026, about 1,100 downloads). | Confirmed [59] |
| Homebrew | No `focal` formula or cask. | Confirmed [45] |
| Repology | Blocked my client. Not checked. | — |

Consequences:

- A package named `focal` conflicts with nothing in the official repos, but collides in the AUR (same binary name, same audience: Hyprland users), on Flathub (same display name; Flathub requires names that are "distinct" [47]) and on crates.io (no `cargo install focal`).
- Search is the larger cost: "focal" + "linux" or "ubuntu" means 20.04.
- Options: rename for all platforms; keep "Focal" as the display name with a distinct package and binary name on Linux (for example `focal-blur`, free in the AUR today [56]); or keep `focal` and accept a file conflict with `focal-git` in the AUR.

**App ID.** Flathub's rules (Confirmed [47][60]): at least three components, at most five; reverse-DNS of a domain the author controls and that relates to the project; domain part lowercase; must not end in `.desktop`, `.app` or `.linux`; must equal the metainfo ID. Verification is a token at `https://<domain>/.well-known/org.flathub.VerifiedApps.txt` or a `_flathub.<domain>` TXT record; `io.github.<user>.<repo>` IDs verify by logging in with the GitHub account.

- **`me.elabo.Focal`**: valid; verified through `elabo.me`. Reviewers check that the domain's site relates to the app, so `elabo.me` should mention or link Focal.
- `me.elabo.tryfocal.Focal`: also valid (four components) and ties to the product subdomain. Longer for no clear gain.
- `io.github.<user>.focal`: no domain needed; ties the ID to a GitHub account name for good.

Changing an app ID later means resubmitting [60], so pick it together with the name.

### 3.6 Building

- **`ubuntu-latest` is Ubuntu 26.04.** The label moved from 24.04 between 19 October and 19 November 2026 (Confirmed [61]). Ubuntu 26.04 has glibc 2.43 (Confirmed [62]).
- **glibc baseline.** Debian 12 has 2.36, Debian 13 has 2.41, Ubuntu 22.04 has 2.35 (Confirmed [62][53]). A binary linked on 26.04 can require symbol versions those systems lack, and then it will not start (Inferred; the usual outcome, not tested). Ubuntu 24.04's glibc was not re-checked, but it is older than 26.04's. Two ways out:
  - Build on the oldest runner: `ubuntu-22.04` (glibc 2.35) is still a hosted label [63]. Simple, but the label will be retired one day.
  - `cargo-zigbuild` with a pinned target such as `x86_64-unknown-linux-gnu.2.35` (v0.24.1, Nov 2026 [37]). C dependencies of the UI toolkit may need care (Inferred).
- **musl** (Inferred): a static musl binary cannot `dlopen` the host's `libwayland-client`, `libxkbcommon`, `libEGL` or Vulkan drivers, which GPU and windowing crates do at run time. Not practical for the app. It is fine for the CLI alone.
- **Architectures.** GitHub lists `ubuntu-24.04-arm`, `ubuntu-22.04-arm` and `ubuntu-26.04-arm` as standard arm64 runners (Confirmed [63]); free for public repositories (Corroborated [64]). Build both x86_64 and aarch64 natively, no cross-compiling.
- **Build-time system packages** (Inferred; depends on the adapter's crates): typically `libwayland-dev`, `libxkbcommon-dev`, `libx11-dev`, `libxcb*-dev`, `libfontconfig-dev`, `libdbus-1-dev` (unless a pure-Rust D-Bus crate is used), `pkg-config`. File 01 reports that `cargo check` for Linux already passes.
- **Rust packaging tools** (versions Confirmed from release pages [37]):

| Tool | Makes | State |
|---|---|---|
| `cargo-deb` v3.8.0 (Sep 2026) | `.deb` from `Cargo.toml` metadata | Active |
| `cargo-generate-rpm` v0.21.1 (Oct 2026) | `.rpm` | Active |
| `dist` (was `cargo-dist`) v0.34.0 (Nov 2026) | Tarballs, shell installer, Homebrew formula, CI workflow | **Renamed to `dist` in 0.24 (Oct 2024). Went quiet in 2025, when Astral ran a fork; the fork's work was merged back in 0.29 (Jul 2025) and releases have continued through 2026.** Corroborated [65]; release dates Confirmed [37]. It does not make Flatpaks, AppImages, debs or rpms, and Focal's Mac and Windows releases are local scripts, so it would be a second system. |
| `appimagetool` 1.9.1 / `linuxdeploy` | AppImage | Active. `cargo-appimage` not checked. |
| `flatpak-builder` + `flatpak-cargo-generator` | Flatpak with vendored crates (Flathub builds have no network) | Standard; not re-checked |
| `cargo-aur` | `PKGBUILD` for a `-bin` package | Not checked |

- **Signing norms.** Linux has no Gatekeeper or SmartScreen and no paid certificate. Trust comes from the channel:
  - apt and rpm repos: a GPG key the user imports once; packages or repo metadata are signed. COPR and Flathub sign for you.
  - AUR: the `PKGBUILD` pins a SHA-256 of the release file.
  - Direct downloads: a `SHA256SUMS` file, optionally signed (minisign, cosign/Sigstore), and GitHub artifact attestations. The project already publishes `.sha256` files for the DMG and the installer (`docs/releasing.md`).
  - Recommendation (Inferred): `SHA256SUMS` plus GitHub artifact attestations for tarballs, debs and rpms built in CI. That is more than most small Linux apps do and costs no key management. Details of attestations were not re-read for this file.
  - This also means Linux release builds would be the first made in CI. Mac and Windows releases are built on the developer's own machines today.

### 3.7 Testing

**In CI**

| Path | Setup | State |
|---|---|---|
| Core logic | `cargo test` on `ubuntu-latest` | Works today per file 01. Add it now. |
| X11 | `Xvfb` + a window manager (`openbox`, `xfwm4`) + `picom` for compositing | Standard (Inferred). `mutter --x11` is gone with GNOME 50 [9]. Blur under Xvfb means software GL. |
| Wayland, wlroots | `sway` with `WLR_BACKENDS=headless`; screenshots with `grim` | Standard practice; the sway man page I fetched does not document the variable (it is a wlroots setting). Not verified this run. |
| Wayland, reference | `weston --backend=headless` | Confirmed: "The headless backend runs in memory" [66]. Weston has no layer-shell (Inferred), so it tests little of Focal. |
| Wayland, GNOME | `mutter --headless --wayland --virtual-monitor 1280x720` or `gnome-shell --headless --virtual-monitor …` inside `dbus-run-session` | Corroborated [67]: one project reports green runs with Mutter 50.1 on GitHub's Ubuntu 26.04 runner. Another found headless Shell unusable without Xwayland on the image. Expect a day of fiddling. |
| GNOME `--devkit` | `gnome-shell --devkit --wayland` replaces `--nested` from GNOME 49 | Corroborated [67]. It opens a viewer window inside a running session. **A local development aid, not a CI mode.** |
| Wayland, KDE | `kwin_wayland --virtual` | Not verified. Only a proposal was found, no working example [67]. |
| GPU | Mesa llvmpipe (GL) and lavapipe (Vulkan) on hosted runners | Standard (Inferred). Blur shaders run, slowly. Assert on pixels with tolerance, not on timing. |

Screenshot assertions are realistic for "the hole is sharp, the rest is not" on sway and Mutter. They will not catch stacking bugs that only occur with real apps.

**Manual testing from the developer's machines**

- **Mac, Apple silicon, UTM.** UTM 5.0 adds Vulkan 1.3 for Linux guests through VirtIO Venus, and OpenGL 4.1 through a new macOS renderer. But UTM's own notes say "Linux desktop rendering in Vulkan does not work… Please configure your guest to use the older VirGL Gallium driver" (Confirmed [68]). So: GNOME and KDE Wayland sessions run on VirGL OpenGL. Fedora and Ubuntu publish aarch64 desktop images (not re-checked). Blur will work and will be slower than on real hardware; frame pacing and 120 Hz fades cannot be judged in a VM (Inferred). UTM 5.0.x was still in beta through September 2026 (Corroborated [69]).
- **Windows 11 PC, WSL2/WSLg.** WSLg runs its own Weston-based compositor in a system distro and projects X11 and Wayland sockets to apps, which appear as individual Windows windows (Confirmed [70]). There is no Linux desktop session, no KWin, no GNOME Shell, no layer-shell, and Linux windows are stacked by Windows. **Not usable** for testing Focal's overlay or window tracking. It is usable for `cargo build` and unit tests. A full desktop in Hyper-V or VirtualBox on that PC is the better use of it (Inferred).
- **Bare metal.** Not needed to start. Needed before release, for: real GPU drivers (Nvidia especially), multi-monitor with mixed scale factors, fractional scaling, HDR and VRR on KWin, and performance of live blur (Inferred). Dual-booting the Windows PC or a cheap second-hand x86 laptop covers it. Fedora KDE and Fedora Workstation together cover the two main targets at their newest versions.

---

## Open questions

1. **Zorin OS 18, openSUSE Leap 16 / Tumbleweed:** default session and X11 availability not verified.
2. **Linux Mint 27's default session.** Mint's own page says Wayland is "fully supported" but does not say which is default. Secondary sources say X11. Check the stable release notes at Christmas.
3. **Does layer-shell work from inside a Flatpak** on KWin, Hyprland, Sway, niri and COSMIC? Needs a test, not reading.
4. **Would Flathub grant `--talk-name=org.kde.KWin` / `org.gnome.Shell.Extensions` and an extensions-folder path to a new app?** Two apps have them. Ask in Flathub's Matrix room before investing.
5. **What exactly does gpu-screen-recorder do with those two bus names?** If it installs a KWin script and a GNOME extension from inside the sandbox, it is the pattern to copy.
6. **Snap classic confinement:** the approval process was not confirmed from a primary page.
7. **`kwin_wayland --virtual` in CI:** no working example found.
8. **Demand for blur on Linux:** Reddit (r/kde, r/gnome, r/hyprland, r/unixporn) was not searched directly. A post there, or a look at how focusglass is received, would be cheap evidence.
9. **Ubuntu package search** returned nothing to my client, and **Repology** refused it. Re-check both by hand for "focal".
10. **Stack Overflow 2026:** I found no OS question on the technology page; it may live elsewhere in the survey.
11. **Firefox telemetry** on Wayland vs X11: nothing newer than 2022 found.
12. **SteamOS 3.10 / Plasma 6.8:** the X11 fallback presumably disappears; not confirmed.

## Sources

1. https://pkgstats.archlinux.de/api/packages/plasma-desktop?startMonth=202611&endMonth=202611 (and the same URL per package) — Arch install shares, November 2026, 33,571 samples.
2. https://www.gamingonlinux.com/2026/12/linux-steamos-jump-back-above-4-percent-on-the-steam-survey-for-november-2026/ — Steam survey November 2026: Linux 4.18%, distro table.
3. https://www.gamingonlinux.com/users/statistics/ — self-reported desktop (KDE 60.9%, GNOME 15.7%…) and session type (Wayland 80.8%).
4. https://pointieststick.com/2025/12/28/highlights-from-2025/ — KDE opt-in telemetry: 79% of Plasma 6 users on Wayland (Dec 2025).
5. https://planet.kde.org/david-edmundson-2026-06-02-ex-11-prepping-for-plasmas-last-x11-supported-release/ — over 95% of Plasma 6.6 users on Wayland; about 76% including Plasma 5.27.
6. https://survey.stackoverflow.co/2025/technology — 2025 survey; OS section exists, figures rendered by script.
7. https://commandlinux.com/statistics/developer-os-preference-stack-overflow-survey/ — secondary: 2025 distro percentages.
8. https://survey.stackoverflow.co/2026/technology — fetched; no OS/distro figures found.
9. https://www.phoronix.com/news/GNOME-Mutter-Shell-50-Alpha — Mutter 50 alpha removed the X11 backend (secondary).
10. https://blogs.gnome.org/alatiera/2025/06/08/the-x11-session-removal/ — GNOME 49 disables the X11 session by default; removal planned for GNOME 50; Xwayland stays.
11. https://documentation.ubuntu.com/release-notes/25.10/ — "The Ubuntu on X.org session is no longer available."
12. https://documentation.ubuntu.com/release-notes/26.04/summary-for-lts-users/ — GNOME 50; Wayland-only Ubuntu session; other desktops may still use X.org; Nvidia on Wayland.
13. https://documentation.ubuntu.com/release-notes/26.10/ — released 15 October 2026 with GNOME 51.
14. https://www.kubuntuforums.net/forum/newbie-support/help-the-new-guy/690792-does-kubuntu-26-04-only-support-wayland — Kubuntu 26.04: X11 installable, unsupported (secondary).
15. https://fedoraproject.org/wiki/Changes/WaylandOnlyGNOME — GNOME X11 packages removed in Fedora 43.
16. https://fedoramagazine.org/whats-new-fedora-workstation-45/ — Fedora 45 Workstation, 3 November 2026, GNOME 51.
17. https://fedoraproject.org/wiki/Changes/KDE_Plasma_6 — Fedora 40 drops the Plasma X11 session.
18. https://linuxiac.com/kde-plasma-6-8-released-drops-x11-sessions-after-30-years-of-kde/ — Plasma 6.8 coverage (secondary).
19. https://www.debian.org/News/2025/20250809 — Debian 13 released 9 August 2025.
20. https://www.debian.org/releases/trixie/release-notes/whats-new.en.html — GNOME 48, Plasma 6.3, LXQt 2.1.0, Xfce 4.20.
21. https://kde.org/announcements/plasma/6/6.8.0/ — Plasma 6.8, 14 October 2026; X11 sessions retired; KDE apps keep X11.
22. https://linuxconfig.org/linux-mint-23-release-date-and-new-features — X11 stays default in the next Mint (secondary).
23. https://blog.linuxmint.com/ — "Linux Mint 27 'Adrien' – BETA Release" (November 2026); based on Ubuntu 26.04; due at Christmas.
24. https://www.linuxmint.com/rel_adrien_whatsnew.php — Cinnamon 6.8: "Wayland is now fully supported".
25. https://system76.com/blog/post/cosmic-epoch-1-updates — COSMIC Epoch 1, 11 December 2025 (found via search; not fetched).
26. https://steamcommunity.com/games/1675200/announcements/detail/697641379212298073 — SteamOS 3.8 announcement (page fetched but the text did not load; details from secondary coverage).
27. https://www.omgubuntu.co.uk/2025/12/elementary-os-8-1-is-out-and-it-now-uses-wayland-by-default — elementary OS 8.1 defaults to Wayland (secondary).
28. https://blog.zorin.com/2025/10/14/zorin-os-18-has-arrived/ — fetched; no mention of Wayland or X11.
29. https://blogs.kde.org/2025/11/26/going-all-in-on-a-wayland-future/ — Plasma 6.8 Wayland-exclusive; X11 session supported into early 2027.
30. https://wiki.xfce.org/releng/wayland_roadmap — xfwm4 stays X11-only; xfwl4 in development; X11 kept for the foreseeable future.
31. https://ubuntuhandbook.org/index.php/2026/01/budgie-desktop-switched-to-wayland/ and https://www.bigiron.cc/guides/wayland-vs-x11-in-2026-what-still-doesnt-work-on-wayland — Budgie 10.10, MATE, LXQt status (secondary; the second is weak).
32. https://extensions.gnome.org/extension-query/?search=dim&sort=downloads (also `search=inactive`, `search=blur`) — extension names, download counts, supported Shell versions.
33. https://github.com/fennerm/flashfocus and https://pypi.org/pypi/flashfocus/json — flashfocus: sway and X window managers; 2.9.0 on 2026-02-25.
34. https://github.com/YaLTeR/niri/discussions/2642 — niri "Dim inactive windows" request and the opacity-rule workaround.
35. https://github.com/hyprwm/Hyprland/issues/2563 and https://github.com/nnutter/hyprblur — desaturation request closed; hyprblur plugin (from search summaries, not fetched).
36. https://blogs.kde.org/2025/10/18/this-week-in-plasma-plasma-6.5-is-nigh-and-kde-is-29-years-old-help-us-celebrate/ — Dim Inactive strength range (from a search summary).
37. GitHub repository and release pages, read 2026-12-08: `hyprwm/Hyprland`, `WillPower3309/swayfx`, `swaywm/sway`, `yshui/picom`, `niri-wm/niri`, `WayfireWM/wayfire`, `pop-os/cosmic-comp`, `aunetx/blur-my-shell`, `xarblu/kwin-effects-better-blur-dx`, `donovanglover/hyprdim`, `iynaix/focal`, `AppImage/appimagetool`, `TheAssassin/AppImageLauncher`, `probonopd/go-appimage`, `kornelski/cargo-deb`, `cat-in-136/cargo-generate-rpm`, `axodotdev/cargo-dist`, `rust-cross/cargo-zigbuild` — stars, licences, latest tags and dates.
38. https://wiki.hypr.land/configuring/core/config-options/ — `dim_inactive`, `dim_strength`, `dim_around`, `inactive_opacity`.
39. https://github.com/WillPower3309/swayfx — "Dim unfocused windows", blur options.
40. https://picom.app/ — `--inactive-dim`, `--inactive-opacity`, window rules.
41. https://github.com/riqgonzalo/kwin-ventanas-inactivas and https://github.com/can1357/kde-blur — KWin inactive-window effects (descriptions from search summaries; star count from the repo page).
42. https://github.com/dobrician/focusglass — Hyprland plugin: grayscale, darkness, content blur, transparency for inactive windows.
43. https://alternativeto.net/software/hazeover — no Linux platform among HazeOver alternatives (from a search summary).
44. https://snapcraft.io/docs/reference/classic-confinement/ — fetched; the review process text was not extracted.
45. https://formulae.brew.sh/api/formula/focal.json and https://formulae.brew.sh/api/cask/focal.json — both 404.
46. https://docs.flathub.org/docs/for-app-authors/linter — finish-args rules: x11/fallback-x11, session-bus never granted, portal names, exceptions policy.
47. https://docs.flathub.org/docs/for-app-authors/requirements — app ID rules; tray-only, extensions, system utilities, console software not accepted; AI policy; names must be distinct.
48. https://flathub.org/api/v2/summary/{app-id} and https://flathub.org/api/v2/appstream/com.vargary.focal — permissions of Extension Manager, gpu-screen-recorder, Flameshot, CopyQ; the existing "Focal" app.
49. https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Background.html — `RequestBackground` with `autostart`.
50. https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html — the GlobalShortcuts portal exists.
51. https://docs.appimage.org/user-guide/troubleshooting/fuse.html — FUSE 2 requirement; `libfuse2t64` on Ubuntu 24.04.
52. https://github.com/AppImage/type2-runtime — static musl runtime; libfuse2 no longer required.
53. https://packages.debian.org/search?keywords=focal&searchon=names&suite=all&section=all, https://packages.debian.org/search?searchon=contents&keywords=focal&mode=exactfilename&suite=stable&arch=any, https://packages.debian.org/bookworm/libc6, https://packages.debian.org/trixie/libc6 — Debian name and file hits; glibc 2.36 and 2.41.
54. https://src.fedoraproject.org/api/0/projects?pattern=focal*&namespace=rpms — zero projects.
55. https://archlinux.org/packages/search/json/?q=focal — zero results.
56. https://aur.archlinux.org/rpc/v5/search/focal?by=name and `…/rpc/v5/info?arg[]=focal-bin` — AUR hits; `focal`, `focal-bin`, `focal-blur` free.
57. https://raw.githubusercontent.com/NixOS/nixpkgs/master/pkgs/top-level/all-packages.nix and `pkgs/by-name/fo/` — no "focal".
58. https://api.snapcraft.io/v2/snaps/find?q=focal and `…/snaps/info/focal` — no snap named focal; "Focale" exists.
59. https://crates.io/api/v1/crates/focal — the `focal` crate, 0.2.8.
60. https://docs.flathub.org/docs/for-app-authors/verification — website token, DNS TXT and code-hosting verification (from a search summary).
61. https://blog.github.com/changelog/2026-09-17-ubuntu-26-generally-available-and-latest-migration/ — `ubuntu-latest` moves to 26.04 between 19 Oct and 19 Nov 2026; x64 and arm64.
62. https://packages.ubuntu.com/resolute/libc6 and https://api.launchpad.net/1.0/ubuntu/+archive/primary (getPublishedSources, glibc, series resolute and jammy) — glibc 2.43 on 26.04, 2.35 on 22.04.
63. https://docs.github.com/en/actions/reference/runners/github-hosted-runners — labels `ubuntu-latest`, `ubuntu-26.04`, `ubuntu-24.04`, `ubuntu-22.04` and the `-arm` variants.
64. https://hidekazu-konishi.com/entry/github_hosted_runner_label_migrations.html — arm64 runner sizes for public repositories (secondary, from a search summary).
65. https://github.com/axodotdev/cargo-dist/blob/main/CHANGELOG.md — rename to `dist` (0.24), fork merged back (0.29) (from a search summary).
66. https://man.archlinux.org/man/weston.1.en — headless backend.
67. https://github.com/achreftlili/sidecast/pull/11, https://github.com/jkitching/x11docker-gnome, https://github.com/devgg003/whattheport-linux/pull/2, https://github.com/guilhermefeitosa66/OpenEmux/issues/994 — headless Mutter and GNOME Shell in CI; `--devkit`; KWin proposal only (from search summaries).
68. https://docs.getutm.app/updates/v5.0/ — Venus Vulkan 1.3, OpenGL 4.1; desktop rendering over Vulkan does not work, use VirGL.
69. https://github.com/utmapp/UTM/discussions/7847 — UTM 5.0.5 beta, September 2026 (from a search summary).
70. https://github.com/microsoft/wslg — WSLg architecture: system distro with X server and Wayland server, sockets projected into the user distro.
