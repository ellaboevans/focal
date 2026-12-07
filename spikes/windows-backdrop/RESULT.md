# S6 (+ start of S5) result: Windows backdrop on a click-through overlay

**Question:** does a system blur draw on a window that is click-through (`WS_EX_LAYERED | WS_EX_TRANSPARENT`), never activated and kept directly below the foreground window? Which blur source works: the DWM system backdrop (`dwm`) or the Windows.UI.Composition host backdrop brush (`host`)?

**Answer: yes.** Both blur sources draw on a click-through (`WS_EX_LAYERED | WS_EX_TRANSPARENT`), never-activated overlay, with no prompt and no special rights (2026-12-07). The **host backdrop brush** is the better choice: it has no fixed tint of its own, and our own visuals go on top (tint, and later textures and masks). The DWM transient-window backdrop adds a milky white layer that we can't change. Without `WS_EX_LAYERED`, clicks don't pass through, whichever source is used.

## Setup
- Windows 11 build 26300 (Insider), one 2560×1600 display. Transparency effects on. Run from WSL via interop.
- Build on Windows (not inside WSL): `cargo build --release` in `spikes/windows-backdrop`.
- Run from a terminal so the log shows: `target\release\windows-backdrop.exe [host|dwm] [layered|plain] [seconds]`. Defaults: `host layered 90`.
- It exits by itself after the given seconds; Ctrl+Alt+Shift+Q quits early.

## Runs

Do each run with a few ordinary windows open (a browser with text, File Explorer, a terminal), and Transparency effects **on** (Settings › Personalisation › Colours).

| # | Command | Blur visible behind the front window? (sharp / blurred / solid colour / nothing) | Clicks pass to windows behind? | Notes |
|---|---|---|---|---|
| 1 | `windows-backdrop host layered` | **Blurred** | **Yes** | The one to build on. Our 12% white tint visual draws on top. |
| 2 | `windows-backdrop dwm layered` | **Blurred**, with a white/milky layer | **Yes** | The tint is the system's; we can't change it |
| 3 | `windows-backdrop host plain` | Blurred | No | No focus changes in the log |
| 4 | `windows-backdrop dwm plain` | *(owner to confirm)* | No (log: no focus changes) | |

## Blur strength and monochrome (route A′)

**Answer: yes.** A Direct2D effect graph on the host backdrop brush works on the click-through overlay: host backdrop → Gaussian blur → saturation, through a `CompositionEffectBrush` (2026-12-07). The extra blur and the saturation are animatable properties (`Blur.BlurAmount`, `Saturation.Saturation`). They change live through `brush.Properties().InsertScalar`, with no rebuild.

- Run: `windows-backdrop host layered auto 65`. It steps the extra blur 0 → 2 → 4 → 8 → 12 → 20 → 30 → 45 and back, every 3 s, with monochrome on/off in between.
- Seen on screen (owner): the background got visibly **blurrier** at each step and turned **grey** with monochrome. **No flicker.**
- **Limit:** the system blur is the floor. Our blur only adds to it, so the weakest setting is the system's own blur, never sharp. On Windows the Mac's 0–100 slider maps to "extra blur on top".
- **Hotkeys:** all of them registered (`RegisterHotKey` OK), but presses during the manual run never arrived as `WM_HOTKEY`. Not investigated: the app's hotkeys get their own test in the adapter. The `auto` mode is how this result was checked.
- Code: `src/effect.rs` (a minimal `IGraphicsEffect` + `IGraphicsEffectD2D1Interop` in Rust, which Win2D provides in C#) and `effect_brush` in `src/main.rs`.

## Findings from the log (runs 1–2)

- **Placement is fast:** `SetWindowPos(overlay, below = foreground)` takes 2–4 ms. With File Explorer it lands exactly below every time.
- **The foreground event can come before the raise.** For WezTerm, `EVENT_SYSTEM_FOREGROUND` fires while the window is still under others. The overlay goes below it there, so the windows above stay sharp until the 1 s safety poll fixes the order (about 0.5 s later). **Fix:** place again about 30–50 ms after each foreground event (the debounce in ADR-006), and also listen for `EVENT_OBJECT_REORDER` or `EVENT_SYSTEM_FOREGROUND` follow-ups.
- **Elevated windows (R13) confirmed:** `SetWindowPos` below an elevated PowerShell console fails with `E_ACCESSDENIED` (UIPI). Placing below the next window down "works", but it leaves that window sharp too. **Product rule:** while an elevated window is in front, pause the blur (a new `Suspension`/`Bypass`), or keep the last placement.
- **Shell windows must be skipped:** the taskbar (`Shell_TrayWnd`) became the foreground window, and the overlay was ordered below it. The taskbar is topmost, and a window inserted below a topmost one becomes topmost itself, so it can cover every normal window. **Product rule:** for `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, Start, search and other shell surfaces, keep the previous target.
- **Desktop:** clicking the wallpaper makes `Progman` the foreground window; hiding the overlay then works as designed.
- **Spike bug (fixed):** thread timers (`SetTimer` with no window) get their own IDs, so the requested ID can't be matched.

## Window-ordering checks (S5, run 2026-12-07)

The run was `windows-backdrop host layered 300`, with three product rules in place:
- place again 50 ms after each foreground change
- leave shell surfaces alone
- pause the blur for elevated windows

The owner did the steps below and reported that **everything looked right**. The log agrees, apart from the three items under "Fixed after the run".

| Check | Result |
|---|---|
| Front window sharp, others blurred; click another window | ✅ Placement takes 1–5 ms. The window often comes to the front after the foreground event: **31 times** in 5 minutes the 50 ms follow-up put the order right. This rule is needed. |
| Alt-Tab, Win+Tab | ✅ Alt-Tab is a burst of `ForegroundStaging` / `XamlExplorerHostIslandWindow` (explorer.exe), and the placement is kept through it. The window picked at the end gets the blur. |
| Snap layouts | ✅ (owner) |
| Start, search, taskbar, tray | ✅ `Windows.UI.Core.CoreWindow` (StartMenuExperienceHost.exe, SearchHost.exe) and `Shell_TrayWnd` are left alone. Nothing was covered. |
| Bare desktop | ✅ `Progman` hides the overlay. |
| Virtual desktops (Ctrl+Win+D, Ctrl+Win+F4) | ✅ The overlay stayed on the current desktop throughout (`IsWindowOnCurrentVirtualDesktop` = true; a `WS_EX_TOOLWINDOW` overlay goes with every desktop). The switch animation shows up as `VirtualDesktopHotkeySwitcher` / `VirtualDesktopGestureSwitcher` foregrounds. |
| UWP / Store app (Calculator, Settings) | ✅ `ApplicationFrameWindow` (ApplicationFrameHost.exe) works; once, the 1 s poll put it right. |
| Dialogs (`#32770`, e.g. msinfo32) | ✅ |
| Elevated window (admin PowerShell) | ✅ The blur pauses while it is in front and comes back when a normal window is clicked. |
| Transparency effects off | ✅ The change is logged within 1 s (`UISettings.AdvancedEffectsEnabled`); it looked fine to the owner. The product should switch to the tint fallback when it is off. |
| Overlay never takes focus | ✅ The overlay never became the foreground window; typing kept going to the app. |
| CPU | ✅ **0.31 s over 300 s = 0.10% of one core** (event-driven; the blur is drawn by DWM). |
| Two monitors with different scaling | ✅ See "Two monitors" below. |
| Battery Saver (laptop) | ⏳ Not tested |
| Word refused like an elevated app | ⏳ Open: not reproduced yet (Word wasn't used in the later runs) |
| Missed events | A few "poll found a new foreground" lines after Alt-Tab or Start. The event for the real window was missed or merged, and the 1 s poll caught it. The product should also hook `EVENT_SYSTEM_MINIMIZEEND` and `EVENT_OBJECT_SHOW`, or poll faster for a moment after shell surfaces. |

## Two monitors (2026-12-07)

Setup: monitor 0 is 2560×1600 at 150%, monitor 1 is 1920×1080 at 100%. With per-monitor-v2 DPI awareness each overlay matches its monitor's rectangle exactly, in physical pixels.

**Global mode** (`global`: only the focused window is sharp): the other monitor blurs completely. It works, and it is the Mac's non-default mode. The owner first saw this as "the other screen goes blurry".

**Per-screen mode** (now the spike's default, as on the Mac): each monitor keeps its own front window sharp. Each overlay sits below a window of its own: the focused window on its monitor, otherwise the front-most app window there. That window must be visible, not minimised, not cloaked, not tool or topmost, not shell, and overlap the monitor by at least 8×8 px (`DWMWA_EXTENDED_FRAME_BOUNDS`). The owner checked every step and said it **behaves as it should**:

| Step | Result |
|---|---|
| Click on monitor 0, then 1 | ✅ Each monitor keeps its front window sharp |
| Click a window behind another on one monitor | ✅ Only that monitor changes |
| Drag a window across | ✅ It follows, but through the 1 s poll (the moves logged as "poll found the order changed"). **Product:** also hook `EVENT_SYSTEM_MOVESIZEEND` (and maybe `EVENT_OBJECT_LOCATIONCHANGE`, throttled) so it updates right away. |
| Window across the border | ✅ Both overlays go below it (both halves sharp) |
| Minimise everything on one monitor | ✅ That monitor's overlay hides (no blur); the other is unchanged |
| Bare desktop | Both overlays hide (as in the core plan for "no focused window") |
| Change a monitor's scaling | `WM_DISPLAYCHANGE` arrives at every overlay. The spike doesn't resize; **the product must rebuild the overlays** (re-enumerate monitors). |
| CPU | 0.16% of one core over 180 s |

**Fixed after this run:** `XamlExplorerHostIslandWindow_WASDK` (a variant with a suffix) wasn't recognised as shell. Shell classes are now matched by prefix.

**Maps to core:** `OverlayPlan { display, below }` per display and `DisplayMode::{PerScreen, Global}` (`crates/core/src/plan.rs`) carry over as they are. The Windows adapter only supplies the snapshot (windows in z-order, frames, displays).

### Fixed after the window-ordering run (built, not run again)
1. **Startup order:** for the first ~5 s the overlay sat *above* the front window. Showing a hidden window raises it to the top, so showing after placing undid the placement. Now it shows first, then places.
2. **More shell classes:** `VirtualDesktopHotkeySwitcher`, `VirtualDesktopGestureSwitcher` and `ApplicationManager_DesktopShellWindow` are now left alone. Before, the overlay was ordered below them while switching desktops.
3. **Elevation is checked directly** (`TokenElevation`), not inferred from a refused `SetWindowPos`. **Open question:** Word (`WINWORD.EXE`) was refused with `E_ACCESSDENIED` like an elevated app. It had closed before it could be checked. If Word isn't elevated, something else (integrity level or protection) blocks the placement, and Focal can't blur behind it. The new log line tells the two apart. Check with Word next time.

## What this decides
- **ADR-007**: which blur source Tier A uses (`dwm` or `host`, docs/windows-port-findings.md §5).
- **ADR-006**: whether z-order insertion holds (S5). **It holds**, with three rules: place again after 50 ms, leave shell surfaces alone, pause for elevated windows.
- If no variant both blurs **and** lets clicks through, the overlay design needs a rethink before any adapter work.
