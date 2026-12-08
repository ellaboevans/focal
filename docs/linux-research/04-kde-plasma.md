# 04: KDE Plasma (KWin)

*Desk research, 2026-12-08. Nothing here was run on a Plasma machine. "KWin source" means the `v6.8.4` tag of `invent.kde.org/plasma/kwin`, cloned and read on this date; older behaviour was checked by fetching the same files at older tags.*

Labels: **Confirmed** = read in a primary source. **Corroborated** = secondary sources agree. **Inferred** = my engineering inference, with the experiment that would settle it.

## Verdict

- Plasma is the friendliest Wayland desktop for Focal. A KWin script can read everything in A2–A6 and, since Plasma 6.5, can also *order* windows (`workspace.constrain`, plus `workspace.raiseWindow` since 6.0). No other Wayland desktop gives an outside app both.
- **Pick architecture (i), with one change: the KWin script is the sensor *and* the stacker.** Focal's Rust process loads a small script over D-Bus at start, the script streams windows, focus and pointer out with `callDBus`, and it keeps Focal's own overlay window directly below the target window. The overlay asks KWin to blur behind it (`ext-background-effect-v1` on 6.7+, `org_kde_kwin_blur` on 6.0–6.6).
- This needs no compiled KWin code, no permission prompt, no screen capture, and is known to be accepted on Flathub (other apps there talk to `org.kde.KWin`).
- What it cannot do: **the blur radius and saturation are KWin's global settings, not ours** (B5, B6 fail; B9 falls back to an alpha gradient). The slider would have to be hidden or relabelled on Plasma, or changed to an opt-in "let Focal set the desktop blur strength".
- Architecture (ii), a C++ KWin effect, is the only route to a per-app radius, real desaturation and a radius gradient. It costs a rebuild for **every KWin patch release** (the plugin ID embeds `major.minor.patch`) and cannot ship in a Flatpak. Treat it as an optional "Focal Pro effect" package for later, following the Better Blur DX / KDE-Rounded-Corners model.
- Architecture (iii), portal capture, breaks C10 (a prompt, a recording indicator) and still needs the script for stacking. Not recommended.
- X11: Plasma 6.8 (14 October 2026) has no X11 session. The last X11 window manager release is 6.7.7 on 19 January 2027. Do not build anything Plasma-X11-specific.
- The two things that must be prototyped before committing: script-driven stacking of our overlay (section 5), and whether the blur fades smoothly with the overlay (section 4).

## 0. Versions and the X11 plan

| Fact | Label | Source |
|---|---|---|
| Current stable is **Plasma 6.8.4**, tarballs 1 December 2026. 6.8.0 shipped 14 October 2026. | Confirmed | [1] [2] [3] |
| Next: 6.8.5 on 5 January 2027; 6.9 beta 19 January 2027; **6.9.0 on 23 February 2027**. | Confirmed | [3] |
| Plasma 6.8 is Wayland-only. X11 apps run through Xwayland. | Confirmed | [2] [4] |
| The X11 session lives on in Plasma 6.7. 6.7.7 (19 January 2027) "marks the termination of support for the X11 window manager". `kwin-x11` has its own repository; its newest tag today is 6.7.6. | Confirmed | [3] [4] |
| Plasma 6.6 is an LTS series with releases planned to February 2029. It is the oldest Plasma worth supporting. | Confirmed | [3] |
| `kwin_x11` has had no API changes since 6.5. | Corroborated | [20] |

So the versions in the field for the next two years are **6.6 (LTS), 6.7, 6.8, 6.9**. Three KWin facts change across them, and each matters to us:

| Change | 6.6 | 6.7 | 6.8 | Source |
|---|---|---|---|---|
| Blur protocol for clients | `org_kde_kwin_blur` only | `ext-background-effect-v1` only (KDE protocol removed) | same as 6.7 | Confirmed [9] [10] [11] |
| Background contrast protocol | present | removed | removed | Confirmed [12] |
| Access to privileged Wayland globals (`org_kde_plasma_window_management`, screencast, fake input) | `.desktop` file must list them in `X-KDE-Wayland-Interfaces` | same | **open to every non-sandboxed client; closed to Flatpak and Snap** | Confirmed [13] [14] [15] |
| Script data directory | `kwin-wayland/` or `kwin-x11/` (6.4–6.7) | same | back to `kwin/` | Confirmed [16], Corroborated [24] |

## 1. KWin scripting API (Plasma 6.8.4)

All rows are **Confirmed** from `src/scripting/workspace_wrapper.h` [5] and `src/window.h` [6] unless marked.

### Workspace

| Member | Access | Notes |
|---|---|---|
| `workspace.stackingOrder` | read | List of windows, bottom to top ("later ones cover earlier ones"). **No change signal on the workspace.** |
| `workspace.windowList()` | call | JS scripts. QML scripts use `workspace.windows`. |
| `workspace.activeWindow` | read/write | Notifies with `windowActivated(window)`. |
| `workspace.cursorPos` | read | `QPoint`, with `cursorPosChanged()`. Integer logical pixels. |
| `workspace.windowAdded`, `windowRemoved`, `windowActivated` | signals | |
| `workspace.screens`, `screenOrder`, `activeScreen`, `screensChanged` | read | Each output has a geometry and a name. |
| `workspace.desktops`, `currentDesktop`, `currentActivity`, `activities` | read (some write) | With change signals. |
| `workspace.raiseWindow(w)` | call | "Raises a Window above all others". Present since 6.0.0. |
| `workspace.constrain(below, above)`, `unconstrain(below, above)` | call | **Since 6.5.** "Defines that a window needs to remain under another." |
| `workspace.windowAt(pos, count)` | call | Topmost windows at a point. |
| `registerShortcut(name, text, keys, callback)` | global | Goes through KGlobalAccel. Returns `true` whenever the callback is callable; it does not report a key conflict [7]. |
| `callDBus(service, path, interface, method, args…, callback?)` | global | Up to 9 arguments, last may be a callback. Always the session bus, always asynchronous [7]. |
| `new QTimer()` | global | Scripts can run their own timers [7]. |

Missing: there is no `stackUnder`, `restack` or `lowerWindow` in the scripting API. KWin's C++ has `Workspace::stackBelow(window, reference)` but it is not exposed [8]. kdotool's README lists "windowlower" under "KWin has such functionality, but it is not exposed to the js API" [17].

### Window

| Property | Access | Notes |
|---|---|---|
| `internalId` | read, constant | A UUID. This is the stable ID for A2. |
| `pid` | read, constant | For Xwayland and Flatpak apps the PID may be a wrapper's. **Inferred**; test with a Flatpak app. |
| `resourceClass`, `resourceName`, `desktopFileName` | read | `desktopFileName` is the app ID for A4 ("org.kde.foo"). `resourceClass` is the fallback. |
| `caption` | read | |
| `frameGeometry` | read/**write** | Signal `frameGeometryChanged(old)`. See A6 below. |
| `clientGeometry` | read | "Without frame borders" (no title bar). |
| `bufferGeometry` | read | "Includes invisible portions of the window, e.g. client-side drop shadows". Do not use. |
| `layer` | **read only** | Enum: Desktop, Below, Normal, Above, Notification, Active, Popup, CriticalNotification, OnScreenDisplay, Overlay [8]. |
| `stackingOrder` | read | Integer index in the stack. Signal `stackingOrderChanged()` **per window**. |
| `keepAbove`, `keepBelow` | read/write | Moves the window to the Above or Below layer. |
| `normalWindow`, `dialog`, `dock`, `desktopWindow`, `popupWindow`, `specialWindow`, `dndIcon` … | read, constant | Type tests. `desktopWindow` identifies plasmashell's desktop (A8). |
| `minimized`, `fullScreen` | read/write | With signals. |
| `active` | read | Signal `activeChanged`. |
| `output` | read | Signal `outputChanged`. |
| `desktops`, `onAllDesktops`, `activities` | read/write | |
| `opacity` | read/write | Whole-window opacity. |
| `skipTaskbar`, `skipSwitcher`, `skipPager`, `noBorder` | read/write | Lets the script hide our overlay from the taskbar and Alt+Tab (B13). |
| `excludeFromCapture` | read/write | Since 6.6. |
| `transient`, `transientFor`, `modal` | read | For "dialogs stay with their parent". |
| `move`, `resize` | read | With `interactiveMoveResizeStarted`, `interactiveMoveResizeStepped(geometry)`, `interactiveMoveResizeFinished`. |
| `hidden` | read | Auto-hide panels. |

### Answers

- **Is `frameGeometry` the visible frame (A6)?** Yes. The C++ comment reads: "Returns the geometry of the Window, excluding invisible portions, e.g. server-side and client-side drop shadows". **Confirmed** [6]. For client-decorated apps this is the `xdg_surface.set_window_geometry` rectangle, so it is as exact as the app makes it. **Inferred**; check with a GTK 4 app and a Chromium app.
- **Units.** Script geometry is `RectF` in the compositor's logical coordinate space. On Wayland KWin never hands out device pixels to scripts; outputs carry the scale. **Inferred** from the types and from the blur code, which multiplies logical rects by `viewport.scale()` to reach device pixels [9]. With fractional scaling, values can be non-integer. Focal's `Rect` should be logical pixels on this adapter.
- **Stacking change notification.** No workspace-level signal is exposed. The script must connect to every window's `stackingOrderChanged`, or simply re-read `workspace.stackingOrder` on `windowActivated`, `windowAdded`, `windowRemoved` and on the 4 Hz tick Focal already has. **Confirmed** (absence in [5]).
- **Can a script restack?** Indirectly, yes. See section 5.

## 2. Loading a script from the Rust process, and getting data back

| Step | How | Label | Source |
|---|---|---|---|
| Load | `org.kde.KWin` `/Scripting` `org.kde.kwin.Scripting.loadScript(path, pluginName) → int id` (`-1` if the name is already loaded). `loadDeclarativeScript` for QML. | Confirmed | [7] |
| Run | `/Scripting/Script<id>` `org.kde.kwin.Script.run()`; or `/Scripting` `start()`. | Confirmed | [7] [17] |
| Unload | `unloadScript(pluginName) → bool`; `isScriptLoaded(pluginName)`. | Confirmed | [7] |
| User steps | None. The file can be anywhere KWin can read; kdotool writes a temp file on each run. | Confirmed | [17] [18] |
| Permanent install (alternative) | `kpackagetool6 --type=KWin/Script -i dir/`, then `kwriteconfig6 --file kwinrc --group Plugins --key <id>Enabled true`, then `qdbus org.kde.KWin /KWin reconfigure`. | Confirmed | [19] |
| Data out | The script calls `callDBus("<our bus name>", "/", "", "method", payload)`. Our process owns a bus name and answers method calls. | Confirmed | [7] [18] |
| Data in | Either reload a regenerated script, or the script polls us with a `callDBus` that has a reply callback. KWin does not let outsiders call into a script. | Confirmed (API), Inferred (design) | [7] |

Prefer runtime loading over a permanent install. A script loaded this way dies with KWin and never lingers in System Settings after Focal is removed. Focal must reload it when KWin restarts (watch `org.kde.KWin` on the bus with `NameOwnerChanged`). **Inferred.**

**Limits on `callDBus`.** The code builds a `QDBusMessage` and sends it asynchronously. There is no rate limit and no payload limit in KWin's code [7]. The practical limits are D-Bus's own (message size in the tens of megabytes, far above a JSON window list). The script runs on KWin's main thread, so heavy work per pointer event would slow compositing. **Inferred**: send the window list only on change, and throttle the pointer with a `QTimer`.

**Latency.** Not measured anywhere I could find. One D-Bus hop between two local processes is normally well under a millisecond, but KWin sends it from the main thread between frames. Expect the overlay's holes to trail a moving window by one frame. **Inferred**; measure with a window drag at 120 Hz.

**Prior art.**

- **kdotool** (Rust, 410 stars, v0.3.0 September 2026). "In each invocation, it generates a KWin script on-the-fly, loads it into KWin, runs it, and then deletes it, using KWin's DBus interface." Results come back by `callDBus` to kdotool's own connection. KDE's own Wayland FAQ names it as the automation tool. **Confirmed** [17] [18] [4].
- **kwin-mcp** and several similar MCP servers (2026) drive Plasma through KWin scripting and D-Bus. **Corroborated** (repository descriptions only) [25].
- **Flathub apps that hold `--talk-name=org.kde.KWin`**: Kando, Nyrna, NormCap, Spectacle, GIMP and others. **Confirmed** by a code search of the `flathub` organisation [26].

## 3. KWin effects

### The three kinds

| Kind | What it is | Can blur + desaturate all but the active window, radius adjustable? | Can draw tint, texture, gradient, holes? | Ships as |
|---|---|---|---|---|
| **Scripted effect** (JS, `KWin/Effect` package) | `animate()` / `set()` on per-window attributes: Opacity, Brightness, Saturation, Scale, Rotation, Position, Size, Translation, Clip, CrossFadePrevious, Shader, ShaderUniform. `effect.addFragmentShader(traits, file)` and `setUniform()` attach a fragment shader to a window drawn from an off-screen texture. | **Desaturate and dim: yes** (that is what Dialog Parent does). **Blur: only what one fragment shader can do** on the window's own texture, in one pass. A large radius in one pass is slow and blocky; the wallpaper and panels are not windows the shader sees the same way. | Tint: by brightness/saturation only. No free drawing, no holes. | Plain files in `~/.local/share/kwin/effects/` (see the directory note in section 0). No compiling. |
| **C++ effect** (`KWin::Effect`, `OffscreenEffect`) | Full access to the paint pipeline: `paintWindow`, `drawWindow`, own framebuffers and shaders. The built-in blur is one. | **Yes, fully.** Per-window radius, saturation matrix, anything. | **Yes.** | A shared library in `<qt plugins>/kwin/effects/plugins/`. Must match KWin's exact version. |
| **QML `SceneEffect`** (`QuickSceneEffect`) | A full-screen QtQuick scene that replaces the screen while active (Overview is one). | Not a fit: it is a modal "full-screen effect" that takes input. | Yes, but see left. | Plain files. |

Sources: **Confirmed** [21] [22] [23]; the judgement on single-pass shader blur is **Inferred** (prototype: a 9×9 tap blur shader on `Effect.Shader`, check cost at 4K).

A fourth option deserves a prototype: a **declarative KWin *script*** (QML, not an effect) can open its own QtQuick window inside KWin. Internal windows go to the Overlay layer, honour `Qt.WindowTransparentForInput`, and can ask for blur behind through the `kwin_blur` window property. Such a script could draw Focal's whole overlay (holes, tint, texture, reveal circle) in KWin's own process with zero IPC lag, driven by the same `workspace` object. **Confirmed** that each piece exists [8] [9] [27]; **Inferred** that they combine into a usable overlay. It still uses the global blur strength, and it sits above everything, so it needs holes rather than stacking.

### C++ effects and ABI

- The plugin interface ID is `"org.kde.kwin.EffectPluginFactory" KWIN_PLUGIN_VERSION_STRING`, and that string is `major.minor.patch`. The loader refuses anything else: "was built for a different version of KWin and needs to be rebuilt". **Confirmed** [22] [28]. So a binary effect breaks on **every** KWin update, 6.8.3 → 6.8.4 included, even when no API changed.
- The effect API itself also changes between minor releases (API version constant 0.237 today). **Confirmed** [22]. Better Blur DX says of its "static blur" feature that "it wasn't trivially portable to the Plasma 6.5 blur and needs to be reimplemented". **Confirmed** [20].

### What the built-in effects do

| Effect | Type | Behaviour | Settings | Source |
|---|---|---|---|---|
| **Blur** (`blur`) | C++ | Blurs the background *behind* a window, inside the region the window asks for (Wayland protocol, X11 property, or decoration). Dual-Kawase, 1 to 4 downsample passes. Draws the blur, then the window on top. Never applies to the desktop window. Skipped while a full-screen effect runs. | `kwinrc [Effect-blur]`: `BlurStrength` 1–15 (default 15), `NoiseStrength` (default 5), `Saturation` percent, UI range 100–500 (default 150). **All three are global.** There is no per-window strength. | Confirmed [9] [29] |
| **Dim Inactive** (`diminactive`) | C++ | For every window but the active one (and its group): `multiplyBrightness` and `multiplySaturation` by `1 − strength`. No blur. Off by default. | `Strength` (25), `DimPanels`, `DimDesktop`, `DimKeepAbove`, `DimByGroup`, `DimFullScreen` | Confirmed [30] |
| **Dialog Parent** (`dialogparent`) | scripted | Dims and desaturates the parent of a modal dialog using `Effect.Saturation` and `Effect.Brightness`. | none | Confirmed [31] |
| **Translucency** (`translucency`) | scripted | Opacity for inactive windows, moving windows, menus. | per-class opacity | Confirmed (package present) [31] |

Background Contrast no longer exists as an effect: it was merged into Blur in June 2025 and its client protocol was dropped in February 2026 [12].

### Third-party effects: how they ship

| Project | State (Dec 2026) | Supported Plasma | Distribution | How it copes with updates | Source |
|---|---|---|---|---|---|
| Better Blur (`taj-ny/kwin-effects-forceblur`) | **Archived**, last push August 2025 | 6.4 | AUR, COPR, Nix | "If the effect stops working after a system upgrade, you will need to rebuild it or reinstall the package." | Confirmed [32] |
| Better Blur DX (`xarblu/kwin-effects-better-blur-dx`) | Active, v2.6.0 October 2026 | README says 6.5, 6.6, 6.7 | AUR (community), COPR (community), Nix flake, build script; Kinoite needs a container build | Same warning. X11 build "not tested much". | Confirmed [20] |
| `kwin-effects-glass` (4v3ngR) | Active; release "for plasma 6.8.0" 16 October 2026 | 6.6–6.8 | AUR, COPR, source | Same warning; each Plasma minor needed a contributed patch. | Confirmed [33] |
| KDE-Rounded-Corners | Active, v0.11.0 October 2026 | 6.6–6.8 | Nightly `.deb`/`.rpm` per distro, COPR, AUR | "After each KWin package update, the effect becomes incompatible." Ships an **autostart script that checks and rebuilds the effect at login**. | Confirmed [34] |
| LightlyShaders | Last push June 2025 | unknown | source | (not checked further) | Confirmed (dates only) [35] |

That is the model a Focal KWin effect would follow: source build plus community packages per distro, a rebuild on each KWin update, and nothing for immutable distros short of a container build. None of these is on Flathub, and none can be: the library must sit in KWin's plugin directory on the host and match the host KWin exactly. **Inferred** from [22] [28]; I found no Flathub statement about it.

### Is there already a "blur inactive windows" effect?

I found none. Searches of GitHub (several phrasings) and the web returned:

- `riqgonzalo/kwin-ventanas-inactivas`: a scripted effect that makes inactive windows translucent and darker. It suggests pairing with Better Blur DX to get a frosted look. No stars; tested on 6.7.5. **Confirmed** [24].
- `can1357/kde-blur`: a Better Blur fork adding "inactive window translucency". **Corroborated** (search result only) [36].

Both blur what is *behind* a see-through inactive window. Neither blurs the inactive window's own content, which is what Focal does. I did not search store.kde.org directly (its listing needs JavaScript); that gap is open.

## 4. Client-side blur protocols

| Protocol | KWin support | What the client controls | Source |
|---|---|---|---|
| `ext-background-effect-v1` (wayland-protocols staging) | **Since KWin 6.7**, version 1. Advertises the `blur` capability while the Blur effect is loaded. | `set_blur_region(wl_region)` in surface coordinates. Nothing else. "The blur algorithm is subject to compositor policies." | Confirmed [10] [37] [38] |
| `org_kde_kwin_blur` | KWin up to **6.6**. Removed in 6.7: "The upstream ext-background effect protocol fills its role now". | A region only. | Confirmed [11] |
| `org_kde_kwin_contrast` | Removed in 6.7. | (was contrast, intensity, saturation, region) | Confirmed [12] |
| `_KDE_NET_WM_BLUR_BEHIND_REGION` (X11 property) | Still read for X11 windows (Xwayland included): a list of x, y, w, h cardinals; empty means the whole window. | A region only. | Confirmed [9] |

- **Does KWin blur behind any surface that asks, layer-shell included?** Yes. `BlurEffect::updateBlurRegion` reads `surface->blurRegion()` for every window with a surface; there is no test of window type except "not the desktop". **Confirmed** [9].
- **Whose strength?** The global `BlurStrength`. There is one `m_offset` and one `m_iterationCount` for the whole effect. **Confirmed** [9].
- **Capability can vanish.** If the user turns the Blur effect off, the `blur` capability is withdrawn and our overlay is just a tint. Focal must watch the `capabilities` event and say so in its status. **Confirmed** [10] [38].
- **Holes.** A `wl_region` is a set of rectangles. Rounded hole corners must be approximated with one-pixel strips. **Confirmed** (protocol) [37]; the visual result is **Inferred**.
- **Fades (B11).** The blur is multiplied by `w->opacity() * data.opacity()`, that is, the *window* opacity KWin tracks [9]. A script can animate `window.opacity`. Whether a client can drive it (for example with `wp_alpha_modifier_v1`, which KWin implements) I did not verify. **Open.** Without it the blur would snap on and off while only our tint fades.
- **Changing the global strength from outside.** `kwriteconfig6 --file kwinrc --group Effect-blur --key BlurStrength N`, then `org.kde.KWin /Effects reconfigureEffect("blur")` (or `/KWin reconfigure`). The effect re-reads its config in `reconfigure()`. **Confirmed** that both halves exist [9] [39]; the round trip is **Inferred**. `Saturation` can be written below the UI's minimum of 100 in the file; the code divides by 100 and builds a matrix, so `0` would give monochrome. **Inferred** from [9].
- **Is that acceptable?** Not by default. It changes the blur behind every panel, menu and translucent terminal on the user's desktop, and it edits a file the user owns. Maximum strength (15) is also already the default, so there is no "more" to ask for. It could be an explicit opt-in.

## 5. Putting a client surface between windows (B3)

| Mechanism | Result | Label | Source |
|---|---|---|---|
| Plain Wayland (`xdg_toplevel`) | No request to choose a stacking position. | Confirmed (protocol design) | — |
| `wlr-layer-shell` (KWin implements v5) | Four fixed layers map to KWin's Desktop, Below, Above and Overlay layers. Normal windows sit between `bottom` and `top`. No position among windows. | Confirmed | [40] |
| `org_kde_plasma_shell` surface roles | Roles: normal, desktop, panel, on-screen display, notification, tooltip, critical notification, applet popup. Each maps to a fixed layer. Also `set_position`, `set_skip_taskbar`, `set_skip_switcher`. Not on KWin's restricted list. No position among windows. | Confirmed | [41] [13] |
| `org_kde_plasma_window_management` | Read-only for our purpose: windows, geometry, PID, app ID, state, and the stacking order (`get_stacking_order`, version 17+; KWin implements 21). Requests cover state, close, move/resize, desktops. **No restack request.** Privileged (see section 0). | Confirmed | [42] [13] |
| KWin window rules (`kwinrulesrc`) | "Layer", "Keep below", "Accept focus" can be forced per window class. Layers only, no position among windows. | Corroborated (not re-read in source) | — |
| `kde-output-order`, `xdg-toplevel-drag` | Unrelated to stacking. | Confirmed (protocol names and purpose) | [13] |
| **KWin script: `raiseWindow`** | Raise our overlay, then raise the target. The overlay ends directly below the target within the Normal layer. | Confirmed (API), Inferred (result) | [5] [8] |
| **KWin script: `constrain(below, above)`** (6.5+) | A standing rule. In `constrainedStackingOrder`, after sorting by layer, each constraint whose `above` window is lower than its `below` window moves `above` to **directly above** `below`. | Confirmed | [5] [8] [43] |

So B3 is reachable on Plasma, through the script. The recipe to prototype (all **Inferred**; nothing found doing exactly this):

1. The overlay is an ordinary `xdg_toplevel` per display with an empty input region, so it lands in the Normal layer with the app windows. The script finds it by PID or app ID, sets `noBorder`, `skipTaskbar`, `skipSwitcher`, `skipPager`, and writes `frameGeometry` to the output's geometry.
2. On each `windowActivated(target)`: `unconstrain(overlay, oldTarget)`; `constrain(overlay, target)`; `raiseWindow(overlay)`. Raising puts the overlay on top; the constraint then lifts the target to directly above it. Net effect: everything else below, overlay, target.
3. `OverlayPlan.below = None` (behind everything): drop the constraint and set `keepBelow`, or use a `bottom` layer-shell surface.

Risks to check in the prototype:

- **Focus.** An `xdg_toplevel` accepts focus unless it carries a plasma-shell role of on-screen display or tooltip [41], and those roles change its layer. KWin may hand focus to the overlay when the active window closes. The script can react (`workspace.activeWindow = …`), or a window rule can force "accept focus: no". A layer-shell surface with keyboard interactivity "none" never takes focus, and constraints are applied across layers, so `constrain(layerShellOverlay, target)` is the alternative. That would lift the target above panels, which may or may not look right.
- **Windows above Normal.** Panels, keep-above windows, notifications and an active full-screen window live in higher layers. An overlay in the Normal layer leaves them sharp. That matches macOS (menu bar and Dock stay sharp) but must be checked against the core's full-screen test.
- **Raise side effects.** `raiseWindow` also updates the focus chain and may fight "click raises window" timing, producing one frame with the overlay on top. Wrap nothing; just measure.
- **Plasma 6.0–6.4** has `raiseWindow` but not `constrain`. Not relevant if 6.6 is the floor.

### The alternative: overlay on top, with holes

Use a layer-shell surface on the `top` or `overlay` layer (or the in-KWin QML window from section 3), cover everything, and cut holes for the windows kept sharp. KWin makes this more robust than elsewhere because the script gives exact frames (`frameGeometry`), per-step move/resize events (`interactiveMoveResizeStepped`), the true stacking order (to clip holes by windows above), and popups/menus as windows with their own geometry. What still fails: the hole trails a dragged window by a frame; the kept window's shadow is blurred away; menus and tooltips of the kept app need their own holes; rounded window corners must be guessed (KWin has a `borderRadiusChanged` signal on windows [6], but no scripting property for the radius that I could find).

## 6. The three architectures

### (i) Script as sensor and stacker + client overlay + compositor blur — recommended

- **Works:** A1–A6, A8 (via `desktopWindow`), A7 pointer, B1–B4, B7, B8, B10–B13, C-items. No prompt. No capture.
- **Fails:** B5 and B6 (global, see section 4). B9 radius falloff (alpha mask only, like Windows). Blur disappears if the user disables the Blur effect or on a software-rendered session.
- **Permission prompts:** none. Loading a script over D-Bus is open to any session-bus client. That is a KWin design fact, not a loophole we should expect to close soon: KDE's own FAQ recommends kdotool, which depends on it [4].
- **Maintenance:** low to medium. Script API names have been stable through Plasma 6 (kdotool supports all of Plasma 6 with one code path [17]); the internals did change types (`Output` → `LogicalOutput`, `QRectF` → `RectF`) without breaking script-visible names [5]. Two blur protocols to carry (6.6 vs 6.7+).
- **Distribution:** native packages, AppImage, **and Flatpak**. In a Flatpak: `--talk-name=org.kde.KWin` (precedent on Flathub [26]) and a script path KWin can read on the host, e.g. under `$XDG_RUNTIME_DIR/app/<id>/`. **Inferred**; verify the path is visible to KWin.

### (ii) A Focal KWin effect, driven over D-Bus

- **C++ variant works for everything in B**, including B5, B6 and B9 with a true radius falloff, and B3 for free (it paints between windows in `paintWindow`; no overlay window exists). Observation (A-items) can live in the effect too.
- **Fails:** distribution. Rebuild per KWin patch release [28]; no Flatpak; no immutable distros without a container build; each Plasma minor may need porting [20] [33]. A crash in our effect is a crash in the user's compositor.
- **Scripted variant** (no compiling): saturation and brightness per window work today; blur is limited to a one-pass shader on each window's own texture; no holes, tint only by brightness. It could be a "lite" mode: desaturate and dim inactive windows with no overlay at all.
- **Permission prompts:** none. Loading: `org.kde.KWin /Effects loadEffect(name)` [39].
- **Maintenance:** high for C++ (see the third-party table), low for scripted.

### (iii) Capture via the ScreenCast portal

- **Works:** any radius, saturation and gradient, since we own the pixels.
- **Fails:** C10 (a consent dialog on first use, and a recording indicator in the tray). The overlay must be kept out of its own capture; KWin 6.6+ has `excludeFromCapture`, script-writable [6]. Adds at least one frame of lag and a full-screen copy per frame. B3 still needs the script.
- Note for honesty: on **6.8**, a non-sandboxed client can bind `zkde_screencast_unstable_v1` directly with no prompt at all [13] [14]. That is technically prompt-free capture. I would not build on it: it is exactly the kind of access KDE has been tightening (data-control was added to the restricted list in September 2026 [15]), it does not exist for Flatpak, and it is still screen recording, which ADR-009 rules out in spirit.
- **Distribution:** fine anywhere, Flatpak included (the portal exists for this).

### Matrix

| Contract item | (i) script + overlay + protocol blur | (ii) C++ effect | (ii) scripted effect | (iii) portal capture |
|---|---|---|---|---|
| A2 windows, order, PID, frame | Yes (script) | Yes (in-process) | Yes | Needs the script anyway |
| A3 frontmost app | Yes (`activeWindow`, `desktopFileName`) | Yes | Yes | Needs the script |
| A6 visible frame | Yes (`frameGeometry`) | Yes | Yes | Needs the script |
| B3 below a named window | **Likely** (script `constrain`/`raiseWindow`); prototype | Yes, by construction | Yes, by construction (per-window attributes) | Needs the script |
| B4 live blur, no capture | Yes, if the Blur effect is on | Yes | Weak (one-pass shader) | No: it *is* capture |
| B5 radius / B6 saturation | **No** (global KWin settings) | Yes / Yes | Radius poor / Saturation yes | Yes / Yes |
| B9 gradient | Alpha only | Radius falloff possible | No | Radius falloff possible |
| B10 holes | Yes (we draw; blur region = rects) | Yes | No (per-window only) | Yes |
| A7 pointer, Shift | Pointer: script. Shift: `org_kde_kwin_keystate` v5 | In-process | Pointer: yes | As (i) |
| C1 hotkeys | KGlobalAccel D-Bus, or portal, or script | Same | Same | Same |
| C10 no prompt, no network | **Holds** | Holds | Holds | **Broken** (portal prompt) |

## 7. Other contract items on Plasma

| Item | Finding | Label | Source |
|---|---|---|---|
| **C1 hotkeys, native** | `org.kde.kglobalaccel` on the session bus: `/kglobalaccel` has `doRegister`, `setShortcutKeys`, `unregister`, `globalShortcutAvailable`; each component object emits `globalShortcutPressed(component, action, timestamp)`. No prompt. The shortcuts appear in System Settings › Shortcuts, where the user can rebind them. | Confirmed (interface), Inferred (flow from a non-Qt app; needs a prototype of the argument shapes) | [44] |
| **C1 hotkeys, portal** | `xdg-desktop-portal-kde` implements GlobalShortcuts. Since Plasma 6.4: a dialog lists **new** shortcuts and lets the user edit them; re-binding known ones shows nothing. | Confirmed | [45] |
| C1, portal caveat | From 6.7.4, shortcuts become active only after `BindShortcuts`; apps must bind on every start. | Corroborated (search summary of KDE bug 524138; not read first-hand) | [46] |
| C1, via script | `registerShortcut` in our KWin script works too, but conflicts are silent and the entries are filed under KWin. Prefer KGlobalAccel directly. | Confirmed | [7] |
| **C2 tray** | StatusNotifierItem is Plasma's native tray protocol. | Corroborated (general knowledge; not re-read) | — |
| **A7 pointer** | `workspace.cursorPos` and `cursorPosChanged` in the script. No D-Bus method on `org.kde.KWin /KWin` returns the pointer. The script should throttle to 60–120 Hz with `QTimer`. | Confirmed | [5] [7] [39] |
| **A7 Shift** | `org_kde_kwin_keystate` version 5 reports `shift` (and alt, control, meta) with state `pressed`. KWin implements it, and it is not on the restricted list, so a Flatpak can use it too. | Confirmed | [47] [13] |
| A7 button down | Not exposed to scripts. During a window drag the script sees `move`/`resize`; otherwise unknown. | Confirmed (absence) | [5] [6] |
| **A8 click on desktop** | The script sees `windowActivated` with a window whose `desktopWindow` is true; its `pid` is plasmashell's. | Confirmed (API), Inferred (that a desktop click activates it) | [6] |
| **A9 file drag** | Windows have a `dndIcon` type flag, but on Wayland the drag icon is not a managed window as far as I can tell. I found no script signal for "a drag is in progress". | **Not verified** | [6] |
| **A10 lock** | `org.freedesktop.ScreenSaver` (`ActiveChanged`, `GetActive`) is served by KScreenLocker. Sleep/wake: logind `PrepareForSleep`. | Confirmed (interface file); logind not re-read | [48] |
| A10 displays, scale | `workspace.screens`, `screensChanged`, `virtualScreenGeometryChanged` in the script; or `wl_output`/`xdg_output` in the client. | Confirmed | [5] |
| **A11 appearance** | The KDE portal's Settings serves `org.freedesktop.appearance` `color-scheme`, `accent-color` and `reduced-motion` (true when `kdeglobals [KDE] AnimationDurationFactor` is 0). It also mirrors `kdeglobals` under `org.kde.kdeglobals.*`. | Confirmed | [49] |
| A11 contrast | The 6.8.4 portal source has **no** `contrast` key. High contrast on Plasma is a colour scheme, not a flag. | Confirmed (absence) | [49] |
| A11 "reduce transparency" | No Plasma setting by that name. The nearest signal is whether the Blur effect is loaded (`/Effects isEffectLoaded("blur")`, or the protocol capability). | Confirmed (API), Inferred (mapping) | [39] [10] |
| **Virtual desktops, Activities** | `window.desktops`, `onAllDesktops`, `activities`; `workspace.currentDesktop`, `currentActivity`, with signals. Per-output virtual desktops arrived in 6.8 (`currentDesktopForScreen`). The script must filter windows by both. | Confirmed | [5] |
| **Fractional scaling** | Script geometry is logical and may be fractional. The overlay should use `wp_fractional_scale_v1` and `wp_viewporter` (both in KWin) so holes land on device pixels. | Confirmed (protocols present), Inferred (alignment) | [13] |
| **Multi-monitor** | One overlay per output. Layer-shell binds a surface to an output directly. An `xdg_toplevel` must be placed by the script (`frameGeometry`) or with plasma-shell `set_position`. | Confirmed (APIs) | [6] [41] |
| **Sensor without a script (6.8 native only)** | `org_kde_plasma_window_management` gives geometry, client geometry, PID, app ID, active/minimized/fullscreen state and stacking order as Wayland events. Usable by a non-sandboxed Focal on 6.8 with no setup; on 6.6–6.7 it needs `X-KDE-Wayland-Interfaces` in an installed `.desktop` file. It cannot restack, so the script is still required. | Confirmed | [42] [13] [14] |

## 8. Plasma on X11 (while it lasts)

- It exists only up to Plasma 6.7 (`kwin_x11`), with the final release on 19 January 2027 [3]. Plasma 6.6 LTS also carries it until 2029.
- The KWin script route works the same there; kdotool says it "should work with both Wayland and X11 sessions" [17]. `workspace.getClient(xid)` maps an X11 window ID to a script window [5].
- Blur: set `_KDE_NET_WM_BLUR_BEHIND_REGION` on our X11 window; same global strength [9].
- Stacking: on X11 a client can restack its own window relative to a sibling with a normal `ConfigureWindow` request, which KWin as window manager may or may not honour for a managed window. I did not verify KWin's policy. The generic X11 research file should cover it; the script recipe from section 5 is the fallback. **Not verified.**
- Pointer, Shift, hotkeys: plain X11 calls work (`XQueryPointer`, `XGrabKey`), so nothing KDE-specific is needed.
- Under Plasma 6.8 Wayland, an Xwayland Focal would see only other Xwayland windows. Not an option.

## Open questions to settle with a prototype

1. **Stacking recipe.** Does `constrain(overlay, target)` + `raiseWindow(overlay)` leave the overlay directly below the target, with no visible frame where it is on top? Test on 6.6 and 6.8, with dialogs, menus, keep-above windows and a full-screen window.
2. **Overlay focus.** Does KWin ever activate the overlay `xdg_toplevel` (after the active window closes, on Alt+Tab, on "show desktop")? Compare with a layer-shell overlay plus cross-layer `constrain`.
3. **Blur fade.** Does the blur follow anything the client controls (surface alpha, `wp_alpha_modifier_v1`), or only script-set `window.opacity`? If only the latter, animate from the script at frame rate and measure.
4. **Blur strength in points.** What Gaussian radius does `BlurStrength` 15 correspond to at scale 1 and 2? Is it close to Focal's default?
5. **Two overlays stacked.** Focal uses two slots per display for crossfades. Does blur-behind on a window above another blurred window cost double, or look wrong?
6. **Latency.** Drag a kept-sharp window at 120 Hz and film the hole. Compare `callDBus` streaming with the in-KWin QML window from section 3.
7. **Rounded holes.** Does a `wl_region` built from one-pixel strips look acceptable, and does it cost repaint time?
8. **KGlobalAccel from Rust.** The exact `doRegister` / `setShortcutKeys` argument lists and the conflict answer, without Qt.
9. **File drag (A9).** Is there any observable sign of a drag on KWin Wayland: a script-visible window, a signal, a data-device event?
10. **Flatpak path.** Can KWin on the host read a script written by a Flatpak app to `$XDG_RUNTIME_DIR/app/<id>/`?
11. **PID and app ID quality** for Flatpak, Snap, Xwayland and Electron windows.
12. **KWin restart.** After `kwin_wayland --replace` or a crash, does our overlay survive, and how fast can the script be reloaded?
13. **Scripted "lite" mode.** Is `Effect.Saturation` + `Effect.Brightness` on all inactive windows, with no overlay, a worthwhile fallback when the Blur effect is off?

## Sources

1. https://invent.kde.org/plasma/kwin (tags, read with `git ls-remote` on 2026-12-08) — newest tag is `v6.8.4`; branches up to `Plasma/6.8`.
2. https://kde.org/announcements/plasma/6/6.8.0/ — Plasma 6.8 released Wednesday 14 October 2026; "support for starting X11 sessions in Plasma is being retired".
3. https://community.kde.org/Schedules/Plasma_6 — 6.8.4 on 2026-12-01; 6.7.7 on 2027-01-19 ends X11 window manager support; 6.9.0 on 2027-02-23; 6.6 LTS dates.
4. https://blogs.kde.org/2025/11/26/going-all-in-on-a-wayland-future/ — 6.8 Wayland-exclusive; X11 session supported "into early 2027"; kdotool and KWin scripts named for automation.
5. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/scripting/workspace_wrapper.h — every `workspace` property, signal and method quoted in section 1; `constrain` "since 6.5".
6. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/window.h — every window property and signal; `frameGeometry` "excluding … server-side and client-side drop shadows".
7. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/scripting/scripting.cpp (and `scripting.h`) — `callDBus`, `registerShortcut`, `QTimer`, the `org.kde.kwin.Scripting` D-Bus methods.
8. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/layers.cpp (with `src/workspace.cpp`, `src/window.cpp`, `src/effect/globals.h`) — `constrainedStackingOrder`, `stackBelow`, `raiseWindow`, layer enum, layer of internal windows.
9. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/plugins/blur/blur.cpp — where blur regions come from, one global strength, opacity modulation, X11 property, `reconfigure`.
10. https://invent.kde.org/plasma/kwin/-/commit/cd944f18 — "wayland: support ext-background-effect-v1", 28 January 2026; absent at tag `v6.6.0`, present at `v6.7.0`.
11. https://invent.kde.org/plasma/kwin/-/commit/7f9e0aa1 — "wayland: remove support for the kde blur protocol", 13 February 2026.
12. https://invent.kde.org/plasma/kwin/-/commit/21f9e7d8 — "plugins/blur: Drop contrast protocol support"; also commits 6df5523a and ddc7f8f1 (contrast merged into blur, June 2025).
13. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/wayland_server.cpp (with `src/wayland/CMakeLists.txt`) — restricted interface list; sandboxed clients refused; the list of protocols KWin builds.
14. https://invent.kde.org/plasma/kwin/-/commit/97b5274a — "Determine whether a client is sandboxed depending on cgroup" (Flatpak or Snap unit name), 18 June 2026; code in `src/wayland/clientconnection.cpp`.
15. https://invent.kde.org/plasma/kwin/-/commit/ac646923 — restricted interfaces are now "allowed for all unsandboxed clients and blocked for all sandboxed clients"; data-control added to the list. The 6.7 rule was read at https://invent.kde.org/plasma/kwin/-/blob/v6.7.0/src/wayland_server.cpp.
16. https://invent.kde.org/plasma/kwin/-/commit/f197af4c — "Remove kwin-wayland datadir. kwin-x11 has been dropped in 6.8."
17. https://github.com/jinliu/kdotool (README) — generates, loads, runs and deletes a KWin script per call; Plasma 6 only; X11 and Wayland; what the JS API lacks.
18. https://github.com/jinliu/kdotool/blob/master/src/main.rs (and `templates.rs`) — the exact `loadScript` → `Script<id>.run` → `callDBus` back → `unloadScript` sequence.
19. https://develop.kde.org/docs/plasma/kwin/ — `kpackagetool6 --type=KWin/Script -i`, `kwriteconfig6 … <id>Enabled true`, `qdbus org.kde.KWin /KWin reconfigure`.
20. https://github.com/xarblu/kwin-effects-better-blur-dx (README) — supported Plasma versions, packaging, rebuild warning, X11 note, the unported feature.
21. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/scripting/scriptedeffect.h (with `src/effect/animationeffect.h`) — scripted effect API, attribute list, `addFragmentShader`, `setUniform`.
22. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/effect/effect.h — effect API version 0.237; plugin IID includes `KWIN_PLUGIN_VERSION_STRING`.
23. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/scripting/scriptedquicksceneeffect.h — the QML `SceneEffect` type.
24. https://github.com/riqgonzalo/kwin-ventanas-inactivas (README) — a scripted effect for inactive windows (opacity and dimming); install paths for 6.4+.
25. https://github.com/isac322/kwin-mcp — description only: desktop automation on Plasma 6 Wayland through KWin.
26. GitHub code search `talk-name=org.kde.KWin` in organisation `flathub` (run 2026-12-08) — manifests of Kando, Nyrna, NormCap, Spectacle, GIMP, GPU Screen Recorder, Yakuake, Firefly Luciferin.
27. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/plugins/windowsystem/windoweffects.cpp (with `src/internalwindow.cpp`) — `kwin_blur` property on internal windows; input-transparent internal windows.
28. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/effect/effectloader.cpp (with `src/config-kwin.h.cmake`) — "was built for a different version of KWin and needs to be rebuilt"; version string is major.minor.patch.
29. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/plugins/blur/blur.kcfg (with `blur_config.ui`) — `BlurStrength` 15, `NoiseStrength` 5, `Saturation` 150; slider ranges.
30. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/plugins/diminactive/diminactive.cpp (with `.kcfg`) — brightness and saturation multiply; options.
31. https://invent.kde.org/plasma/kwin/-/tree/v6.8.4/src/plugins/dialogparent/package — scripted, uses `Effect.Saturation` and `Effect.Brightness`; `translucency` beside it.
32. https://github.com/taj-ny/kwin-effects-forceblur — archived; README packaging and rebuild warning.
33. https://github.com/4v3ngR/kwin-effects-glass — releases per Plasma version; README packaging.
34. https://github.com/matinlotfali/KDE-Rounded-Corners (README) — per-distro packages; "After each KWin package update, the effect becomes incompatible"; autostart rebuild script.
35. https://github.com/a-parhom/LightlyShaders — last push date only.
36. https://github.com/can1357/kde-blur — seen as a search result only; not read.
37. https://wayland.app/protocols/ext-background-effect-v1 — protocol text; lists KWin 6.7 as first supporting version.
38. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/wayland/backgroundeffect_v1.cpp — KWin's implementation; capability tied to the blur effect.
39. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/org.kde.kwin.Effects.xml (and `org.kde.KWin.xml`) — `loadEffect`, `unloadEffect`, `reconfigureEffect`, `isEffectLoaded`; `/KWin` methods.
40. https://invent.kde.org/plasma/kwin/-/blob/v6.8.4/src/layershellv1window.cpp — layer-shell layer mapping; focus rule.
41. https://invent.kde.org/libraries/plasma-wayland-protocols/-/blob/master/src/protocols/plasma-shell.xml (with KWin `src/xdgshellwindow.cpp`) — roles and requests; which roles refuse focus.
42. https://invent.kde.org/libraries/plasma-wayland-protocols/-/blob/master/src/protocols/plasma-window-management.xml — events and requests; no restack; KWin implements version 21 (`src/wayland/plasmawindowmanagement.cpp`).
43. https://invent.kde.org/plasma/kwin/-/commit/b8e9968f — "scripting: Allow un/constraining windows. Makes it possible for scripts to put certain windows above/below others." 20 June 2025.
44. https://invent.kde.org/frameworks/kglobalaccel/-/blob/master/src/org.kde.KGlobalAccel.xml (and `org.kde.kglobalaccel.Component.xml`) — D-Bus methods and signals.
45. https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/merge_requests/368 — "Improve the global shortcuts workflow", merged 11 April 2025, milestone 6.4.
46. https://bugs.kde.org/show_bug.cgi?id=524138 — cited from a search summary; not opened.
47. https://invent.kde.org/libraries/plasma-wayland-protocols/-/blob/master/src/protocols/keystate.xml (with KWin `src/wayland/keystate.cpp`) — shift and `pressed` since version 5.
48. https://invent.kde.org/plasma/kscreenlocker/-/blob/master/dbus/org.freedesktop.ScreenSaver.xml — `ActiveChanged`, `GetActive`.
49. https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/v6.8.4/src/settings.cpp — `color-scheme`, `accent-color`, `reduced-motion`; no `contrast`.
50. https://docs.flathub.org/docs/for-app-authors/linter — linter rules read for KWin; only a *system-bus* `org.kde.KWin` rule is listed.
