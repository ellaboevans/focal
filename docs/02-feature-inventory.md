# 02: Complete feature inventory

Every feature I found, with where it came from, when it appeared, how confident I am, and a **priority for our personal build**:
- **P0**: MVP; without it the product doesn't exist.
- **P1**: needed for a daily-driver experience on par with Monocle.
- **P2**: nice to have.
- **Skip**: not needed for personal use.

"Ver." is the Monocle version that introduced or last changed the feature. "Win" gives Windows feasibility: ✅ straightforward, 🟡 possible with caveats, 🔶 needs the Tier B capture renderer, ⛔ not applicable.

## A. Core focus effect

| ID | Feature | Details | Ver. | Conf. | Priority | Win |
|---|---|---|---|---|---|---|
| F01 | **Blur all but the active window** | Background windows, desktop and wallpaper are blurred; the focused window stays crisp. | 1.0 | Confirmed | P0 | ✅ (Acrylic) |
| F02 | **Focus modes: Ambient vs Deep** | *Ambient* = "gradient overlay" (peripheral context, you can glance at other windows). *Deep* = "fullscreen overlay" (everything else fully obscured). Switch with ⌃⌥⌘M, URL `mode/toggle\|ambient\|deep`; a third-party source says Shift-click on the menu-bar icon also switches. | 1.0–1.1 | Confirmed | P1 | ✅ |
| F03 | **Custom blur radius** | Slider. Scripting range 0–100. Developer: "hacked NSVisualEffectView… Apple doesn't expose this". | 3.0 | Confirmed | P1 | 🔶 (Acrylic radius is fixed) |
| F04 | **Tint** | Presets: system accent ("As System"), blue, purple, pink, red, orange, yellow, green, graphite, black; custom hex `RRGGBB`; tint opacity 0–100. | 3.0 / 3.5.1 | Confirmed | P0 | ✅ |
| F05 | **Grain** | Film-grain noise over the background, 0–100. 1.1.1 fixed repeating stripe patterns (so it is a tiled/procedural texture). | 1.1 | Confirmed | P2 | ✅ (static noise layer) |
| F06 | **Monochrome / grayscale** | Background windows in black and white; on/off plus intensity 0–100. | 3.0 / 3.5.1 | Confirmed | P1 | 🔶 |
| F07 | **Blur-free mode** | Turns blur off and keeps tint, grain and monochrome, for a "classic dimmed look" (HazeOver-like). | 3.5 | Confirmed | P0 (cheapest mode; also the fallback) | ✅ |
| F08 | **Overlay opacity** | Experimental slider. | 1.1 | Confirmed | P1 | ✅ |
| F09 | **Fade transition timing** | Slider for how fast the overlay fades in and out. | 1.1 | Confirmed | P1 | ✅ |
| F10 | **Window-to-window transitions** | Smooth animated blur change when focus moves between windows (experimental in 2.0). | 2.0 | Confirmed | P1 | ✅ |
| F11 | **Reveal effect: Fade or Cursor** | The overlay appears and disappears either as a fade or "fanning out from the cursor", especially across multiple displays. | 3.5 | Confirmed | P2 | ✅ |
| F12 | **Themes** | Theme picker affecting all Monocle windows (the app's own UI chrome, not the overlay). | 2.0 | Confirmed | Skip | — |

## B. Activation and gestures

| ID | Feature | Details | Ver. | Conf. | Priority | Win |
|---|---|---|---|---|---|---|
| F13 | **Global shortcut: toggle** | Default ⌃⌥⌘F. Function keys F1–F12 allowed (1.1); shortcuts can be cleared with a trash icon (1.1.2). | 1.0 | Confirmed | P0 | ✅ |
| F14 | **Global shortcut: switch mode** | Default ⌃⌥⌘M. | 1.0.2 | Confirmed | P1 | ✅ |
| F15 | **Global shortcut: ignore app** | Default ⌃⌥⌘E (exclude or include the frontmost app). | 1.0.2 | Confirmed | P1 | ✅ |
| F16 | **Global shortcut: toggle controls** | Default ⌃⌥⌘C. The exact meaning is undocumented; probably shows or hides an on-screen controls HUD or the Settings window. | 3.x | Confirmed (name only) | P2 | ✅ |
| F17 | **Global shortcut: Settings window** | Toggles Settings. | 3.0 | Confirmed | P2 | ✅ |
| F18 | **Cursor shake to toggle** | Shake the pointer to turn on; shake again to turn off. | 3.0 | Confirmed | P1 | ✅ |
| F19 | **Shake sensitivity** | Slider from Low to High (3.0.2); sensitivity improvements and **optional modifiers** (3.0.1). | 3.0.1–3.0.2 | Confirmed | P1 | ✅ |
| F20 | **Shift + shake = Peek** | Temporarily reveals the screen; at least 2 s, and continues while the modifier is held (3.5). | 3.0 / 3.5 | Confirmed | P1 | ✅ |
| F21 | **Per-action "Off"** | The Toggle and Peek shake actions can each be disabled separately from the master shake switch. | 3.5 | Confirmed | P1 | ✅ |
| F22 | **Corner Peek** | Flick the cursor into a screen corner for a quick look under the overlay ("Gestures" tile). | 3.5 | Confirmed | P2 | ✅ |
| F23 | **Menu-bar icon** | Status item; left-click action is configurable (open Settings or toggle overlay, 3.0); Control-click acts as right-click (1.0.2); distinct icons for states including **Excluded** and **Gradient** (2.0). | 1.0–3.0 | Confirmed | P0 | ✅ (tray icon) |
| F24 | **Click wallpaper to reveal desktop** | Clicking the desktop reveals it (fixed in 1.1). | 1.1 | Confirmed | P1 | ✅ |

## C. Focus rules

| ID | Feature | Details | Ver. | Conf. | Priority | Win |
|---|---|---|---|---|---|---|
| F25 | **Ignored (excluded) apps** | When an ignored app is frontmost, the overlay is not applied. Picker with Cmd-click multi-select (3.5). **Finder is excluded by default** (1.0.2). "Excluded apps respect screen bounds" (3.0). URL `ignore`, `unignore`, `ignore/toggle`. | 1.0.2–3.5 | Confirmed | P0 | ✅ |
| F26 | **App Groups** | Two or more apps share focus; the whole group stays clear when any member is active (example: "Claude & Xcode"). | 3.5 | Confirmed | P1 | ✅ |
| F27 | **App-wide focus** | Keeps every window of the frontmost app sharp, not only the key window (experimental in 2.0, promoted later). URL `reveal-all/...`. | 2.0 / 3.5.1 | Confirmed | P1 | ✅ |
| F28 | **Rules view** | A settings page grouping exclusions and groups (cleaned up in 1.1.2). | 1.1.2 | Confirmed | P1 | ✅ |

## D. Environment awareness

| ID | Feature | Details | Ver. | Conf. | Priority | Win |
|---|---|---|---|---|---|---|
| F29 | **Multi-display: Per-screen vs Global** | *Per-screen*: each display keeps its own frontmost window sharp. *Global*: overlay anchored to one focus across all screens. Global was removed in 3.0 and restored in 3.5. | 1.1–3.5 | Confirmed | P0 (per-screen) / P1 (global) | ✅ |
| F30 | **Display hot-plug** | Overlays rebuild cleanly when docking, undocking or plugging in displays. | 3.5 | Confirmed | P0 | ✅ |
| F31 | **"Displays have separate Spaces" detection** | Adapts when that macOS setting is off (one Space spans all displays). | 3.5 | Confirmed | P1 | ⛔ (no equivalent) |
| F32 | **Stage Manager support** | Auto-detected; the strip of recent apps stays visible; optional **"Blur Stage Manager"** toggle covers the thumbnails (3.5.1); fixed fade when Stage Manager is on the right (left-aligned Dock). | 3.5 / 3.5.1 | Confirmed | P2 | ⛔ |
| F33 | **Auto-hide Dock and menu bar during focus** | Experimental in 1.1, improved in 3.5. **The only feature that needs a permission (Automation)**. | 1.1 / 3.5 | Confirmed | P2 | ✅ (taskbar auto-hide) |
| F34 | **Hide overlay while dragging files** | Temporarily hides the overlay so drag targets stay visible. | 3.0.1 | Confirmed | P1 | ✅ |
| F35 | **Sleep / wake / screen lock robustness** | Fixed in 3.5. | 3.5 | Confirmed | P0 | ✅ |
| F36 | **Works with hidden desktop icons** | Blur still works when Finder desktop icons are hidden. | 1.1 | Confirmed | P1 | ✅ |
| F37 | **External monitor blur fixes / multi-monitor fix** | Long-standing "only one display blurs" bug fixed in 3.5. | 1.1 / 3.5 | Confirmed | P0 | ✅ |

## E. Automation and integrations

| ID | Feature | Details | Ver. | Conf. | Priority | Win |
|---|---|---|---|---|---|---|
| F38 | **URL scheme** (`monocle://`) | About 26 commands (full list in doc 04). Used from Shell (`open`), AppleScript, Shortcuts, Raycast. Fire-and-forget; nothing is returned. | 3.0 / 3.5 / 3.5.1 | Confirmed | P1 | ✅ (custom protocol + CLI) |
| F39 | **Raycast extension** | Third-party, MIT, 26 no-view commands that call the URL scheme. | Jan 2026 | Confirmed | P2 (comes free with F38) | ✅ (PowerToys Run / Flow Launcher via CLI) |
| F40 | **Homebrew cask** | `brew install --cask monocle-app`. | 3.0 | Confirmed | Skip (personal) | winget/scoop optional |
| F41 | **macOS Focus-mode auto-toggle** | **Not shipped**: tried and "wasn't reliable enough"; in backlog. | — | Confirmed (absent) | P2 (an opportunity for us) | 🟡 (Windows Focus sessions) |

## F. App shell, licensing, privacy

| ID | Feature | Details | Ver. | Conf. | Priority | Win |
|---|---|---|---|---|---|---|
| F42 | **Settings window** | Native look ("rebuilt with native macOS feel", 3.0); tiles such as Gestures and Contact; Cmd+W closes; two-finger swipe dismisses (3.0.1); first-run tooltip (1.0.1); Ideas/Issues button (2.0). | 1.0–3.5 | Confirmed | P1 | ✅ |
| F43 | **Launch at login** | Toggle (state bug fixed in 3.0.3). | ≤3.0.3 | Confirmed | P0 | ✅ |
| F44 | **Updates** | Sparkle appcast, "Check for Updates" command. | 1.x | Confirmed | Skip (personal) | — |
| F45 | **Licensing** | Gumroad key, 7-day trial, seats, reset, multi-profile. | 1.0–3.5 | Confirmed | Skip | — |
| F46 | **Before/after GIF generator** | Experimental desktop "setup sharing" tool; **removed** in 3.0.3. | 2.0 → removed | Confirmed | Skip | — |
| F47 | **Zero permissions for the core feature** | No Screen Recording, no Accessibility: "macOS draws the blur itself". | 1.0 | Confirmed | P0 (design goal) | 🟡 (Tier A yes; Tier B uses capture) |
| F48 | **No analytics** | Network only for licence (Gumroad) and updates (heyiam.dk). | — | Confirmed | P0 (we make no network calls at all) | ✅ |
| F49 | **Reduce Transparency behaviour** | With macOS Reduce Transparency on, the system material renders gray instead of blur. | — | Corroborated | P1 (detect and fall back to blur-free) | ✅ (Windows "Transparency effects" / Battery Saver) |
| F50 | **Performance** | About 1.8% CPU idle with blur on (M3); 0% when off; "rebuilt blur rendering" and "improved idle CPU" in 3.5. | 3.0 / 3.5 | Confirmed | P0 (budget, see ADR-024) | ✅ |

## Count by priority (our build)
- **P0** (MVP): F01, F04, F07, F13, F23, F25, F29 (per-screen), F30, F35, F37, F43, F47, F48, F50
- **P1** (parity): F02, F03, F06, F08, F09, F10, F14, F15, F18, F19, F20, F21, F24, F26, F27, F28, F29 (global), F31, F34, F36, F38, F42, F49
- **P2**: F05, F11, F16, F17, F22, F32, F33, F39, F41
- **Skip**: F12, F40, F44, F45, F46

## Features we might add (ideas Monocle doesn't have)
- **Focus-mode / Focus-session integration** (macOS Focus filters, Windows Focus sessions). Monocle tried this and did not ship it.
- **Per-app effect profiles** (for example, more blur when the terminal is focused).
- **Scheduled or time-boxed focus** (a Pomodoro-style timer that toggles the overlay).
- **CLI with state read-back** (`status` returns JSON). Monocle's URL scheme is fire-and-forget only.
- **Screen-share-aware mode** (auto-on when a meeting app starts sharing).
- **Window-level pinning** (pin a specific window, not a whole app, into the focus set). PowerDimmer has a version of this.
