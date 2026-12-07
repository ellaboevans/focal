# Focal for Windows: findings and what it takes

*Review of the codebase at `30d1453` (v1.2.0), 2026-12-07. Not committed; a working note.*

## 1. Verdict

**A Windows version is feasible.** The architecture was designed for it, and that has mostly held up. `focal-core` is about 4,000 lines of platform-neutral Rust: the state machine, rules, planner, fades, gestures, settings, and the URL/CLI grammar. It is reused as is. The planner's central output, "put this display's overlay directly below window X" (`OverlayPlan.below`), maps one-to-one onto Win32 z-order insertion (`SetWindowPos(overlay, hwndInsertAfter = X)`), which is *easier* on Windows than on macOS.

The work is the other half. The macOS adapter is about 7,000 lines, and none of it carries over. Three parts are genuinely hard rather than just work:

1. **The blur itself.** Windows has no public way to set a blur radius on a window's backdrop. **Spike S6 (2026-12-07) settled most of this:** the host backdrop brush with composition effects (route A′) gives a blur slider (as extra blur on top of the system's) and monochrome, on a click-through overlay, with no screen capture. Only a true graduated radius, and blur weaker than the system's, still need capture.
2. **The settings UI.** The Mac glass panel is 3,300 lines of AppKit, and none of it carries over. The UI technology for Windows is undecided (ADR-034 left it open).
3. **"Never takes focus."** Windows can't do what the Mac panel does: a non-activating window that still gets keyboard input. The tray menu and any settings window *will* take focus on Windows, so the adapter has to tolerate that.

**Update 2026-12-07:** spike S6 has run on Windows 11 (`spikes/windows-backdrop/RESULT.md`). The blur works on a click-through overlay, and route A′ gives extra blur and monochrome. S5 (z-order) has started and S7 (capture) has not. The rest of the Windows claims are still desk research.

## 2. What exists today for Windows

| Area | State |
|---|---|
| Design docs | `docs/07-windows-feasibility.md`, ADR-006 (z-order), ADR-007 (blur tiers, Win 11 22H2 minimum), ADR-008 (WinEvent hooks), adapter table in docs/08 §8.4 |
| Spikes | S6 backdrop: **done** (A′ works). S5 z-order: **passes**, on one and two monitors, per-screen and global (≈0.1% CPU). S7 capture: not started |
| Code | Only stubs. `src/main.rs` logs "the Windows adapter is not built yet" and exits. The CLI is `#[cfg(unix)]`. `crates/macos` is `#![cfg(target_os = "macos")]`, so the workspace should already *compile* on Windows into a do-nothing binary. Unverified: no Rust toolchain in this WSL environment, and no CI. |
| Paths | `settings::default_path()` → `%APPDATA%\Focal\settings.toml`, `logger::log_path()` → `%LOCALAPPDATA%\Focal\focal.log`: already Windows-aware |
| CI | **None** (no `.github/`). Nothing checks that the core still builds or passes tests on Windows. |
| Site | "Windows coming soon" in the README, home page and FAQ |

The docs predate most of the Mac app. docs/07 plans the Windows build against the original "P0" feature set, but v1.2.0 now has graduated blur, three textures, a dark look, cursor reveal, Corner Peek, app groups, pinned windows, file-drag hide and a 3,300-line settings panel. Parity is a bigger target than the roadmap's "Phase 2: 2–3 weeks".

## 3. Shared-code cleanup to do first (about 1 week)

The core is clean, but some platform-neutral logic lives in `crates/macos`, and some Mac assumptions have crept into the core. Fix these first, or the Windows adapter will copy-paste them and they'll drift apart.

**Move from `crates/macos` into `focal-core`** (all pure logic):
- `remote::status_json` (`crates/macos/src/remote.rs:176`) and `statusbar::describe` (`statusbar.rs:123`): the CLI's JSON contract and the status text. Both platforms must produce identical output.
- The request-handling part of `Controller::remote` (`app.rs:542`): `Edit` application with the `last_edge`/`last_mono` memory, ignore/unignore switching, and peek rules. Only the timer is platform-specific.
- `Controller::change_settings` (`app.rs:796`): the debounced-save idea and the "ignore our own write when the watcher reads it back" (`written`) trick. The logic is neutral; only the timer differs.
- The no-window grace period (`NO_WINDOW_GRACE`, `app.rs:404`) and the pinned-window naming and dedup (`app.rs:934`).
- A good shape for all of this: a small `focal_core::app` "controller core" that owns `Engine`, takes a `now`, and returns actions plus "wake me at t" requests. Each adapter then supplies only timers, windows and drawing.

**Mac assumptions inside `focal-core`:**
- `settings.rs:286` and `:474`: the default ignored app is `com.apple.finder`. Windows needs `explorer.exe`, and the comments in `DEFAULT_FILE` mention bundle IDs. Make the defaults per platform.
- `settings.rs:293`: the default hotkeys are `ctrl+alt+cmd+…`. On Windows `cmd` means the Win key, and Win-key combinations are crowded and partly reserved by the shell. Pick Windows defaults (for example `ctrl+alt+shift+f`) and check them against `RegisterHotKey` failures.
- `hotkey.rs` `Display` prints `⌃⌥⌘F`. Windows needs `Ctrl+Alt+Win+F`.
- App identity: `App.id` is documented as "executable path (Windows)". Matching full paths breaks when an app updates into a new versioned folder (Chrome, VS Code, Discord, Squirrel apps). Match on the executable file name, and handle UWP apps, which all run under `ApplicationFrameHost.exe` (resolve to the hosted app's AppUserModelID).
- `remote.rs` `HELP` says "open -a Focal" and "bundle-id". `cli.rs` says "start it with: open -a Focal".
- `Environment` (`plan.rs`) has `reduce_transparency`, `increase_contrast` and `dark`. Windows adds Battery/Energy Saver, which turns acrylic off. Either fold it into `blur_unavailable()` or add a field, and adjust the "Reduce Transparency stops the blur" text.
- `Suspension` needs a `FullscreenGame` (or `Presentation`) variant for `SHQueryUserNotificationState` (docs/07 §7.4).
- `src/main.rs`: on Windows a `focal://` URL launches a *second* process, unlike macOS, where LaunchServices hands the URL to the running app. The second process has to forward its argument over the IPC pipe and exit, instead of failing on the lock.
- `cli.rs`: the `UnixStream` becomes a named pipe. The `focal_core::remote::socket_path()` concept becomes a pipe name, `\\.\pipe\focal-<user>`, with an ACL limited to the current user (ADR-016).

## 4. The Windows adapter, piece by piece

A new crate, `crates/windows`, on the official `windows` (windows-rs) crate, mirroring `crates/macos`. Effort: S = days, M = about a week, L = several weeks.

| Mac file (lines) | Job | Windows approach | Effort |
|---|---|---|---|
| `app.rs` (1,340) | Main loop, timers, wiring | Win32 message loop on the UI thread; `SetTimer` or a waitable timer for fades and the pointer sampler; the core runs inline as on Mac | M (less after §3) |
| `windowlist.rs` (178) | Window list front to back, pid, bounds | `EnumWindows` (already front to back). Filter: visible, not cloaked (`DWMWA_CLOAKED`, which also covers other virtual desktops), not tool windows, not our own. **Use `DWMWA_EXTENDED_FRAME_BOUNDS`, not `GetWindowRect`**: Win 10/11 windows have about 7 px invisible resize borders, which would show as sharp strips around holes and break `stack_fills`. Owned dialogs map to their root owner (`GetAncestor(GA_ROOTOWNER)`). | M |
| (observer) | Focus changes | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, …, WINEVENT_OUTOFCONTEXT)` plus minimize start/end and destroy; `EVENT_OBJECT_LOCATIONCHANGE` only while holes are shown (ADR-008). Debounce about 16 ms. | S–M |
| `overlay.rs` (911) | Per-display overlay pair, blur, tint, texture, holes, cursor reveal, fades | **See §5.** Popup window per slot with `WS_EX_LAYERED \| WS_EX_TRANSPARENT \| WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW \| WS_EX_NOREDIRECTIONBITMAP`, content through `Windows.UI.Composition` (`ICompositorDesktopInterop::CreateDesktopWindowTarget`). Fades, the crossfade and the cursor-reveal circle become compositor animations, which can replace the 120 Hz frame timer. Textures: upload `focal_core::texture` tiles as a tiled surface brush. | **L** |
| `displays.rs` (72) | Displays and coordinates | `EnumDisplayMonitors`/`GetMonitorInfo`, per-monitor-v2 DPI awareness (in the app manifest), `WM_DISPLAYCHANGE`/`WM_DPICHANGED`. Decide once whether core `Rect`s are physical pixels (simplest on Windows) and keep to it. | S |
| `hotkeys.rs` + `keycodes.rs` (232) | Global hotkeys | `RegisterHotKey` with `MOD_NOREPEAT`; `Key` → `VK_*` map. Fails cleanly on conflict, like Carbon. | S |
| `statusbar.rs` (281) | Menu-bar icon and menu | `Shell_NotifyIconW` (v4), left click → toggle, right click → `TrackPopupMenu`. Light/dark icon variants that follow the taskbar theme (`SystemUsesLightTheme`). **Gotcha:** a tray menu only dismisses properly if its owner calls `SetForegroundWindow` first, so Focal briefly *is* the foreground app. The focus tracker must ignore Focal's own process and keep the previous target sharp (see §6). | S–M |
| `remote.rs` (232) | URL scheme + CLI server | `HKCU\Software\Classes\focal` → `"…\focal.exe" "%1"`; named-pipe server thread; forward from second instance. | S–M |
| `login.rs` (33) | Launch at login | `HKCU\…\CurrentVersion\Run`. Respect the user's Task Manager "Startup apps" toggle (`StartupApproved`), or the switch will look broken. | S |
| (environment) | Sleep, lock, dark, transparency, contrast, motion | `WM_POWERBROADCAST`, `WTSRegisterSessionNotification`; `UISettings` (`AdvancedEffectsEnabled`, `AnimationsEnabled`, colour changes for dark mode and the accent colour); `SPI_GETHIGHCONTRAST`; energy-saver power-setting notification. | M |
| (gestures) | Shake, Shift-peek, Corner Peek | `GetCursorPos` polling at 120/15 Hz feeding the existing `focal_core::shake`/`corner`; `GetAsyncKeyState(VK_SHIFT)`. The logic is already shared. | S |
| (desktop click) | Click bare desktop to clear the blur | The foreground becomes `Progman`/`WorkerW` → `DesktopFocus`. Explorer owns the desktop, the taskbar and File Explorer windows under one pid, so check window classes, not just the pid. | S–M |
| (file drag) | Hide the blur during a file drag | **No Windows equivalent** of the Mac's global drag pasteboard. Only heuristics (low-level mouse hook + drag cursor shape). Defer, or ship off by default. | M, uncertain |
| `panel/` (3,449) | Quick panel + More settings | **See §7.** | **L** |
| `login`/`open_link`/reveal | Small shell calls | `ShellExecuteW`, `explorer /select,` | S |

Mac-only work with **no Windows counterpart, so nothing to build**: Spaces handling (`follow_space`, `space_sliding`), the notch strip, Stage Manager, the Liquid Glass fallbacks. Virtual desktops look easy: tool windows reportedly show on every virtual desktop. That behaviour is undocumented, so confirm it in S5; `IVirtualDesktopManager::MoveWindowToDesktop` is the documented fallback.

## 5. The blur: what you can and can't match

This is the decision that shapes the product.

**macOS today** uses Apple's private Core Animation backdrop filters to set any blur radius (the 0–100 slider), saturation (monochrome) and a true graduated radius (`variableBlur`).

**Windows offers three routes:**

| | A. DWM system backdrop (`DWMSBT_TRANSIENTWINDOW`), as in ADR-007 | A′. Host backdrop brush + composition effects (**chosen; proven in S6**) | B. Screen capture + GPU blur (ADR-007 Tier B) |
|---|---|---|---|
| How | One window attribute; DWM draws acrylic behind the window | `DWMWA_USE_HOSTBACKDROPBRUSH` (Win 11) + `Compositor.CreateHostBackdropBrush()`, fed into a `CompositionEffectBrush` graph and `CompositionMaskBrush` | `Windows.Graphics.Capture` per monitor → D3D11 blur → present; overlay excluded with `WDA_EXCLUDEFROMCAPTURE` |
| Blur slider | ❌ fixed | ✅ **proven:** our Gaussian adds blur on top of the system's (live, animatable). The system blur is the floor, so it can't go below that. | ✅ any radius |
| Monochrome | ❌ | ✅ **proven:** saturation effect on the brush | ✅ |
| Tint, textures | 🟡 drawn in our own layers above the backdrop | ✅ in the same graph | ✅ |
| Gradient | ❌ the backdrop can't be alpha-masked | 🟡 alpha-mask fade (what the Mac falls back to without `variableBlur`), not a radius gradient | ✅ true radius gradient |
| Holes, cursor-reveal circle | 🟡 hard-edged window regions only | ✅ composition masks | ✅ |
| Cost | lowest | low (DWM does the blur) | highest: continuous capture and GPU work per monitor |
| Battery Saver / Transparency off | turns off, so fall back to tint | same | still works |
| Risks | does it work on a layered, click-through, no-activate popup? | **answered:** it works on a layered, click-through, no-activate popup | yellow capture border on unpackaged apps; "this app reads your screen" perception; GPU budget |

Sources: host backdrop is pre-blurred ([Win32Acrylic](https://github.com/ALTaleX531/Win32Acrylic), [WindowsCompositionSamples #202](https://github.com/Microsoft/WindowsCompositionSamples/issues/202)); `CreateHostBackdropBrush` ([Microsoft Learn](https://learn.microsoft.com/hu-hu/uwp/api/windows.ui.composition.compositor.createhostbackdropbrush?view=winrt-22621)). Removing the capture border documentedly needs user consent and a package-manifest capability ([RequestAccessAsync](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscaptureaccess.requestaccessasync?view=winrt-20348), [IsBorderRequired](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired)). A forum post claims it works unpackaged through `IGraphicsCaptureSession3` ([handmade.network](https://handmade.network/forums/t/8701-wcap/2)), but that is unverified.

**Recommendation (confirmed by S6):** build Tier A on A′. It covers most of the Mac look: fixed-strength blur, monochrome, tint, textures, gradient as a fade, holes, cursor reveal and fades. That is far more than plain A. Keep B as the opt-in "advanced effects" route for the blur slider and a true graduated radius, as ADR-007 says. The blur slider means "extra blur on top" on Windows: its lowest setting is the system's blur, not sharp. Monochrome works as it does on the Mac.

**Answered by S6 (2026-12-07): yes.** Both the DWM backdrop and the host backdrop render on a `WS_EX_LAYERED | WS_EX_TRANSPARENT` overlay, and clicks pass through. Without `WS_EX_LAYERED`, clicks don't pass. The original question was: does any system blur render on a window that is *also* click-through? True click-through needs `WS_EX_LAYERED | WS_EX_TRANSPARENT` ([Old New Thing](https://devblogs.microsoft.com/oldnewthing/20121217-00/?p=5823)), and I found no confirmation that DWM backdrops or the host backdrop brush render on layered windows. If they don't, the fallback is a non-layered window that is made click-through another way (for example `WM_NCHITTEST` → `HTTRANSPARENT`, which only passes clicks within the same thread, so it's not enough on its own). That would need real research. **Run this first, as day one of S6.** Nothing else matters if it fails.

## 6. Behaviour differences to design for

- **Focus-taking UI.** On macOS, Focal never activates (ADR-033), and the panel gets keys anyway. On Windows, the tray menu and any settings window with text fields or a shortcut recorder will become the foreground window. Rule for the Windows adapter: when the foreground window is Focal's own, keep the last outside target sharp. Also check that every shell flyout still opens and closes properly.
- **Re-insert order on switch.** When the user clicks another window, Windows raises it above the overlay, so it is sharp immediately. The window they left stays sharp until the overlay is re-inserted, which is the same feel as the Mac crossfade. Good. Apps that raise themselves without taking focus need the 1 Hz safety poll (ADR-008).
- **Things above the overlay for free:** the taskbar, Start, Alt-Tab, Snap Layouts, toasts and topmost windows such as PowerToys Always On Top. That's acceptable (docs/07 §7.5).
- **Elevated (admin) windows, UAC, exclusive-fullscreen games:** S5 tests. Suspend for fullscreen D3D and presentation mode.
- **Mixed DPI across monitors:** per-monitor-v2 awareness from the first line of code.

## 7. Settings UI: a decision for you

ADR-034 deliberately left this open. Options:

| Option | Look | Effort | Notes |
|---|---|---|---|
| **1. Tray menu + settings file only** (MVP) | Native menu | S | `settings.toml` is already the source of truth and hot-reloads. Fine for a first public beta. |
| **2. Slint flyout, `fluent` style, acrylic or Mica behind it** | Close to Windows 11 | L | Stays in Rust. There's a working spike (`spikes/settings-slint`). Accessibility through AccessKit. About 18 min cold build, about 12 MB more. |
| **3. Custom-drawn flyout** (Direct2D or Composition, like the Mac panel) | Most "Focal" | XL | Same approach as `panel/`, but every control and all Narrator/UI Automation support written by hand. |
| **4. WebView2 flyout** (HTML/CSS) | Whatever you design (the site shows the team is strong here) | M–L | WebView2 ships with Windows 11; tens of MB while open; a JS↔Rust bridge. |
| **5. WinUI 3 / C# helper process** | Fully native | L | Breaks ADR-002 (Rust everywhere): a second language and build system. |

My lean: **1 for the MVP, then 2.** If design polish matters more than staying in Rust, 4 is a strong contender. I'd avoid 5.

## 8. Shipping on Windows

ADR-025 still says "personal use, unsigned, no installer". That no longer matches the project: the Mac build is a signed, notarized public download. Windows needs the equivalent:

- **Installer:** a per-user installer (no admin) into `%LOCALAPPDATA%\Programs\Focal`, registering the URL scheme, Run key and Start-menu shortcut, with an uninstaller that removes all of them. Candidates: Inno Setup, WiX via `cargo-wix` (MSI), or MSIX. MSIX gives package identity, which may matter for the capture border in Tier B, but it complicates the `focal` CLI on PATH and the registry registrations. Publish `Focal-Setup.exe` to GitHub releases, and add a winget manifest later.
- **Code signing:** unsigned builds get the SmartScreen "Windows protected your PC" screen. Microsoft's cheap route, Azure Artifact Signing, is open to **individual** developers only in the US and Canada (organisations: US, Canada, EU, UK) ([Microsoft Learn](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)). Elsewhere, the usual route is an OV certificate from a CA, which costs money each year and now needs a hardware or cloud key. Either way, SmartScreen reputation builds up with downloads; signing doesn't remove the warning on day one. **Decide who signs:** you personally, or an organisation.
- **CI:** add GitHub Actions now, independent of the port: `cargo test -p focal-core` on `windows-latest` and `macos-latest`, plus `cargo build` for the whole workspace on both. This catches Mac assumptions creeping into the core.
- **Site:** pick the download by OS, update the "coming soon" copy, and have `/api/release` and the changelog cover two assets.
- **Updates:** the current approach ("Check for Updates" opens the changelog page) works unchanged on Windows.

## 9. What you need

- **A Windows 11 22H2+ machine.** This WSL2 host is one, but Focal must be built and run **on the Windows side**, not inside WSL: rustup with the `x86_64-pc-windows-msvc` toolchain, plus Visual Studio Build Tools (C++ workload + Windows SDK). Arm64 Windows (Snapdragon laptops) is a second target to consider.
- For testing (docs/11): two monitors with different scaling, a laptop for Battery Saver, an admin terminal, a game, and ideally a Windows 11 VM for clean-install tests.
- A signing decision (§8).

## 10. Suggested plan

Part-time, about 15–20 h/week, as the roadmap assumes. These are rough estimates; re-plan after the spikes.

| Step | What | Rough time |
|---|---|---|
| 0 | CI on Windows + macOS; core cleanup from §3 | ~1 week |
| 1 | **Spikes.** S6 first (backdrop on a click-through layered window; A vs A′). Then S5 (z-order across Alt-Tab, Snap, virtual desktops, elevated windows, UWP, fullscreen). S7 (capture) can wait. | 1–2 weeks |
| 2 | **MVP:** overlay below the foreground per monitor, blur/tint, fades, ignore list (Explorer), tray icon + menu, hotkeys, launch at login, sleep/lock/DPI/display rebuild, fullscreen-game suspend, `focal://` + CLI over a named pipe, per-user installer | 3–5 weeks |
| 3 | **Parity:** textures, gradient, dark look, cursor reveal, shake/peek/Corner Peek, desktop click, app-wide focus, groups, pins (holes), Narrator support, settings flyout | 6–10 weeks |
| 4 | Optional: Tier B capture (blur slider, true graduated blur), taskbar auto-hide, file-drag hide | 3–5 weeks |

So: **a usable Windows beta about 1.5–2 months in, and rough feature parity about 3–4 months in**, at that pace. The spikes in step 1 can move these numbers a lot, in either direction.

## 11. Decisions (made 2026-12-07)

1. **Blur:** the proof of concept may differ from the Mac's, but matching it is strongly preferred. Spike both A′ and B (§5), and keep the blur slider if either delivers it at an acceptable cost.
2. **Settings UI:** a normal settings **window** with every setting, not a tray flyout. Option 2 (Slint, `fluent` style) is the default way to build it, unless the spike shows a reason not to.
3. **Signing:** deferred until the full build. The beta ships unsigned, and the SmartScreen warning is expected.
4. **Windows 11 only** (22H2+).
5. **Ship a beta first** (step 2 in §10), then work towards parity.
