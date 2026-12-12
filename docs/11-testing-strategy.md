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
5. **Guest Lock escape checklist** (macOS, before each release; ADR-038, spike S11). Lock to one window with ⌃⌥⌘L, then to two windows from the panel's Guest Lock card, once Basic and once Strict. Run with `FOCAL_LOG=debug` and keep the log. Each item should end with the guest still in the locked windows, or at the system's lock screen:
   - The look is Focal's blur, with the locked windows sharp; the Dock is dimmed. Click the desktop, the Dock and other apps' windows: the Touch ID or password prompt appears; Cancel leaves you in the locked windows. The menu bar, its items and Control Center still work; an app opened from them is sent away at once and brings the prompt.
   - Cmd-Tab and Mission Control (keys and swipes) to other apps, with two locked windows overlapping. Basic: the app disappears at once, the prompt appears, and the locked windows stay whole behind it (no part of them blurred); Touch ID unlocks and brings that app forward; Cancel leaves the locked windows (`guest lock: … came forward`, `hid it`, `asking for the owner`). Strict: they don't open.
   - Swipe to another desktop (three or four fingers, and Ctrl-arrow). Basic: the slide looks as it does when not locked, with no black screen; the new desktop is blurred when it lands; the prompt appears; Cancel slides back to the locked windows. Strict: the swipe doesn't happen (check the `Dock gesture events` count in the log when the lock ends).
   - Cmd-Space, Cmd-Shift-3/4/5, Cmd-Opt-Esc and the locked app's Cmd-N/T/O/W/Q. Strict: none acts. Globe-C (Control Center) still works. Then the same with a password field focused (Secure Input): note what gets through.
   - Type `focal://quit` and `focal://off` in a locked browser; run `focal unpin all` and `focal quit` in a locked terminal; use a paired phone. All refused.
   - Edit the settings file during the lock: the change applies when the lock ends.
   - Open Mission Control slowly with three fingers, and close it: the blur leaves and comes back with Mission Control's own animation, with no hole jumping or blink. Open it and pick another app's window: it is hidden when Mission Control closes, and the holes are where the locked windows are.
   - Click outside the locked windows a few times: the blur stays.
   - Drag and resize a locked window; open a sheet or a second window in it (blurred, can't be clicked). Close a locked window: its place is covered and the lock stays on.
   - Plug in or unplug a display; sleep and wake; close and open the lid.
   - Unlock with Touch ID, with the password (one wrong try first), with Cancel (stays locked), and by locking the Mac and signing back in. Every hidden app comes back.
   - Time limit 30 min (or edit `time_limit = 1`): when it runs out, the locked windows are blurred too.
   - Quit Focal from Activity Monitor during a lock, and `kill -9` it: the Mac goes to the login screen, and after signing in the hidden apps are back.
   - A Mac with no login password: Lock does nothing and says why.
   - Browser: choose a Chrome window, **Open a Guest Window**; the Guest window replaces it in the card.
   - VoiceOver: the panel's Guest Lock card and Focal's menu-bar icon ("Locked to a window") read sensibly; Reduce Transparency (the blur turns to a tint) and Increase Contrast.
6. **Performance runs**: a 10-minute idle run and a 10-minute "switch every 2 seconds" run, recording CPU, GPU and energy impact (Activity Monitor energy column / Windows Task Manager GPU engine + power usage). The ADR-024 budget must hold.

## 11.2 Environment matrix
| Platform | Versions | Displays | Scales |
|---|---|---|---|
| macOS | 14.6, 15.x, 26.x | Built-in only; built-in + 1 external; 2 externals in clamshell | Retina 2×, non-Retina 1× external |
| Windows | 11 22H2+, 11 latest; (10 22H2 only if ADR-007 is amended) | 1, 2 and 3 monitors | 100%, 150% and mixed DPI |

## 11.3 Regression hot-list (from Monocle's changelog)
Every item below caused a Monocle bug at some point, so each is a permanent regression test: only one display blurs; flicker switching modes; launch-at-login state wrong; grain stripes; blur breaking with hidden desktop icons; desktop-click reveal; multi-monitor after hot-plug; sleep/wake/lock; Stage Manager fade on the right side; Dock/menu-bar auto-hide restore.
