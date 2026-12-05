# 09: Roadmap

Estimates assume one experienced developer working part-time (about 15–20 h/week). They are rough and should be re-planned after Phase 0.

## Phase 0: De-risking spikes (1–2 weeks)
Each spike answers one question with a throwaway prototype and a short written result. Spike code is not product code.

| # | Spike | Question | Success criterion |
|---|---|---|---|
| S1 | macOS material overlay | Does a click-through, all-Spaces overlay with the system behind-window material blur other apps' windows on macOS 14, 15 and 26 without any permission prompt? | Visible blur of a Safari window behind it; zero TCC prompts |
| S2 | macOS cut-out mask | Can we mask a rounded-rect hole at the frontmost window's bounds (from the window list) and keep it in sync during drags? | Hole tracks a dragged window with ≤1 frame visible lag at 60 Hz, CPU < 5% while dragging |
| S3 | macOS blur radius and saturation | Can the material's internal blur radius and saturation be adjusted, and does it survive a Space switch and appearance change? | Radius 0–max adjustable; saturation 0 gives grayscale; documented fallback if not |
| S4 | macOS order-relative alternative | Does ordering our overlay relative to another app's window number work on current macOS? | Yes/no with evidence. If yes, it becomes an alternative strategy (ADR-003). |
| S5 | Windows z-order insertion | Does inserting a non-topmost overlay directly below the foreground window hold across Alt-Tab, Snap, virtual desktops, elevated windows and UWP frame hosts? | Foreground always sharp across a 30-step manual script |
| S6 | Windows Acrylic backdrop | Does the transient-window backdrop on a full-monitor, click-through, no-activate overlay blur the windows beneath it? What does it look like with Battery Saver or Transparency off? | Visual capture of blur; fallback path triggers correctly |
| S7 | Windows Tier B | Capture → blur → present loop with the overlay excluded from capture; CPU/GPU cost at 4K60 | < 8% GPU on a mid-range iGPU at quarter-resolution blur |
| S8 | Shake detector | Record 50 natural shakes and 50 non-shake fast movements; tune thresholds | ≥ 95% true positive, ≤ 1 false positive per hour of normal use |
| S9 | Rust UI/shell feasibility | objc2 status item + settings window; windows-rs tray + settings window | Both shells show a menu and a basic settings pane |

## Phase 1: macOS MVP (2–3 weeks)
P0 features: overlay with blur and blur-free; tint; per-screen multi-display; focus tracking; ignored apps (Finder excluded by default); toggle hotkey; menu-bar toggle and menu; launch at login; hot-plug, sleep and wake rebuild; settings file with hot reload.
**Exit criteria**: daily-driven for 3 days without a "stuck overlay" or a lost blur; idle CPU < 2% with blur on.

## Phase 2: Windows Tier A MVP (2–3 weeks)
Same P0 set on Windows 11 22H2+: Acrylic overlay below the foreground window, tint, per-monitor overlays, foreground hook, ignore list (Explorer desktop bypass), tray icon, hotkey, login item, power/DPI/display rebuild, fullscreen-game suspend.
**Exit criteria**: as for Phase 1, plus no interference with games, UAC prompts or the Start menu.

## Phase 3: Parity features (3–4 weeks, both platforms)
Ambient/Deep modes with gradient mask; fade and window-to-window transitions; shake toggle + Shift-shake peek + sensitivity + per-action off; corner peek; hover-unblur (from DeskBlur); App Groups; App-wide focus; Global display mode; desktop-click reveal; file-drag hide; opacity and fade timing; grain; Reduce Transparency, Battery Saver and Transparency-off fallbacks; URL scheme + CLI with JSON status; settings UI (all panes).

## Phase 4: Advanced effects and polish (2–3 weeks)
macOS: custom radius and monochrome (flagged); Stage Manager strip handling; "separate Spaces" handling; Dock/menu-bar auto-hide (Automation).
Windows: Tier B renderer (custom radius, monochrome); taskbar auto-hide; optional Win 10 accent-policy fallback.
Both: cursor reveal effect; profiles and Light/Dark auto-switch; "dim displays without keyboard focus".

## Phase 5: Extras (optional)
Focus-mode / Focus-session integration; pinned windows; per-app effect overrides; scheduled focus blocks; Raycast/PowerToys Run wrappers; screen-share-aware mode.

## Milestones summary
| Milestone | Cumulative time |
|---|---|
| Spikes complete, ADRs confirmed or amended | ~2 weeks |
| macOS MVP daily driver | ~5 weeks |
| Windows MVP daily driver | ~8 weeks |
| Parity on both | ~12 weeks |
| Advanced effects | ~15 weeks |

## Definition of done (every feature)
- Works on every supported OS version in the test matrix (doc 11).
- Survives display hot-plug, sleep and wake, and a Space or desktop switch without a stuck overlay.
- Reachable by hotkey or gesture, tray/menu, URL and CLI where it makes sense.
- Has a setting with a sensible default, persisted and hot-reloaded.
- Stays within the performance budget (ADR-024).
