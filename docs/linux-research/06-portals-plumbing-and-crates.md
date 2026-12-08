# 06: Portals, desktop plumbing, capture and crates

*Desk research, 2026-12-08. Nothing here was run on a Linux machine. Labels: **Confirmed** = read in a primary source today; **Corroborated** = secondary sources agree; **Inferred** = engineering inference, with the experiment that would settle it. Numbers in [brackets] refer to "Sources".*

## Verdict

- The desktop-neutral layer covers the easy two thirds of section C and A10/A11 well: tray (StatusNotifierItem via `ksni`), settings (portal `Settings`), sleep and lock (logind), URL scheme, autostart, paths. None of these shows a prompt.
- It does **not** solve the five hard questions. No portal gives the window list, stacking, or a pointer position. `GlobalShortcuts` solves hotkeys only on GNOME 48+, KDE and Hyprland, and there the *desktop* owns the keys, not Focal's settings file.
- The capture fallback for B4 (portal `ScreenCast`) breaks promise C10 everywhere it works: one consent dialog, and a "screen is being shared" indicator for as long as Focal runs. GNOME's indicator cannot be turned off by an app.
- A monitor stream contains Focal's own overlay. Only KWin 6.6+ can drop a window from capture cleanly, and not through a client API. So capture-and-blur is at best a KDE-only or per-window design. Treat it as a last resort.
- Hotkeys have one neutral fallback that already exists: the user binds a key in their compositor to `focal toggle`. The CLI and Unix socket work today.
- Crates are healthy. `zbus`, `ashpd`, `ksni`, `wgpu`, `wayland-client`, `x11rb`, `pipewire`, `slint` all released in 2026. Watch three things: the zbus 5/6 split, MSRV (Slint 1.19 already needs Rust 1.95 against the declared 1.89), and Slint's licence.
- The Slint settings window ports with small changes. Slint 1.17+ also ships a tray element built on `ksni`.

## 1. xdg-desktop-portal

**Current release: 1.22.1, 2026-06-17** (1.22.0 on 2026-06-08; 1.21.x were pre-releases; 1.20.4 is the old stable). **Confirmed** [1]. Backend releases seen: xdg-desktop-portal-gnome 51.0 (2026-09-13), xdg-desktop-portal-kde 6.8.4 (2026-12-01). **Confirmed** [12][15]. I could not read release tags for the hyprland, wlr, cosmic, gtk and xapp backends (GitHub API rate limit); their `.portal` files below are from the default branch today.

Portals are D-Bus services on the session bus. They work for unsandboxed apps. Interface versions in 1.22.1: GlobalShortcuts 2, ScreenCast 6, RemoteDesktop 2, InputCapture 2, Settings 2, Background 2, OpenURI 5, Notification 2, host Registry 1. **Confirmed** [2]–[8].

### Portal × backend support

Read from each backend's `.portal` file. **Confirmed** [12][15][17][20]–[24]. "Yes" means the interface is listed, not that every option works.

| Portal | gnome | kde | hyprland | wlr | cosmic | gtk | xapp | lxqt |
|---|---|---|---|---|---|---|---|---|
| GlobalShortcuts | Yes (48+) | Yes (v2) | Yes (no key assignment) | No | **No** | No | No | No |
| ScreenCast | Yes | Yes | Yes | Yes | Yes | No | No | No |
| RemoteDesktop | Yes | Yes | No | No | Yes | No | No | No |
| InputCapture | Yes | Yes | Yes | No | No | No | No | No |
| Settings | Yes | Yes | No | No | Yes | Yes (build option) | Yes | No |
| Background | Yes | Yes | No | No | No | No | Yes | No |
| Notification | Yes | not listed | No | No | No | Yes | No | No |
| Screenshot | Yes | Yes | Yes | Yes | Yes | No | Yes | No |

Notes:
- `UseIn`: gnome → GNOME; kde → KDE; hyprland → `wlroots;Hyprland;sway;Wayfire;river`; wlr → `wlroots;sway;Wayfire;river;phosh;Hyprland`; xapp → `X-Cinnamon;MATE;XFCE`. **Confirmed** (same files).
- Sway, river, Wayfire and labwc users normally get `-wlr` plus `-gtk`: ScreenCast and Settings, nothing else. **Corroborated** (common setup; depends on each user's `portals.conf`).
- OpenURI needs no backend interface of its own (the frontend does it, with `AppChooser` for the picker). **Inferred** from the `.portal` lists.

### GlobalShortcuts (C1)

- **Model.** `CreateSession`, then `BindShortcuts(session, [(id, {description, preferred_trigger})], parent_window)`. Then `Activated` / `Deactivated` signals carry the shortcut ID. `ListShortcuts` returns what is bound. **Confirmed** [2].
- **The user decides the keys.** `BindShortcuts` "will typically result [in] the portal presenting a dialog showing the shortcuts and allowing users to configure" them. The reply is "a subset" of what was asked, possibly empty. **Confirmed** [2].
- **The app can suggest.** `preferred_trigger` uses the XDG shortcuts spec syntax (e.g. `CTRL+ALT+f`). It is a hint only. **Confirmed** [2].
- **Bind once per session.** "An application can only attempt bind shortcuts of a session once." To change the set, close the session and open a new one. **Confirmed** [2].
- **Rebinding later.** `ConfigureShortcuts(session, parent_window, {activation_token})` was added in interface v2 (xdg-desktop-portal 1.21.0, stable in 1.22). It only asks the desktop to *show its own* shortcut UI. The app still cannot set keys. `ShortcutsChanged` tells the app when the user changed them. **Confirmed** [1][2].
- **Consequence for Focal.** `Action::RegisterHotkeys` from the settings file cannot be honoured through the portal. The settings file's hotkeys become a first-run suggestion. The settings window should show the desktop's `trigger_description` and offer a "Change…" button that calls `ConfigureShortcuts`. **Inferred**.
- **Host apps and the app ID.** Since 1.21.0 the frontend refuses a session when the app ID is empty: error `NotAllowed`, "An app id is required". **Confirmed** [1][9]. A host app gets an ID in one of two ways:
  1. The frontend reads the systemd unit of the process. A name like `app-<launcher>-<ID>-<random>.scope` gives the ID, if `<ID>.desktop` exists. This works when the desktop launched the app, not from a terminal or a plain autostart on a non-systemd session. **Confirmed** [10].
  2. The app calls `org.freedesktop.host.portal.Registry.Register(app_id, {})`. Added in 1.19.4 (2025-02-15), stable since 1.20.0 (2025-02-19). It must be the first portal call on that D-Bus connection, can be done once, and the ID "must be able to match the basename of a .desktop file". **Confirmed** [1][3][10].
  So Focal must install `<app-id>.desktop` and call `Register` first. `ashpd` 0.14 has `register_host_app` and `register_host_app_with_connection`. **Confirmed** [61].
- **GNOME.** Backend added in xdg-desktop-portal-gnome 48.rc (GNOME 48, March 2025); fixes in 49, 50 and 51. **Confirmed** [13]. The backend hands the request to GNOME Settings (`org.gnome.Settings.GlobalShortcutsProvider`), passing the preferred trigger, and implements `ConfigureShortcuts`. **Confirmed** [14]. Whether GNOME prompts again on later runs for the same IDs: **not verified**.
- **KDE.** Interface v2. New shortcut IDs show a dialog asking to add them, with the preferred keys pre-filled. IDs the app bound before are restored with no dialog. If the user declines, KDE registers them with no keys "so we don't prompt on next application start". `ConfigureShortcuts` opens System Settings at `kcm_keys/<component>`. **Confirmed** [16].
- **Hyprland.** The backend registers each shortcut with an empty trigger and shows no dialog. The user must bind it in their config: `hl.bind("SUPER + SHIFT + A", hl.dsp.global("appid:id"))`, found with `hyprctl globalshortcuts`. `preferred_trigger` is ignored. **Confirmed** [18][19]. This is no better than binding a key to `focal toggle`.
- **wlr, COSMIC, Cinnamon, Xfce, MATE.** No backend. **Confirmed** [20][21][23].

### ScreenCast (capture fallback for B4)

- **What it is.** `CreateSession` → `SelectSources` → `Start` → `OpenPipeWireRemote`. The app gets a PipeWire fd and one stream per source. **Confirmed** [4].
- **Sources.** `types` bitmask: 1 MONITOR, 2 WINDOW, 4 VIRTUAL (a new virtual monitor). `multiple` allows several. Monitor streams report `position` and `size` in compositor coordinates. **Confirmed** [4].
- **Prompt.** `Start` "will typically result [in] the portal presenting a dialog letting the user do the selection". **Confirmed** [4].
- **Prompt once.** `persist_mode` 2 = "until explicitly revoked". `Start` then returns a `restore_token`. Each token is single-use; every start returns a new one to store. If the monitor is gone or permission was withdrawn, the user is prompted again. Added in v4. **Confirmed** [4]. KDE implements restore data for outputs, windows and regions. **Confirmed** [40]. Support in the wlr, hyprland and cosmic backends: **not verified**.
- **Cursor.** Modes 1 Hidden (default), 2 Embedded, 4 Metadata. **Confirmed** [4]. Focal would use Hidden.
- **Buffers.** PipeWire negotiates DMA-BUF (with modifiers) or shared memory per stream. **Corroborated** [68]. The consumer must handle both.
- **Rate and latency.** The compositor pushes a frame after it composites, so a blur made from the stream is at least one frame behind what is on screen. A window dragged over the overlay would show a trailing blurred copy. **Inferred**; measure with a prototype.
- **v6 change.** Streams carry `pipewire-serial`; connect by serial, not by node ID. **Confirmed** [4].

**Does a monitor stream include Focal's own overlay? Yes.** A monitor stream is the composited output. The portal has no "exclude this window" option, and neither has `ext-image-copy-capture-v1`, whose only option is `paint_cursors`. **Confirmed** for the two protocols [4][36]; **Corroborated** for the behaviour [37]. Per compositor:

| Compositor | Way to keep a window out of capture | Usable by Focal? |
|---|---|---|
| KWin 6.6+ | `Window::excludeFromCapture` ("Exclude this window from ScreenCast", applied to transients). Set by the user from the window menu, by a window rule (6.7+), or from a KWin script. The window becomes invisible in the stream. **Confirmed** [29][30][31] | Yes, with a KWin script or rule. No Wayland client request for it. |
| Mutter | None in the portal or in `org.gnome.Mutter.ScreenCast`. One project works round it with a Shell extension that depends on paint timing. **Corroborated** [37] | No |
| Hyprland | Window rule `no_screen_share`: "drawing black rectangles in their place". Layer rule `no_screen_share`: "Hides the layer". **Confirmed** [32][33] | Window rule: no (black, not see-through). Layer rule: maybe; needs a test. User must edit their config. |
| niri | `block-out-from "screencast"`: "replaced with solid black rectangles"; the layer-rule doc also shows `kind="hide"`. **Confirmed** [34][35] | Black: no. `kind="hide"`: maybe; needs a test. User config. |
| sway / wlroots | Nothing found | No |

How others avoid the feedback loop: capture individual windows (WINDOW sources) and composite them themselves; capture a region that the overlay does not cover; or tell the user to move the tool out of the way. **Corroborated** [37]. For Focal, per-window capture means: a portal pick per window (new windows are not in a restored session), then re-drawing the desktop from those streams. That is writing a second compositor. **Inferred**.

**The "being shared" indicator.**
- GNOME: `ScreenSharingIndicator`, a panel button labelled "Stop Screen Sharing" (icon `screencast-stop-symbolic`), shown while any sharing handle is live, kept visible at least 5 s. No setting to hide it in this code. **Confirmed** [38]. Third-party Shell extensions exist to hide it. **Corroborated** [39].
- KDE: the portal backend creates a `KStatusNotifierItem` per session (`media-record` icon, "Screen casting") in the system tray. **Confirmed** that the backend uses KStatusNotifierItem [40]; details **Corroborated** [41]. The user can hide the entry in tray settings; the app cannot.
- Hyprland, wlr, COSMIC: **not verified**. No built-in panel; depends on the bar.
- For a product whose line is "nothing recorded", a permanent red or orange "sharing" mark is the opposite message, and one click on GNOME's button kills the blur.

### RemoteDesktop and InputCapture (A7)

- `RemoteDesktop` only *injects* input (`NotifyPointerMotion`, `NotifyPointerMotionAbsolute`, …). It has no call or signal that reports where the pointer is. **Confirmed** [7].
- `InputCapture` delivers events over libei only after the pointer crosses a barrier the app set, and while active the events go "directly to the application instead of using those events to update the pointer position on-screen". "There is currently no way for an application to activate immediate input capture." It takes the pointer away; it does not observe it. **Confirmed** [8].
- One side door: a `ScreenCast` stream with `cursor_mode` 4 sends the cursor as PipeWire metadata, and `spa_meta_cursor` has a `position` field. **Confirmed** [4][42]. That gives a pointer position on every desktop with ScreenCast, but only while screen sharing is live, with its prompt and indicator. It gives no button or Shift state.
- **Conclusion.** There is no desktop-neutral, prompt-free way to read the global pointer position on Wayland. **Confirmed** by absence in the portal interfaces. On X11, `XQueryPointer` works; compositor-specific routes are in the other files.

### Settings (A11)

- Namespace `org.freedesktop.appearance`: `color-scheme` (u: 0 none, 1 dark, 2 light), `accent-color` ((ddd) sRGB 0–1; out of range = unset), `contrast` (u: 0 normal, 1 higher), `reduced-motion` (u: 0 none, 1 reduced). **Confirmed** [5].
- `reduced-motion` was added in xdg-desktop-portal 1.21.0 (2026-01-21), so stable in 1.22. **Confirmed** [1].
- Read with `Read`/`ReadAll`; changes arrive as the `SettingChanged` signal. No prompt. Works unsandboxed. **Confirmed** [5]. `ashpd` wraps all four keys and their change streams. **Confirmed** [61].
- Backends, from their source: gnome serves all four; kde serves color-scheme, accent-color, reduced-motion (contrast not seen in my grep); gtk serves color-scheme and contrast only; xapp serves contrast, color-scheme, accent-color. **Confirmed** [25]–[28]. cosmic lists Settings; keys **not verified**.
- There is no "reduce transparency" key. `plan::Environment`'s reduce-transparency input has no portal source; treat high contrast as its stand-in or read desktop-specific settings. **Confirmed** by absence [5].

### Background (C6) versus writing the autostart file

- `RequestBackground(parent_window, {reason, autostart, commandline, dbus-activatable})`. **Confirmed** [6].
- For a host app the frontend itself writes `$XDG_CONFIG_HOME/autostart/<app-id>.desktop` (with an `X-XDP-Autostart` key). Since 1.21.0 it refuses when there is no valid app ID ("Autostart not supported (no AppId detected)"). **Confirmed** [1][11].
- So the portal does, with more moving parts, what Focal can do in one file write. The XDG autostart spec (v0.5): `$XDG_CONFIG_HOME/autostart/*.desktop`, default `~/.config/autostart/`; `Hidden=true` disables an entry. **Confirmed** [60].
- **Recommendation:** write and delete `~/.config/autostart/<app-id>.desktop` directly. No prompt, works on every desktop that honours the spec. Use `Background` only in a Flatpak build. **Inferred**. Whether GNOME or KDE show a dialog for `RequestBackground` from a host app: **not verified**.
- sway, Hyprland, river and niri do not process XDG autostart themselves; users start things from their config, or run `systemd --user` with `xdg-desktop-autostart.target`. A user unit `WantedBy=graphical-session.target` is the alternative there. **Corroborated**; check per compositor in the other files.

### OpenURI, Notification

- `OpenURI` (v5): opens a URI or file in the default app; `SchemeSupported` since 1.19.1. For a host app `xdg-open` does the same with no dependency. **Confirmed** [1].
- `Notification` (v2 since 1.19.1): desktop notifications keyed by app ID. Focal shows none today; not needed. **Confirmed** [1].

## 2. Tray icon (C2)

- **Protocol.** StatusNotifierItem (SNI): the app exports `org.kde.StatusNotifierItem` on the session bus and registers with `org.kde.StatusNotifierWatcher`. Properties include `IconName` / `IconPixmap`, `Title`, `ToolTip`, `Status`, `Menu` (object path of a `com.canonical.dbusmenu` menu). Methods the host calls: `Activate(x,y)`, `SecondaryActivate`, `ContextMenu`, `Scroll`. **Corroborated** (spec read via `ksni` and Slint docs [45][54]).
- **Hosts.**

| Desktop | SNI host | Label |
|---|---|---|
| KDE Plasma | Built in | Corroborated [67] |
| GNOME | None. Needs the "AppIndicator and KStatusNotifierItem Support" extension | Confirmed [43] |
| Ubuntu (GNOME) | Extension preinstalled and enabled | Corroborated [67] |
| Fedora Workstation, Debian GNOME | Not installed by default | Corroborated [67] |
| Xfce 4.16+ | Status Tray plugin | Corroborated [67] |
| Cinnamon | XApp status applet | Corroborated [67] |
| LXQt | Built in | Corroborated [67] |
| MATE, Budgie | Depends on version and applet; sources disagree | Unverified |
| COSMIC | Reported working | Corroborated [67] |
| Hyprland, sway, niri | Only if the bar has a tray (waybar `tray` module) | Corroborated [67] |

- **No host.** Registration fails when no `StatusNotifierWatcher` exists. Focal must run without a tray and stay reachable by hotkey, CLI and `focal --settings`. **Inferred**.
- **Click behaviour.** KDE, Xfce, Cinnamon: left click calls `Activate`. GNOME's extension: a single left click opens the *menu*; a double click calls `Activate` "if implemented"; middle click calls `SecondaryActivate`. **Confirmed** [43][44]. So "a click toggles" (ADR-018) cannot hold on GNOME. Put Toggle first in the menu. `ksni`'s `MENU_ON_ACTIVATE` makes left click open the menu everywhere, and 0.3.8 removes the extension's double-click wait for such trays. **Confirmed** [45][46].
- **Tooltip.** The GNOME extension does not show tooltips, by choice. **Confirmed** [43]. Put the state in the first, disabled menu line as well.
- **Icons.** Either an icon *name* from the icon theme (install `focal-on-symbolic.svg` etc. under `hicolor`; `ksni` has `icon_theme_path` for a private folder) or ARGB pixmaps. Symbolic named icons are recoloured by the panel for light and dark; pixmaps are not. **Corroborated**; test on a light and a dark panel.
- **Rust crates.**

| Crate | Backend | GTK needed? |
|---|---|---|
| `ksni` 0.3.8 | Pure Rust SNI + dbusmenu over `zbus` 5. `blocking` + `async-io` features avoid tokio | **No** [45] |
| `tray-icon` 0.28.0 | Default: GTK 3 + libappindicator/libayatana. Optional `ksni` feature | Default yes; `ksni` feature no [47] |
| Slint `SystemTrayIcon` (1.17+) | `ksni` on Linux | No [48][49] |
| `system-tray` 0.8.9 | A tray *host* library (for bars), not for apps | n/a |
| `stray` 0.1.3 | Host library; last release 2023-01 | Unmaintained |

**Recommendation:** `ksni` directly. Focal's main process is not a Slint app, so the Slint element does not fit.

## 3. Session and power events (A10)

- **Sleep/wake.** `org.freedesktop.login1.Manager.PrepareForSleep(b)` on the *system* bus: `true` right before suspend, `false` after resume. **Confirmed** [56][57]. No inhibitor lock needed just to listen.
- **Lock/unlock.** The session object (`/org/freedesktop/login1/session/<id>`) emits `Lock` and `Unlock` signals and has a `LockedHint` property (watch `PropertiesChanged`). Signals are emitted only on the real session path, not on `session/self` or `session/auto`, so resolve the path first (`GetSession` with `$XDG_SESSION_ID`, or `GetSessionByPID`). **Confirmed** [56]. `Lock` is a *request* to lock; `LockedHint` is the state the locker reports. Prefer `LockedHint`. **Inferred**: check that swaylock and hyprlock set it; they may not.
- **Screensaver.** `org.freedesktop.ScreenSaver` `ActiveChanged(b)` on the session bus (KDE and others) and `org.gnome.ScreenSaver` `ActiveChanged(b)` (GNOME). The gtk portal backend ships both XML files, which shows they are in live use. **Confirmed** that the interfaces exist [22]; which desktops emit them: **Corroborated**. Listen to both and to logind; treat any as "locked".
- **Non-systemd distros.** elogind provides the same `org.freedesktop.login1` API. **Corroborated**. With neither, Focal loses A10 sleep/lock; the 4 Hz re-check covers the rest.
- **Hot-plug and scale** come from the display server (`wl_output`/`xdg-output`, RandR), not from here.
- **Crate.** `logind-zbus` 5.3.2 exists but is small, last released 2025-05, and is on zbus 5. Three `zbus` proxy traits written by hand are less risk. **Inferred**.

## 4. URL scheme (C5)

- In `<app-id>.desktop`: `Exec=focal %u` and `MimeType=x-scheme-handler/focal;`. `%u` is "a single URL". **Confirmed** [59].
- Registration: a package installs the file to `/usr/share/applications` and its post-install runs `update-desktop-database`. A per-user install writes `~/.local/share/applications/`, runs `update-desktop-database ~/.local/share/applications`, and may run `xdg-mime default <app-id>.desktop x-scheme-handler/focal`. **Corroborated** (standard practice; not re-read today).
- Delivery: `xdg-open focal://toggle` starts `focal focal://toggle` as a new process. That process forwards the URL over the Unix socket and exits, exactly as `src/main.rs` does on Windows. The existing branch is `cfg!(windows) && is_url && !cli::is_running()`; Linux needs the same branch so a URL can start Focal when it is not running. **Confirmed** by reading `src/main.rs` and `src/cli.rs`.
- Alternative: `DBusActivatable=true` plus the `org.freedesktop.Application` interface (`Activate`, `Open`, `ActivateAction`), which needs a D-Bus service file and an owned bus name equal to the app ID. More parts, no gain for Focal. **Corroborated** (spec section 8 exists [59]; I could not fetch its text today).

## 5. Paths (C8)

XDG Base Directory spec v0.8. **Confirmed** [58].

| What | Path | Why |
|---|---|---|
| Settings | `$XDG_CONFIG_HOME/focal/settings.toml` (default `~/.config`) | Same as today when unset |
| Log | `$XDG_STATE_HOME/focal/focal.log` (default `~/.local/state`) | Spec: state "that should persist between restarts", names "logs, history" |
| Socket | `$XDG_RUNTIME_DIR/focal.sock` | Spec: runtime dir is for "sockets, named pipes"; must be owned by the user, mode `0700`, removed at logout |
| Lock | `$XDG_RUNTIME_DIR/focal.lock` | Spec requires file locking to work there |
| Icons, `.desktop` | `$XDG_DATA_HOME/icons/hicolor/…`, `$XDG_DATA_HOME/applications/` | Per-user install only |

- Variables holding a relative path must be ignored. If `XDG_RUNTIME_DIR` is unset, "fall back to a replacement directory with similar capabilities and print a warning". **Confirmed** [58].
- Socket practice: the `0700` directory already keeps other users out. For the fallback, create `/tmp/focal-<uid>/` with mode `0700` and check owner and mode before use. Remove a stale socket only after taking the lock. **Inferred**.
- Code impact: `remote::socket_path()` is "beside the settings file" and `single_instance()` is "beside the log". Both need a Linux branch; `src/cli.rs` uses `socket_path()` and needs no change. **Confirmed** by reading the code.
- Crates: `etcetera` 0.11.0, `directories` 6.0.0, `xdg` 3.0.0 all work. Four environment lookups do not justify a dependency. **Inferred**.

## 6. Settings UI (C3)

**Slint, current version 1.19.1 (2026-11-24).** **Confirmed** [62].

- **Backends.** winit (X11 and Wayland) is the default on Linux since 1.16; Qt is optional; LinuxKMS is for embedded. `backend-winit-x11` / `backend-winit-wayland` select one. **Confirmed** [50][51][52].
- **Renderers.** software, FemtoVG (OpenGL, or wgpu), Skia (GL, Vulkan, software), Vello (experimental). The Windows build uses `renderer-software`; on Wayland that goes through `softbuffer`. A 1.18 fix covers software-renderer artifacts on Wayland. **Confirmed** [49][50][52].
- **Styles.** `fluent` (default everywhere), `material`, `cupertino`, `cosmic`, `qt`; `native` is `qt` on Linux if Qt is present, else `fluent`. Fixed at compile time (`SLINT_STYLE`). Styles follow the system dark or light setting. **Confirmed** [53]. `fluent` will look like a Windows app on GNOME and KDE; `cosmic` is the least foreign built-in choice. Judging that is taste: **Inferred**, look at screenshots.
- **Dark mode, accent.** Read from the Settings portal over `zbus`; accent colour since 1.16; a 1.18 fix for older portals. **Confirmed** [49][50].
- **Accessibility.** `accessibility` feature → AccessKit → `accesskit_unix` (AT-SPI over D-Bus). **Confirmed** [49]. Quality with Orca: **not verified**.
- **Decorations.** The Wayland feature enables winit's `wayland-csd-adwaita` (`sctk-adwaita`), so on GNOME, which offers no server-side decorations, winit draws an Adwaita-like title bar. **Confirmed** [49]. It is close to native, not identical.
- **Fractional scaling.** winit supports `wp-fractional-scale-v1`. **Corroborated** (not re-read today).
- **System libraries.** Slint needs "Wayland or X11, glibc, and D-Bus". X11 run-time: libx11-xcb, libxcursor, libxkbcommon-x11, libx11. **Confirmed** [52][55]. Wayland needs libxkbcommon and libwayland at run time (loaded dynamically); fontconfig for font discovery. **Corroborated**.
- **Binary size.** Not measured. **Inferred**: a few MB for the software renderer plus winit with both X11 and Wayland. Measure with `cargo bloat`.
- **Sharing `settings_window.rs`.** The file is 1,341 lines; about 600 are the inline `slint!` UI. Windows-only parts: `FindWindowW`/`SetForegroundWindow` (raise the existing window), two `ShellExecuteW` calls (open file, open link), and the Win key in shortcut capture. Move the file to a shared crate with a three-function platform shim (`raise_existing`, `open_path`, `open_link` → `xdg-open`). **Confirmed** by reading the file. One real difference: where hotkeys come from the portal, the capture field must become a read-only label plus a "Change…" button.
- **Tray bonus.** Slint 1.17 added `SystemTrayIcon`, built on `ksni`. **Confirmed** [48][50].

**Alternatives.** GTK4 + libadwaita (`gtk4-rs`, `relm4`) is the most native on GNOME and brings the portal, accessibility and decorations for free, but looks foreign on KDE, adds a C library stack, and means a second settings UI to maintain. `iced`/libcosmic is native only on COSMIC. Qt through `cxx-qt` is native on KDE but needs a C++ toolchain and Qt's licence terms. `egui` is small and easy but has the weakest native look and accessibility. None beats reusing the existing Slint window. **Inferred**.

## 7. Rendering the overlay ourselves

- **`wgpu` 31.0.1.** Vulkan first, GLES fallback, on Wayland and X11. Transparent surfaces need `CompositeAlphaMode::PreMultiplied` in the surface capabilities; the Wayland Vulkan and EGL paths normally offer it. **Corroborated**; the capability list must be checked at run time. wgpu needs a real `wl_display*`, so `wayland-client` must use its system backend (`libwayland-client.so`). **Inferred**.
- **Raw EGL + GLES** (`khronos-egl` or `glutin`, plus `glow`). Smaller than wgpu. An EGL config with alpha gives premultiplied transparency on Wayland. `khronos-egl` 6.0.0 dates from 2023-10 and `glutin` 0.32.3 from 2025-04: stable, slow-moving. **Confirmed** dates [62].
- **Software** (`tiny-skia` into `wl_shm` or X11 `PutImage`). Enough for tint + holes + texture + gradient *when the compositor does the blur* (KWin blur, Hyprland layer blur). `wl_shm` `ARGB8888` is premultiplied by protocol. No GPU context, no libwayland. Cost: one full-screen buffer per overlay; a 4K ARGB frame is 33 MB, so redraw only on change and animate fades with compositor alpha where possible. **Inferred**.
- **PipeWire in Rust.** `pipewire` 0.10.1 (2026-08-19), official bindings on freedesktop GitLab, commits in October 2026. Needs libpipewire-0.3 headers and clang (bindgen) at build time. **Confirmed** [62][65].
- **DMA-BUF import.** wgpu 30 added `vulkan::Device::texture_from_dmabuf_fd()`; wgpu 31 added GLES DMA-BUF import and made the Vulkan extensions automatic. Both are `wgpu-hal` level, not the safe API. **Confirmed** [64]. Projects using it report that layout transitions, queue-family transfers and "do not requeue the PipeWire buffer while the GPU reads it" are the app's job, and all keep a shared-memory fallback. **Corroborated** [68]. Zero-copy is feasible in Rust but it is `unsafe` HAL work.
- **Existing clients.** `ashpd` (portal side, optional `pipewire` feature); `lamco-pipewire` 0.11.0 (active, MSRV 1.95); `scap` (last stable 0.0.8, 2024-12; a beta from 2025-08: stale); `libwayshot` 0.10.0 (wlr-screencopy and newer protocols, optional GBM/EGL; BSD-2). OBS imports DMA-BUFs through EGL with a shared-memory fallback. **Confirmed** versions [62]; OBS **Corroborated**.
- **Blur.** Dual Kawase is what KWin's blur effect uses (`downsample.frag`, `upsample.frag`, an `offset` uniform to vary strength between iteration counts). **Confirmed** [66]. Each down pass takes 5 samples per output pixel, each up pass 8, at halving resolutions. **Corroborated** [69].
- **Cost at 4K (3840×2160, 8.3 MP), 3 levels.** Down: (2.07 + 0.52 + 0.13) MP × 5 ≈ 14 M samples. Up: (0.52 + 2.07 + 8.29) MP × 8 ≈ 87 M. About 100 M bilinear samples a frame, 6 G/s at 60 Hz. That is roughly 1–3 ms a frame on a recent integrated GPU, less on a discrete one. **Inferred**; I found no published 4K figure. Radius 80 pt needs 5–6 levels, which adds little because the extra levels are tiny. Desaturation and tint are free in the last pass. A radius *gradient* (B9) needs per-pixel level blending: possible, about double the up-pass cost.

## 8. Crates

Versions and dates from the crates.io API today. **Confirmed** [62]. Project: MSRV 1.89, edition 2024, MIT.

| Crate | Latest | Released | MSRV | Licence | System libraries | Note |
|---|---|---|---|---|---|---|
| `zbus` | 6.6.0 | 2026-11-30 | 1.89 | MIT | none (pure Rust) | Very active. 6.0 came out 2026-10-16 |
| `ashpd` | 0.14.3 | 2026-11-21 | 1.89 | MIT | none | On zbus 6. 0.13.13 (MSRV 1.87) is on zbus 5 |
| `ksni` | 0.3.8 | 2026-11-26 | 1.80 | Unlicense | none | On zbus **5** |
| `x11rb` | 0.14.0 | 2026-07-16 | 1.68 | MIT/Apache | none (libxcb optional) | |
| `wayland-client` | 0.31.15 | 2026-07-22 | 1.71 | MIT | none; libwayland if GPU surfaces are used | |
| `smithay-client-toolkit` | 0.21.1 | 2026-07-23 | 1.86 | MIT | libxkbcommon | |
| `wayland-protocols-wlr` | 0.3.12 | 2026-03-31 | 1.71 | MIT | none | |
| `wayland-protocols` | 0.32.13 | 2026-06-19 | 1.86 | MIT | none | |
| `pipewire` | 0.10.1 | 2026-08-19 | 1.80 | MIT | libpipewire-0.3, clang at build | |
| `wgpu` | 31.0.1 | 2026-12-05 | 1.87 | MIT/Apache | Vulkan loader or EGL at run time | Major release about every 3 months |
| `glow` | 0.18.0 | 2026-07-09 | none stated | MIT/Apache/Zlib | GL | |
| `khronos-egl` | 6.0.0 | 2023-10-05 | none stated | MIT/Apache | libEGL | **Stale** (3 years), API is stable |
| `glutin` | 0.32.3 | 2025-04-30 | 1.71 | Apache-2.0 | libEGL/GLX | Slow |
| `tiny-skia` | 0.12.0 | 2026-02-02 | none stated | BSD-3-Clause | none | |
| `global-hotkey` | 0.11.0 | 2026-12-03 | 1.77 | MIT/Apache | none (x11rb) | **"Linux (X11 Only)"** [63] |
| `tray-icon` | 0.28.0 | 2026-12-03 | **1.92** | MIT/Apache | GTK 3 + libappindicator by default | MSRV conflict; 0.24.2 (1.73) is the last below 1.89 |
| `notify` | 9.0.0 | 2026-11-21 | **1.91** | CC0-1.0 | none (inotify) | MSRV conflict; 8.2.2 needs 1.88. Not needed: `SettingsFile::watch` polls |
| `xdg` | 3.0.0 | 2025-05-04 | 1.60 | MIT/Apache | none | Quiet |
| `directories` | 6.0.0 | 2025-01-12 | none stated | MIT/Apache | none | Quiet |
| `etcetera` | 0.11.0 | 2025-10-28 | 1.87 | MIT/Apache | none | |
| `logind-zbus` | 5.3.2 | 2025-05-20 | none stated | MIT/Apache | none | Low use; on zbus 5 |
| `slint` | 1.19.1 | 2026-11-24 | **1.95** | GPL-3.0-only OR Slint Royalty-free 2.0 OR commercial | see §6 | See flags |
| `accesskit` | 0.25.2 | 2026-10-25 | 1.87 | MIT/Apache | none | Pulled by Slint |
| `sctk-adwaita` | 0.12.0 | 2026-07-23 | none stated | MIT | none | Pulled by winit |
| `stray` | 0.1.3 | 2023-01-22 | — | MIT | — | **Unmaintained**; a host library anyway |
| `scap` | 0.0.8 | 2024-12-10 | 1.71 | MIT | libpipewire | **Stale** |
| `lamco-pipewire` | 0.11.0 | 2026-12-07 | **1.95** | MIT/Apache | libpipewire | MSRV conflict |
| `libwayshot` | 0.10.0 | 2026-11-08 | none stated | BSD-2-Clause | none | |

Flags:
- **MSRV, existing.** `Cargo.lock` already holds `slint` 1.19.1, whose `rust-version` is 1.95, while the workspace declares 1.89. CI uses `dtolnay/rust-toolchain@stable`, so nothing catches it. Slint 1.16.x (MSRV 1.88) is the last release at or below 1.89, and it has no `SystemTrayIcon`. Either raise the declared MSRV or pin Slint. **Confirmed** [62] and by reading `Cargo.lock` and `ci.yml`.
- **MSRV, new.** `tray-icon`, `notify` 9 and `lamco-pipewire` exceed 1.89. None is needed.
- **zbus split.** `ashpd` 0.14 needs zbus 6; `ksni`, Slint's winit backend, `accesskit_unix` and `logind-zbus` need zbus 5. Using `ashpd` 0.14 beside `ksni` compiles two zbus majors into the daemon. Options: `ashpd` 0.13.13 (zbus 5; check it has `configure_shortcuts`), or hand-written proxies on one zbus version. **Confirmed** [45][49][62].
- **Copyleft.** Only Slint has a copyleft option (GPL-3.0-only). Focal's MIT code must use it under the Royalty-free licence, as the Windows build presumably does already; re-read its terms for Linux packaging (distros may ask). Dynamic system libraries are permissive or LGPL (GTK 3 and libappindicator, only if `tray-icon`'s default backend were used). **Confirmed** licence strings [62]; the legal reading is **not verified**.
- **Async runtime.** `zbus`, `ksni` and `ashpd` can all run on `async-io` with blocking wrappers. No tokio is needed. **Confirmed** [45][62].

## 9. Where a Linux build would prompt or show an indicator (C10)

| Choice | GNOME (Wayland) | KDE Plasma | Hyprland | sway / wlroots | X11 (any) |
|---|---|---|---|---|---|
| Blur done by the compositor | none | none | none | none (if available at all) | none |
| Blur from portal ScreenCast | Source dialog once (with `persist_mode` 2), then a "Stop Screen Sharing" panel button the whole time | Dialog once; tray "Screen casting" item the whole time | Picker dialog; indicator depends on the bar | Picker (`-wlr` chooser); no built-in indicator | Not needed: X11 can read the screen with no prompt |
| Hotkeys via GlobalShortcuts portal | GNOME Settings dialog on first bind (48+) | "Add shortcuts?" dialog on first bind; silent after | No dialog; user edits config | Not available | Not needed |
| Hotkeys via compositor config → `focal toggle` | none (user adds a custom shortcut) | none | none | none | none (`XGrabKey` also works) |
| Tray | none; no icon without the extension | none | none | none | none |
| Settings portal, logind, autostart file, URL scheme, `xdg-open` | none | none | none | none | none |
| Background portal (if used) | Not verified | Not verified | no backend | no backend | — |
| Pointer position via ScreenCast cursor metadata | Same as the ScreenCast row | same | same | same | Not needed |

Sources for the rows: [2][4][14][16][18][38][40]. Reading it: the promise holds only for "compositor blur + compositor-config hotkeys" (and the GlobalShortcuts dialog is a mild, one-time, on-topic prompt). Any design that opens a ScreenCast stream breaks the promise on the two biggest desktops, visibly and permanently.

## Open questions to settle with a prototype

1. GNOME 51: does `BindShortcuts` prompt on every start or only for new IDs? Does a host app registered through `Registry.Register` get the right name and icon in the dialog?
2. Does `Registry.Register` have to be on the same D-Bus connection as the `GlobalShortcuts` calls (I read "register a D-Bus peer" as yes)? Then `ashpd` must share Focal's connection.
3. KWin 6.6+: does `excludeFromCapture`, set from a KWin script on Focal's overlay, remove it from a *monitor* stream with no artefact? Does it also apply to layer-shell surfaces?
4. Hyprland layer rule `no_screen_share` and niri `block-out-from … kind="hide"`: is the overlay see-through in the stream, or black?
5. Latency of a ScreenCast monitor stream, in frames, on GNOME and KDE; and whether the blur visibly trails a dragged window.
6. Restore tokens: do the wlr, hyprland and cosmic backends honour `persist_mode` 2?
7. `LockedHint`: do swaylock, hyprlock and COSMIC's locker set it?
8. Tray: symbolic named icon versus pixmap on GNOME (light and dark), KDE, Xfce, waybar. Does the three-state icon update without flicker?
9. Slint software renderer on Wayland at fractional scale (125 %, 150 %): sharp text? Binary size of the settings process.
10. `wgpu` on Wayland: is `PreMultiplied` offered on Mesa (Intel, AMD) and on NVIDIA? If not, use raw EGL.
11. Dual Kawase at 4K on an Intel integrated GPU: real milliseconds for radius 20 and radius 80.
12. Does `ashpd` 0.13.13 expose `configure_shortcuts` and `reduced_motion`, to stay on one zbus major?

## Sources

1. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/NEWS.md — release dates; 1.19.4 host registry; 1.21.0 `ConfigureShortcuts`, reduced-motion, app ID now required for GlobalShortcuts and autostart; 1.21.2 pipewire-serial.
2. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.portal.GlobalShortcuts.xml — v2 interface text.
3. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.host.portal.Registry.xml — `Register` rules.
4. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.portal.ScreenCast.xml — v6: sources, cursor modes, persist/restore, stream properties.
5. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.portal.Settings.xml — appearance keys.
6. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.portal.Background.xml — `RequestBackground` options.
7. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.portal.RemoteDesktop.xml — only `Notify*` input methods.
8. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/data/org.freedesktop.portal.InputCapture.xml — barrier-triggered capture.
9. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/src/global-shortcuts.c — "An app id is required".
10. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/src/xdp-app-info-host.c — app ID from systemd unit name; registered host apps.
11. https://github.com/flatpak/xdg-desktop-portal/blob/1.22.1/src/background.c — frontend writes `autostart/<id>.desktop`.
12. https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/data/meson.build — GNOME backend interface list; tags via GitLab API.
13. https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/NEWS — GlobalShortcuts added in 48.rc.
14. https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/src/globalshortcuts.c — uses GNOME Settings provider; `ConfigureShortcuts`.
15. https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/master/data/kde.portal — KDE interface list; tags via GitLab API.
16. https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/master/src/globalshortcuts.cpp — version 2, dialog only for new IDs, kcm_keys.
17. https://github.com/hyprwm/xdg-desktop-portal-hyprland/blob/master/hyprland.portal — interface list.
18. https://github.com/hyprwm/xdg-desktop-portal-hyprland/blob/master/src/portals/GlobalShortcuts.cpp — registers with empty trigger.
19. https://wiki.hypr.land/configuring/core/binds/globals/ — `hyprctl globalshortcuts`, `global` dispatcher.
20. https://github.com/emersion/xdg-desktop-portal-wlr/blob/master/wlr.portal — Screenshot and ScreenCast only.
21. https://github.com/pop-os/xdg-desktop-portal-cosmic/blob/master/data/cosmic.portal — no GlobalShortcuts.
22. https://github.com/flatpak/xdg-desktop-portal-gtk/blob/main/data/gtk.portal.in and `data/meson.build` — interface list; ScreenSaver XML files.
23. https://github.com/linuxmint/xdg-desktop-portal-xapp/blob/master/data/xapp.portal — interface list.
24. https://github.com/lxqt/xdg-desktop-portal-lxqt/blob/master/data/lxqt.portal — Access and FileChooser only.
25. https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/src/settings.c — four appearance keys.
26. https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/master/src/settings.cpp — color-scheme, accent-color, reduced-motion.
27. https://github.com/flatpak/xdg-desktop-portal-gtk/blob/main/src/settings.c — color-scheme, contrast.
28. https://github.com/linuxmint/xdg-desktop-portal-xapp/blob/master/src/settings.c — contrast, color-scheme, accent-color.
29. https://invent.kde.org/plasma/kwin/-/merge_requests/8442 — "Allow windows to be excluded from screen capture", merged for 6.6.
30. https://invent.kde.org/plasma/kwin/-/merge_requests/8828 — "Exclude from screencast" window rule, merged for 6.7.
31. https://invent.kde.org/plasma/kwin/-/blob/master/src/window.h — `excludeFromCapture` scriptable property.
32. https://wiki.hypr.land/configuring/core/rules/window-rules/ — `no_screen_share` draws black rectangles.
33. https://wiki.hypr.land/configuring/core/rules/layer-rules/ — layer `no_screen_share`.
34. https://github.com/YaLTeR/niri/blob/main/docs/wiki/Configuration:-Window-Rules.md — `block-out-from`.
35. https://github.com/YaLTeR/niri/blob/main/docs/wiki/Configuration:-Layer-Rules.md — layer `block-out-from`, `kind="hide"`.
36. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-image-copy-capture/ext-image-copy-capture-v1.xml — only option is `paint_cursors`.
37. https://github.com/DisplayXR/displayxr-runtime/pull/1620 — secondary: no exclusion on GNOME; extension workaround. Search summary only, not read in full.
38. https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/main/js/ui/status/remoteAccess.js — sharing and recording indicators, 5 s minimum.
39. https://github.com/naingyeminn/hide-sharing-indicator — secondary: an extension is needed to hide it.
40. https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/master/src/screencast.cpp — KStatusNotifierItem; restore data.
41. https://github.com/screenpipe/screenpipe/issues/7758 — secondary: KDE indicator properties as observed on 6.8.1.
42. https://docs.pipewire.org/structspa__meta__cursor.html — cursor metadata has `position`.
43. https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/master/README.md — click reveals menu; double click activates; no tooltips.
44. https://github.com/ubuntu/gnome-shell-extension-appindicator/blob/master/indicatorStatusIcon.js — click handling code.
45. https://github.com/iovxw/ksni (README, `Cargo.toml`, `src/lib.rs`) — zbus 5, features, `MENU_ON_ACTIVATE`.
46. https://github.com/iovxw/ksni/blob/master/CHANGELOG.md — 0.3.8 notes.
47. https://github.com/tauri-apps/tray-icon (README, `Cargo.toml`) — GTK 3 default, `ksni` feature.
48. https://github.com/slint-ui/slint/blob/master/api/rs/slint/Cargo.toml — default features; `system-tray` pulls `ksni`.
49. https://github.com/slint-ui/slint/blob/master/internal/backends/winit/Cargo.toml and `internal/core/Cargo.toml` — `wayland-csd-adwaita`, accesskit_unix, zbus 5, softbuffer.
50. https://github.com/slint-ui/slint/blob/master/CHANGELOG.md — 1.16 winit default on Linux; 1.17 `SystemTrayIcon`; portal fixes.
51. https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/ — backends and renderers.
52. https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backend_winit/ — renderer selection; X11 dependencies.
53. https://docs.slint.dev/latest/docs/slint/reference/std-widgets/style/ — styles; `native` on Linux.
54. https://docs.slint.dev/latest/docs/slint/reference/window/systemtrayicon.md — tray element, per-platform click behaviour.
55. https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/linux/general.md — "Wayland or X11, glibc, and D-Bus".
56. https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html — `PrepareForSleep`, `Lock`/`Unlock`, `LockedHint`.
57. https://systemd.io/INHIBITOR_LOCKS/ — meaning of the `PrepareForSleep` boolean.
58. https://specifications.freedesktop.org/basedir-spec/latest/ — v0.8; state and runtime directories.
59. https://specifications.freedesktop.org/desktop-entry-spec/latest/exec-variables.html — `%u`; spec v1.5 table of contents (D-Bus Activation is section 8).
60. https://specifications.freedesktop.org/autostart-spec/latest/ — v0.5; autostart directories, `Hidden`.
61. https://docs.rs/ashpd/0.14.3/ashpd/ — `register_host_app`, `GlobalShortcuts::configure_shortcuts`, `Settings::reduced_motion`.
62. https://crates.io/api/v1/crates/<name> (and `/<version>/dependencies`) — every version, date, MSRV, licence and dependency in §8.
63. https://github.com/tauri-apps/global-hotkey/blob/dev/README.md — "Linux (X11 Only)".
64. https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md — v30 `texture_from_dmabuf_fd`; v31 GLES DMA-BUF import; MSRV policy.
65. https://gitlab.freedesktop.org/pipewire/pipewire-rs — tags and recent commits.
66. https://invent.kde.org/plasma/kwin/-/blob/master/src/plugins/blur/blur.cpp — dual Kawase passes.
67. Secondary, search summaries only: https://help.aikido.dev/aikido-device-protection/deploying-aikido-endpoint/device-protection-mdm-guides/linux/install-device-protection-for-linux/tray-icon-support-on-linux , https://tailscale.com/docs/features/client/linux-systray , https://github.com/niqoz/usclaude — tray hosts per desktop; Ubuntu preinstalls the extension.
68. Secondary, search summaries only: https://github.com/jeffmhopkins/JStream/pull/606 , https://github.com/moq-dev/moq/issues/2819 — DMA-BUF import pitfalls with wgpu 30.
69. https://blog.frost.kiwi/dual-kawase/ — secondary: 5 and 8 samples per pass.
