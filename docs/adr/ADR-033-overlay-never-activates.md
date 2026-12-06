# ADR-033: The overlay process never activates (Prohibited activation policy)

- **Status**: Accepted (S2, S9): Prohibited overlay process, status item in it. Settings as a separate helper app is superseded by ADR-034 (a non-activating panel in this process)
- **Date**: 2026-12-05

## Context
Spike S2 found that a process with the **Accessory** activation policy still becomes the frontmost application when launched. It takes keyboard focus from the user's app, and "the frontmost app's window" then resolves to the overlay app itself. Calling `deactivate()` right after launch did not hand focus back. With the **Prohibited** policy the process never becomes frontmost, and its borderless, click-through overlay windows still render on every display (verified on macOS 27.2.1). S1's empty menu bar had the same cause.

Focus stealing is unacceptable for this product. The tool exists so you can keep working in the focused window.

## Options considered
1. **Prohibited for the overlay process.** Never activates, no Dock icon, no menu bar. Cons: it cannot show an interactive, key-taking window (Settings) without changing policy, and whether a Prohibited app can own a menu-bar status item is untested.
2. **Accessory + hand focus back** (reactivate the previous app). Cons: a visible focus flicker, cooperative-activation rules on macOS 14+, and `deactivate()` was shown not to work.
3. **Two processes**: a Prohibited overlay agent, plus a normal (Accessory) process for the menu-bar item and Settings, talking over the ADR-016 IPC channel.

## Decision
The overlay process uses **Prohibited**. The menu-bar item and Settings window are decided in spike S9, between:
- (a) switching the policy to Accessory only while Settings is open, then back to Prohibited, and
- (b) option 3, a separate UI process.

Default lean: **(b)**. It fits ADR-016's IPC design, keeps the always-running process minimal, and means a crash in the settings UI can never leave a stuck overlay.

## Consequences
- Focus detection can trust `frontmostApplication` (it is never us). Keep the own-pid filter as a guard anyway.
- The status item must be tested under Prohibited, and if it doesn't work there it moves to the UI process.
- Windows has no equivalent issue: the overlay uses non-activating, tool-window extended styles (ADR-006).

## Revisit when
- S9 shows the status item and Settings work cleanly with a policy switch in one process. Then (a) is simpler.

## Update after spike S9 (2026-12-05)
S9 tested both options on macOS 27.2.1 (`spikes/menubar-shell/RESULT.md`):
- **The status item works under Prohibited.** It is visible and its menu opens and dispatches actions, and neither the item nor its menu takes focus. The item is drawn by the system outside our process and follows the active display's menu bar.
- **Option (a) works, with drawbacks.**
  - The policy switches back and forth reliably, and focus returns to the previous app by itself in 9–19 ms.
  - But `activate()` is refused under cooperative activation when another app (e.g. Chrome) is frontmost; only the deprecated `activateIgnoringOtherApps(true)` got through.
  - While Settings is up, the menu bar keeps showing the previous app's menus.
  - `NSApp.hide()` hides the overlays too.
- **Option (b) works out of the box.**
  - Window on screen in 0.33–0.38 s (warm). It takes focus by normal launch activation, and focus returns 0–12 ms after it quits.
  - The overlay orders below it like any other app.
  - 23–33 MB physical footprint only while open.
  - It also keeps Slint/winit, which wants to own `NSApplication`, out of the overlay process.

**Decision: (b).** The status item stays in the Prohibited overlay process. Settings is a separate helper app (e.g. `Focal.app/Contents/Helpers/Focal Settings.app`), launched with `NSWorkspace openApplication`, talking to the overlay over ADR-016 IPC. The overlay process never calls `NSApp.hide()`.

The manual check (real clicks) confirmed it: the menu works, and `activate()` is refused **even after a real click** on the status item while another app is frontmost. Option (a) would rely on the deprecated `activateIgnoringOtherApps`.
