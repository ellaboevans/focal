# 07: Windows feasibility study

Goal: reproduce Monocle's behaviour on Windows 10/11, keeping the "no special permissions" spirit where possible.

## 7.1 Key difference from macOS

On Windows, **cross-process z-order insertion is documented and supported**. You can position your top-level window **directly below any other top-level window**, including the foreground window of another process. This gives a cleaner design than the macOS cut-out mask:

- The overlay is a full-monitor, non-topmost, click-through, non-activating window.
- Every time the foreground window changes, re-insert the overlay **immediately below it** in z-order.
- Result: the foreground window, and anything above it (its menus, tooltips, topmost windows, the taskbar), stays sharp. **No geometry tracking is needed for the basic case.** Moving or resizing the foreground window just works because the overlay sits beneath it.
- App-wide focus, App Groups and pinned windows: re-stack the extra windows above the overlay too (raise them in z-order just below the foreground window), or fall back to cut-out regions. See ADR-006 and ADR-015.

## 7.2 Blur without capture: DWM system backdrops

| Option | What it blurs | Availability | Control | Verdict |
|---|---|---|---|---|
| **System backdrop "transient window" (Desktop Acrylic)** through the documented DWM window attribute | Live view of the desktop **and content behind the window** | **Windows 11 22H2 (build 22621)+** | Fixed blur amount; tint and luminosity through your own overlay layers; **disabled by Battery Saver** and by "Transparency effects: off" | **Primary for Win 11 (Tier A)** |
| Undocumented accent policy (acrylic blur-behind) through the window-composition attribute | Content behind | Windows 10 1803+ and 11 | Gradient tint colour and alpha; widely reported **drag lag** on some builds | **Fallback for Win 10 (Tier A-legacy)**, behind a flag |
| Legacy DWM blur-behind | On Windows 8+ it no longer blurs (transparency only) | — | — | Not usable |
| Mica | Wallpaper only, not windows | Win 11 | — | Not suitable |

**Consequences**
- **Custom blur radius and monochrome are not possible** with system backdrops. They need Tier B.
- **Tint, dim, opacity, grain and gradient (Ambient) masks** work fine, as layers drawn on top of the backdrop in our own overlay. Use DirectComposition, or a simple layered surface for the tint and grain.
- Check the "Transparency effects" setting and Battery Saver; switch to **blur-free mode** automatically (the equivalent of macOS Reduce Transparency).

## 7.3 Tier B: the capture pipeline (custom radius, monochrome, precise grain)

1. Capture each monitor with **Windows.Graphics.Capture**, or DXGI Desktop Duplication as a fallback.
2. **Exclude our own overlay from capture** with the display-affinity setting "exclude from capture" (Windows 10 2004+). Without this the overlay would capture and blur itself in a feedback loop.
3. GPU pipeline (Direct3D 11 + Direct2D effects): Gaussian blur with any radius, then saturation (monochrome intensity), then tint, then grain, then Ambient gradient mask.
4. Present into the overlay window (DirectComposition swap chain), which is z-ordered below the foreground window as in Tier A.
5. Capture indicator: Windows 11 can draw a yellow capture border. The capture API has a "border required" property that can be turned off (Win 11). Verify for unpackaged apps in a spike.
6. Cost: one or more full-resolution capture plus blur passes per monitor at refresh rate. Throttle: capture only on change (the capture API delivers frames on change), downsample before blurring (blur at half or quarter resolution, then upscale, which also looks better), and pause when idle.

**Privacy note:** Tier B reads screen pixels in-process. Everything stays on the GPU and in memory, nothing is stored or sent, and the feature is off by default.

## 7.4 Feature mapping

| Monocle feature | Windows mechanism | Feasibility |
|---|---|---|
| Foreground tracking | WinEvent hook for **foreground change** (out-of-context, no injection, no admin) | ✅ |
| Move/resize tracking (only if cut-outs are used) | WinEvent hook for **location change**, filtered to the tracked windows; also move/size start and end events | ✅ |
| Minimize / restore / close | WinEvent minimize-start/end and object-destroy events; when nothing is focused, choose the next window by z-order | ✅ |
| Per-screen vs Global | Monitor enumeration; monitor-from-window; one overlay per monitor; per-monitor DPI awareness v2 | ✅ |
| Display hot-plug, DPI change | Display-change and DPI-change window messages; device-change notifications; rebuild | ✅ |
| Sleep / lock / resume | Power broadcast messages; session-change notifications (lock/unlock); rebuild on resume | ✅ |
| Virtual desktops | Virtual desktop manager: "is window on current desktop"; overlays are per-monitor, desktop-agnostic; re-evaluate the foreground on desktop switch (the foreground hook fires) | ✅ |
| Exclusive fullscreen games / D3D fullscreen | User-notification-state query (fullscreen D3D / presentation mode): **auto-suspend** (the PowerToys guidance: never in game mode) | ✅ |
| Shell surfaces (taskbar, Start, Action Center, Alt-Tab, Snap layouts) | These are topmost or above normal z-order, so they stay above our non-topmost overlay automatically; treat Explorer's desktop (the Progman/WorkerW windows) as "desktop" (equivalent of Finder excluded) | ✅ |
| Cursor shake | Poll pointer position (about 120 Hz) or a low-level mouse hook (no admin; keep the callback tiny) | ✅ |
| Modifier peek | Async key-state query for Shift/Ctrl/Alt | ✅ |
| Corner peek | Pointer position vs monitor work-area corners | ✅ |
| File-drag hide | Detect OLE drag start with a heuristic (mouse button down + pointer leaving the source window while the cursor shape changes to a drag cursor), or watch Explorer drag events | 🟡 heuristic |
| Click wallpaper reveals desktop | Foreground becomes the Explorer desktop window → treat as "desktop focus" → hide overlay | ✅ |
| Global hotkeys | System hotkey registration (fails cleanly on conflict) | ✅ |
| Tray icon + menu | Shell notification icon; left-click action configurable | ✅ |
| Taskbar auto-hide (Dock/menu-bar analogue) | Documented app-bar message to set the auto-hide state; restore on exit and crash | ✅ |
| Stage Manager | No equivalent | ⛔ |
| "Separate Spaces" | No equivalent | ⛔ |
| Focus-mode integration | Windows 11 Focus sessions: no stable public API to observe; could poll Do Not Disturb or notification state | 🟡 P2 |
| URL scheme | Custom protocol registered under the current user's classes in the registry, routed to the running instance (single-instance through a named mutex + pipe) | ✅ |
| Launch at login | Current-user Run registry key, or a Startup-folder shortcut | ✅ |
| Click-through overlay | Layered + transparent + no-activate + tool-window extended styles (no taskbar button, not in Alt-Tab) | ✅ |
| Exclude overlay from screenshots or sharing (optional) | Display affinity "exclude from capture" (also needed for Tier B) | ✅ (user choice; default **visible**, because hiding clutter in calls is a use case) |

## 7.5 Windows-specific risks
1. **Topmost windows from other apps** (always-on-top players, PowerToys Always On Top) sit above the overlay and stay sharp. That is acceptable, possibly desirable.
2. **Foreground-change storms** (Alt-Tab cycling, toast notifications): debounce re-stacking (about 16–30 ms).
3. **Elevated (admin) windows**: a non-elevated process can still reposition **its own** window relative to them in z-order, and WinEvent hooks still deliver foreground events. Verify in a spike; UIPI should not block this because we never touch the elevated window.
4. **Acrylic drag lag** (Win 10 accent policy): keep it opt-in only.
5. **Battery Saver** turns off acrylic: detect it and fall back to tint-only.
6. **Multiple DPI scales across monitors**: per-monitor-v2 awareness is required, or overlays will be offset.
7. **UWP/WinUI apps** use a frame host window: the foreground window is the frame host. Use its bounds and z-order. Fine.

## 7.6 Verdict
A Windows version with **real blur, tint, grain, Ambient/Deep modes, shake, peek, rules and multi-monitor support** is feasible on Windows 11 22H2+ **with no special permissions** (Tier A). **Custom radius and monochrome** need the capture pipeline (Tier B), which is feasible but costs more power. It should be an opt-in "advanced effects" setting.
