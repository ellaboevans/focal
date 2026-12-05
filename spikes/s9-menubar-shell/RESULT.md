# S9 result: menu-bar item and Settings window

**Questions:**
1. Can the overlay process, which runs under the **Prohibited** activation policy so it never takes focus (ADR-033), still show a menu-bar item with a working menu?
2. How should the Settings window be shown?
   - **(a)** switch that process to Accessory while Settings is open, then back
   - **(b)** run Settings as a **separate Slint process** (ADR-019)
3. What does Slint cost (size, start-up, memory), and how does it look?

**Answer:**
1. **Yes.** The status item and its menu work under Prohibited, and neither the item nor its menu takes focus.
2. **Both options work. Choose (b).** (a) runs into macOS's cooperative-activation rules and leaves the menu bar showing another app's menus. (b) behaves like any normal app with no special handling, and keeps the always-running process small and free of UI toolkits.
3. **Slint is fine for this** with the `cupertino` style on macOS:
   - 12.3 MB binary
   - about 0.33–0.38 s from launch to window (warm)
   - 23–33 MB physical footprint, only while Settings is open

Tested 2026-12-05 on macOS 27.2.1 with two displays. Release builds. Run 4 times; the final run passed 24/24 checks. No permissions were needed.

## How the test works
`s9-menubar-shell auto` runs the whole sequence (about 17 s):
- one overlay per display at the normal window level, kept below the focused window as in S4
- a status item "◐ Focal" with the menu Toggle blur / Settings… (a) / Settings… (b) / Quit

Each step checks the frontmost app and the window list. `S9_SNAPSHOT_DIR` captures the screens. Screenshots stay out of git because they show the user's screen.

## Findings: menu-bar item under Prohibited

| Check | Result |
|---|---|
| Status item appears | ✅ `isVisible`, and visible in the screenshot |
| Creating it takes no focus | ✅ The frontmost app is unchanged |
| Where it appears | It follows the **active display's** menu bar: the built-in display in one run, the external display (x = 3194) in another. |
| How it is drawn | **By the system, outside our process.** Its button window has a placeholder number (`0x100000000`) that is not in our window list, so don't check its visibility through the window list. |
| Menu opens | ✅ A menu window (layer 101) belonging to our process appears; the screenshot shows all four items. |
| Opening the menu takes no focus | ✅ The user's app (Ghostty or Chrome) stays frontmost while the menu is open. |
| Menu actions reach our target | ✅ Toggle off: overlays leave the window list in about 280 ms. Toggle on: back in 12–25 ms. |

The menu was opened by the spike (`performClick`) and closed by a timer that also runs in the menu-tracking run-loop mode. A **real click is the manual check below.**

## Findings: Settings option (a), policy switch in the overlay process

Three cycles per run. Each cycle hands focus back differently: natural, cooperative yield, or `hide()`.

| Step | Result |
|---|---|
| `setActivationPolicy(Accessory)` and back to `Prohibited` | ✅ Both return `true`, every time |
| Settings becomes frontmost via `activate()` | ✅ in **2–76 ms** when **Ghostty** (the app that launched us) was frontmost. ❌ **Refused** when **Chrome** was frontmost: macOS 14+ cooperative activation lets a background app activate only with permission. |
| Fallback: deprecated `activateIgnoringOtherApps(true)` | ✅ Took effect within a few ms in every case. It is deprecated, and Apple may stop honouring it. |
| Settings window is key, and sharp (overlays ordered below it) | ✅ Key in 0–16 ms; overlays below it within 8–93 ms |
| Focus returns after closing, "natural" (close the window, then Prohibited) | ✅ Back to the previous app in **9–19 ms**, with no extra calls |
| Focus returns, cooperative (`yieldActivationToApplication` + `activateFromApplication`) | ✅ 11–22 ms. This is Apple's intended macOS 14+ API. |
| Focus returns, `hide()` | ✅ 5–14 ms, **but `hide()` also hides the overlays** (it hides every window of the app). `unhideWithoutActivation()` brings them back without taking focus. **Never call `hide()` in the overlay process.** |
| Overlays survive the policy switches | ✅ Still on screen, and re-settled below the previous app within 0–89 ms |
| Menu bar while Settings (a) is frontmost | ⚠️ It keeps showing the **previous app's menus** (Ghostty's), because Accessory apps don't own the menu bar. Cmd-W, Cmd-Q and Edit shortcuts (copy and paste in text fields) would need custom handling. |

## Findings: Settings option (b), separate Slint process (`spikes/s9-settings-slint`)

| Measure | Result |
|---|---|
| Launch to window on screen | **322–379 ms** warm (Slint itself is ready about 70–100 ms after `main`; the rest is process start). 524 ms once under load. **First launch of a new binary: 0.7–2.2 s** (macOS scans new executables once). |
| Takes focus | ✅ Yes, by normal launch activation, without any activation calls. Frontmost within 1–9 ms of its window appearing. |
| Sharp | ✅ The overlay orders below it like any other app (20–91 ms) |
| Focus returns when it quits | ✅ In **0–12 ms**, with no calls from us |
| Menu bar | Shows the Settings app's own name. With a real bundle and app menu, Cmd-Q, Cmd-W and Edit come for free. |
| Values back to the shell | ✅ Printed on exit (`radius=30.0 tint=20 …`). The product uses ADR-016 IPC for live preview. |
| Binary size | 12.3 MB (stripped, thin LTO; femtovg and software renderers, winit, accessibility) |
| Memory | RSS 93–101 MB, mostly shared system frameworks. **Physical footprint: 33 MB with femtovg, 23 MB with the software renderer** (`SLINT_BACKEND=winit-software`). The shell (overlays + status item) uses 16 MB. |
| Build time | 17 min 41 s cold (mostly downloading and compiling Slint for the first time); about 24 s incremental |
| Look | Default (Fluent-like) style: cyan sliders, clearly not macOS. **`SLINT_STYLE=cupertino`**: segmented tabs, grey sliders with white knobs, blue pop-up button, close to native. Screenshots in the scratchpad only. |

## Why (b)
1. **Activation.** (b) is launched by the user's click and activated as a normal launch. (a) is refused by cooperative activation **even after a real click** (manual check), so it would depend on the deprecated `activateIgnoringOtherApps`.
2. **Menu bar and shortcuts.** (b) gets a normal app menu. (a) leaves another app's menus on screen.
3. **Toolkit isolation.** Slint (through winit) wants to own `NSApplication` and its event loop, and sets its own activation policy. Running it inside the Prohibited overlay process would fight over the same `NSApplication`. (b) avoids that completely.
4. **Robustness and footprint.** A Settings crash can't leave a stuck overlay. The always-running process stays at 16 MB, with no UI toolkit loaded.
5. **Cost:** about 0.35 s to open and a 12 MB helper. That is acceptable for a window opened rarely.

## What this confirms or changes
- **ADR-033 → decide option (b).**
  - The status item stays in the Prohibited overlay process; it works there.
  - Settings is a separate helper app, e.g. `Focal.app/Contents/Helpers/Focal Settings.app`, launched with `NSWorkspace openApplication`.
  - Never call `NSApp.hide()` in the overlay process.
- **ADR-019 confirmed (Slint)**, with these notes:
  - **Choose the style per platform**: `cupertino` on macOS, `fluent` on Windows, set through `slint-build` per target.
  - Add the `#[edition]` attribute that Slint 1.19 now asks for.
  - Consider the software renderer for the Settings window (about 10 MB less memory, possibly a smaller binary; not measured).
  - Pre-warm nothing. 0.35 s is fine.
- **ADR-016**: Settings ↔ overlay IPC is now required, not optional (live preview, "Settings is open" state).
- **ADR-003 / S4**: the focus tracker treats the Settings process like any other app. No special case is needed.

## Not covered here
- Windows: the tray icon and Settings process are part of S5–S7 follow-ups (Slint `fluent` style).
- Slint IME, accessibility (VoiceOver) and a shortcut-recorder control: check when the real Settings UI is built.
- Size of a software-renderer-only build.

## Manual check (run by the user, 2026-12-05)
`s9-menubar-shell manual 120`, with real clicks on **◐ Focal** while working in Chrome:

| Step | Result |
|---|---|
| Menu opens on click; Chrome keeps focus | ✅ |
| Toggle blur | ✅ Off, then on |
| Settings… (b) | ✅ The Slint window had focus **0.8 s** after the click. Focus went back to Chrome when it closed. |
| Settings… (a) | ⚠️ **`activate()` was refused even after a real click** while Chrome was frontmost. The window only came up through the deprecated `activateIgnoringOtherApps(true)` fallback (after the 1 s wait). Focus went back to Chrome about 0.1 s after closing. The window was empty, as intended. |
| Quit | ✅ |

This settles the open question: a click on our status item does **not** give the Prohibited/Accessory process permission to activate under cooperative activation. Option (a) would depend on a deprecated call, which confirms option (b).

To re-run: `spikes/s9-menubar-shell/target/release/s9-menubar-shell manual 120`.
