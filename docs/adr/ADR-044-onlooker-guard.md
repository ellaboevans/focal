# ADR-044: An experimental onlooker guard, from the built-in camera

- **Status**: Proposed. Experimental (ADR-030), macOS and Windows, off by default. Spike S13 passed for cost and for one person at a desk; the second-person cases are for the owner's test with the test build (`docs/onlooker-guard-research.md`).
- **Date**: 2026-12-20

## Context
Hide Everything (ADR-040) covers the screen at once, but only when the owner sees someone coming and presses the shortcut. People in cafés, trains and open offices asked for it to happen by itself when someone looks over their shoulder.

The only sensor that can see a second person is the camera. That is a large step for Focal. Until now it has needed no permissions at all, apart from Accessibility for Guest Lock's optional Strict mode (ADR-009), and it makes no network requests apart from the update check (ADR-026, ADR-036). So this has to be:
- opt-in;
- clearly explained;
- honest about what it costs and what it can't do;
- easy to take out again.

## Options considered
1. **The camera with Vision's face rectangles, on the Mac, frames in memory only.** Vision runs on this Mac, needs no network and no model of our own, and reports each face's box, confidence and head pose.
2. **Vision's face landmarks, for gaze.** More work per frame, for a better "looking at the screen" signal. Spike S13 found that face rectangles revision 3 already report yaw, roll and pitch, which is enough to tell a profile from a face turned to the screen.
3. **Attention APIs** (the system's "attention aware" features). Not available to third-party Mac apps.
4. **Don't build it.** The safest choice for privacy, and still an option if the owner's test goes badly.

## Decision
Option 1, as an experiment.

- **Off by default.** `[experimental] onlooker_guard = false`. It is turned on in More settings › Experimental, under a plain explanation of what it does and costs, or with `focal guard on`. A `focal://` link can't turn it on (any web page can open one), and a phone can't touch it (ADR-037). Turning it off puts Focal back exactly as it was without it (ADR-030).
- **Permission only when turned on.** macOS asks for the camera the first time the guard is turned on, never before. Focal.app gains `NSCameraUsageDescription` ("Focal uses the camera only if you turn on the experimental onlooker guard…") and the hardened runtime's camera entitlement. Without access, the guard says so in More settings and the menu ("No camera access") and stays on, so allowing it later in System Settings just works.
- **Only the built-in camera.** `AVCaptureDeviceTypeBuiltInWideAngleCamera`: never a Continuity Camera (it would wake the owner's iPhone) or a plugged-in webcam.
- **Frames.**
  - 640×480, 3 a second.
  - The built-in camera can't run slower than 15 fps at any size (S13), so the camera runs at 15 and the capture connection delivers 3.
  - Each frame goes to Vision on the capture queue and is let go. Only each face's box, confidence and yaw reach the engine.
  - Nothing about a frame is stored, sent or logged. The log says only when the camera starts and stops and when the guard raises or lifts the curtain, never how many faces it saw.
  - `focal status` reports the guard's state, not a face count, so a script or a phone can't use Focal as a people counter.
- **Counting** (`focal_core::onlooker`, unit-tested):
  - Faces below 0.5 confidence, or narrower than 4.5% of the frame (someone across a room), don't count.
  - The largest face is the owner's, and is never taken for a picture.
  - Any other face counts if it is turned towards the screen (|yaw| ≤ 40°), unless "only faces looking at the screen" is turned off.
  - A face that stays still for 8 s (its centre moving less than 0.6% of the frame between frames) is a picture on the wall and stops counting until it moves.
- **Curtain on and off:**
  - **Raising:** a second face in `frames` frames in a row (2 by default, 1–10) raises the privacy curtain.
  - **Lifting:** one face or none for `clear_after` seconds (3 by default, 1–60) lifts it.
  - **The owner's shortcut:** while the guard's curtain is up, Hide Everything's shortcut (or the menu, or `focal curtain off`) lifts it, and the guard rests for a minute, with the camera off.
  - **The owner keeping it up:** `focal curtain on` while the guard's curtain is up makes it the owner's.
  - **The owner's own curtain** is never the guard's to lift.
- **The curtain says why.** A small glass note at the top of each screen: "Someone else is looking". The menu's first line says "Everything is hidden: someone else is looking", and VoiceOver says it too.
- **When the camera is off:**
  - The displays are asleep, the session is locked or switched out, or the lid is closed (read from `AppleClamshellState`). A curtain the guard put up stays up then, so the Mac wakes into it, and frames take it down.
  - "Only on battery power" is on and the Mac is plugged in.
  - A guest lock or the owner's own curtain covers the screen already.
  - The guard is resting after the owner lifted its curtain.
  - When it stops for a reason other than sleep, it takes its own curtain down, since it can no longer tell when to.
- **Shown:**
  - The menu has "Onlooker Guard: Watching · the camera light is on" (or why not) while the guard is on; choosing it turns the guard off.
  - More settings › Experimental shows the same state under the switch.
  - `focal status` has `onlooker_guard: {on, state, paused_seconds, curtain}`.

## Consequences
- **Cost** (S13, M3 MacBook Air, 10 minutes):
  - About 6.5% of one core and an energy impact of about 7 in Focal, plus about 4% and 4 in the system's camera daemon (`appleh13camerad`).
  - AVFoundation and Vision's face model are held while the camera runs: a process doing only this sat at 155–163 MB, steady. How much that adds to Focal itself is to be measured with the test build.
  - Hence "only on battery" as an option, and the guard off by default.
- **The camera light is on** the whole time it watches. That is right, and some people will find it odd; the explanation says so.
- **Limits, stated in the app and the README:**
  - It sees only what the camera sees: someone beside or behind the screen, out of its view, isn't caught.
  - It can't tell who is who: the closest face counts as the owner's, so someone who sits down in the owner's place is "the owner".
  - A picture is counted until it has been still for 8 seconds.
  - Someone walking past who looks at the screen counts.
  - In the dark, Vision may find fewer faces: darkened frames lost none in S13, but a real dark room (noise, the camera raising its gain) is still to be tried.
- **Focal now asks for a second permission.** SECURITY.md and the privacy notes in README and the guide say what it is for.
- **Windows** (built after spike S14, `spikes/onlooker-guard-windows/RESULT.md`):
  - **The camera:** `Windows.Media.Capture` on a thread of Focal's own, with exclusive control so it can choose the smallest format at least 640 wide (640×360 at 15 fps on the test laptop). If a call already has the camera, the guard shares it, read only, at the call's format.
  - **Face detection:** `FaceDetector` on at most 3 frames a second, from a `Realtime` frame reader. It reports boxes only, with no confidence and no yaw. Faces reach the core with confidence 1 and no yaw, so every face in view counts and "only faces looking at the screen" has no effect there; Settings says so.
  - **Access:** there's no prompt for a desktop app. Windows' camera privacy settings decide, read from the consent store. If the camera is refused, the guard shows "No camera access" and a tray notification says where to allow it.
  - **When the camera is off:** the screen asleep (`GUID_CONSOLE_DISPLAY_STATE`), the lid closed (`GUID_LIDSWITCH_STATE_CHANGE`), or the session locked, all folded into `Conditions::lid_open`; sleep (#98); and the same cases as the Mac.
  - **Shown:**
    - The note on the curtain is a small topmost window on each screen. The curtain goes directly below it rather than to the top, so other apps' topmost windows can't make it blink.
    - The tray menu shows the guard's state; choosing it turns the guard off.
    - Settings › Experimental has the switch, the frames, the seconds and "Only on battery power".
  - **Windows 11's own onlooker detection** (`HumanPresenceSensorReading.OnlookerPresence`) needs a presence sensor. The test laptop has none, so it isn't used yet; where it can be read, it should be preferred.
  - **Tested by hand** on Windows 11 26H2, Core Ultra 7 255H:
    - A second person raised the curtain 8 times, and it came down again each time.
    - Win+L turned the camera off within 0.6 s, and signing in turned it back on.
    - Hide Everything's shortcut showed the screen and rested the guard with the camera off.
    - The tray menu item turned the guard off.

## Revisit when
- The owner's test with a second person shows false alarms or misses (then tune `LOOKING_YAW`, `STILL`, the defaults, or drop the feature: option 4).
- People want it only on chosen Wi-Fi networks. Reading the network's name needs Location permission on macOS 14 and later: a third permission, for a separate decision.
- A flag has been stable for about 3 months (ADR-030): promote it or remove it.
