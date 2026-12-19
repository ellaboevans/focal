# ADR-043: Focus sessions, the blur on for a set time

- **Status**: Proposed
- **Date**: 2026-12-19

## Context
People turn the blur on to get something done and then forget it's on, or want a clear stretch of work with an end they don't have to watch for. They asked for "the blur for 25 minutes": on now, gone by itself later, with a sign that the time is up.

Focus apps tend to grow statistics, history and streaks. Focal stays small: a session is the blur, a time and an end.

## Options considered
1. **A timer in each adapter.** Each platform would decide what "ended" and "asleep" mean, twice, and none of it could be tested without the app.
2. **A timer in the core on the engine's clock**, the one Guest Lock's time limit already runs on (ADR-038). The adapter only feeds the clock and carries out what the engine says.
3. **A session as a saved look switched on and off by the clock.** Applying a look writes the settings file (ADR-041), so a crash or a quit in the middle would leave the session's look as the person's own.

## Decision
Option 2.
- **Starting:** "Focus for" 15, 25 or 50 minutes, or Custom… (1 to 480). From the menu and tray, the Mac's glass panel, the phone remote, `focal focus [minutes]` (25 if none is given) and `focal://focus/<minutes>`. The blur comes on, and a peek in progress ends. Starting again during a session starts the time again with the new length; what comes back at the end is still what was there before the first. Turning Presenter Mode on ends a session first, so what it keeps from before is what was there before the session. Refused during a guest lock and while presenting (Presenter Mode already holds the blur on, and its look). Under the curtain it starts: the curtain stays up, and the session goes on after it comes down.
- **A look for sessions (optional):** `[focus] look` names a saved look (Settings offers it only when there are saved looks). During a session it is *drawn*, never applied: the settings and the file keep the person's own look, so nothing about the session is written and a quit or crash can't leave it behind. Changing the look during a session (a slider, another look, Presenter Mode) is taken as the person taking over: the session's look goes and theirs shows, and the session goes on. A look that has been deleted or renamed is ignored.
- **The clock:** the engine's (`Engine::tick`), as Guest Lock's time limit. The adapters' clock now **counts sleep** (macOS: `CLOCK_MONOTONIC`, not `Instant`'s `CLOCK_UPTIME_RAW`, which stops while the Mac sleeps; Windows: `QueryInterruptTime`). So a session ends at its time whether the computer was awake or not.
- **Ending when the time is up:** the usual fade back to what was there before the session (the blur on or off, and the look), a soft system sound (`[focus] sound`, on by default), and a notification, "Focus session done": on the Mac a card of Focal's under the menu-bar icon (below), on Windows a tray notification. A session whose time ran out while the computer was asleep, the session was switched out, or that the clock noticed more than 5 s late, ends **quietly** on waking: the same fade, no sound and no notification.
- **Ending early:** End Session (the menu, the panel, the phone, `focal focus stop`, `focal://focus/stop`) puts back what was there before, with no sound and no notification.
- **Turning the blur off during a session** (the shortcut, a shake, the menu or the panel's power button) asks, once, in Focal's own non-activating glass (ADR-033) under the menu-bar icon: "End your focus session?" with **Keep Focusing** and **End Session**. While it shows, more of the same don't ask again. It goes by itself after 10 s as Keep Focusing. End Session ends the session and turns the blur off, which is what was asked. From the command line, a URL or a phone nobody is there to ask: `off` ends the session and turns the blur off. On Windows the question is a small topmost, non-activating window of the same words.
- **Shown during a session:** the menu's first line, "Focusing · 18 min left", and End Session under it; the menu-bar icon drawn with a thin ring that empties as the time goes (on the Mac); the minutes next to the icon (`[focus] menu_bar_minutes`, off by default; on Windows a small tag drawn on the tray icon, whose tooltip always has them); the panel's Focus tile (with **Look During Sessions** in its menu and the menu bar's, Mac; Settings › Saved looks, Windows); a card on the phone; and `focus` in `focal status` (`{"minutes": 25, "seconds_left": 1092}`, or `null`).
- **Saved:** the settings only: `[focus] look`, `sound` and `menu_bar_minutes`, written only on macOS and Windows. Nothing about a session: no statistics, history or streaks, and a restart starts with none.
- **Guest Lock:** refuses starting and ending a session (as every settings change), and its blur covers everything anyway. A session's time running out during a lock ends it underneath, quietly; the lock is unchanged.

## Consequences
- The timer and its rules are in `focal_core::focus` and the engine, and are unit-tested there (starting, stopping, ending across sleep, putting back the look).
- **Guest Lock's time limit now counts sleep too** (amends ADR-038): a lock with 30 minutes left that sleeps for an hour is covered on waking. Time running out locks more, never less, so this errs the safe way.
- The look during a session is not "in use" in the looks menu: that menu shows the person's own look, which is what Update and Save act on.
- **On the Mac, "Focus session done" is Focal's own glass card, not Notification Center.** Focal is `LSBackgroundOnly`, so it never activates, not even at launch (ADR-033). macOS doesn't let background-only apps post notifications: `UNUserNotificationCenter` refuses the request ("Notifications are not allowed for this application") without asking, and Focal never appears in System Settings › Notifications, so there is no permission to ask for. Making Focal a UI-element app would bring back the focus stealing at launch that S2 found. The card sits under the menu-bar icon in the panel's style, never becomes key, goes away when clicked or after 8 s, and is read out by VoiceOver. It isn't in Notification Center's history, and it doesn't show on another Mac or a phone.
- **Do Not Disturb is left alone.** Neither macOS nor Windows has a public way for an app to turn Focus or Do Not Disturb on and off; doing it through private interfaces would break between releases.

## Revisit when
- People want a session to carry other settings than a look (ignored apps, Hide Everything).
- People ask for sessions that repeat (work and break), which would need more than one length and is the start of the features this ADR leaves out.
