# 03: Wayland protocols, and Hyprland, Sway, niri, COSMIC and friends

*Desk research, 2026-12-08. Nothing here was run on a Linux machine. Protocol XML and compositor sources were read from fresh clones of the upstream repositories on that date; support tables were read from wayland.app the same day.*

Labels: **[C]** Confirmed (read in a primary source), **[R]** Corroborated (secondary sources agree), **[I]** Inferred (engineering inference; the experiment that would settle it is named). Numbers in brackets point to "Sources".

Versions current on 2026-12-08: wayland-protocols 1.50 (2026-10-29) [3]; wlroots 0.20.2 (2026-07-07) [57]; Hyprland 0.57.2 (2026-11-09) [34]; Sway 1.12 (2026-05-25) [40]; SwayFX 0.6.1 (2026-11-13) [41]; niri 26.04 (2026-04-25) [48]; river 0.5.2 (2026-11-10) [51]; labwc 0.20.3 (2026-10-30) [52]; Wayfire 0.11 (2026-07-27) [53]; COSMIC Epoch 1.12.0 (2026-12-01) [18]. **[C]**

## Verdict

- No Wayland protocol, standard or private, lets an ordinary client put a surface between two other apps' windows. B3 as written is impossible everywhere in this file except inside a compositor plugin (Hyprland, Wayfire) or inside river's window manager. **[C]**
- The workable design is "holes instead of z-order": one click-through `wlr-layer-shell` surface per output on the `top` layer, blurred by the compositor through `ext-background-effect-v1`, with the kept-sharp windows cut out of the blur region. The geometry comes from each compositor's own IPC.
- `ext-background-effect-v1` is real and shipping (Hyprland, niri, COSMIC, KWin, Mutter) but it carries **one bit**: a blur region. No radius, no saturation, no tint. Radius and saturation (B5, B6) are compositor settings, reachable at runtime only on Hyprland, SwayFX and Wayfire. **[C]**
- Best targets, in order: **Hyprland** (everything needed exists, including pointer position and a client-chosen hotkey protocol), **SwayFX**, **niri** (blur works but defaults to wallpaper-only "xray"; no pointer position), **COSMIC** (geometry and blur exist; blur strength is the user's theme setting; no global shortcuts portal).
- Not viable for blur: **Sway** and **labwc** (no blur in the compositor at all; only a dim overlay is possible, and labwc exposes no window geometry). **river** needs Focal to live inside the window manager.
- Popups are the main defect of the holes design: a menu that extends outside its window's frame is blurred on Hyprland; on Sway it is drawn above every layer and stays sharp.
- A Flatpak build would lose `layer-shell` and the window-list protocols on Sway and COSMIC, which hide them from sandboxed clients. **[C]**

## 1. What core Wayland denies an ordinary client

| Capability | Status | Evidence |
|---|---|---|
| Global coordinates of its own window | **Impossible in core and xdg-shell.** Every position in `wayland.xml` is "surface-local". A toplevel has no position request or event. | **[C]** [1] |
| Positioning its own window | Not intended. Pekka Paalanen (Wayland maintainer): "If your use case is to position a window at absolute coordinates, that is simply not supported and not intended to be attempted on desktops." Simon Ser: "You can't control the position of child windows. You can control the relative position of subsurfaces and xdg-popups." | **[C]** [2] |
| Other clients' windows (list, geometry) | Not in core. Unstandardised for geometry: `ext-foreign-toplevel-list-v1` gives title and app_id only. Geometry exists only in COSMIC's private protocol and in compositor IPC. | **[C]** [6][16] |
| Stacking control | Not in core. A client can order only its own subsurfaces and popups. `xx-zones-v1` (experimental, merged 2026-02-05) lets a client place *its own* toplevels inside a compositor-granted zone; it says nothing about other clients or z-order. | **[C]** [1][14] |
| Global pointer position | Not in core: `wl_pointer` reports motion only while the pointer is over the client's own surface, in surface-local coordinates. Reachable sideways through the cursor session of `ext-image-copy-capture-v1` (see §2.4) and through compositor IPC. | **[C]** [1][10] |
| Global key grabs | Not in core: `wl_keyboard` delivers keys only to the surface with keyboard focus. Unstandardised until 2026: `xx-hotkey-v1` merged into `experimental/` on 2026-09-10; Hyprland implements it. | **[C]** [1][13] |
| Reading the screen | Not in core. Standardised as `ext-image-copy-capture-v1` (staging) and the older `wlr-screencopy`; compositors treat both as privileged. | **[C]** [10][38] |

"Impossible" here means: no request exists, and the maintainers have said it will not be added to the desktop shell. "Unstandardised" means: some compositors offer it through a private protocol or a socket.

## 2. Protocol inventory

Support columns read from wayland.app on 2026-12-08 [15]. Its rows were for Hyprland 0.57.2, Sway **1.11**, niri 26.04, river 0.5.0, labwc 0.20.2, Wayfire **0.9.0**, COSMIC 1.11.0, KWin 6.7, Mutter 51. The Sway and Wayfire rows are one or two releases stale; where it matters I checked the source.

### 2.1 Layer shell

`wlr-layer-shell-unstable-v1`, wlr-protocols, version 5. **[C]** [4]

- Four layers, "ordered by z depth, bottom-most first": `background`, `bottom`, `top`, `overlay`. "Traditional shell surfaces will typically be rendered between the bottom and top layers. Fullscreen shell surfaces are typically rendered at the top layer. Multiple surfaces can share a single layer, and ordering within a single layer is undefined." **[C]** [4]
- **A layer surface cannot sit between two normal windows.** The protocol has four fixed slots and no request that names another client's surface. **[C]** [4]
- Per output: `get_layer_surface` takes a `wl_output` (or null for the compositor's choice). **[C]** [4]
- `exclusive_zone = -1`: "the surface indicates that it would not like to be moved to accommodate for other surfaces, and the compositor should extend it all the way to the edges it is anchored to." This is what a full-output overlay wants. **[C]** [4]
- `keyboard_interactivity = none` is the default: "the compositor should never assign it the keyboard focus." **[C]** [4]
- Click-through: "If you do not want to receive [pointer, touch, tablet events], set the input region on your surface to an empty region." **[C]** [4]
- `set_layer` (since v2) moves a surface between layers at runtime. **[C]** [4]
- Support: Hyprland v5, niri v5, COSMIC v5, KWin v5, Sway v4, river v4, labwc v4, Wayfire v4. **Mutter: no.** **[C]** [15] On river it depends on the window manager implementing `river-layer-shell-v1`. **[C]** [50]
- Successor: `ext-layer-shell` is merge request !28, opened 2020-04-16, still "Draft", last touched 2026-02-17. Nothing has merged. **[C]** [5]
- B1, B2 and B13 are met by this protocol: layer surfaces are not toplevels, so they do not appear in `ext-foreign-toplevel-list` or task switchers. **[I]** (check `hyprctl clients` and a dock on each compositor.)

### 2.2 Window lists

| Protocol | Status | Gives | Does not give | Support |
|---|---|---|---|---|
| `ext-foreign-toplevel-list-v1` | staging; wayland-protocols 1.32 (added 2023-04-25, tagged 2023-07-03) | title, app_id, a stable `identifier` string, closed | geometry, stacking, pid, focus state | Hyprland, Sway, niri, river, labwc, COSMIC; not KWin, not Mutter; Wayfire has it in git main |
| `wlr-foreign-toplevel-management-unstable-v1` v3 | wlr-protocols | title, app_id, output enter/leave, state (maximized, minimized, **activated**, fullscreen), parent; requests to activate, close, etc. | geometry, stacking, pid | Hyprland, Sway, niri, river, labwc, Wayfire; not COSMIC, KWin, Mutter |

**[C]** for the event lists [6][7], the dates [3] and the support [15]; Wayfire main lists `ext-foreign-toplevel-list` in `proto/meson.build` [53].

Open proposals: `ext-foreign-toplevel-list` v2 (!529, opened 2026-08-26) only changes how `finished` works. `foreign-toplevel-state` (!196) has been a draft since 2023-03-15. Two `foreign-toplevel-info` proposals were closed in 2023. A pidfd proposal (!488) was closed 2026-04-05. **No geometry or stacking proposal is in flight.** **[C]** [58]

The `activated` state gives A3 on wlroots compositors with no IPC, but only app_id and title, no pid.

### 2.3 Blur behind a surface

`ext-background-effect-v1`, staging, wayland-protocols **1.45** (merged 2025-05-26, tagged 2025-06-13). Author Xaver Hugl (KDE); acks from Smithay/COSMIC and KDE. **[C]** [8][9][3]

- Exactly two things: a `capabilities` event with one flag, `blur`; and `set_blur_region(wl_region | null)` on a per-surface object. The region is in surface-local coordinates, clipped to the surface, double-buffered. **[C]** [8]
- **No radius, no saturation, no tint, no noise.** "The blur algorithm is subject to compositor policies." The merge request says the design is generic "so that other related effects can be added in the future, like for example contrast improvements." None has been added; the only open change (!550, 2026-11-12) clarifies the capabilities event. **[C]** [8][9]
- A `wl_region` is a union of rectangles. Rounded holes must be approximated with thin rectangles, or left to the surface's alpha where the compositor masks blur by alpha (§4). **[C]** [1]
- Support: Hyprland 0.57.2, niri 26.04, COSMIC 1.11.0, KWin 6.7, Mutter 51. Not Sway, river, labwc, Wayfire. **[C]** [15] Verified in source for Hyprland (`src/protocols/BackgroundEffect.cpp`), niri (wiki "Since: 26.04") and cosmic-comp (`src/wayland/handlers/background_effect.rs`). **[C]** [31][44][19] SwayFX's tree has no reference to it. **[C]** [41]

`org_kde_kwin_blur`: KDE's older protocol, region only as well; the base for the above [9]. wayland.app's `kde-blur` page marks no compositor in my list, **including KWin 6.7**, as supporting it. I did not check KWin's source; that is the KDE file's job. **Unverified.** [15]

Hyprland's own handling: a layer surface is blurred if `decoration.blur.enabled` is on and either the client set a non-empty blur region through `ext-background-effect`, or a user layer rule says `blur = true`. The protocol region clips the blur. **[C]** [31][23]

### 2.4 Screen capture without the portal

| Protocol | Status | Support |
|---|---|---|
| `ext-image-capture-source-v1` + `ext-image-copy-capture-v1` | staging, wayland-protocols 1.37 (2024-08-31) | Hyprland, Sway, river, labwc, COSMIC; **not niri**, KWin, Mutter; Wayfire in git main |
| `wlr-screencopy-unstable-v1` v3 | wlr-protocols | Hyprland, Sway, niri, river, labwc, Wayfire; not COSMIC |

**[C]** [10][11][3][15][53]

- **Excluding the client's own layer surface: no.** The only session option is `paint_cursors`. Sources are a whole output or a whole foreign toplevel. An overlay that blurs a capture of its own output would capture itself. **[C]** [10][11]
- Permission model: none in the protocol. Each compositor decides.
  - Sway: capture, layer-shell, foreign-toplevel, data-control, xdg-output and others are hidden from any client that connected through a security context (Flatpak); everyone else gets them without a prompt. **[C]** [38]
  - COSMIC: the same split, by a `client_not_sandboxed` filter. **[C]** [18]
  - Hyprland: an opt-in permission system (`ecosystem.enforce_permissions`, off by default). When on, `screencopy` and `cursorpos` default to **ask**. A layer rule `no_screen_share` hides a layer from capture. **[C]** [28][23]
- **Pointer position falls out of this protocol.** `create_pointer_cursor_session(source, wl_pointer)` returns an object with `enter`, `leave` and `position(x, y)` events, the hotspot position relative to the source's buffer. With an output source that is the pointer position on that output. wlroots implements cursor sessions for output sources; Hyprland implements them and gates them behind its `cursorpos` permission. **[C]** [10][12][31] Whether position events flow without also capturing frames, and at what rate: **[I]**, needs a 50-line client on Sway.

### 2.5 The rest, one line each

| Protocol | Landed | Relevance to Focal |
|---|---|---|
| `ext-data-control-v1` | staging, 1.39 | None. (Clipboard managers.) A9 file-drag detection is not exposed by it. |
| `wp-cursor-shape-v1` | staging, 1.32 | None; the overlay never has pointer focus. Settings window only (Slint handles it). |
| `pointer-constraints`, `relative-pointer` | unstable, 1.1 (2016) | None. Both need pointer focus on our surface. |
| `wp-fractional-scale-v1` | staging, 1.31 | **Needed.** Tells the overlay its output's scale so the buffer is crisp. |
| `wp-viewporter` | stable | **Needed** with fractional scale; also lets a small buffer stretch over the output. |
| `xdg-output` | unstable, 1.10 | **Needed for A1**: logical position and size of each output in the global space. Sway hides it from sandboxed clients [38]. |
| `wp-alpha-modifier-v1` | staging, 1.35 | Useful for B11 fades without redrawing. Supported by Hyprland, Sway, river, labwc, COSMIC, KWin; not niri, Mutter, Wayfire [15]. Whether it also fades the *blur* is per compositor: **[I]**. |
| `ext-idle-notify-v1` | staging, 1.27 | None. |
| `ext-session-lock-v1` | staging, 1.25 | None directly. Lock state for A10 comes from logind. |
| `wp-security-context-v1` | staging, 1.32 | **Matters for packaging**: marks sandboxed clients, which then lose privileged globals on Sway and COSMIC. |
| `xx-hotkey-v1` | **experimental**, merged 2026-09-10 | **C1.** The client names its own trigger; the compositor answers `bound` or `denied` with a reason, and may `revoke`. Only Hyprland ships it. The file itself warns it is experimental and should be opt-in. **[C]** [13][15][31] |

Dates **[C]** from the repository history [3]; support **[C]** [15].

### 2.6 Protocols and IPC that expose geometry or stacking

| Interface | Owner | What it gives | Geometry? | Stacking? |
|---|---|---|---|---|
| `zcosmic_toplevel_info_v1` v3 | COSMIC | Extends an `ext_foreign_toplevel_handle_v1` with state (incl. `activated`, `sticky`), output and workspace membership, and since v2 a **`geometry(output, x, y, width, height)`** event, re-sent on every change | **Yes**, per output | No |
| `zcosmic_overlap_notify_v1` | COSMIC | For one of *your* layer surfaces: `toplevel_enter(handle, x, y, w, h)` / `toplevel_leave`, and the same for other layer surfaces. A full-output layer surface therefore receives the rectangle of every toplevel on that output. Meant for auto-hiding panels. | **Yes**, the overlap rectangle | No |
| `hyprland-toplevel-export-v1` | Hyprland | Captures one window's pixels | No | No |
| `hyprland-toplevel-mapping-v1` | Hyprland | Maps a foreign-toplevel handle to the window address used by `hyprctl` | No (it is the join key to IPC) | No |
| `hyprland-focus-grab-v1` | Hyprland | Restricts input focus to a whitelist of the client's own surfaces (for menus) | No | No |
| `hyprland-global-shortcuts-v1` | Hyprland | Client registers named actions; "the app does not know what key(s) trigger it"; the user binds them in the config | n/a | n/a |
| `hyprland-surface-v1` v2 | Hyprland | `set_opacity`: "applies to visual effects such as blur behind the surface in addition to the surface's content"; `set_visible_region` (an optimisation hint) | No | No |
| `river-window-management-v1` v7 | river | Everything, but for **one** client, the window manager | Yes (the WM sets it) | Yes (`place_above` / `place_below`) |
| Compositor IPC sockets | Hyprland, Sway, niri, Wayfire | See §3 | Yes | Partly |

**[C]** [16][17][21][50]. COSMIC's two protocols are implemented only by COSMIC, Hyprland's only by Hyprland [15].

river: 0.4.0 (2026-03-15) moved all window management into a separate client that speaks `river-window-management-v1`. The README says the protocol is "stable. We do not break window managers." The old built-in tiling lives on as `river-classic`. The protocol gives the WM window dimensions, `unreliable_pid`, app_id, title, a render list with `place_below`, its own "shell surfaces" that can be placed anywhere in that list, and the global pointer position. If another WM is already connected the client gets `unavailable` and nothing else. **So on river B3 is possible, but only for the window manager itself.** Focal would have to be a WM feature or a library the WM links. **[C]** [49][50][51]

## 3. Per compositor

### 3.1 Hyprland 0.57.2

**Read this first: Hyprland's configuration is now Lua.** The wiki documents `~/.config/hypr/hyprland.lua`, `hl.config({...})`, `hl.bind(...)`, `hl.layer_rule({...})`. `hyprctl keyword` is no longer in the documented or registered command list; runtime changes go through `hyprctl eval '<lua>'`. `config/lua` entries appear in release notes from 0.55.1 (2026-05-13); 0.55.0 shipped 2026-05-09. Every older blog post that says `hyprctl keyword decoration:dim_inactive true` or `layerrule = blur, ns` is out of date. **[C]** [25][22][33][34]

- **IPC.** Two sockets under `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/`. **[C]** [26]
  - Request socket: `hyprctl -j clients` returns per window `address`, `at`, `size`, `workspace`, `floating`, `monitor`, `class`, `title`, `pid`, `xwayland`, `pinned`, `fullscreen`, `focusHistoryID`, `stableId`, and more. `activewindow`, `monitors`, `layers`, `cursorpos` ("current cursor position in global layout coordinates"). **[C]** [33][25]
  - **No z-order field.** Order must be rebuilt from `floating`, `pinned`, `fullscreen` and `focusHistoryID`. **[I]**: floating above tiled, most recently focused floating on top. Test with three overlapping floating windows.
  - Event socket: `activewindowv2`, `openwindow`, `closewindow`, `movewindowv2` (workspace moves), `changefloatingmode`, `fullscreen`, `workspacev2`, `focusedmonv2`, `openlayer`, `pin`, and others. **There is no move, resize or geometry event.** Geometry must be polled. **[C]** [26]
  - The wiki warns that the request socket is served synchronously: "any spam of the utility will cause slowdowns." Polling at 60–120 Hz during a drag is therefore questionable. **[C]** [25]
  - Lua inside the compositor has the same data without the socket: `hl.on("window.active", ...)`, `hl.get_windows()`, `hl.get_cursor_pos()`, timers, and since 0.56.0 `is_key_down` and a key event. A Focal-supplied Lua module could push changes to Focal's own socket. It would run in the user's config. **[C]** that the APIs exist [27][34]; **[I]** that this is a good channel.
- **Native dim.** `decoration.dim_inactive` + `dim_strength`, `inactive_opacity`, `dim_special`, the `dim_around` window rule ("Dims everything around the window. Meant for floating windows") and the `dim_around` **layer** rule ("Dims everything behind the layer"), `no_dim`, per-window `opacity` rules with active/inactive values. All settable at runtime with `hyprctl eval 'hl.config({...})'`. **[C]** [22][23][24][25]
- **Thin-driver option.** Focal could switch `dim_inactive` on and off and stop there. That gives dimming of unfocused windows only: no blur of other windows (Hyprland's blur is of what lies *behind* a translucent surface, not of a window's own content), no texture, gradient, tint colour, cursor reveal, shake, corner peek or app groups, and it edits settings the user owns. **[I]**
- **Blur for layer surfaces.** By client request (`ext-background-effect`) or by user layer rule (`blur`, `ignore_alpha`, `xray`). `ignore_alpha`: "Makes blur ignore pixels with an opacity equal or lower to this." **[C]** [23][31]
- **Blur parameters** are global, in `decoration.blur`: `size` (default 8), `passes` (1, range 0–10), `vibrancy` ("Increase saturation of blurred colors", 0–1), `brightness`, `contrast`, `noise`, `xray`, `proportional` ("blur strength will be proportional to pixel opacity"; needs `render:use_shader_blur_blend`), and a `variant` with new styles (acrylic, glass, haze, ...). **[C]** [22]
  - Runtime: yes, `hl.config()` from `hyprctl eval`. But they are **global**: changing them for Focal changes every blurred terminal and bar. **[C]** [25]
  - B6 (desaturate to monochrome): **no knob**. `vibrancy` only increases saturation. **[C]** [22]
  - B9 (radius gradient): `proportional` may give it through the overlay's alpha. **[I]**; try it.
  - B11 (fades): `hyprland-surface-v1.set_opacity` fades content and blur together. **[C]** [21]
- **Plugins.** C++ shared objects loaded into the compositor (`hyprctl plugin load`, or `hyprpm`). The API header exposes function hooks, window decorations, layer and window "effects", dispatchers, Lua functions. Window decorations have four layers: `BOTTOM` ("lowest"), `UNDER`, `OVER`, `OVERLAY`. A plugin can therefore draw below the focused window inside the render pass, which is real B3. **[C]** for the API [30][59]; **[I]** that a full-output decoration at `BOTTOM` behaves; build one.
  - ABI: none. The wiki's template has each plugin compare `__hyprland_api_get_hash()` with the hash of the headers it was built against and refuse to load on mismatch ("Mismatched headers! Can't proceed"). Plugins are rebuilt from source per Hyprland build; `hyprpm` automates it. Shipping a prebuilt plugin is not realistic. **[C]** [30]
- **Pointer (A7).** `hyprctl cursorpos`; `hl.get_cursor_pos()`; the capture cursor session (permission `cursorpos`). Shift state: `hl.is_key_down` (0.56+). **[C]** [25][27][28][34]
- **Hotkeys (C1).** Four routes: (a) the user adds a bind such as `hl.bind("SUPER + F", hl.dsp.exec_cmd("focal toggle"))` (the wiki's `exec_cmd` dispatcher); (b) `hyprland-global-shortcuts-v1`, bound by the user with the `global` dispatcher; (c) the GlobalShortcuts portal, which xdg-desktop-portal-hyprland implements; (d) `xx-hotkey-v1`, where Focal names the key and learns at once whether it is taken, the only route that matches C1's "failing cleanly on conflict". **[C]** [29][35][13][31]

### 3.2 Sway 1.12

- **IPC** (i3-compatible, `$SWAYSOCK`). `get_tree` gives every node's `rect`, `window_rect`, `deco_rect`, `geometry`, `pid`, `app_id`, `focused`, `visible`, `fullscreen_mode`, `floating_nodes`, and a `focus` array of child IDs in focus order. **[C]** [36][37]
- **Stacking.** Tiled windows never overlap. Floating windows are drawn in the order of the workspace's floating list; raising one moves it to the end. So `floating_nodes` order is z-order. **[C]** from `container_raise_floating` [39]; **[I]** that the JSON array keeps that order.
- **Events.** `subscribe ["window"]` reports `new`, `close`, `focus`, `title`, `fullscreen_mode`, `move` ("reparented in the tree"), `floating`, `urgent`, `mark`. **No resize or geometry event.** A drag of a floating window or a resize of a split must be polled. **[C]** [36]
- **Dim or blur built in:** none. Per-window `opacity` command only. **[C]** [36]
- **Blur for layers:** none. Sway creates no background-effect global, and wlroots' scene graph has no blur. **[C]** [38][15]
- **Plugins:** none.
- **Pointer:** not in the IPC. The capture cursor session (§2.4) is the only route. **[C]** [36][12]
- **Hotkeys:** `bindsym $mod+f exec focal toggle` in the user's config. xdg-desktop-portal-wlr implements only Screenshot and ScreenCast. xdg-desktop-portal-hyprland lists `sway` in `UseIn` and does implement GlobalShortcuts, but it relies on Hyprland's private protocol, so **[I]** it does not work on Sway. **[C]** for the two `.portal` files [42][35].
- **Scene order**, from `sway/tree/root.c`: background, bottom, tiling, floating, **shell_top**, fullscreen, fullscreen_global, unmanaged, **shell_overlay**, **popup**, seat, session_lock. **[C]** [39]
- **Result:** on stock Sway Focal can only draw a tinted, textured, click-through dim layer with holes. No blur without capturing the screen, which C10 rules out.

### 3.3 SwayFX 0.6.1

Sway 1.12 plus the scenefx 0.5 renderer, on wlroots 0.20. Same IPC as Sway. **[C]** [41]

- **Native dim:** `default_dim_inactive <0–1>`, `for_window [...] dim_inactive`, `dim_inactive_colors.unfocused <colour>`. **[C]** [41]
- **Blur:** `blur enable`, `blur_xray`, `blur_passes` (0–10), `blur_radius` (0–10), `blur_noise`, `blur_brightness`, `blur_contrast`, **`blur_saturation` (0–2)**. All global. **[C]** [41]
- **Layer blur:** `layer_effects <namespace> blur enable; blur_ignore_transparent enable; blur_xray ...`, also at runtime: `swaymsg layer_effects "waybar" "blur enable"`. **[C]** [41]
- It does **not** implement `ext-background-effect`; blur is switched on by namespace from the user's side or over IPC. **[C]** [41]
- **Thin driver:** `swaymsg default_dim_inactive 0.4` gives a native dim with a colour. Same losses as on Hyprland.
- B6: `blur_saturation 0` should give monochrome. **[I]**; check the shader or try it.
- Pointer, hotkeys, plugins: as Sway.

### 3.4 niri 26.04

- **IPC** (`$NIRI_SOCKET`, JSON; `niri msg --json windows`; crate `niri-ipc`). A window has `id`, `title`, `app_id`, `pid` (optional), `workspace_id`, `is_focused`, `is_floating`, `is_urgent`, `focus_timestamp`, and `layout`: `tile_size`, `window_size`, `window_offset_in_tile`, `pos_in_scrolling_layout`, and **`tile_pos_in_workspace_view`** (optional). **[C]** [43]
  - Positions are relative to the *workspace view*, not the global space; Focal must add the output's position and account for the working area. The field is optional and "whether some optional properties are present or absent ... may change across niri releases." **[C]** [43]
  - No stacking field. "Floating windows in niri always show on top of the tiled windows." **[C]** [43][47]; **[I]** order among floating windows by `focus_timestamp`.
- **Events:** `EventStream` sends `WindowsChanged`, `WindowOpenedOrChanged`, `WindowClosed`, `WindowFocusChanged`, **`WindowLayoutsChanged`**, `WorkspaceActivated`, `OverviewOpenedOrClosed`, `ConfigLoaded`, and more. This is the best event coverage of the group. **[C]** [43] Whether layout events fire per frame during the scroll animation: **[I]**.
- **Blur landed in 26.04** ("Since: 26.04"): "background effects ... include blur, xray, saturation, and noise", for windows and layer surfaces, by rule or by the client through `ext-background-effect`. Blur asked for through the protocol "will exactly follow the shape requested". **[C]** [44]
  - **Xray is on by default** whenever an effect is active: it "makes the window background 'see through' to your wallpaper, ignoring any other windows below." A Focal overlay would by default blur **the wallpaper, not the windows**. **[C]** [44]
  - Real blur needs `xray false`, which only the user's config can set (the wiki's own example sets it for the `top` and `overlay` layers). Non-xray effects are marked **experimental**: "They disappear during window open/close animations and while dragging a tiled window." **[C]** [44][46]
  - Parameters: global `blur { passes 3; offset 3; noise 0.02; saturation 1.5 }`; per layer rule `noise` and **`saturation` ("0 is desaturated")**. So B6 is possible on niri, through the user's config. **[C]** [45][46]
  - Runtime from outside: the IPC has no config request. The config file is live-reloaded, and so are included files. Focal could own an included file. **[C]** [43][47] **[I]** that users would accept this.
- **Native dim:** window rule `match is-focused=false` with `opacity`. Static config, not a toggle. **[C]** [46]
- **Plugins:** none.
- **Pointer (A7): not available.** No IPC request, and niri does not implement `ext-image-copy-capture`. **[C]** [43][15]
- **Hotkeys:** `binds { Mod+F { spawn "focal" "toggle"; } }`. The GlobalShortcuts portal also works: niri's docs list `gnome-control-center` as "required for the global shortcuts portal to work", through xdg-desktop-portal-gnome, and niri's source implements the shell D-Bus interface for it. **[C]** [47] I did not check which release first had it.

### 3.5 river 0.5.2

- No general IPC. Window data and control exist only inside `river-window-management-v1` (§2.6). **[C]** [49][50]
- No blur (wlroots scene, no background-effect). **[C]** [15]
- Layer shell v4, if the WM supports it. `wlr-foreign-toplevel` gives focus state but no geometry. **[C]** [15][50]
- Realistic scope: a dim overlay with no holes, or a contribution to a specific river window manager.

### 3.6 labwc 0.20.3

- "It cannot be controlled with dbus, sway/i3/custom-IPC or other technology." **[C]** [52]
- A stacking compositor with no geometry or z-order exposed anywhere, and no blur. `wlr-foreign-toplevel` gives the active app_id only. Hotkeys: `<keybind>` with an `Execute` action in `rc.xml`. **[C]** [52][15]
- **Not a viable target** for anything beyond a full-screen dim.

### 3.7 Wayfire 0.11

- **IPC** (plugins `ipc` and `ipc-rules` must be enabled; JSON over a socket). Methods include `window-rules/list-views`, `view-info`, `get-focused-view`, **`get-cursor-position`**, `events/watch`, `wayfire/set-config-options`, `wayfire/get-keyboard-state`, `wf/alpha/set-view-alpha`, `wm-actions/send-to-back`. A view carries `id`, `pid`, `app-id`, `title`, `geometry`, `bbox`, `base-geometry`, `layer`, `role`, `activated`, `fullscreen`, `minimized`, `last-focus-timestamp`, `always-on-top`. Events include `view-geometry-changed` and `keyboard-modifier-state-changed`. **[C]** [53]
- Z-order: no index. **[I]** `list-views` may be in stacking order; check.
- **Blur plugin:** options `method` (box, gaussian, kawase, bokeh), per-method offset/degrade/iterations, **`saturation`**, and `blur_by_default`, a criteria string (default `type is "toplevel"`). Options are settable at runtime with `wayfire/set-config-options`. No `ext-background-effect`. **[C]** [53] Whether the criteria can match one layer-shell surface by namespace: **[I]**.
- **Plugins:** C++; `WAYFIRE_API_ABI_VERSION` is a date (2026-08-01 in git). A plugin can add scene-graph nodes, so B3 is possible in-compositor. **[C]** for the macro [53]; **[I]** for the rest.
- Wayfire is the only wlroots compositor here that gives pointer position, modifier state, geometry events and runtime blur settings over IPC. Its user base is small.

### 3.8 COSMIC (cosmic-comp, Epoch 1.12.0)

- **No IPC socket.** Window data comes from Wayland protocols: `ext-foreign-toplevel-list` (title, app_id) plus `zcosmic_toplevel_info_v1` (state, geometry) and `zcosmic_overlap_notify_v1`. No pid, no z-order. **[C]** [16][17]
- `wlr-layer-shell`, toplevel-info, workspace and capture globals are filtered with `client_not_sandboxed`; overlap-notify with `client_has_no_security_context`. A Flatpak Focal would get none of them. **[C]** [18]
- **Blur:** `ext-background-effect` is implemented for any surface with a blur region. The strength is `theme.cosmic().frosted + 1`, the user's system-wide theme setting. No per-client radius, no saturation. **[C]** [18][19] Whether blur shows for layer surfaces exactly as for windows: **[I]**.
- **Plugins:** none.
- **Pointer:** nothing found. `ext-image-copy-capture` is offered to unsandboxed clients; I did not check whether cosmic-comp implements cursor sessions. **Unverified.**
- **Hotkeys:** xdg-desktop-portal-cosmic's `cosmic.portal` lists Access, FileChooser, RemoteDesktop, Screenshot, Settings, ScreenCast. **No GlobalShortcuts.** **[C]** [20] The fallback is a custom shortcut in COSMIC Settings that runs `focal toggle`. **[I]**

### 3.9 Tiling specifics

- On Sway, niri's scrolling layout and Hyprland's tiled layouts the focused window does not overlap its neighbours. Z-order insertion buys nothing there; a `top`-layer surface with one hole is equivalent. **[I]**
- Floating windows are always above tiled ones (Sway: separate `floating` scene layer [39]). When the focused window is tiled, Focal's rule "everything above the focused window stays sharp" would keep every floating window sharp. That is probably not what a tiling user expects; the holes design can simply blur them, which z-insertion could not. A product decision. **[I]**
- Fullscreen: on Sway the fullscreen layer is above `shell_top`, so a `top` overlay disappears under a fullscreen window on its own, which matches Focal's full-screen rule. An `overlay`-layer surface would cover it. **Use `top`.** **[C]** [39] Hyprland and niri: **[I]**, check.
- Hole accuracy: Sway's `rect` includes server-side borders and title bar, `window_rect` the content. niri says to use the tile properties "as they correspond to what the user visually considers 'window'." Hyprland's `at`/`size` exclude borders; rounding (`decoration.rounding`) must be read from config and matched. Gaps are outside the frame and get blurred, which is right. **[C]** for the field meanings [36][43]; **[I]** for Hyprland.
- Popups, menus, tooltips: see §4.

## 4. The "holes instead of z-order" design

One surface per output: layer `top`, anchored to all four edges, `exclusive_zone = -1`, `keyboard_interactivity = none`, empty input region. Blur region = whole output minus the kept windows. The buffer holds tint, texture, gradient and reveal, transparent in the holes.

**What it needs**

1. Geometry and enough ordering to know which windows are above the focused one (§3).
2. Updates fast enough to track moves and resizes. Only niri and Wayfire send geometry events. Hyprland and Sway need polling, and Hyprland's socket is synchronous.
3. A compositor that blurs behind layer surfaces (Hyprland, SwayFX, niri, COSMIC, Wayfire).

**Does blur respect a non-rectangular shape?**

| Compositor | Region | Alpha |
|---|---|---|
| Hyprland | Blur is clipped to the client's `ext-background-effect` region. **[C]** [31] | With the user's `ignore_alpha` layer rule, blur is discarded where the surface's alpha is at or below the threshold. Without the rule: **[I]** blur fills the region regardless of alpha. |
| niri | Blur "will exactly follow the shape requested". **[C]** [44] | Not stated. |
| SwayFX | No region. | `blur_ignore_transparent enable` in `layer_effects`. **[C]** [41] |
| COSMIC | Region stored per surface and used by the blur element. **[C]** [19] | Not checked. |

The overlay must be translucent everywhere it wants blur; an opaque buffer hides the blur. A fully transparent buffer with a blur region should still show blur on Hyprland, niri and COSMIC (**[I]**), but not on SwayFX with `blur_ignore_transparent`, where a faint tint is required.

**Where it breaks**

- **Popups.** Hyprland draws each window's popups in the window pass, before the `top` layers, so a menu or tooltip that leaves its window's frame is blurred and tinted. **[C]** from the order in `Renderer.cpp` [32]. On Sway/SwayFX there is a `popup` scene layer above `shell_overlay`. **[C]** [39] **[I]** that all xdg popups live there, so menus stay sharp. niri and COSMIC: not checked. No IPC here reports popup geometry, so holes cannot be cut for them. Combo boxes and context menus near a window edge are the visible defect.
- **Compositor animations.** Windows slide and fade when opened, moved or switched. A hole placed at the final geometry leads the window; one placed at the polled geometry lags by the poll interval. Whether IPC reports animated or target geometry is not documented for Hyprland. **[I]**; measure. niri's non-xray blur switches itself off during some animations [44].
- **Rounded corners.** Compositor-side rounding must be matched exactly by the hole or a sharp sliver shows. Wayland regions are rectangles, so corners need alpha masking or scanline rectangles.
- **Shadows.** Server-side shadows fall outside the frame and are blurred away. Acceptable. Client-side shadows are excluded by the xdg window geometry the compositors report. **[I]**
- **Other windows overlapping the hole.** If a non-kept window overlaps the kept one from above, the hole exposes it sharp. Needs z-order to subtract; available on Sway (floating list), a guess elsewhere.
- **Two fade slots (B1).** Two stacked blurred layer surfaces blur twice during a crossfade. Use one surface and crossfade inside the buffer; a blur region cannot fade, except on Hyprland through `hyprland-surface-v1.set_opacity`. Elsewhere blur appears and disappears in one frame while the tint fades. **[I]**
- **Radius and saturation.** The slider (B5) can only drive compositor-global settings (Hyprland, SwayFX, Wayfire), a user-owned config file (niri), or nothing (COSMIC). Monochrome (B6): niri and probably SwayFX and Wayfire; not Hyprland, not COSMIC. Radius gradient (B9): no.
- **Fallback when there is no blur.** Tint, texture, gradient alpha, holes, reveal and fades all still work on any layer-shell compositor, since Focal draws them. On Sway, river and labwc that is the whole product.

## 5. Matrix against the contract

| | A2 window list, frames, pid, order | A3 front app | B3 overlay below a named window | B4 live blur, no capture | B5 / B6 radius, saturation | A7 pointer, Shift | C1 hotkeys |
|---|---|---|---|---|---|---|---|
| **Hyprland** | Yes by IPC; order inferred; geometry polled | Yes | No. Plugin: yes | **Yes**, client-requested | Global, runtime. No monochrome | **Yes** (`cursorpos`, Lua `is_key_down`) | **Yes**: `xx-hotkey-v1`, portal, private protocol, or config bind |
| **Sway** | Yes by IPC; floating order known; geometry polled | Yes | No | **No blur** | No | Cursor session (unproven); Shift no | Config bind only |
| **SwayFX** | As Sway | Yes | No | Yes, by `layer_effects` over IPC | Global, runtime; saturation 0–2 | As Sway | Config bind only |
| **niri** | Yes by IPC with events; view-relative; no order | Yes | No | Yes, but wallpaper-only unless the user sets `xray false` (experimental) | Config file only; saturation 0 allowed | **No** | Config bind; GlobalShortcuts portal |
| **river** | Only inside the WM | `activated` state, no pid | Only inside the WM | No | No | Only inside the WM | WM config |
| **labwc** | **No** | `activated` state, no pid | No | No | No | Cursor session (unproven) | `rc.xml` |
| **Wayfire** | Yes by IPC with events; order unverified | Yes | No. Plugin: likely | Blur plugin by criteria (unproven for one layer surface) | Runtime by IPC; saturation yes | **Yes** (IPC) | Config bind; `command/register-binding` over IPC |
| **COSMIC** | Frames by private protocol, events; **no pid**, no order | `activated` + app_id, no pid | No | Yes, client-requested | **Neither** (user's theme) | Unverified | Settings shortcut only; no portal |

## 6. Rust crates (crates.io, 2026-12-08)

| Crate | Latest | Released | Notes |
|---|---|---|---|
| `wayland-client` | 0.31.15 | 2026-07-22 | Healthy; the base of everything below. |
| `wayland-protocols` | 0.32.13 | 2026-06-19 | Tracks wayland-protocols 1.49. Has `ext::background_effect` (since 0.32.9), `foreign_toplevel_list`, `image_copy_capture`. **No 1.50 yet**, and experimental `xx-hotkey` is not in it. |
| `wayland-protocols-wlr` | 0.3.12 | 2026-03-31 | Layer shell, foreign-toplevel, screencopy. |
| `wayland-protocols-misc` | 0.3.12 | 2026-03-31 | |
| `wayland-protocols-plasma` | 0.3.12 | 2026-03-31 | `org_kde_kwin_blur`. |
| `wayland-protocols-hyprland` | 1.2.0 | 2025-11-12 | A year old; may lack the newest protocol versions. |
| `smithay-client-toolkit` | 0.21.1 | 2026-07-23 | 0.21.0 (2026-07-14) added `ext-background-effect` v1 and had breaking changes to its delegate macros. Layer-shell helper included. |
| `hyprland` (hyprland-rs) | 0.4.0-beta.3 | 2025-09-24 | **Stale**: still a beta, last release predates Hyprland's Lua change; last repository commit 2026-07-26. Expect to speak the two sockets directly. |
| `swayipc` / `swayipc-async` | 4.0.0 / 3.0.0 | 2025-10-26 | Small and stable; the protocol barely moves. |
| `niri-ipc` | 26.4.0 | 2026-04-25 | Published from niri's own tree, versioned with niri. Its docs say types may change across releases. |
| `cosmic-protocols` | 0.2.0 | 2026-01-08 | Generated bindings; the git repository (2026-11-30) is ahead of the crate. `cosmic-client-toolkit` 0.2.0 same date. |

**[C]** versions and dates [54]; changelog details [55]; hyprland-rs activity [56]. **[I]** the judgements.

## 7. Open questions to settle with a prototype

1. **Hyprland:** does a `top`-layer surface that sets a blur region blur the *windows* beneath it, or only the wallpaper cache (`new_optimizations`, `xray`)? Does a fully transparent buffer still blur without an `ignore_alpha` rule?
2. **Hyprland:** do `at`/`size` report animated or target geometry? What polling rate can the request socket bear? Is a Lua `hl.on` bridge better?
3. **Hyprland:** does `decoration.blur.proportional` give a usable blur gradient through overlay alpha (B9)?
4. **Hyprland:** rebuild z-order from `hyprctl -j clients`. Is array order the render order?
5. **Sway / wlroots:** does a cursor session on an output source deliver `position` events without frame capture, at input rate, and for all outputs at once?
6. **niri:** with `xray false` on a `top` layer, how does the blur behave during workspace switches and column scrolling? Does `WindowLayoutsChanged` fire per frame?
7. **niri, COSMIC:** are a window's popups drawn above or below `top`-layer surfaces?
8. **COSMIC:** is the blur applied to layer surfaces, and how strong is it at each "frosted" level? Does overlap-notify update during a drag?
9. **SwayFX:** `blur_saturation 0` monochrome? Does `blur_radius 10` approach Focal's 80-point maximum?
10. **All:** does `wp-alpha-modifier` (or surface alpha) fade the blur, or only the content?
11. **All:** latency from a window move to the hole moving, measured with a high-speed capture.
12. **Wayfire:** can `blur_by_default` criteria select one layer-shell surface? Is `list-views` in stacking order?
13. **xx-hotkey-v1 on Hyprland:** what does it deny, and is it enabled by default?

## Sources

1. https://gitlab.freedesktop.org/wayland/wayland/-/raw/main/protocol/wayland.xml : core protocol; surface-local coordinates only; `wl_keyboard`/`wl_pointer` focus model; `wl_region`.
2. https://gitlab.freedesktop.org/wayland/wayland/-/issues/110 : Pekka Paalanen (note 217091) and Simon Ser on absolute positioning being unsupported by intent.
3. https://gitlab.freedesktop.org/wayland/wayland-protocols (tags and `git log`) : release dates 1.25–1.50 and the commit in which each staging protocol was added.
4. https://gitlab.freedesktop.org/wlroots/wlr-protocols/-/blob/master/unstable/wlr-layer-shell-unstable-v1.xml : layers, exclusive zone, keyboard interactivity, input region, v5.
5. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests/28 : `ext-layer-shell`, still a draft.
6. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-foreign-toplevel-list/ext-foreign-toplevel-list-v1.xml : events are title, app_id, identifier, done, closed.
7. https://gitlab.freedesktop.org/wlroots/wlr-protocols/-/blob/master/unstable/wlr-foreign-toplevel-management-unstable-v1.xml : states and requests; no geometry.
8. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-background-effect/ext-background-effect-v1.xml : one capability (blur), one request (`set_blur_region`).
9. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests/272 : merge date, authorship, acks, "based on org_kde_kwin_blur"; !424 and !550 for follow-ups.
10. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-image-copy-capture/ext-image-copy-capture-v1.xml : `paint_cursors` is the only option; cursor session `position` event.
11. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-image-capture-source/ext-image-capture-source-v1.xml : sources are outputs and foreign toplevels.
12. https://gitlab.freedesktop.org/wlroots/wlroots/-/blob/master/types/wlr_ext_image_copy_capture_v1.c and `types/ext_image_capture_source_v1/output.c` : wlroots implements cursor sessions for outputs.
13. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/experimental/xx-hotkey/xx-hotkey-v1.xml and merge request !525 : client-chosen global hotkeys, merged 2026-09-10.
14. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests/264 : `xx-zones`, merged 2026-02-05; positions a client's own windows only.
15. https://wayland.app/protocols/ (pages `ext-background-effect-v1`, `wlr-layer-shell-unstable-v1`, `ext-foreign-toplevel-list-v1`, `wlr-foreign-toplevel-management-unstable-v1`, `ext-image-copy-capture-v1`, `ext-image-capture-source-v1`, `wlr-screencopy-unstable-v1`, `alpha-modifier-v1`, `security-context-v1`, `kde-blur`, `cosmic-toplevel-info-unstable-v1`, `cosmic-overlap-notify-unstable-v1`, `hyprland-*`, `river-window-management-v1`, `xx-hotkey-v1`, and the one-line protocols) : compositor support tables.
16. https://github.com/pop-os/cosmic-protocols/blob/main/unstable/cosmic-toplevel-info-unstable-v1.xml : `geometry` event since v2.
17. https://github.com/pop-os/cosmic-protocols/blob/main/unstable/cosmic-overlap-notify-unstable-v1.xml : overlap rectangles for a layer surface.
18. https://github.com/pop-os/cosmic-comp/blob/master/src/state.rs : which globals are filtered for sandboxed clients; background-effect global; release feed https://github.com/pop-os/cosmic-epoch/releases.
19. https://github.com/pop-os/cosmic-comp/blob/master/src/backend/render/mod.rs and `src/wayland/handlers/background_effect.rs` : blur strength from the theme's `frosted` value; blur region handling.
20. https://github.com/pop-os/xdg-desktop-portal-cosmic/blob/master/data/cosmic.portal : no GlobalShortcuts interface.
21. https://github.com/hyprwm/hyprland-protocols/tree/main/protocols : surface (opacity), toplevel-mapping, toplevel-export, focus-grab, global-shortcuts.
22. https://github.com/hyprwm/hyprland-wiki/blob/main/content/configuring/core/config-options.md : dim and blur options, defaults and ranges.
23. https://github.com/hyprwm/hyprland-wiki/blob/main/content/configuring/core/rules/layer-rules.md : `blur`, `ignore_alpha`, `xray`, `dim_around`, `no_screen_share`; Lua syntax.
24. https://github.com/hyprwm/hyprland-wiki/blob/main/content/configuring/core/rules/window-rules.md : `opacity`, `no_blur`, `no_dim`, `dim_around`.
25. https://github.com/hyprwm/hyprland-wiki/blob/main/content/configuring/core/advanced-configuration/using-hyprctl.md : `eval`, `cursorpos`, `clients`, `-j`, the synchronous-dispatch warning; `lua-utilities.md` for runtime `hl.config`.
26. https://github.com/hyprwm/hyprland-wiki/blob/main/content/ipc/_index.md : the two sockets and the full event list.
27. https://github.com/hyprwm/hyprland-wiki/blob/main/content/configuring/core/advanced-configuration/events.md : `hl.on` events.
28. https://github.com/hyprwm/hyprland-wiki/blob/main/content/configuring/core/advanced-configuration/permissions.md : `screencopy`, `cursorpos`, `plugin` permissions; off by default.
29. https://github.com/hyprwm/hyprland-wiki/blob/main/content/configuring/core/binds/globals.md : `pass`, `global` dispatcher, portal shortcuts.
30. https://github.com/hyprwm/hyprland-wiki/blob/main/content/hyprland-plugins/development/getting-started.md and https://github.com/hyprwm/Hyprland/blob/main/src/plugins/PluginAPI.hpp : plugin API surface, version and hash checks.
31. https://github.com/hyprwm/Hyprland/tree/main/src/protocols (`BackgroundEffect.cpp`, `XXHotkey.cpp`, `ImageCopyCapture.cpp`), `src/desktop/view/LayerSurface.cpp` (`shouldBlur`), `src/render/OpenGL.cpp` : blur region clipping, hotkey and cursor-session implementations.
32. https://github.com/hyprwm/Hyprland/blob/main/src/render/Renderer.cpp : popup pass inside the window pass, before top and overlay layers; `ignore_alpha` use.
33. https://github.com/hyprwm/Hyprland/blob/main/src/ipc/s1/Commands.cpp : JSON keys of `clients`; registered commands.
34. https://github.com/hyprwm/Hyprland/releases : dates of 0.55.0–0.57.2; `config/lua` change entries.
35. https://github.com/hyprwm/xdg-desktop-portal-hyprland/blob/master/hyprland.portal : implements GlobalShortcuts; `UseIn` list.
36. https://github.com/swaywm/sway/blob/master/sway/sway-ipc.7.scd : tree properties and window event types.
37. https://github.com/swaywm/sway/blob/master/sway/ipc-json.c : `pid`, `app_id`, `rect`, `window_rect`, `geometry`, `visible`.
38. https://github.com/swaywm/sway/blob/master/sway/server.c : globals created; privileged list hidden from security-context clients.
39. https://github.com/swaywm/sway/blob/master/sway/tree/root.c and `sway/tree/container.c` : scene layer order; `container_raise_floating`.
40. https://github.com/swaywm/sway/releases : 1.12 on 2026-05-25.
41. https://github.com/WillPower3309/swayfx (README.md, meson.build) : blur, `layer_effects`, dim options; based on sway 1.12, scenefx 0.5, wlroots 0.20.
42. https://github.com/emersion/xdg-desktop-portal-wlr/blob/master/wlr.portal : Screenshot and ScreenCast only.
43. https://github.com/YaLTeR/niri/blob/main/niri-ipc/src/lib.rs : `Window`, `WindowLayout`, `Request`, `Event`.
44. https://github.com/YaLTeR/niri/blob/main/docs/wiki/Window-Effects.md : blur since 26.04, xray default, experimental non-xray.
45. https://github.com/YaLTeR/niri/blob/main/docs/wiki/Configuration:-Miscellaneous.md : global `blur {}` section.
46. https://github.com/YaLTeR/niri/blob/main/docs/wiki/Configuration:-Layer-Rules.md and `Configuration:-Window-Rules.md` : `background-effect` per rule; `is-focused`, `opacity`.
47. https://github.com/YaLTeR/niri/blob/main/docs/wiki/Important-Software.md, `Configuration:-Include.md`, `Floating-Windows.md`, `src/dbus/gnome_shell.rs` : global shortcuts portal; live reload of includes; floating above tiled.
48. https://github.com/YaLTeR/niri/releases : v26.04 on 2026-04-25.
49. https://codeberg.org/river/river (README.md) : non-monolithic design; protocol declared stable.
50. https://codeberg.org/river/river/src/branch/main/protocol/river-window-management-v1.xml and `river-layer-shell-v1.xml` : `unavailable`, `place_below`, shell surfaces, `pointer_position`, `unreliable_pid`.
51. https://codeberg.org/river/river/releases : 0.4.0 on 2026-03-15; 0.5.2 on 2026-11-10.
52. https://github.com/labwc/labwc (README.md, docs/labwc-config.5.scd, releases) : no IPC; protocol list; 0.20.3.
53. https://github.com/WayfireWM/wayfire (`plugins/ipc-rules/`, `metadata/blur.xml`, `src/api/wayfire/plugin.hpp`, `proto/meson.build`, releases) : IPC methods and view fields, blur options, ABI macro, 0.11.
54. https://crates.io/api/v1/crates/<name> : versions and dates in §6.
55. https://github.com/Smithay/wayland-rs/blob/master/wayland-protocols/CHANGELOG.md and https://github.com/Smithay/client-toolkit/blob/master/CHANGELOG.md : which protocol versions each release tracks.
56. https://github.com/hyprland-community/hyprland-rs/commits/master : last commit 2026-07-26.
57. https://gitlab.freedesktop.org/wlroots/wlroots/-/tags : 0.20.2 on 2026-07-07.
58. https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests?search=foreign-toplevel : !529, !196, !155, !59, !488.
59. https://github.com/hyprwm/Hyprland/blob/main/src/render/decorations/IHyprWindowDecoration.hpp : decoration layers BOTTOM, UNDER, OVER, OVERLAY.
