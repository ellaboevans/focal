# 08: Proposed architecture for our build

Working name: **"Focal"**. It is a placeholder; any name that is not "Monocle" will do (ADR-029).

## 8.1 Principles
1. **One brain, two bodies.** All behaviour (state, rules, gestures, commands, settings) lives in a platform-neutral core. Each OS gets a thin "platform adapter" that only *observes* (windows, displays, input) and *renders* (overlays).
2. **Zero permissions by default.** Optional capabilities (precision tracking, Tier B effects, Dock/taskbar hide) are opt-in, each with a clear explanation.
3. **No network.** No telemetry, licensing or auto-update in the personal build.
4. **Everything is a command.** Hotkeys, gestures, tray-menu items, URL scheme and CLI all produce the same command objects into one queue (ADR-016).
5. **Rebuild on doubt.** Any environment change (display, Space or desktop, sleep, DPI) tears down and rebuilds the overlays from state (ADR-021).
6. **Flags for experiments**, as Monocle does (ADR-030).

## 8.2 Component diagram (described)

    ┌──────────────────────────── Focal process ─────────────────────────────┐
    │                                                                         │
    │  INPUT SOURCES                CORE (platform-neutral)        OUTPUTS    │
    │  ─────────────                ───────────────────────        ───────    │
    │  Hotkey service  ───┐                                                   │
    │  Gesture engine  ───┤      ┌──────────────────────┐                     │
    │   (shake, corner,   ├────► │ Command bus (queue)  │                     │
    │    modifier peek)   │      └──────────┬───────────┘                     │
    │  Tray/menu-bar UI ──┤                 ▼                                 │
    │  URL scheme handler ┤      ┌──────────────────────┐    ┌──────────────┐ │
    │  CLI / IPC server ──┘      │ State machine        │───►│ Render plan  │ │
    │                            │ (Off/On/Peek/Suspend)│    │ (per display)│ │
    │  PLATFORM OBSERVERS        └──────────┬───────────┘    └──────┬───────┘ │
    │  ──────────────────                   │                       ▼         │
    │  Focus tracker ────────► Focus model ─┤            ┌──────────────────┐ │
    │  Window geometry ──────►  (focused    │            │ Overlay renderer │ │
    │  Display topology ─────►   set, rects)│            │ (mac: material + │ │
    │  Environment watcher ──►              │            │  mask; win: DWM  │ │
    │  (sleep, Space, DPI,     ┌────────────┴─────────┐  │  backdrop/z-order│ │
    │   power, transparency)   │ Rules engine         │  │  or Tier B)      │ │
    │                          │ (ignore, groups,     │  └──────────────────┘ │
    │                          │  app-wide, pins)     │                       │
    │  Settings store ◄──────► └──────────────────────┘    Settings UI window │
    │  (file + watcher)                                                       │
    └─────────────────────────────────────────────────────────────────────────┘

## 8.3 Core modules (shared)

| Module | Responsibility | Notes |
|---|---|---|
| **Command bus** | Typed commands with a source tag (hotkey, gesture, url, cli, ui); serialised processing on the core thread | ADR-016 |
| **State machine** | `Off`, `On(mode)`, `Peeking(until)`, `Suspended(reason)`; transitions trigger the render plan | §8.5 |
| **Focus model** | Normalised view of "what is focused": app ID, window IDs, rectangles, display ID | Fed by the platform observers |
| **Rules engine** | Given the focus model and settings, computes the **clear set** (windows to keep sharp) or **bypass** (ignored app, so no overlay) | ADR-015 |
| **Render planner** | For each display: effect parameters (blur, tint, grain, saturation, opacity), mode mask (Ambient gradient or Deep), clear regions, transition | Pure function from state to plan, so it is unit-testable |
| **Gesture engine** | Shake detection from pointer samples; corner-flick; modifier holds | ADR-010, ADR-022 |
| **Settings** | Schema, defaults, validation, migration, file watcher (hot reload), profiles | ADR-017 |
| **IPC/CLI protocol** | Request/response messages (JSON) over a Unix domain socket (macOS) or named pipe (Windows) | ADR-016 |

## 8.4 Platform adapters

| Concern | macOS adapter | Windows adapter |
|---|---|---|
| App shell | **Prohibited** activation policy (never takes focus, ADR-033), no Dock icon, status item; Settings is a separate helper app | Tray-only Win32 app, single instance |
| Focus tracking | Workspace activation notifications + on-screen window list (bounds, PID, z-order) | Foreground WinEvent hook |
| Geometry updates | Window list read off the main thread on activation and order changes, 4 Hz safety check; drag-rate polling only in mask mode; optional Accessibility observer in "precision mode" | Not needed for the z-order design; location-change hook only for cut-out cases |
| Overlay placement | Normal level, **ordered directly below the focused window** (ADR-003); cut-out mask as fallback for App Groups | **Directly below the foreground window** in z-order; non-topmost |
| Blur | System behind-window material; radius and saturation through the advanced-effects module (private, flagged) | DWM transient backdrop (Win 11 22H2+); Tier B capture renderer optional |
| Tint/grain/gradient | Core Animation layers above the material | DirectComposition visuals above the backdrop |
| Displays | Screen list + reconfiguration callback | Monitor enumeration + display/DPI change messages |
| Environment | Space change, sleep/wake, lock, Reduce Transparency, Stage Manager setting, "separate Spaces" setting | Power/session messages, virtual desktop switch, Transparency setting, Battery Saver, fullscreen/presentation state |
| Hotkeys | Carbon hot-key registration | System hotkey registration |
| Pointer | Mouse-location polling | Cursor-position polling |
| Dock/taskbar hide | Apple Events to System Events (Automation prompt) | App-bar auto-hide state message |
| URL scheme | Info.plist URL type | HKCU protocol registration |
| Login item | Service-management login item | HKCU Run key |

## 8.5 State machine

| State | Entered by | Leaves to | Overlay |
|---|---|---|---|
| **Off** | toggle/off command; start-up default | On | none |
| **On(Ambient \| Deep)** | toggle/on | Off, Peeking, Suspended | rendered per plan |
| **Peeking(until t)** | Shift+shake, corner flick, peek hotkey, hover-unblur | back to On when t passes **and** the modifier is released | faded out |
| **Suspended(reason)** | ignored app frontmost; desktop clicked; file drag; fullscreen game; screen locked; display rebuild in progress | back to On when the reason clears | hidden (fast fade) |

Mode switching (Ambient ↔ Deep) and effect changes are **parameter updates** inside On, not state transitions, so they animate smoothly.

## 8.6 Data model (settings, described in prose; ADR-017 covers the format)

- **general**: launch-at-login; start-enabled; menu-bar/tray click action; theme.
- **effect**: blur radius 0–100; blur-free flag; tint (preset, accent, or hex) and tint opacity 0–100; grain 0–100; monochrome on/off and intensity 0–100; overlay opacity 0–100; fade duration in ms; reveal style (fade or cursor); transition between windows on/off.
- **mode**: ambient or deep; ambient gradient falloff (distance and softness).
- **displays**: per-screen or global; per-display overrides (enabled, effect profile); "dim displays without keyboard focus" option.
- **rules**: ignored apps (by bundle ID or executable path); app groups (name and list of apps); app-wide focus on/off; pinned windows (session-only); desktop-click reveals.
- **gestures**: shake enabled; sensitivity 1–10; shake-toggle action (on/off); shake-peek modifier and action; peek minimum duration; corner peek (corners selected, dwell or flick); hover-unblur.
- **hotkeys**: toggle, mode, ignore, peek, settings.
- **environment**: auto-hide Dock/menu bar or taskbar; Stage Manager strip clear/blur (Mac); suspend in fullscreen games (Win); low-power fallback to blur-free; Reduce Transparency fallback.
- **advanced**: Tier B renderer (Win); private-material tweaks (Mac); experimental flags.
- **profiles**: named effect presets (for example "Calm", "Deep work", "Light mode"), with optional automatic switching by system appearance (light or dark).

## 8.7 Main event flows

**A. Focus change (macOS)**
App activation notification → focus tracker reads the window list → focus model updated → rules engine → render planner computes new holes → renderer animates mask (window-to-window transition) → done. Target: under 50 ms to a stable frame.

**As built (Phase 3, `focal_core::fade`):** there is no mask to animate yet, so a window-to-window transition is a crossfade between two overlay windows per display. The spare one is ordered below the new window and fades in, and the old one fades out where it is. The window you switched to is sharp at once, and the one you left blurs over `fade_ms` (default 220 ms, smoothstep). Turning the blur on or off, and ignored apps, fade the current overlay. A partial fade reverses from where it is. An app in front with no window gets 0.3 s of grace before the overlay fades, because apps that are launching have none for about 200 ms. Frames come from a 120 Hz timer that runs only during a fade (idle CPU is unchanged at about 0.2%).

**Spaces (as built, ADR-028):** each display keeps one overlay pair per Space, so a Space's blur slides with its windows. While a Space slides (wallpapers off their display's origin in the window list), Focal changes nothing. After the slide, a display whose pair is no longer on screen switches to the pair for the new Space.

**Gradient and texture (as built):** `[gradient]` limits the blur to a band that is deepest at one screen edge and fades out by `reach`. The blur's radius follows the gradient through Core Animation's `variableBlur` filter on the backdrop layer (spike S10, ADR-004). The radius is cubic in the mask, and the background is captured at full resolution while a gradient is on. An alpha mask (`CAGradientLayer`) on the blur view is boosted ×3, so it fades only where the radius is near nil. The tint and texture get the plain gradient as their own masks. Without `variableBlur`, one plain alpha mask blends blurred into sharp. The stops come from `GradientParams::stops` in the core, and the fall-off is eased so no band shows where it starts. Textures (`grain`, `frost`, `mist`: fogged glass with droplets) are generated by `focal_core::texture` as seamless tiles in premultiplied RGBA. The generator is deterministic and takes about 20 ms per kind, once. Each overlay covers itself with tile layers that share one `CGImage`, pixel for pixel. Strength is the layer's opacity, so moving the slider never redraws the tile.

**B. Focus change (Windows, Tier A)**
Foreground hook fires → debounce about 16 ms → rules engine → if bypass, hide overlay; otherwise **re-insert each monitor's overlay directly below the new foreground window** (plus extra clear windows for groups or app-wide focus) → animate tint and opacity.

**C. Window dragged (macOS)**
Order-below mode (default): nothing to do. The overlay sits under the window in z-order, so the window moves sharp with no tracking (S4). Mask mode (App Groups, fallback): mouse-down detected → geometry polling at display refresh rate → hole follows the window → mouse-up → polling drops to the 4 Hz safety check.

**D. Shake to toggle**
Pointer samples at about 120 Hz → gesture engine finds N direction reversals within T ms above amplitude A (scaled by sensitivity) → emit toggle, or peek if the modifier is held → re-arm after 0.8 s of quiet (ADR-010).

**As built (Phase 3, `focal_core::shake`):** the macOS app polls the pointer (120 Hz while moving, 15 Hz at rest, off when both actions are disabled) and feeds `Gestures::push`. A shake sends `Toggle`. A Shift-shake sends `Suspend(Peek)`, and `Resume(Peek)` follows once Shift is up and at least 2 s have passed. The menu-bar status reads "Peeking behind the blur" (the same for a timed `peek/<seconds>` command). The Settings window has a Gestures page with both switches and the sensitivity slider (warning at 8+).

**Quick panel (as built, `crates/macos/src/panel/`):** clicking the menu-bar iris opens a glass panel of tiles: ignore the app in front, the iris power button, shake, the blur, tint and texture sliders, the four textures, monochrome and the gradient. It is a borderless, non-activating `NSPanel` at the status-bar level. It can become key, so Escape closes it and its controls draw active, but Focal never activates, so the app in front keeps focus. A global mouse-down monitor (no permission needed) closes it on a click elsewhere. The glass is `NSGlassEffectView` on macOS 26 and later, the popover material before that. The window shadow is off: a key borderless window's shadow outlines its frame, not the glass. The window has a 40 pt clear margin, so the glass's own soft shadow fades out instead of being cut off at the window's edges. The menu-bar icon is drawn outside Focal's process, so pressing it reaches the outside-click monitor; the monitor ignores clicks on the icon and leaves them to the icon's action, which closes the panel. A change applies at once (`ApplySettings`) and is written to `settings.toml` 0.3 s after the last one, so dragging a slider writes the file once. The watcher reads that save back a moment later, maybe after newer clicks, so Focal ignores text it wrote itself. "More settings…" (or ⌃⌥⌘,) turns the same glass into a scrolling page of every option (`panel/more.rs`), replacing the separate Slint Settings window: its controls are native switches, sliders and a pop-up of running apps to ignore, plus a pill segmented control of Focal's own whose thumb glides between choices. They are built once and updated in place so a redraw never interrupts a drag. Shortcuts are recorded with a local key monitor, which works because the panel can be key. LOOK, GRADIENT and TEXTURE each have a Reset chip that restores only that card's settings (LOOK keeps the blur level and the texture). The first press turns it into an orange "Reset?" for 3 s, and a second press resets, so a stray click can't wipe a card. Accessibility (`panel/ax.rs`): Focal draws its own tiles, chips and segments, so it tells VoiceOver what they are. The toggles read as switches with their state, and the textures, segments and swatches as radio buttons in named groups. Sliders are named and speak their units. Icons, captions and value labels are hidden from VoiceOver; for text fields and image views that has to be set on the cell. The order VoiceOver reads in follows the layout. Reset prompts are announced, and the overlay windows are hidden so VoiceOver goes straight past the blur. Reduce Motion makes page switches, opening and the segment thumb instant. Increase Contrast strengthens edges and secondary text. Keyboard focus starts empty, as in Control Center, and the focus ring follows each tile's rounded corners. Both pages stay inside the glass and only hide: swapping the glass's content view let Liquid Glass fade the old page's layers out in the wrong place. Motion is stepped by a display-rate timer whose clock starts on the first tick. Switching pages slides and fades them while the window's height eases about its top edge. Opening and closing can't fade the glass, because below full opacity it drops its blur and pops back at the end. Instead it unfolds down from the menu bar, or folds back up, while its controls fade.

**E. Display hot-plug or wake**
Environment watcher → state `Suspended(rebuild)` → destroy overlays → enumerate displays → create overlays → recompute focus → resume previous state.

**F. URL/CLI command**
OS delivers the URL (or the CLI connects to the socket or pipe) → parse → command bus → state change → (CLI only) reply with a JSON state snapshot.

**App groups and pinned windows (as built, ADR-015):** two more ways to keep a window sharp besides the focused one, both through the hole mask app-wide focus uses (`plan::hole_mask`, `OverlayPlan::mask`).
- **Groups** (`rules.groups`): while an app in a group is in front, each other member's front window on each display stays sharp, or every window with app-wide focus on. Groups match windows by bundle ID, so `Snapshot::app_ids` maps processes to bundle IDs. The adapter looks each process up once with `NSRunningApplication`.
- **Pins** are session-only and live in the engine as (window ID, process) pairs. They come from `Command::PinFocused`, `TogglePinFocused`, `Pin(id, pid)`, `Unpin(id)` and `UnpinAll`, so the shortcut (⌃⌥⌘P), the menu, the panel and `focal pin` all share them. Each observation also checks every pinned window by ID across all Spaces (`CGWindowListCopyWindowInfo` with `OptionIncludingWindow`) and unpins the ones that have closed.
- **Panel**: a row of two tiles above the footer, Pinned (lit while any window is) and Groups, each with a count. Each opens More settings scrolled to its card.
  - The App groups card shows one line per group: a name field, the apps' icons and an arrow. The open group lists its apps with Remove, plus "Add an app…" and Delete. "New group with…" starts a group.
  - The Pinned windows card lists each window with Unpin, plus "Pin a window…" and "Unpin all". "Pin a window…" is a menu of the windows on this screen by app and size, with no slivers under 120 pt.
  - Window titles and minimised windows would need Accessibility access, so the menu has neither, and Focal stays permission-free (ADR-009). When it can offer at most the window in front, it says other windows are on other Spaces.

## 8.8 Repository layout (proposal, as a folder description, not code)

- `core/`: state machine, rules, planner, gestures, settings, protocol (no OS dependencies; fully unit-testable)
- `platform-macos/`: AppKit shell, observers, overlay renderer, advanced-effects module (flagged)
- `platform-windows/`: Win32 shell, hooks, DWM renderer, Tier B renderer (flagged)
- `cli/`: thin client for the IPC protocol (built: `src/cli.rs` in the `focal` binary; the grammar is `crates/core/src/remote.rs`, the server `crates/macos/src/remote.rs`)
- settings UI: on macOS, the glass panel in `crates/macos/src/panel/` (ADR-034); on Windows, a Slint window (Fluent style) run as `focal.exe --settings`, a process of its own that edits `settings.toml` (`crates/windows/src/settings_window.rs`)
- `tools/`: pointer-trace recorder and replayer for gesture tuning; overlay test harness (doc 11)
- `docs/`: these research files and ADRs
