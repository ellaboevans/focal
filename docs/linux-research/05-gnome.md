# 05: GNOME (Mutter and GNOME Shell)

*Researched 2026-12-08. Source code read at the `51.2` tags of Mutter and GNOME Shell unless another tag is named. Numbers in brackets point to "Sources" at the end.*

Each claim carries a label:

- **Confirmed**: read in a primary source (code, release notes, an issue, an API response).
- **Corroborated**: secondary sources agree; no primary source read.
- **Inferred**: engineering inference. The experiment that would settle it is named.

## Verdict

- GNOME is on **51** (51.2, 2026-12-01). The X11 session was disabled by default in 49 and the X11 backend was removed in **50**. GNOME is Wayland-only from 50 on. [1][3][4]
- An ordinary Wayland client on Mutter cannot do A2, A3, A5, A7, B3 or C1 (without a prompt). Mutter has no layer-shell, no foreign-toplevel protocol, no image-copy-capture. This has not changed. [5]
- One thing did change: **Mutter 51 implements `ext-background-effect-v1`** (blur behind a client's own surface). It does not rescue the no-extension route, because the client still cannot place that surface or see other windows. [4][5][6]
- A GNOME Shell extension can do every hard item. It runs inside the compositor, sees every window, can put its own actor between two window actors, and can blur what is under that actor.
- **Pick architecture (b): a "Focal bridge" extension driven by the Rust process over D-Bus.** The Rust core keeps the state machine, settings, CLI, URL scheme and settings UI. The extension observes, grabs hotkeys, shows the indicator and draws.
- The bridge cannot be fully thin. Anything that must be frame-exact (following a window while it is dragged, fades, the cursor reveal) has to run inside the extension. The plan sent over D-Bus should name windows by ID, not by rectangle.
- Cost: an extension must be re-tested every six months. GNOME 51 alone removed `Shell.GLSLEffect` and `ui/pointerWatcher.js`. Four GNOME versions are in supported distributions today (46, 48, 50, 51). [26][34]
- Do not wait for upstream. Mutter's maintainers rejected layer-shell in 2019 and there is no open work on a window-list protocol. [9][10]

## 0. Versions and distributions

| Fact | Value | Label | Source |
|---|---|---|---|
| Current GNOME | 51.2 (Mutter tag 2026-12-01, Shell tag 2026-11-27). 51.0 tagged 2026-09-14. | Confirmed | [1][2] |
| Previous stable | 50.7 (2026-12-01). 50.0 tagged 2026-03-15. 49.0 tagged 2025-09-15. | Confirmed | [1][2] |
| X11 session disabled by default | GNOME 49 ("Disabled X11 Session", still a build option) | Confirmed | [3] |
| X11 backend removed | Mutter 50.alpha: "Drop the X11 backend [!4505]". gjs.guide: "GNOME Shell 50 removed X11 support". | Confirmed | [4][26] |
| Ubuntu 22.04 LTS (jammy) | gnome-shell 42.9 | Confirmed | [34] |
| Ubuntu 24.04 LTS (noble) | gnome-shell 46.0 | Confirmed | [34] |
| Ubuntu 26.04 LTS (resolute) | gnome-shell 50.1 | Confirmed | [34] |
| Ubuntu 26.10 (stonking) | gnome-shell 51.0 | Confirmed | [34] |
| Fedora 44 / 45 (both "current") | gnome-shell 50.6 / 51.0. Fedora 43 (49.10) went end-of-life 2026-12-02. | Confirmed | [34] |
| Debian 13 (trixie) / 12 (bookworm) | gnome-shell 48.7 / 43.9. Testing (forky) has 51.0. | Confirmed | [34] |
| RHEL 10 | Believed to be GNOME 47. **Not verified here.** | Unverified | none |

So a release made today meets GNOME **46, 48, 50 and 51** on supported distributions, plus 42 and 43 on the oldest LTS releases.

## 1. What Mutter gives an ordinary Wayland client

The full list of Wayland protocols Mutter 51.2 builds is in `src/meson.build`. `main` is identical. [5]

| Protocol | In Mutter 51.2? | Label | Notes |
|---|---|---|---|
| `wlr-layer-shell` | No | Confirmed [5] | Rejected. See below. |
| `wlr-foreign-toplevel-management` | No | Confirmed [5] | No issue found in the tracker by title search. |
| `ext-foreign-toplevel-list` | No | Confirmed [5] | Same. |
| `ext-image-copy-capture` | No | Confirmed [5] | Capture goes through the ScreenCast portal and PipeWire, with a prompt. |
| `ext-background-effect-v1` | **Yes, since 51.beta** | Confirmed [4][5][6] | Blur only. See below. |
| `xdg-toplevel-tag` | Yes (since 49) | Confirmed [5] | Lets an extension recognise a client's window by tag (`Meta.Window.get_tag()`). |

**Layer-shell: a stated refusal.** Mutter issue #973 (2019, closed). Jonas Ådahl, Mutter maintainer: "For mutter, we don't want to support arbitrary third party panels etc, as that is not how GNOME is designed to work, so it's not the right place for this either." Issue #1922 (2021) was closed by its reporter with "layer-shell was already proposed in the past and got rejected". **Confirmed** [9][10].

**`ext-background-effect-v1` in Mutter 51.** **Confirmed** by reading `src/wayland/meta-wayland-background-effect.c` and MR !5071 (merged 2026-07-03) [6]:

- The client sets a blur region on its own surface. Mutter advertises the `blur` capability only.
- The client does not choose the radius. Mutter holds one global set of parameters: radius 24, saturation 1.25, noise 0.015 by default. [7]
- These can be changed from inside the compositor with `Meta.Compositor.set_background_blur_params(radius, saturation, noise)`, a public `META_EXPORT` function added in 51.rc (MR !5160). GNOME Shell 51.2 does not call it. [7][8]
- It is new and has bugs. Issue #5273 (opened 2026-12-08, Mutter 51.1): a blurred window keeps gnome-shell at about 150% CPU because a shader is recompiled every frame. Issue #4922 "blur is flickering" is closed. [12]

**What an external client alone still cannot do on GNOME:**

| Contract item | Possible without an extension? | Label |
|---|---|---|
| A2/A3/A5 window list, focus, changes | No. `org.gnome.Shell.Introspect.GetWindows` exists but only the portal backends may call it, and it returns no position and no stacking order. | Confirmed [22] |
| B3 place a surface below a named window | No. xdg-shell has no stacking or positioning request, and there is no layer-shell. | Confirmed [5] |
| B2 click-through | Partly. A client can set an empty input region, so clicks pass. It cannot stop Mutter treating the surface as a normal window (focus, Alt-Tab, overview). | Inferred. Test: map an `xdg_toplevel` with an empty input region and watch focus. |
| B4 live blur | On 51 only, with Mutter's fixed radius. Useless without B3. | Confirmed [6][7] |
| A7 pointer position | No. | Confirmed (no protocol for it in [5]) |
| C1 hotkeys | Only through the GlobalShortcuts portal, with a dialog. See §2.6. | Confirmed [28] |

The brief's statement "an external client alone cannot do A2, B3, B4" is **correct for A2 and B3**. For B4 it needs one correction: from GNOME 51 a client can get a blur, but not one it controls and not one it can place.

## 2. The extension route

An extension is JavaScript (GJS, ES modules since GNOME 45) loaded into the gnome-shell process. It can call the whole Mutter, Clutter and Shell API. [25][27]

### 2.1 Windows, stacking, focus, geometry (A2–A6)

All **Confirmed** as present in the 51.2 headers (`src/meta/window.h`, `src/meta/display.h`, `shell-global.c`) [17][21]:

| Need | API |
|---|---|
| Window actors, bottom to top | `global.get_window_actors()`; each has `.meta_window` |
| Stacking order | `global.display.sort_windows_by_stacking(list)` |
| Focus | `global.display.focus_window`, signal `notify::focus-window` |
| Visible frame (A6) | `Meta.Window.get_frame_rect()`. Its doc comment: "doesn't include any extra reactive area ... or any area that the client adds to draw a client-side shadow". `get_buffer_rect()` includes the shadow. |
| IDs | `get_id()` (64-bit), `get_stable_sequence()`, `get_pid()` |
| App identity (A3/A4) | `get_wm_class()`, `get_gtk_application_id()`, `get_sandboxed_app_id()`, `Shell.WindowTracker.get_default().get_window_app(w).get_id()` (desktop file ID) |
| Monitor, fullscreen | `get_monitor()`, `is_fullscreen()`, `global.display.get_monitor_in_fullscreen(i)`, signal `in-fullscreen-changed` |
| Type filter | `get_window_type()`, `is_skip_taskbar()`, `is_override_redirect()` |
| Change signals (A5) | Display: `restacked`, `window-created`, `grab-op-begin`, `grab-op-end`, `window-entered-monitor`, `workareas-changed`. Window: `position-changed`, `size-changed`, `unmanaged`, `workspace-changed`. Workspace manager: `active-workspace-changed`. |

A6 is solved exactly: Mutter knows the frame without the client-side shadow, for Wayland and Xwayland windows alike.

### 2.2 Placing something directly below a window (B3)

- Window actors are children of `global.window_group`. An extension may add its own `Clutter.Actor` there and call `global.window_group.set_child_below_sibling(overlay, focusedActor)`. **Confirmed**: Mutter's `sync_actor_stacking()` carries the comment "We allow for actors in the window group other than the actors we know about, but it's up to a plugin to try and keep them stacked correctly". [13]
- **Mutter does not keep foreign children in place.** When the window order really changes, it lowers every window actor to the bottom in turn, then the backgrounds. A foreign actor therefore ends up **above all windows**. **Confirmed** from the same function. [13]
- The fix is to re-insert on `restacked`. `meta_display_restacked()` is called straight after `meta_compositor_sync_stack()`, in the same callback, so the handler runs before the next paint. **Confirmed** [14]. Whether a one-frame flash can still occur is **Inferred**; a prototype will show it.
- Prior art: **Rounded Window Corners Reborn** inserts a shadow actor below each window actor with `global.windowGroup.insert_child_below(shadow, actor)` and re-syncs in a `restacked` handler. **Confirmed** [31]. **Blur my Shell** takes the other route and puts its blur actor *inside* the window actor at child index 0. **Confirmed** [29].
- "Behind every window" (`below: None`) is the bottom of `window_group`, just above the background actors.
- The top panel and the overview live outside `window_group`, so they stay sharp. `window_group` is hidden while the overview is open (comment in `xdndHandler.js`), so the overlay disappears with the windows. **Confirmed** [24]. That is the right behaviour; the overview shows clones.

### 2.3 Blur, saturation, tint, texture, mask (B4–B10)

**`Shell.BlurEffect`** [20]:

- Two modes. `ACTOR` blurs the actor. `BACKGROUND` "blurs the pixels beneath the actor, but not the actor itself". **Confirmed** from the doc comment.
- In background mode it blits from the framebuffer being painted. Whatever was already drawn there is blurred: wallpaper and every window below the actor. **Confirmed** (`paint_background()`).
- Cost, from the source comment: background mode "can be computationally expensive, since the contents beneath the actor cannot be cached". It downscales for large radii (`MAX_RADIUS 12`). **Confirmed**.
- Properties: `radius` (int), `brightness` (0–1), `mode`. Up to GNOME 45 the property was **`sigma`**; from 46 it is `radius`, with `radius = sigma × 2`. **Confirmed** by reading the file at tags 3.36 to 50 and the gjs.guide 46 porting page [20][26].
- It has no saturation control and one radius for the whole actor.

**What that means for each item:**

| Item | Route in an extension | Label |
|---|---|---|
| B4 live blur | `Shell.BlurEffect` in background mode on one full-monitor actor. No capture permission. | Confirmed [20] |
| B5 radius 0.5–80 | Set `radius` (integer). Sub-pixel values need our own shader. | Confirmed / Inferred |
| B6 saturation | Not in `Shell.BlurEffect`. `Clutter.DesaturateEffect` exists but is an offscreen effect on the actor's *own* content. Chaining it outside the blur would redirect the paint to an offscreen buffer, and the blur would then sample that empty buffer, not the screen. A custom shader that captures, blurs and desaturates is needed. | Inferred. Test: stack both effects, both orders. |
| B7 tint | A translucent `background-color` on the actor, drawn over the blur. | Inferred |
| B8 texture tile | An actor with `St.ImageContent` and `content_repeat = Clutter.ContentRepeat.BOTH`, with an opacity. `Clutter.Image` was removed in GNOME 48. | Confirmed that both APIs exist [26] |
| B9 gradient | Alpha gradient: a shader mask. Variable **radius**: not available from `Shell.BlurEffect`; needs a custom multi-pass blur. Same position as Windows (alpha only) unless we write our own. | Inferred |
| B10 holes | The focused window covers its own hole for free, because the overlay is below it. Holes are only needed for windows *below* the overlay that must stay sharp. Use a shader mask with rounded-rectangle uniforms, or tile several actors. `set_clip` takes one rectangle only. | Inferred |
| B11 fades | Clutter property transitions (`actor.ease`) run in the compositor's frame clock. | Confirmed (standard Shell API) |
| B12 cursor reveal | A growing circle in the same mask shader, driven by a Clutter timeline. | Inferred |
| B13 hidden from a11y, Alt-Tab | The overlay is an actor, not a window. It is in no window list. | Confirmed by construction |

**Custom shaders.** `Shell.GLSLEffect` was **removed in GNOME 51**. The replacement is `Clutter.ShaderEffect` with `vfunc_get_static_snippet()` returning a `Cogl.Snippet`. **Confirmed** [26]. Blur my Shell v78 builds every effect on `Clutter.ShaderEffect` across 46–51. **Confirmed** [29].

**A third blur route on 51+:** the bridge could let Mutter's own blur do the work. The Rust process would own a plain Wayland surface with a blur region; the extension would find it (by tag or PID), restack it and set the global parameters. Saturation 0 is allowed by the API. But the parameters are global, so every other blurred app (terminals, for example) would change too. **Not recommended.** [7][8]

**Known hazards** (all to be measured):

- *Culling.* `MetaWindowGroup` skips painting the parts of lower windows hidden by opaque windows above. A foreign actor is not cullable and does not occlude. But the area *under the focused window* is not painted, so a blur kernel near the focused window's edge may sample stale pixels. **Inferred** from `meta-cullable.c` [15]. Mutter's own blur had to add redraw-clip expansion for a related reason [6].
- *Partial redraws.* Mutter repaints only the damaged region. A blur spreads damage by its radius. Blur my Shell carries a whole module for this (`render/backdrop/damage.js`, `capture.js`). **Confirmed** that the module exists and what its comments say [29].
- *Full-screen cost.* Focal blurs nearly the whole screen, continuously, under a moving video. Blur my Shell's application blur covers one window. Expect a higher GPU cost than anything on extensions.gnome.org today. **Inferred**.

### 2.4 Blur my Shell

| Fact | Value | Label |
|---|---|---|
| Version | 78 on extensions.gnome.org (2026-11-11); repository commit of 2026-12-09 | Confirmed [29][30] |
| Downloads | about 6.18 million | Confirmed [30] |
| Shell versions | 46 to 51 in one package. Older GNOME needs old tags: v58 for 45, v47 for 43–44, v29 for 40–42. | Confirmed [29] |
| Licence | GPL-3.0-or-later | Confirmed [29] |
| Static blur | Blurs a copy of the wallpaper once. Cheap. Shows only the wallpaper. | Confirmed (README) |
| Dynamic blur | Blurs what is really behind, windows included. | Confirmed (README) |
| Application blur | A blur actor inserted at index 0 inside each window actor, sized from `get_frame_rect()` against `get_buffer_rect()`. The app must be translucent. | Confirmed (`components/applications/`) |
| Implementation today | Its own capture (framebuffer blit), dual-Kawase blur and "pipelines" of `Clutter.ShaderEffect`s. It no longer uses `Shell.BlurEffect`. | Confirmed (source) |
| Session modes | `user` and `unlock-dialog` | Confirmed (metadata) |
| Performance note in its UI | "Shows the blur on every workspace, at some performance cost" | Confirmed |

Releases per GNOME version, from the extensions.gnome.org version list [30]:

| Newest Shell supported | Versions published | Dates |
|---|---|---|
| 45 | 11 | 2023-09-19 to 2024-03-24 |
| 46 | 6 | 2024-03-25 to 2024-08-15 |
| 47 | 3 | 2024-08-19 to 2024-09-14 |
| 48 | 2 | 2025-03-10 to 2025-08-16 |
| 49 | 1 | 2025-11-03 (seven weeks after 49.0) |
| 50 | 2 | 2026-04-02, 2026-04-09 |
| 51 | 6 | 2026-09-28 to 2026-11-11 |

**Licence.** Focal is MIT. Copying Blur my Shell code makes the file that contains it GPL-3.0-or-later. The extension is a separate program from the Rust app and talks to it over D-Bus, so a GPL extension would not change the app's licence. This is the usual reading, not legal advice. **Inferred.** Simpler: read it for technique, write our own. Note that extensions.gnome.org requires GPL-compatible terms anyway (§4); MIT qualifies.

### 2.5 Existing extensions closest to Focal

From the extensions.gnome.org search API on 2026-12-08 [30]. "Last" is the newest version's upload date.

| Extension | Downloads | Last | Shell | What it does |
|---|---|---|---|---|
| Dim Background Windows | 25,671 | 2026-10-24 | 45–51 | A GLSL shader on each unfocused window actor changes brightness and saturation. Reacts to focus, window creation, overview. [33] |
| Focus | 15,947 | 2026-07-10 | 50 | "Transparent inactive windows" |
| Transparent Windows | 15,663 | 2026-06-29 | 45–50 | Separate opacity for active and inactive windows |
| Transparent Inactive Windows | 6,513 | 2025-06-22 | 45–48 | Makes non-active windows semi-transparent |
| Grayscale Windows | 5,903 | 2026-11-12 | 46–51 | Grayscale per window or for everything, by shortcut |
| Window Desaturation | 4,286 | 2026-03-22 | 48–50 | "Highlight the focused window by desaturating all other windows" |
| Focus on Active Window | 3,661 | 2026-05-12 | 45–50 | Border on the active window, dims inactive ones |
| Shade Inactive Windows Reborn | 539 | 2026-09-28 | 45–51 | Shades inactive windows; app exclusion list |
| Highlight Focus | 12,381 | 2025-11-17 | up to 49 | Temporary border on the focused window |
| Blur my Shell | 6,181,142 | 2026-11-11 | 46–51 | Blurs *behind* translucent windows and shell parts. Not "blur the others". |

**No extension found blurs everything except the focused window.** Searches: blur, dim, focus, inactive, unfocused, opacity, spotlight, distraction, highlight, desaturate, grayscale, "blur inactive", "blur windows", "blur unfocused", zen, hazeover, isolate, "focus mode", backdrop. **Confirmed** for extensions.gnome.org as of today; GitHub was not searched exhaustively.

All of these act per window (an effect on each unfocused window actor). None draws one overlay below the focused window. Per-window effects cannot blur the wallpaper or the gaps, and they blur each window in isolation, which looks different from Focal. A per-window blur (`Shell.BlurEffect` in actor mode on each background window) is, however, a cheap fallback worth keeping in mind.

### 2.6 Pointer, hotkeys, tray, drags, desktop

**Pointer (A7).**

- `global.get_pointer()` returns `[x, y, mods]`. It reads `Meta.CursorTracker` and masks with `CLUTTER_MODIFIER_MASK`, so `mods` carries Shift and the button bits. **Confirmed** [21].
- Better than polling: `global.backend.get_cursor_tracker()` emits `position-invalidated` when the pointer moves. GNOME Shell's magnifier uses it. **Confirmed** [24][26].
- `ui/pointerWatcher.js` (an idle-aware polling helper) existed up to 50 and was **removed in 51**. **Confirmed** [26]. Do not depend on it.
- `captured-event` on `global.stage` does **not** see events over client windows on Wayland. `meta_display_handle_event()` returns `CLUTTER_EVENT_STOP` once `meta_wayland_compositor_handle_event()` has sent the event to a client. **Confirmed** in `core/events.c` for the return path [16]; that the stage signal is therefore silent is **Inferred**.
- Polling `get_pointer()` at 60–120 Hz inside the shell is a cheap in-process call. **Inferred** acceptable; prefer the signal.

**Hotkeys (C1).** Three ways:

| Way | Works on | Notes | Label |
|---|---|---|---|
| `global.display.grab_accelerator(accel, flags)` plus the `accelerator-activated` signal, from the extension | every GNOME version | No GSettings schema needed. Returns `Meta.KeyBindingAction.NONE` if the string does not parse or the combination is already bound: a clean conflict signal. Must call `Main.wm.allowKeybinding(Meta.external_binding_name_for_action(id), modes)`. | Confirmed [19][24] |
| `Main.wm.addKeybinding(name, settings, flags, modes, handler)` | every GNOME version | Needs a schema under `org.gnome.shell.extensions.*` with one `as` key per shortcut. | Confirmed [24][25] |
| GlobalShortcuts portal, from the Rust process | GNOME 48+ (backend added in xdg-desktop-portal-gnome 48.rc) | Shows a dialog on first bind. Open bugs: `ListShortcuts` returns an empty list (#185), changed shortcuts lost at next start (#191), stuck or wrong activations in Mutter (#4846, #4925). Not on Ubuntu 24.04. | Confirmed [28] |

Use `grab_accelerator`: the Rust core sends the four accelerators over D-Bus and gets success or conflict back. A fallback with no extension is a user-made custom shortcut that runs `focal toggle`; `cli.rs` already supports it.

**Tray (C2).**

- GNOME Shell has no StatusNotifierItem host. Ubuntu ships its AppIndicator extension enabled by default; Fedora does not. **Confirmed** for Ubuntu [36]. For Fedora this is recalled, **not verified here**.
- The bridge extension can add its own UI. `QuickSettings.QuickToggle`, `QuickMenuToggle` and `SystemIndicator` are exported by `js/ui/quickSettings.js` in 46.0 and 51.2. **Confirmed** [24][27].
- Fit: a **`QuickMenuToggle`** (on/off, with a small menu for peek, settings, quit) plus a `SystemIndicator` icon in the top bar for the three states is the GNOME-native shape. A `PanelMenu.Button` is closer to the Mac and Windows status item and gives a tooltip-free one-click toggle. Offer the Quick Settings toggle by default and the panel button as an option. **Inferred** design judgement.

**Drag in progress (A9).**

- Window moves and resizes: `grab-op-begin` / `grab-op-end` on the display. **Confirmed** [17].
- Drag-and-drop between Wayland clients: no public "drag started" signal. `Meta.Dnd` (`global.backend.get_dnd()`) emits `dnd-enter`, `dnd-position-change`, `dnd-leave`, but on Wayland only while the shell holds a modal grab (the overview). **Confirmed** in `meta-dnd.c` [18].
- A workable probe: Mutter adds a `MetaDnDActor` to `global.compositor.get_feedback_group()` for the drag icon. Watch that group for children. **Inferred**: the actor is only created when the drag has an icon surface. Test with a file drag from Nautilus and from Firefox.
- The extension cannot read the MIME types, so "a drag of files" becomes "any drag". Windows has the same limit.

**Desktop click (A8).**

- Stock GNOME has no desktop icons and no desktop window. A click on the wallpaper reaches the shell's background actor, not a client, so the extension can catch it with a click gesture on the background group. Focus does not change. **Inferred.** Test: click the wallpaper with a window focused.
- Ubuntu's DING draws a separate GTK process's window that the extension turns into a `Meta.WindowType.DESKTOP` window. **Confirmed** [32]. A click there shows up as focus moving to a DESKTOP-type window, which maps well to "the desktop owner is in front".

### 2.7 Environment (A10, A11)

| Need | Where | Label |
|---|---|---|
| Dark mode | `org.gnome.desktop.interface` `color-scheme` | Confirmed [35] |
| Accent colour | `org.gnome.desktop.interface` `accent-color`, added in 47 | Confirmed [35][26] |
| Reduce motion | `org.gnome.desktop.interface` `enable-animations`; and `org.gnome.desktop.a11y.interface` `reduced-motion`, exposed as `St.Settings.reducedMotion` in 51 | Confirmed [35][26] |
| High contrast | `org.gnome.desktop.a11y.interface` `high-contrast` | Confirmed [35] |
| "Reduce transparency" | No GNOME setting found. Treat high contrast as the trigger. | Unverified absence |
| Lock, unlock | An extension is disabled on the lock screen unless `metadata.json` lists `unlock-dialog`. So `disable()` runs on lock and the overlay goes away by itself. Review rules allow `unlock-dialog` only when necessary. | Confirmed [25][27] |
| Display hot-plug, scale | `Main.layoutManager` `monitors-changed`; `Meta.MonitorManager` `monitors-changed` | Confirmed (`js/ui/layout.js`, `meta-monitor-manager.c`) |
| Sleep, wake | logind `PrepareForSleep` from the Rust side | Inferred (standard) |
| Workspaces | `global.workspace_manager` `active-workspace-changed`; `Meta.Window.showing_on_its_workspace()` | Confirmed [17] |
| Fullscreen | `is_fullscreen()`, `in-fullscreen-changed` | Confirmed [17] |

All of these GSettings keys can be read by the Rust process too (the Settings portal or `gsettings`), so A11 does not need the extension.

## 3. Architecture

### The three options

**(a) Self-contained extension, everything in GJS.**

- For: one click from extensions.gnome.org; no native binary; the form GNOME users expect. Every competitor in §2.5 is built this way.
- Against: `focal-core` (about 4,900 lines: engine, planner, fades, gestures, settings, remote grammar) is rewritten in JavaScript and must be kept in step. The CLI, `focal://` links, the settings file and the Slint settings window would be dropped or duplicated.

**(b) Thin bridge extension, Rust keeps the brain.** *Recommended.*

- The extension exports a D-Bus object on the session bus (`Gio.DBusExportedObject`), sends window, focus, pointer and environment changes as signals, and accepts a plan.
- For: one planner on every platform. The extension stays small, so there is less to break every six months. CLI, URL scheme, settings file, single instance and logging already work on Unix (C4, C7).
- Against: two pieces to install. A round trip on the session bus per focus change. **Inferred** at about a millisecond; a prototype should measure focus-change-to-first-frame.

**(c) No extension.**

- Fails. No window list (A2), no stacking (B3), no pointer (A7). The ScreenCast portal would add a recording prompt and break C10. `Meta.Window.make_above()` exists but only compositor-side.

### What "thin" has to mean

Some work cannot cross D-Bus and stay correct:

- **Following a moving window.** `position-changed` fires every frame during a drag. If the hole were a rectangle sent from Rust, it would trail the window. The plan must say "below window 42; keep windows 42 and 57 sharp", and the extension must resolve those IDs to live actors each frame.
- **Fades and the cursor reveal.** Up to 120 Hz. The plan carries a target and a duration; Clutter animates.
- **Re-stacking after `restacked`.** Must happen before the next paint, inside the shell.

So the bridge owns geometry-following, animation and stacking. The core owns everything that is a decision. This needs one change to the core's output: holes by window ID as well as by rectangle.

### How others do it

| Project | Pattern | Label |
|---|---|---|
| Window Calls Extended (12,657 downloads, 45–51, updated 2026-11-05) | Extension only exports D-Bus methods listing windows and their properties; outside tools such as espanso call it. | Confirmed (description) [30] |
| Focused Window D-Bus (13,712 downloads, 49–51) | Same idea, focused window only. | Confirmed [30] |
| Desktop Icons NG | Extension spawns a helper with `Meta.WaylandClient.new_subprocess`, recognises its windows with `owns_window()`, then sets type, above and sticky from inside the shell. | Confirmed [32] |
| GSConnect (2.85 million downloads, 46–51) | Extension plus its own background service. | Confirmed for downloads and versions [30]; the service split is recalled, not verified here |
| AppIndicator support (3.29 million, 45–51) | Extension implements the missing host side of a D-Bus protocol that ordinary apps speak. | Confirmed [30] |
| Rounded Window Corners Reborn (292,363 downloads) | Pure in-shell; supports **only 51** in its current release. | Confirmed [30][31] |

The pattern of "native app + small extension that exposes the compositor over D-Bus" is established and accepted on extensions.gnome.org.

A fourth idea, for the record: compile `focal-core` to WebAssembly and load it in the extension. That would give (a) without duplication. The review rule "Extensions MUST NOT include binary executables or libraries" makes approval on extensions.gnome.org unlikely. **Inferred**; ask the reviewers before spending time on it.

## 4. Distribution and maintenance

**Review rules that matter to Focal** (gjs.guide, all **Confirmed** [25]):

- Create nothing before `enable()`; destroy every object, signal and timer in `disable()`.
- "Extensions MUST NOT include binary executables or libraries." Use of external scripts and binaries is "strongly discouraged"; processes "MUST be spawned carefully and exit cleanly".
- No telemetry. Clipboard access must be declared. No minified or obfuscated code; TypeScript must be transpiled to readable JavaScript.
- Extensions MUST be distributed under terms compatible with GPL-2.0-or-later. MIT code is allowed.
- GSettings schema IDs must start with `org.gnome.shell.extensions`.
- `session-modes` must be dropped if only `user` is used.
- `shell-version` may list stable releases and at most one development release. No claiming future versions.
- **"Extensions must not be AI-generated."** Submissions showing "imaginary API usage" or "comments serving as LLM prompts" are rejected. The author must be able to explain the code.

Consequence: the extension cannot ship or download the `focal` binary. It should detect that the app is absent and say so. An extension whose job is to serve a separate app is acceptable (see §3 table), but **whether reviewers accept one that does nothing without the app is Inferred**. Ask in the extensions Matrix room first.

**Version pinning and breakage.**

- GNOME Shell refuses to load an extension whose `shell-version` does not list the running major version, unless the user turns off validation. **Confirmed** (`_isOutOfDate()` in `extensionSystem.js`) [23].
- Breaking changes that would have hit a Focal extension, by release (**Confirmed** from the gjs.guide porting pages [26]):

| GNOME | Change |
|---|---|
| 45 | ES modules; extensions for 44 and for 45 are not source-compatible (the review guidelines show both forms [25]) |
| 46 | `Shell.BlurEffect.sigma` renamed `radius`; `Clutter.Container` removed |
| 47 | `Clutter.Color` removed; accent colour added |
| 48 | `Clutter.Image` removed (use `St.ImageContent`); unredirect functions moved to `Meta.Compositor` |
| 49 | `Meta.Rectangle` removed; `Clutter.ClickAction` removed; `Meta.WaylandClient` redesigned; cursor-tracker API changed |
| 50 | X11 removed; `restart` signals gone |
| 51 | `Shell.GLSLEffect` removed; `ui/pointerWatcher.js` removed; event controllers recommended over actor event signals |

  Every release in three years touched something a blur overlay uses. Budget a porting pass every March and September, starting at the `.beta` in February and August.
- Blur my Shell's record (§2.4): one to six releases per GNOME version, and up to seven weeks' lag after a GNOME release.

**Installing.**

| Route | Loads without logging out? | Label |
|---|---|---|
| From extensions.gnome.org (browser or Extension Manager) | Yes for a first install: the shell downloads, loads and enables it at once. | Confirmed (`extensionDownloader.js`) [23] |
| Update from extensions.gnome.org | No. Staged in `extension-updates/` and applied at the next login. | Confirmed [23] |
| `gnome-extensions install focal.zip` | No. The man page: "so that it will be loaded in the next session". | Confirmed [23] |
| `.deb` / `.rpm` into `/usr/share/gnome-shell/extensions/` | No. Extensions are scanned at shell start. On Wayland the shell cannot be restarted without ending the session. The user must also enable it (`gnome-extensions enable`), or a distribution default must. | Confirmed for scan-at-start [23]; rest Inferred |

So a package install on GNOME ends with "log out and back in, then enable Focal". The first-run flow in the Rust app should detect a missing or disabled bridge and explain this.

## 5. Mutter's roadmap: is waiting worthwhile?

| Topic | State | Label |
|---|---|---|
| Blur for apps | Done in 51 (`ext-background-effect-v1`). Issue #3023 closed 2026-07-31: "That API now exists in Mutter and GTK". Parameters are compositor policy, not per client. | Confirmed [6][7][11] |
| Shell or libadwaita using blur by default | Not decided. Separate issues were opened in gnome-shell and the design team's tracker. | Confirmed that they are referenced [11]; not read |
| Layer-shell | Refused (2019). No new issue. | Confirmed [9][10] |
| Window-list protocol or "window info" portal | Nothing found in Mutter, GNOME Shell or xdg-desktop-portal-gnome trackers by title search. | Confirmed absence in code [5]; search coverage is partial |
| Arbitrary stacking for clients | Nothing. Against the stated design. | Inferred from [9] |

Nothing upstream will remove the need for an extension. Do not wait.

## 6. X11 on GNOME

- GNOME 49 (September 2025): X11 session off by default, still buildable. GNOME 50 (March 2026): X11 backend deleted from Mutter. **Confirmed** [3][4].
- Xwayland stays. X11 *apps* still run, and the extension sees their windows as `Meta.Window`s like any other.
- Consequences for an "X11 path" (EWMH window list, `XQueryPointer`, X hotkeys):

| Distribution | GNOME | X11 session for GNOME? | Label |
|---|---|---|---|
| Ubuntu 22.04, 24.04 | 42, 46 | Yes, selectable at login | Recalled, not verified here |
| Debian 12, 13 | 43, 48 | Yes, optional | Recalled, not verified here |
| Ubuntu 26.04, 26.10; Fedora 44, 45 | 50, 51 | **No** | Confirmed (follows from [4]) |

- An X11 client under Xwayland sees only other X11 windows, and gets no pointer position over Wayland windows. The X11 path does not work "through Xwayland". **Inferred** (standard Xwayland behaviour).
- Even in a real GNOME X11 session, Mutter is still the compositor and offers X11 clients no blur. The X11 path would give observation and stacking but not B4. The extension works in both session types with the same code. **Inferred.**
- Conclusion: on GNOME, build the extension only. An X11 path buys nothing here.

## 7. GNOME-derived desktops

| Desktop | Compositor | What differs | Label |
|---|---|---|---|
| **Ubuntu session** | Mutter + GNOME Shell (50 on 26.04) | Bundles AppIndicators, Desktop Icons NG, Dash to Dock (Ubuntu Dock), Tiling Assistant and others in one package, "all enabled by default". So: a tray host exists (C2 could use StatusNotifierItem), a desktop window exists (A8), and a dock is on screen. GNOME extensions work unchanged. | Confirmed [36] |
| **Cinnamon** (Linux Mint) | Muffin, a Mutter fork | X11 is still the default session; Wayland left "experimental" in Cinnamon 6.8. Muffin **does** implement `wlr-layer-shell-unstable-v1`. Cinnamon has its own extension system (CJS), not compatible with GNOME extensions. Treat as: X11 path today, a Cinnamon extension or layer-shell later. | Layer-shell Confirmed [36]; session status Corroborated |
| **Budgie** | 10.10 is Wayland-only and runs on **labwc** (wlroots), no longer on a Mutter fork | Not a GNOME-style target any more. Covered by the wlroots research. | Corroborated |
| **Pantheon** (elementary OS) | Gala, built on libmutter (50 or 51) | No GNOME Shell, so no GNOME extensions. Gala has a private protocol (`io_elementary_pantheon_shell_v1`) with panels, `set_keep_above` and `add_blur` for panels. Gala plugins are Vala, compiled. If built on libmutter 51 it should inherit `ext-background-effect-v1`. | Protocol and Mutter versions Confirmed [36]; inheritance Inferred |

Only the Ubuntu session is served by the GNOME extension. The others need their own answer.

## 8. Contract matrix for the extension route

"Bridge" means the in-shell extension. "Core" means the Rust process.

| Item | Verdict | How | Label |
|---|---|---|---|
| A2 window list | Yes | `global.get_window_actors()`, `sort_windows_by_stacking`, `get_frame_rect`, `get_pid`, `get_id` | Confirmed |
| A3 frontmost app | Yes | `display.focus_window` + `Shell.WindowTracker` | Confirmed |
| A6 visible frames | Yes, exact | `get_frame_rect()` excludes client-side shadows | Confirmed |
| A7 pointer, buttons, Shift | Yes | `Meta.CursorTracker` `position-invalidated` + `global.get_pointer()` | Confirmed |
| A8 desktop click | Probably | Click gesture on the background group; DESKTOP-type window on Ubuntu | Inferred |
| A9 drag in progress | Partly | Grab ops for window moves; feedback-group probe for DnD; no MIME types | Inferred |
| B3 below a named window | Yes, with upkeep | Own actor in `global.window_group`; re-insert on `restacked` | Confirmed |
| B4 live blur | Yes | `Shell.BlurEffect` background mode, or own shader | Confirmed |
| B5 radius | Yes | Integer `radius`; property is `sigma` before 46 | Confirmed |
| B6 saturation | Needs own shader | Not in `Shell.BlurEffect` | Inferred |
| B8 texture | Yes | `St.ImageContent` + content repeat | Confirmed APIs exist |
| B9 gradient | Alpha yes; radius only with own blur | Shader mask | Inferred |
| B10 holes | Yes | Focused window is above the overlay; shader mask for the rest | Inferred |
| B12 cursor reveal | Yes | Same mask shader, Clutter timeline | Inferred |
| C1 hotkeys | Yes | `display.grab_accelerator`; returns NONE on conflict | Confirmed |
| C2 status icon | Yes | Quick Settings toggle and/or panel button in the bridge | Confirmed APIs exist |
| C10 no prompt, no network | Yes | No portal, no capture. Installing an extension is itself a trust step: it runs inside the shell. | Confirmed / judgement |

## 9. Open questions to settle with a prototype

1. **Edge bleed from culling.** With the overlay below an opaque focused window, does the blur pick up stale pixels along that window's edge? Try `Shell.BlurEffect` first. If it bleeds, try expanding the redraw or painting the lower windows without culling.
2. **Cost.** GPU and frame time for a full-monitor background blur at radius 30 and 80, at 4K and at 1440p/165 Hz, with a video playing underneath. Compare against Mutter 51's own blur path.
3. **Restack flash.** Does re-inserting in the `restacked` handler always land before the next frame, including during Alt-Tab and workspace switches?
4. **Saturation.** Can one `Clutter.ShaderEffect` capture, blur and desaturate, on 46 and on 51, with one code base? How much version-specific code does it need?
5. **Workspace switch and overview animations.** These use clones of window actors. Does the overlay vanish, freeze or smear during them?
6. **Drag detection.** Does a `MetaDnDActor` appear in the feedback group for drags from Nautilus, Firefox, Chromium and an Xwayland app?
7. **Desktop click** on stock GNOME and with Ubuntu's DING.
8. **D-Bus latency.** Focus change to first blurred frame, end to end. Target: under one frame at 60 Hz.
9. **Review.** Ask the extensions.gnome.org reviewers whether a bridge that requires the `focal` app is acceptable, and how they read the AI-generated-code rule for this project.
10. **Fractional scaling.** Frame rectangles are in logical pixels on Wayland. Check 125% and 150% for seams around holes.
11. **Direct scanout.** An overlay actor on a monitor stops Mutter scanning a fullscreen window out directly. Confirm the bridge removes or hides its actors whenever the plan is empty.
12. **Old GNOME.** Decide the floor. 46 (Ubuntu 24.04) is the natural one: it has `radius`, ES modules and Quick Settings. 42/43 would need a second code base.

## Sources

1. https://gitlab.gnome.org/api/v4/projects/GNOME%2Fmutter/repository/tags — Mutter tags and dates: 51.2 (2026-12-01), 50.7, 51.0 (2026-09-14).
2. https://gitlab.gnome.org/api/v4/projects/GNOME%2Fgnome-shell/repository/tags — Shell tags: 46.0 to 51.0 dates, 51.2.
3. https://release.gnome.org/49/developers/ — "Disabled X11 Session": off by default in 49, still a build option.
4. https://gitlab.gnome.org/GNOME/mutter/-/raw/51.2/NEWS — "Drop the X11 backend [!4505]" (50.alpha); "Add ext-background-effect-v1 blur support [!5071]" (51.beta); "Add background effect policy [!5160]" (51.rc).
5. https://gitlab.gnome.org/GNOME/mutter/-/raw/51.2/src/meson.build — the complete list of Wayland protocols Mutter builds (also read on `main`, 49.8, 50.0, 50.7, 51.0).
6. https://gitlab.gnome.org/GNOME/mutter/-/merge_requests/5071 — review thread for the blur protocol; merged 2026-07-03; maintainers' wish that the shell sets policy. Code: https://gitlab.gnome.org/GNOME/mutter/-/raw/51.2/src/wayland/meta-wayland-background-effect.c
7. https://gitlab.gnome.org/GNOME/mutter/-/merge_requests/5160 — global blur parameters and their defaults (24 / 1.25 / 0.015); merged 2026-08-05.
8. https://gitlab.gnome.org/GNOME/mutter/-/raw/51.2/src/meta/compositor.h — `meta_compositor_set_background_blur_params` and `get_feedback_group` are exported.
9. https://gitlab.gnome.org/GNOME/mutter/-/issues/973 — layer-shell request; Jonas Ådahl's refusal (2019).
10. https://gitlab.gnome.org/GNOME/mutter/-/issues/1922 — "layer-shell was already proposed in the past and got rejected" (2021).
11. https://gitlab.gnome.org/GNOME/mutter/-/issues/3023 — blur API for apps; closed 2026-07-31 as implemented.
12. https://gitlab.gnome.org/GNOME/mutter/-/issues/5273 — background blur keeps gnome-shell at about 150% CPU on 51.1 (opened 2026-12-08).
13. https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/src/compositor/compositor.c — `sync_actor_stacking()`: foreign actors allowed, not kept in place.
14. https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/src/core/stack-tracker.c — `restacked` emitted right after the compositor syncs the stack.
15. https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/src/compositor/meta-cullable.c — culling skips non-cullable children and children with effects.
16. https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/src/core/events.c — events sent to a Wayland client are stopped before Clutter.
17. https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/src/meta/window.h and `src/core/window.c`, `src/core/display.c` — window accessors, `get_frame_rect` doc comment, signal names.
18. https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/src/compositor/meta-dnd.c and `src/wayland/meta-wayland-data-device.c` — DnD signals only during modal on Wayland; drag feedback actor.
19. https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/src/core/keybindings.c — `meta_display_grab_accelerator` returns NONE on parse failure or existing binding.
20. https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.2/src/shell-blur-effect.c — modes, cost comment, properties; same file at tags 3.36.0, 40.0, 44.0, 45.0 (`sigma`) and 46.0 onward (`radius`).
21. https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.2/src/shell-global.c — `get_pointer`, `get_window_actors`, `window-group`, `compositor` properties.
22. https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.2/js/misc/introspect.js — `GetWindows` limited to portal backends; fields returned.
23. https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.2/js/ui/extensionSystem.js, `js/ui/extensionDownloader.js`, `subprojects/extensions-tool/man/gnome-extensions.rst` — version check, load-at-start, immediate load on remote install, "loaded in the next session".
24. https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.2/js/ui/windowManager.js, `shellDBus.js`, `xdndHandler.js`, `magnifier.js` — `addKeybinding`, `allowKeybinding`, window group hidden in overview, cursor-tracker signal use.
25. https://gjs.guide/extensions/review-guidelines/review-guidelines.html — all review rules quoted in §4.
26. https://gjs.guide/extensions/upgrading/gnome-shell-46.html (and `-47`, `-48`, `-49`, `-50`, `-51`) — per-release breaking changes.
27. https://gjs.guide/extensions/topics/session-modes.html, https://gjs.guide/extensions/overview/anatomy.html, https://gjs.guide/extensions/topics/quick-settings.html, https://gjs.guide/extensions/development/creating.html — session modes, install paths, Quick Settings classes, devkit testing.
28. https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/raw/main/NEWS — "Add global shortcuts portal backend" in 48.rc. Bugs: xdg-desktop-portal-gnome issues 185 and 191; Mutter issues 4846 and 4925.
29. https://github.com/aunetx/blur-my-shell — README, `metadata.json` (v78, 46–51, GPL-3.0-or-later), `src/components/applications/`, `src/render/backdrop/`, `docs/extension-integration.md`.
30. https://extensions.gnome.org/extension-query/?search=… and https://extensions.gnome.org/api/v1/extensions/<uuid>/versions/ — download counts, supported Shell versions and upload dates for every extension named.
31. https://github.com/flexagoon/rounded-window-corners — `src/manager/event_handlers.ts`, `event_manager.ts`: actors inserted in the window group, re-synced on `restacked`.
32. https://gitlab.com/rastersoft/desktop-icons-ng — `extension.js`, `emulateX11WindowType.js`: `Meta.WaylandClient.new_subprocess`, `owns_window`, `set_type(DESKTOP)`.
33. https://github.com/stephane-13/gnome-shell-extension-dim-background-windows — README: GLSL fragment shader per background window.
34. https://sources.debian.org/api/src/gnome-shell/ ; https://api.launchpad.net/1.0/ubuntu/+archive/primary?ws.op=getPublishedSources&source_name=gnome-shell ; https://mdapi.fedoraproject.org/f44/pkg/gnome-shell ; https://bodhi.fedoraproject.org/releases/F45 — distribution versions and release states.
35. https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/tree/main/schemas — `color-scheme`, `accent-color`, `enable-animations`, `high-contrast`, `reduced-motion`.
36. https://github.com/ubuntu/gnome-shell-ubuntu-extensions (bundled extensions, "all enabled by default"); https://raw.githubusercontent.com/linuxmint/muffin/master/src/meson.build (layer-shell in Muffin); https://github.com/elementary/gala (`protocol/pantheon-desktop-shell-v1.xml`, `meson.build`); https://buddiesofbudgie.org/blog/budgie-10-10-released and https://linuxiac.com/linux-mints-next-release-will-fully-support-wayland-in-cinnamon/ (secondary, found by search, not fetched).
37. https://www.omgubuntu.co.uk/2026/09/gnome-51-released and https://linuxiac.com/gnome-51-released-with-offline-maps-faster-desktop-performance/ — GNOME 51 release date of 2026-09-16 (secondary; the tag date in [1] is primary).
