# S11 result: Guest Lock on macOS

**Question:** do the six things the Guest Lock design leans on (docs/guest-lock-research.md §9) hold on macOS 27?

**Answer: yes for the Basic lock and the fail-closed helper; Strict has checks left.** Run on 2026-12-11, macOS 27.2.1, two displays, release build: automated runs first, then the manual checks by hand, from their terminal logs and what the person running them reported seeing. Each finding says which is which.

| Question | Answer |
|---|---|
| Q1 Barrier | **Yes.** Separate windows around the hole at level 25: 0 leaks, the app in front never changed. |
| Q2 Unlock prompt | **Yes.** It shows for a never-active app, above the barrier, with no activation. |
| Q3 Keyboard filter | **Partly.** Every shortcut tried reached the tap and was dropped; scrolling and pinch still worked. Not tried: Secure Input, the app's own shortcuts. Not confirmed: that no dropped shortcut still acted. |
| Q4 Hiding another app | **Yes.** It works from a never-active app; its return value can't be trusted. |
| Q5 Unlock signal | **Yes.** `com.apple.screenIsUnlocked`. The NSWorkspace session notifications don't fire for the lock screen. |
| Q6 Fail closed | **Yes, with the private call only.** A dead parent is noticed in 30–80 ms. `SACLockScreenImmediate` put the Mac at the login prompt. Sleeping the display did not ask for a password. |

## How it works
One binary, one mode per question (`src/main.rs` lists them). Every mode ends by itself after a set time, with a second timer on another thread as a backstop, so a barrier or a tap can't be left behind.

- **`barrier`** covers every screen at a window level above the Dock and menu bar, except a hole at the window that was in front at the start. Two ways to make the hole: **tiles** (up to four windows around it, nothing over it) and **mask** (one window with a transparent hole, ADR-003). A local event monitor counts the clicks the barrier takes. A global one counts clicks that reach other apps and names what took each one outside the hole: those are leaks. Mouse monitors need no permission.
- **`auth`** asks LocalAuthentication to verify the owner (`deviceOwnerAuthentication`) from a Prohibited-policy app, and logs each change of the app in front and each new window above the normal level, with its level, while the prompt is up.
- **`tap`** installs an active session event tap and drops the lock's shortcut list. It looks at key codes only when Command, Control or Option is held or the key is a function key; plain typing is counted and passed on. It reports Secure Input turning on and off, and the system turning the tap off.
- **`hide`** calls `NSRunningApplication.hide()` on another app and optionally asks a second app to come forward.
- **`session`** logs every candidate "signed back in" signal with its time.
- **`failclosed`** starts a helper that holds the read end of a pipe. The pipe closing without a "clean end" byte means the parent died, and the helper locks the Mac.

## Findings

### 1. The barrier holds at level 25, made of separate windows ✅ (Q1)
`guest-lock layers`: the Dock is at level 20 and the menu bar at 24, so 25 clears both.

`barrier 60` (tiles, level 25), with clicks on the Dock, the menu bar on both displays and elsewhere:

| | |
|---|---|
| Clicks the barrier took | 9 |
| Clicks that reached the locked window | 3 |
| Clicks that reached anything else | **0** |
| Changes of the app in front | 0 |
| Hole updates in 60 s | 194 |

Three `WindowManager` windows appeared at levels 19, 14 and 2, all under the barrier. What they were isn't known (a hot corner or window tiling, at a guess). Nothing appeared above the barrier.

Reported by eye: the hole kept up with the window while it was dragged and resized.

### 2. A transparent hole probably swallows clicks ⚠️ (Q1)
`GL_BARRIER=mask` (one window per screen, a transparent hole): the barrier took 17 clicks. Nine of them, between 14.7 s and 25.0 s, fall in one 300 × 520 pt area in the middle of the second display, which is what clicking inside the terminal would look like. The run was ended with Ctrl-C, so it printed no report, and the terminal's frame wasn't logged: likely, not proven. The feature uses separate windows either way, so hit-testing never depends on transparent pixels (the research doc's worry about Sonoma and 26.3).

The runs at levels 101 and 1000 were ended after a few seconds with almost nothing logged. They say nothing, and level 25 needs nothing from them.

Spike flaw: Ctrl-C skips the report.

### 3. The unlock prompt works from a never-active app ✅ (Q2)
Five runs, each verified:

| Run | Reply after | Prompt | App in front afterwards |
|---|---|---|---|
| Prohibited, no barrier | 6.5 s | `coreautha`, level 1000 | Ghostty |
| Prohibited, barrier at 25 | 10.7 s | `coreautha`, level 1000, above the barrier | Ghostty |
| Accessory, barrier at 25 | 8.5 s | the same | Ghostty |
| Prohibited, asked to activate, barrier at 25 | 9.2 s | the same | Ghostty |
| Prohibited, barrier at 1000 | 3.3 s | `coreautha`, level 1000, level with the barrier | Ghostty |

- The prompt is the system's own window (`coreautha`), at level 1000. It becomes the app in front while it is up, and the app that was in front comes back by itself when it closes. A watchdog must not treat it as an intruder.
- Focal can stay Prohibited (ADR-033): no policy switch, no activation. Under Accessory the spike itself came to the front at launch, as S2 found.
- **The barrier should stay below level 1000.** At 1000 the prompt is level with it, not above. In this run the prompt was still seen and used (reported by eye), but that depends on which window was ordered last.
- Not exercised: Cancel, and a wrong password. `owner.rs` maps LAError −1 to "failed" and everything else to "cancelled" from the documentation, not from a run.

### 4. An event tap sees and drops every shortcut tried ✅, with gaps left ⚠️ (Q3)
`tap 90`, Accessibility granted to the terminal:

- **Seen and dropped:** Cmd-Tab, Cmd-Space, Cmd-Shift-3/4/5, Cmd-Opt-Esc, Ctrl-Up/Down/Left/Right, the Globe key.
- **The Globe key arrives twice:** as a modifier change (key code 63) and as a key event (179). Both were dropped.
- **Gestures:** 2,333 events of type 29 were dropped. Types 30 to 32 never arrived.
- **Media and brightness keys:** 35 system-defined events, passed on as designed. The Mission Control key may be among them: it never showed up as a key event.
- The system never turned the tap off.

Reported by eye: scrolling and pinch still worked in the terminal with type 29 dropped.

Not confirmed, and needed before Strict is built:
- whether any dropped shortcut still acted (the tap returning nothing is not proof the system did nothing), and whether swipes between Spaces stopped: the answer given covered what still worked, not these;
- Secure Input: no password field was focused during the run (0 periods);
- the app's own shortcuts (Cmd-N/T/O/W/Q) weren't pressed.

### 5. `hide()` works, and lies about it ✅ (Q4)
From a Prohibited app, on Notes, twice: `hide()` returned **false** both times, and Notes was hidden a second later both times. When Notes was in front, the app in front before it (Ghostty) came forward by itself. So: call it, ignore the return value, check `isHidden` afterwards.

`activate()` returned true, but its target was already in front both times, so that says nothing about bringing the locked app back.

Later the same day, with a timeline added to the mode (`GL_BACK=activate|open`), on Finder in front with Chrome before it:

| Run | App in front after | Finder hidden after |
|---|---|---|
| hide only | Chrome (the app before), 30 ms | 50 ms; **showing again at 80 ms** |
| hide, and `activate()` on Ghostty (not the app before) | Ghostty, 40 ms | 40 ms |
| hide, and open Ghostty again through the workspace | Ghostty, 30 ms | 50 ms |

- A never-active app can bring forward an app that was not the one before, both ways, in under 50 ms.
- In the first run Finder un-hid itself 30 ms later. It had just been brought forward with `open -a`, which may be why; either way it did not come back to the front.

### 6. `com.apple.screenIsUnlocked` is the sign-in signal ✅ (Q5)
One lock with Ctrl-Cmd-Q and one sign-in:

| Time | Signal |
|---|---|
| 3.5 s | session dictionary: locked = true (polled twice a second) |
| 3.8 s | `com.apple.screenIsLocked` |
| 15.6 s | `com.apple.screenIsUnlocked` |
| 16.0 s | session dictionary: locked = false |

**None of the NSWorkspace notifications fired**, not session resign/become active, not screens sleep/wake. Those are for fast user switching and real sleep. So Focal's `Suspension::SessionInactive` doesn't happen when the screen locks, today.

Both names are undocumented. The feature takes `screenIsUnlocked` as "the owner signed in" only after it has seen `screenIsLocked` during the same lock. Not tried: closing and opening the lid, and a screen saver that ends inside the password delay.

### 7. A dead parent is noticed in 30–80 ms, and the private call locks the Mac ✅ (Q6)
| Run | Parent ended by | Helper acted after | Action's result |
|---|---|---|---|
| `dry --self-kill` | SIGKILL | 25 ms | none (dry) |
| `dry --clean` | a normal end | did nothing, as designed | — |
| `displaysleep --self-kill` | SIGKILL | 78 ms | `pmset displaysleepnow` exit 0 |
| `sac --self-kill` | SIGKILL | 31 ms | `SACLockScreenImmediate` returned 0 |
| `sac` | killed by hand | 30 ms | `SACLockScreenImmediate` returned 0 |
| `sac` | nobody | did nothing, as designed | — |

The helper is in its own session, and outlives the parent and the shell's job.

Reported by eye: after `sac` the Mac was at the login prompt. After `displaysleep`, waking the display asked for no password (finding 8).

### 8. Sleeping the display is not a lock on this Mac ⚠️ (design change)
The helper reads the screen-lock setting before acting: `screenLock delay is 300 seconds`. After `pmset displaysleepnow`, anyone who wakes the display within five minutes is back in with no password, and that is what happened when it was tried. The research doc's first choice for failing closed only works when "require password immediately" is on, and Focal can't set that for the person. Options for ADR-038:
- the private `SACLockScreenImmediate` (it locked the Mac here);
- sleep the display only when the delay is immediate, and say so at the start when it isn't ("if Focal stops, the lock ends");
- ask the owner to turn the setting on as part of Strict.

## ADR implications
- **New ADR-038** (Guest Lock). Built from these results so far: the Basic lock (barrier, system unlock prompt, sign-in fallback, refusing commands).
- **ADR-003:** the barrier is separate windows around the holes, not the cut-out mask (findings 1 and 2).
- **ADR-033** holds: the unlock prompt needs no activation and no policy switch (finding 3).
- **ADR-005:** the holes follow at display rate while a mouse button is down, as S2 recommended for the mask.
- **ADR-009:** Strict needs Accessibility; nothing else in the lock needs a permission (findings 1, 3, 5, 6).
- **Session handling:** the screen locking is not `SessionInactive` (finding 6).

### 9. In the app: the Basic lock works, and Mission Control gets past it ⚠️
The lock built from these results was run once in Focal (debug build, same day). From its log:
- ⌃⌥⌘L started the lock; "Unlock" in the capsule raised the system's prompt, which verified the owner 2.4 s later, and the lock ended with 0 failed attempts.
- **Mission Control opened twice during the lock, and two other apps came to the front.** Basic filters no keys or gestures, so this is expected; the log doesn't say whether it was a key, a swipe, or a click on a window in Mission Control. The plan kept the locked window clear throughout. Whether the barrier stayed up over the other apps wasn't logged (it is now).
- Follow-up, built: while locked, an ordinary app that comes forward and owns no locked window is hidden (finding 5), and shown again when the lock ends.

Second app run, with that watchdog (reported by eye, with its log):
- The Dock and the menu bar were blocked, and no click outside the locked window got through.
- Most apps that came forward were hidden quickly. **Finder stayed in front for about 30 s, with three hides logged, and Music for at least 5 s.** The log said when an app was hidden, not when it came forward, so the delays can't be read from it.
- Unlocking by locking the Mac and signing back in ended the lock; every hidden app came back.
- Cause not established; not seen again after the rework below. Alone, hiding Finder and bringing another app forward takes under 50 ms (finding 5). One hole was found by reading the code: the watchdog was off while the unlock prompt was up, and anyone can raise the prompt. Changed since, not yet run: the watchdog stays on then; it follows the system's "an app came forward" notification and a 10 Hz timer instead of the window list (which waits out Space slides); it tries again every 0.3 s, opening the locked app again from the second try; and it logs when an app comes forward, each try, and when it leaves.

Third app run, after the rework (from its log):
- The barrier went up as 5 windows across two displays.
- **The watchdog sent every app away on the first try:** Chat, Finder, Spotify and Music each came forward and left the front within 0.01 s. The system's notification drove all four, 0.00 s after each came forward; the 10 Hz timer was never needed.
- **Failing closed works from the app.** Ctrl-C on the terminal running Focal killed it during the lock; the helper (in a session of its own, so the Ctrl-C didn't reach it) wrote `stopped during a guest lock; locked the Mac (status 0)`, and the Mac went to the login prompt.
- The four hidden apps were still hidden after signing back in: when Focal dies, nobody shows them again. They come back from the Dock or Cmd-Tab.
- While a mouse button was held during the lock (most likely dragging the locked window), the app strip was laid out again on every 60 Hz read of the window list, about 50 times in 4 s, because its place follows the window in use. The strip is under the barrier during a lock, so it is now hidden for the lock's length.

Reported by eye after the third run:
- **The barrier wore the tint.** It looked mauve or pink, as a gradient. The settings in use say `tint = "accent"` with the gradient off, and the system accent is purple (`AppleAccentColor` 5): purple darkened to at most 40%, fading from the bottom, which matches.
- **Touch ID from the capsule works.**

Fourth app run: unlocking with the password (reported by eye, with its log).
- **Typing reached the prompt's password field**, with the barrier up and Focal never active, and the password ended the lock: Unlock at 0 s, `OwnerAnswered(Verified)` 36.3 s later.
- The watchdog left the prompt alone: `coreautha` came to the front and no "came forward" line was logged, so the regular-apps-only filter holds.
- The log says `0 failed attempts`. Whether a wrong password was typed first isn't known. Either way, the count can't see wrong passwords inside one prompt: the system lets the person try again in place and answers only once, at the end. It counts prompts that ended in failure.

### 10. Mission Control hides a Transient window, not a Stationary one ✅ (after the blur redesign)
Fifth app run (the lock keeps Focal's blur, raised to level 16; the log): Mission Control was noticed 0.25 s late at most each time, the blur faded out over 0.22 s and back in after it closed, and the person saw the hole sit over Mission Control while it opened ("it cuts, then blinks"). The window list also showed windows at their thumbnail sizes 2 ms after Mission Control closed.

`guest-lock mc` (two 120 pt windows at level 16, then Mission Control opened with `open -a "Mission Control"` and closed again):

| | Before | Mission Control open (from 0.18 s) | After it closed |
|---|---|---|---|
| A, Stationary (as the lock was) | on screen | **stayed on screen** | on screen |
| B, Transient | on screen | **off screen from 0.46 s** | on screen again |

So during a lock the blur and the click catchers are Transient: Mission Control hides and restores them itself. Not seen: whether they fade with a three-finger swipe as it moves; to check by eye. AppKit's occlusion state read "not visible" for both all along, so it is no use for a Prohibited app's windows.

### 11. Synthetic clicks don't arrive ⚠️ (inconclusive)
`guest-lock click` was to post one click on a click catcher and see whether anything reacted, after the person saw the blur leave for a moment when they clicked outside the locked window (the log showed "Mission Control opened" then, the only way the blur hid during a lock). Neither the catcher nor any other app received the click, posted at the HID tap or the session tap. Not chased further: during a lock the blur no longer depends on Focal's Mission Control check, so whatever that click set off can no longer make the blur leave.

### 12. Swipes to another desktop: no blur there, and Strict didn't stop them ⚠️ (sixth app run, from its log)
- **Strict ran** (`keyboard filter on`; 360 and 1,059 events dropped in two locks), and the two before it were Basic for want of Accessibility (`Strict needs Accessibility … locking without the keyboard filter`). Space slides still happened during the Strict locks, so dropping type-29 gesture events does not stop the Dock's swipes. Ctrl-arrows were on the list too, so these were trackpad swipes. The filter now drops type 30 as well (`kCGSEventDockControl`) and counts dropped events by kind; not yet confirmed.
- **Each swipe made a new pair of blur windows** ("new Space, overlay pair 0 → 1 of 2" … "5 → 6 of 7"): raised windows aren't at level 0, so the Space-following code never found a pair "here" and made another, shown only after the slide ended. That is the "no blur on the next desktop". During a lock the pair is now on every desktop instead.
- The pattern "slide → Finder came forward → asked the locked app forward → a 40–80 ms slide back" showed the watchdog already brought the guest back to the locked desktop; it now asks for the owner first.
- The Dock's own window is display-sized (`Dock layer 20 … w 1710 h 1112`), so it can't say where the Dock bar is; the screen's usable area does, when the Dock doesn't hide itself. WindowManager has a window at level 16, where the lock's blur was; the blur is at 21 now.

### 13. A blur above the ordinary window level goes dead when a desktop slides ⚠️ (design change)
Seventh app run (the blur at level 21, on every desktop): a swipe to another desktop showed the locked windows sliding off for a moment, then a black screen for the slide. `guest-lock spaces` (2026-12-12; switches desktops with a posted Ctrl-arrow and back, records the test area, and `spaces-measure.swift` reduces the recording to brightness numbers, which is all that is kept):

| Blur window over a white band | Before | From the frame the slide starts | After coming back |
|---|---|---|---|
| level 21, on every desktop, Transient | 0.52 | **0.11** | 0.11 |
| level 21, on every desktop, Stationary | 0.52 | **0.11** | 0.11 |
| level 21, on every desktop, plain | 0.52 | **0.11** | 0.11 |
| level 0, MoveToActiveSpace + Stationary | 0.53 | 0.52 (to the slide's end) | — |
| level 0, MoveToActiveSpace + Transient | 0.53 | 0.52 (to the slide's end) | — |

- **A raised blur loses its blur the moment a desktop starts to slide**, and a stock one never gets it back (Focal's comes back because it re-applies its effect every quarter second). Focal strips the material's own veil, so dead reads as black: the black screen.
- **Every raised window is on every desktop.** White squares at levels 3, 19 and 21 with MoveToActiveSpace + Stationary, + Transient or plain all read 1.00 on the other desktop. So a blur above the Dock can't belong to one desktop, and the "more blur" seen two runs earlier was one blur pair per swipe piling up on screen.
- So the lock's blur went back to the ordinary level (ADR-038, third revision).

What the method can't show:
- **The slide itself.** Neither stills nor a recording shows it: for the 0.9 s of a slide every window reads as in its old place, then the new desktop appears. Only state changes (a blur dying) show mid-slide. What an ordinary-level blur looks like while it slides is known from normal Focal, not from here.
- **Which ordinary-level windows belong to one desktop.** On the main display every level-0 test window, placed any way (`spaces membership`: below or above the front window, or ordered front; Stationary or Transient), was listed on screen on the next desktop too. Yet Focal's own log of the same switches shows its blur pair on the second display was not ("new Space, overlay pair 0 → 1 of 2", and back), while the pair on the main display was. With "Displays have separate Spaces" off, the main display's blur seems to stay through a switch and the second display's to belong to its desktop. Focal's per-desktop pairs handle both.

### 14. Mission Control hides an ordinary-level Transient window too ✅
`guest-lock spaces membership`, with Mission Control opened by `open -a "Mission Control"`: the three level-0 Transient windows left the screen while it was open and came back after; the three Stationary ones stayed. So the lock's blur can be an ordinary-level window and still be hidden by Mission Control itself (finding 10).

### 15. The third revision, run as a real lock without a person ✅ (with one open question)
`locktest.zsh` (2026-12-12): the Focal built here, run as a second copy with its own HOME beside the owner's running Focal, locked by its command line, ended by killing it after freezing it and killing its helper first. Two displays, "Displays have separate Spaces" off.

| Step | What the window list and the log showed |
|---|---|
| Lock | `guest lock started`; each display's blur window in front of that display's other windows |
| Finder brought forward on the locked desktop | hidden 0.00 s after it came forward, out of the front after 0.04 s; the owner asked for once; the system's prompt on screen |
| Ctrl-arrow to the next desktop | the slide seen; on the second display a new blur pair for the new desktop, the first display's stayed; `went to another desktop; asking for the owner`, once (the prompt was already up) |
| On the next desktop | blur windows in front again; 6 re-orderings logged in the whole run |
| End | prompt gone, no helper, no test Focal, no app left hidden |

Brightness of a spot under the blur, from the recording: 0.75 before; from the frame the slide starts 0.52 (not black: with the blur at level 21 it was dead, finding 13) for the length of the slide; 0.80 on the next desktop.

Open: at the landing, on the display where the new pair is made, the spot dips to 0.00 for about 60 ms and comes up to the blur over 240 ms. The same dip is in a recording of normal Focal (no lock) switching desktops, and holding the new window fully transparent for its first 80 ms did not change it, so it is not Focal's window drawing black: either the recorder's view of a blur window that has just been created, or something macOS does there. To check by eye, in a lock and in normal use.

### 16. The third revision, by eye ✅ (eighth app run, 2026-12-12)
Reported by the owner, with the log: two overlapping locked windows on the second display, Basic.
- **Swipe to another desktop:** no black screen; the new desktop was blurred as it landed (no dark blink seen, so finding 15's 60 ms dip is the recorder's, or too short to see); one prompt; Cancel slid back with no second prompt (`on another desktop: asked the locked app forward`, then a 0.2 s slide).
- **Another app coming forward** (Cmd-Tab, and a window picked in Mission Control): hidden 0.00 s after it came forward, out of the front in 0.02 to 0.09 s, six times; the locked windows stayed whole behind the prompt; Touch ID unlocked and brought that app forward; Cancel left the locked windows.
- After a Cancel, the app that was in front before the prompt came back and was sent away without a second prompt (`Music came forward`, `hid it`, no `asking`).
- Clicks outside the locked windows asked for the owner (three times). Clicking between the two locked windows only swapped the order of their holes.
- Mission Control was opened fourteen times during the locks.

Not covered by this run: Strict (no keyboard filter line in the log), and what the dimmed Dock looks like.

One thing the log shows and the owner didn't see: for about nine seconds a 920 × 436 window of some other app sat between the two locked windows in the stack and was blurred over the lower one. Which app isn't logged.

Testing notes (for doc 11):
- A second Focal can run beside the first with another HOME, for tests that need a real lock (`locktest.zsh`). The HOME path must be short: the command socket's path may be 103 bytes.
- `screencapture` stills and `-v` recordings do not show desktop slides (above).
- zsh does not word-split `$var` (again, see S2): one recording was thrown away for it. Use `${=var}`.
- A local event monitor needs the app's event loop, not a bare run loop: that, not a failed post, is probably why finding 11's click "didn't arrive". `CGPreflightPostEventAccess()` says whether posting is allowed.
- A window at a non-zero level is Transient by default, and floats: the first white band, at level 3, never left with its desktop.

## Checks still to run
1. `$B tap 90`: does any shortcut still act although "dropped"? Do swipes between Spaces stop? Then with a password prompt up in another tab (`sudo -k; sudo true`): which shortcuts act? And Cmd-N/T/O/W/Q.
2. `$B auth`: Cancel once, a wrong password once.
3. In the app, with the third revision: a Strict lock (shortcuts and swipes blocked, as they were before it), and the dimmed Dock.

## How the checks are run
Build with `cargo build --release` in `spikes/guest-lock`, and run from a terminal window: that window is the "locked" one, and Ctrl-C in it ends any mode early (without the report). `B=spikes/guest-lock/target/release/guest-lock`. The modes and their environment variables are listed at the top of `src/main.rs`.

## Not covered
- Subtracting windows that overlap the hole (a sheet or another app's window over the locked window). That is in `focal_core::lock` now, unit-tested.
- The opaque cover. The spike draws Focal's blur material; the feature's barrier is solid.
- Several locked windows.
