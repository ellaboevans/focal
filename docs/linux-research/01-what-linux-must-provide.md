# 01: What Focal needs from Linux (the port contract)

*Written from the code at `c48ed6a` (v1.3.0), 2026-12-08. Every line here is read from the source, not from the older design docs.*

This file lists what a Linux adapter (`crates/linux`) has to give `focal-core`, and what the macOS and Windows adapters use to give it. The other files in this folder ask, for each item, whether Linux can provide it and how.

## 1. How Focal is put together

- `crates/core` (about 4,900 lines) holds all behaviour: the state machine (`engine.rs`), the planner (`plan.rs`), fades (`fade.rs`), gestures (`shake.rs`, `corner.rs`), settings (`settings.rs`), the URL and command-line grammar (`remote.rs`), status text and JSON (`status.rs`), textures (`texture.rs`). It calls no OS API.
- An adapter observes the screen, feeds the core a `Snapshot`, and draws the `Plan` the core returns. `crates/macos` is about 6,500 lines and `crates/windows` about 4,200.
- The loop, on every platform:
  1. Something changes (focus, a window moves, a timer, a hotkey, a command).
  2. The adapter builds a `Snapshot` and calls `Engine::observe`.
  3. `Engine::plan()` returns one `OverlayPlan` per display plus `EffectParams`.
  4. The adapter places and draws each display's overlay.

## 2. The contract

"Hard" marks the items Linux desktops are known to restrict. They decide whether a port is possible on a given desktop.

### A. Observing

| # | The core needs | Where in the code | macOS | Windows | Hard on Linux? |
|---|---|---|---|---|---|
| A1 | Displays: an ID and a frame each, in one global coordinate space | `geometry::Display` | `NSScreen` | `EnumDisplayMonitors`, physical pixels | No |
| A2 | **Every normal app window on screen, front to back**, each with a stable ID, its process ID and its frame in global coordinates. Focal's own windows left out. | `Snapshot::windows`, `geometry::Window` | `CGWindowListCopyWindowInfo` (no permission) | `GetTopWindow`/`GW_HWNDNEXT`, `DWMWA_EXTENDED_FRAME_BOUNDS` | **Yes** |
| A3 | The app in front: process ID, an app identifier, a name | `Snapshot::frontmost`, `geometry::App` | `NSWorkspace` | `GetForegroundWindow` + program file name | **Yes** |
| A4 | An app identifier for every window's process, for ignored apps and app groups | `Snapshot::app_ids`, `platform::APP_ID` | bundle ID | program file name (`chrome.exe`) | Partly |
| A5 | To be told when focus, stacking or geometry changes, plus a 4 Hz safety re-check | `controller::TICK` | workspace notifications | `SetWinEventHook` | **Yes** |
| A6 | Window frames must be the *visible* frame. Invisible resize borders or shadow margins would show as sharp strips around holes and break the full-screen test. | `geometry::stack_fills`, `plan::hole_mask` | exact already | extended frame bounds | Yes (client-side shadows) |
| A7 | The pointer's global position, whether a button is down, whether Shift is down, sampled at 60–120 Hz while it moves | `shake::Sample`, `corner::CornerPeek` | `NSEvent.mouseLocation` polling | `GetCursorPos`, `GetAsyncKeyState` | **Yes** |
| A8 | A click on bare desktop, and which process owns the desktop | `desktop::DesktopFocus` | global mouse monitor + window list | foreground is `Progman`/`WorkerW` | **Yes** |
| A9 | Whether a drag (of files) is in progress | `Suspension::FileDrag` | drag pasteboard | `SysDragImage` window visible | **Yes** |
| A10 | Sleep, wake, lock, unlock, display hot-plug, scale change | `Suspension::{Sleep, SessionInactive, DisplayRebuild}` | workspace notifications | `WM_POWERBROADCAST`, session notifications | No |
| A11 | Dark mode, "reduce transparency", high contrast, reduce motion, the accent colour | `plan::Environment`, `color::TintColor::Accent` | `NSWorkspace` accessibility options | `UISettings`, `SPI_GETHIGHCONTRAST` | No |

### B. Drawing

| # | The core needs | Where in the code | macOS | Windows | Hard on Linux? |
|---|---|---|---|---|---|
| B1 | Two overlay surfaces per display that cover it fully | `fade::Fader` (two "slots") | borderless `NSWindow` | layered popup | No |
| B2 | Overlays pass every click and key through and never take focus | ADR-033 | `ignoresMouseEvents`, activation policy Prohibited | `WS_EX_TRANSPARENT \| WS_EX_NOACTIVATE` | No |
| B3 | **Each overlay sits directly below one named window of another app in the stacking order** (`OverlayPlan.below`), or behind every window when `None` | `plan::OverlayPlan`, ADR-003, ADR-006 | `orderWindow:relativeTo:` | `SetWindowPos(hwndInsertAfter)` | **Yes** |
| B4 | **The overlay blurs what is behind it, live**, including other apps' windows and the wallpaper, with no screen-capture permission | ADR-004, ADR-007, ADR-009 | system backdrop layer | host backdrop brush | **Yes** |
| B5 | Blur radius 0.5 to 80 points from a slider | `plan::blur_radius` | private backdrop filter | extra Gaussian on top of the system blur | Yes |
| B6 | Saturation 0 to 1 (monochrome) applied to what is behind | `EffectParams::desaturate` | private filter | saturation effect | Yes |
| B7 | A tint colour and alpha over the blur | `EffectParams::tint` | layer | brush | No |
| B8 | A texture tile (grain, frost, mist) repeated over the overlay, with an opacity | `texture::render` (RGBA tile) | tiled layers | tiled brush | No |
| B9 | A gradient: effect deepest at one edge, fading out. Ideally the blur *radius* falls off, not only its alpha | `GradientParams::{alpha_at, radius_at}` | `variableBlur` | alpha mask only | Radius: yes |
| B10 | Holes: rectangles (rounded) cut out of the overlay and filled back in, painted in order | `plan::MaskStep` | mask layer | composition mask | No, if we draw the overlay ourselves |
| B11 | Overall alpha per slot, animated at up to 120 Hz for fades and crossfades | `Fader::view`, `controller::FRAME` | timer | timer | No |
| B12 | The cursor reveal: a soft circle that grows from the pointer across every display | `controller::REVEAL_TIME` | mask | mask | No, given B10 |
| B13 | Overlays stay out of screen readers, the task switcher and the taskbar | ADR-032 | accessibility hidden | tool window | Depends |

### C. Shell and integration

| # | The core needs | Where in the code | macOS | Windows | Hard on Linux? |
|---|---|---|---|---|---|
| C1 | Four global hotkeys, re-registered when settings change, failing cleanly on conflict | `Action::RegisterHotkeys`, `hotkey.rs` | Carbon | `RegisterHotKey` | **Yes** (Wayland) |
| C2 | A status icon with three states, a tooltip and a menu; a click can toggle | `status::menu_text`, ADR-018 | status item | notification-area icon | Partly (GNOME) |
| C3 | A settings UI covering every option | ADR-019, ADR-034 | AppKit glass panel | Slint window, own process (`focal --settings`) | No (Slint runs on Linux) |
| C4 | The `focal` command talks to the running app | `remote::socket_path`, `src/cli.rs` | Unix socket | named pipe | **No: `cli.rs` already works on any Unix** |
| C5 | `focal://` links reach the running app, and start it if needed | `src/main.rs` | LaunchServices | registry + forward over the pipe | No |
| C6 | Launch at login | `Action::SetLaunchAtLogin` | `SMAppService` | `Run` key | No |
| C7 | One instance per user | `single_instance()` in `src/main.rs` | file lock | file lock | No: same code |
| C8 | Settings and log paths | `settings::default_path`, `logger::log_path` | `~/Library/…` | `%APPDATA%` | No, but see §3 |
| C9 | Open a link in the browser, open the settings file, reveal the log | `controller::updates_url` | `NSWorkspace` | `ShellExecuteW` | No (`xdg-open`) |
| C10 | No network, no telemetry, no permission prompt for the core | ADR-009, ADR-026 | holds | holds | **Under question on Wayland** |
| C11 | A signed, one-step install | ADR-025, `docs/releasing.md` | notarized DMG | Inno Setup installer, winget | Different norms |

## 3. What the code does on Linux today

Checked on 2026-12-08 with `cargo check --target x86_64-unknown-linux-gnu --workspace --locked`: **it compiles.** `focal-macos` and `focal-windows` are empty on Linux, and `src/main.rs` logs "Focal runs on macOS and Windows only" and exits.

The core has no Linux branch. Every `#[cfg(not(windows))]` item is really "macOS", so a Linux build inherits Mac values:

| Item | File | Linux gets today | Linux should get |
|---|---|---|---|
| Default ignored app | `platform.rs:21` | `com.apple.finder` | The file manager and desktop of the session, or nothing |
| Default hotkeys | `platform.rs:29` | `ctrl+alt+cmd+f` (Super on Linux) | To decide. `Super` combinations are heavily used by GNOME and KDE. |
| Hotkey display | `hotkey.rs:122` | `⌃⌥⌘F` | `Ctrl+Alt+Super+F` |
| Modifier name in the file | `platform.rs:35` | `cmd` | `super` (keep `cmd` and `win` as aliases) |
| App identifier wording | `platform.rs:14` | "bundle ID" | Desktop file ID or `app_id` / `WM_CLASS` |
| "Reduce Transparency" wording | `platform.rs:6` | macOS wording | Per desktop |
| Start hint | `platform.rs:41` | `open -a Focal` | `focal` or the app launcher |
| Help text | `remote.rs:311` | macOS text | Linux text |
| Default settings file text | `settings.rs:506` | Mac comments and defaults | Linux text |
| Settings path | `settings.rs:545` | `~/.config/focal/settings.toml` | `$XDG_CONFIG_HOME/focal/settings.toml` (same when unset) |
| Socket path | `remote.rs:250` | beside the settings file | `$XDG_RUNTIME_DIR/focal.sock` is the convention |
| Log path | `logger.rs:44` | `~/.focal/focal.log` | `$XDG_STATE_HOME/focal/focal.log` |
| Lock file | `main.rs:52` | beside the log | `$XDG_RUNTIME_DIR` |
| `Rect` comment | `geometry.rs:1` | "points" (Mac) or physical pixels (Windows) | Decide: logical or physical pixels. Wayland speaks logical; X11 speaks physical. |

`.github/workflows/ci.yml` runs macOS and Windows only. Adding `ubuntu-latest` would keep the core honest from day one.

## 4. The five questions that decide the port

Everything in sections A, B and C that is not marked hard is ordinary work. The port stands or falls on these, per desktop:

1. **A2/A3/A5:** Can an ordinary app learn every window's frame, process and stacking order, and be told when they change?
2. **B3:** Can it put its own surface *between* other apps' windows, directly below a chosen one?
3. **B4–B6:** Can it get a live blur of other apps' windows behind that surface, with a chosen radius and saturation, without asking to record the screen?
4. **A7:** Can it read the global pointer position and Shift state?
5. **C1:** Can it register global hotkeys?

On X11 the expected answer to 1, 2, 4 and 5 is yes. On Wayland the protocol's design says no to all five for an ordinary client, and each compositor offers its own way round. The research files take each desktop in turn.
