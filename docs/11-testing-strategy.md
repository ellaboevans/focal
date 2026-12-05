# 11: Testing strategy

Overlay apps fail in the seams: z-order, multi-display, sleep, Spaces and desktops, DPI. Testing therefore weights the environment matrix and scripted manual scenarios more heavily than conventional unit tests.

## 11.1 Layers
1. **Core unit tests** (fast, run on every change): state machine transitions; rules engine (ignore, groups, app-wide, pins); render planner (state + focus model → plan) using table-driven cases; settings validation and migration; URL and CLI parsing.
2. **Gesture tests with recorded traces**: a recorder tool saves pointer samples (timestamped positions) of real shakes, normal fast movements, drawing, gaming flicks and corner flicks. The detector is replayed against the corpus and scored for true and false positives at each sensitivity level. Thresholds are set to meet the S8 criteria. This is how Monocle's two rounds of post-release sensitivity fixes (3.0.1 and 3.0.2) could have been avoided.
3. **Adapter integration tests** (per OS, semi-automated): launch test windows from a harness app (solid colours with known patterns), toggle focus programmatically, take screenshots, and assert that the focused window's pixels match the reference exactly while the background differs (blurred). Screenshots in tests need capture permission on the test machine only, not in the product.
4. **Scripted manual scenarios** (checklist before each release, about 20 minutes per OS):
   - Switch apps with the app switcher (Cmd-Tab / Alt-Tab) 20 times quickly. The foreground must always be sharp.
   - Drag and resize the focused window across displays.
   - Unplug and replug an external display while on; close the laptop lid with an external display attached.
   - Sleep, wake and lock the screen while on.
   - Switch Spaces or virtual desktops; enter a fullscreen app.
   - Open context menus, popovers, sheets and save dialogs in the focused app.
   - Drag a file from Finder/Explorer to another app.
   - Click the wallpaper.
   - Mac: Stage Manager on/off; "Displays have separate Spaces" on/off; Reduce Transparency on/off; light/dark switch.
   - Windows: Battery Saver on; Transparency effects off; elevated window (admin terminal) foreground; UAC prompt; fullscreen game; Snap layouts; Start menu and Win+Tab.
   - Screen-share in a video-call app: the overlay should be visible to viewers by default.
5. **Performance runs**: a 10-minute idle run and a 10-minute "switch every 2 seconds" run, recording CPU, GPU and energy impact (Activity Monitor energy column / Windows Task Manager GPU engine + power usage). The ADR-024 budget must hold.

## 11.2 Environment matrix
| Platform | Versions | Displays | Scales |
|---|---|---|---|
| macOS | 14.6, 15.x, 26.x | Built-in only; built-in + 1 external; 2 externals in clamshell | Retina 2×, non-Retina 1× external |
| Windows | 11 22H2+, 11 latest; (10 22H2 only if ADR-007 is amended) | 1, 2 and 3 monitors | 100%, 150% and mixed DPI |

## 11.3 Regression hot-list (from Monocle's changelog)
Every item below caused a Monocle bug at some point, so each is a permanent regression test: only one display blurs; flicker switching modes; launch-at-login state wrong; grain stripes; blur breaking with hidden desktop icons; desktop-click reveal; multi-monitor after hot-plug; sleep/wake/lock; Stage Manager fade on the right side; Dock/menu-bar auto-hide restore.
