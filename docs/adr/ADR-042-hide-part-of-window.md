# ADR-042: Hide part of a window

- **Status**: Proposed (built on macOS in #90 and on Windows in #91; run by the owner on both)
- **Date**: 2026-12-19

## Context
Some apps show something private in a fixed place: a list of chats, an inbox, an account name. People want the rest of the window, and the blur doesn't help, because it keeps the window in use sharp. They asked to keep just that part blurred, whether the blur is on or off.

## Options considered
1. **Blur the region inside the window's own pixels.** Not possible without injecting into other apps, which Focal never does.
2. **A small blur window of Focal's over each box, ordered directly above the window it covers,** the way the blur is ordered directly below the window in use (ADR-003), the other way up, as Guest Lock's browser catchers already are (#71).
3. **Topmost patches.** Simpler to place, but they'd float over every other window, including ones in front of the covered window.

## Decision
Option 2.
- **What is drawn:** each box is a patch of the look's blur, tint and texture, never lighter than a blur of 60 and always opaque, so a weak look still hides text. A box crossing two displays is drawn as one piece per display (ADR-013).
- **Placement:** directly above its window, so a window in front still covers it, and click-through. It follows moves and resizes and goes when the window is minimised, hidden or on another Space. While a covered window moves, its patches are moved to where the window will be a frame on: per display frame on the Mac (a `CADisplayLink`, covered windows only), from the window's own location events on Windows. A look ten times a second handles order and windows coming and going, and only runs while an app with hidden parts is open.
- **Drawing:** a layer that dims everything but the window in front; drag a box, Delete removes the one under the pointer, Escape, Return or **Done** finishes. On the Mac it's a non-activating panel, so the app stays in front (ADR-033). It's refused during a guest lock, under the curtain and over Focal's own windows.
- **Storage:** `[[hidden]]` tables per app (bundle ID on the Mac, program file name on Windows, as ignored apps are). Each box holds two of `left`/`right`/`width` and two of `top`/`bottom`/`height`, in points from the nearest edge or as a share of the window (`"35%"`), so it survives resizing. On Windows the points are device-independent pixels of the window's display. Nothing else: no titles, text or pictures. Older versions ignore the tables and keep them when they save.
- **Not part of the focus effect:** boxes show with the blur on or off, and in captures whatever `show_in_captures` says (ADR-027), since they keep part of a window private. The curtain and a guest lock cover them anyway.
- **Control:** the menu and tray, the Mac's panel, an optional shortcut (`hide_part`), More settings › Hidden Parts (Mac) or Settings › Apps › Hidden parts (Windows), and `focal hide-part`, `focal hidden list` and `focal hidden clear [app]`. A `focal://` link can't clear them, phones can't touch them, and a guest lock refuses all three.

## Consequences
- The covered app is never touched, and no permission is needed.
- A patch can be a frame behind at a box's edge while the window moves, and a window that opens, is raised by keyboard or moves without the mouse can show a hidden part for about a tenth of a second.
- Always-on-top windows of the app aren't covered. Sharing or capturing a single window doesn't include its patches; sharing the whole screen does.
- On the Mac, Mission Control and App Exposé show hidden parts sharp: the system hides Focal's windows there. On Windows, Microsoft Store apps all run in `ApplicationFrameHost.exe`, so they share one set of boxes.

## Revisit when
- People want Mission Control covered while an app with hidden parts is open (as it is while presenting or under the curtain), accepting that Mission Control would then be blank.
- Boxes are wanted per window, or tied to what a window shows rather than its edges.
