# ADR-040: A privacy curtain that hides everything with one shortcut

- **Status**: Proposed (built on macOS and Windows in #76 and #77; run by the owner on both)
- **Date**: 2026-12-16

## Context
Someone walks up behind you. The normal blur keeps the window you're using sharp, which is exactly the window they shouldn't see. Guest Lock (ADR-038) hides everything outside the locked windows, but it needs Touch ID or Windows Hello to end and is meant for handing the computer over, not for a few seconds of privacy. People asked for one key that hides the whole screen and the same key to bring it back.

## Options considered
1. **Turn the blur on and make it full-screen** with a preset. It still leaves the window in use sharp, and a peek, a shake or a click on the desktop would open it.
2. **A Guest Lock with no windows.** Already what an expired lock draws, but it needs the owner to end it and starts the lock's watchdog, click catchers and fail-closed helper.
3. **A curtain: its own state in the engine,** drawn like a lock with nothing locked, but with no unlock prompt and none of the lock's machinery.

## Decision
Option 3.
- **State.** `Command::Curtain(Switch)` in the core engine, with its own plan, `plan::plan_curtain`: every display fully covered, in front of every window, no holes, in the lock's look (full opacity, no gradient, a minimum blur). It is never saved, so a restart starts with it down. `focal status` reports `"curtain": true`.
- **Up at once, down as usual.** It comes up with no fade and no sweep, whatever the settings say (`controller::transition`); it comes down with the normal fade or sweep.
- **Nothing opens it but lifting it.** Peek, Corner Peek, shake-peek, a click on the desktop and a file drag are refused; Mission Control and display changes don't lift it. Only sleep and an inactive session hide it.
- **Not with a lock.** A guest lock refuses it, and a lock can't start under it.
- **Placement.** `Plan::curtain` and `Plan::on_top` tell the adapters to put the blur in front of every window. Before, they inferred that from "a lock is on", which also changes Mission Control behaviour on the Mac and click catching on Windows; the curtain must not get those.
- **macOS.** The blur stays an ordinary-level window (S11: a raised blur goes dead when a desktop slides), so the menu bar, the Dock and always-on-top windows stay above it. Clicks pass through, as it is not a lock: a window that comes forward is covered again by the next of ten looks a second (`CURTAIN_WATCH`). Mission Control draws every window over the blur, so while the curtain is up it is covered by an opaque window above it (`Plan::cover_mission_control`, `mc_cover.rs`; added with Presenter Mode, ADR-027).
- **Windows.** While it is up the overlays go `HWND_TOPMOST`, so the taskbar and full-screen windows are covered, and open menus are raised back above it so the tray's **Show Everything** stays usable. Task View is drawn above even topmost windows, so it can't be covered: while the curtain is up (or Presenter Mode is on), the keyboard filter drops Win+Tab, and Task View opened from the taskbar or a swipe is sent Esc as it comes to the front (#85).
- **Ways in.** `ctrl+alt+cmd+h` on the Mac and `ctrl+alt+shift+h` on Windows (`[hotkeys] curtain`, added to older settings files by default), Hide Everything in the menu, a panel tile on the Mac, a phone tile, `focal curtain on|off|toggle` and `focal://curtain/toggle`.

## Consequences
- One key hides everything and the same key brings it back, with no password: it is privacy from a glance, not a lock. Anyone at the keyboard can lift it.
- On the Mac, the menu bar, the Dock, notifications and picture-in-picture windows stay visible above it. On Windows, Start, Alt+Tab, notifications and Windows Hello prompts do; Task View opened from the taskbar or a swipe shows for a moment before it is closed.
- A window that comes forward shows for up to about 0.1 s before the curtain is back in front of it.
- With Reduce Transparency on (Mac), the curtain is a tint, not a blur, so text behind it can still be read.
- Plain shake-to-toggle still switches the blur underneath; it doesn't open the curtain.

## Revisit when
- People want it to lock as well (then it is a Guest Lock with no windows, ADR-038).
- Windows' Task View or the Mac's Mission Control turn out to leak in a way the cover and the Esc don't catch.
