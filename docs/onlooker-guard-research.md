# The onlooker guard: research and spike S13

Can Focal notice a second face from the Mac's built-in camera, cheaply and accurately enough to raise the privacy curtain (ADR-040) by itself? This is the write-up of spike S13 (`spikes/onlooker-guard`), made before the feature was built. ADR-044 records the decision.

## What was tried
`spikes/onlooker-guard` is a standalone Rust program using the same bindings the app would (`objc2-av-foundation`, `objc2-vision`).
- **Capture:** `AVCaptureSession` on the built-in camera only (`AVCaptureDeviceTypeBuiltInWideAngleCamera`), with a session preset of 640×480 (or 352×288).
- **Analysis:** each delivered frame goes to `VNDetectFaceRectanglesRequest` revision 3, which reports every face's box, confidence, yaw, roll and pitch.
- **Output:** one line per frame (face count, and those numbers for each face), and a summary at the end.
- **Privacy:** frames stay in memory, on the capture queue: nothing is written, sent or logged.
- **Cost:** `measure.zsh` samples `top` every 10 s for the spike and the camera daemon (`POWER` is Activity Monitor's Energy Impact), and `footprint` for memory.

**Machine:** MacBook Air, Apple M3 (Mac15,12), macOS 27.2.1, FaceTime HD Camera. A busy machine (Chrome, Music, other apps open), as a real one is. One person, at the desk.

## Findings

### 1. The camera can't run at 2 to 4 frames a second
Every format of the built-in camera supports 15–30 fps, and nothing lower (`onlooker-guard formats`):

| Format | Frame rates |
|---|---|
| 1920×1080, 1280×720, 1760×1328, 1552×1552, 640×480 | 15–30 fps |

So the sensor always runs at 15 fps at least. What can be lowered is how many frames reach the program: on macOS a capture connection can deliver fewer frames than the device runs (`AVCaptureConnection.videoMinFrameDuration`, deprecated only on iOS). That worked exactly: **3.00 fps delivered** over 10 minutes (1,797 frames), median gap 0.334 s. A time-based skip in the delegate stays as a backstop.

### 2. Cost
| Run | Focal side (CPU of one core / energy impact) | Camera daemon `appleh13camerad` | Memory (footprint) | Vision per frame (median / p95) |
|---|---|---|---|---|
| 640×480, 3 fps, **10 min** | **6.5% / 6.8** | **4.2% / 4.2** | 161–163 MB, steady | 11 ms / 36 ms |
| 640×480, 2 fps, 2 min | 4.7% / 4.9 | 3.7% / 3.7 | 158–159 MB | 11 ms / 31 ms |
| 352×288, 3 fps, 2 min | 7.0% / 7.3 | 4.2% / 4.2 | 154–155 MB | 14 ms / 114 ms |
| 640×480, 4 fps, 2 min | not measured (the samples came back empty while the machine was busy; Vision took 72 ms a frame) | | 161–162 MB | 72 ms / 295 ms |

- The camera daemon uses nothing at rest and about 4% of a core whenever the camera is on, whatever the frame rate: it runs the sensor at 15 fps regardless.
- **A lower resolution didn't help.** At 352×288 the camera still runs at its native size and scales each frame down.
- In all: **about 10–11% of one core and an energy impact of about 11 at 3 fps**, about 8.5 at 2 fps.
- The memory is AVFoundation and Vision's face model, held while the camera runs: a process doing only this sits at 155–163 MB. It held steady over 10 minutes, with no growth.
- 3 fps at 640×480 is the choice: reacting within two-thirds of a second costs about 2.5% of a core more than 2 fps.

### 3. One person at the desk: no false second face
In 3,311 frames over about 19 minutes of runs (24 + 1,793 + 537 + 238 + 377 + 342) with one person at the desk, Vision found **no second face**. It found one face in 93–100% of frames, and none when the person looked down or away.

### 4. Head pose: can yaw tell "looking at the screen" from "walking past"?
**Yaw comes free:** the face-rectangles request (revision 3) already reports yaw, roll and pitch, so the landmarks request isn't needed for this.

How far the owner, using the Mac, turned:

| | Median | p95 | Max |
|---|---|---|---|
| 10-minute run | 8° | 27° | 60° (looking away) |
| Shorter runs | 3–10° | 14–16° | 18–43° |

What this supports:
- Someone looking at the screen faces the camera, which sits just above it, so their |yaw| is small too.
- Someone walking past behind shows a profile, |yaw| 60–90°. Vision often doesn't find a full profile at all, so they don't count either way.
- The guard counts other faces within ±40° (`LOOKING_YAW`), with a switch to count every face.

**Not tested here:** a real second person walking past, or looking over a shoulder from an angle. That is the owner's test below.

### 5. A dark room
Darkening each frame in memory by 1, 2 and 3 stops (CoreImage's exposure adjustment) changed the face count in **none** of 537 frames.

That models a dim picture, but **not a dark room**:
- In a real dark room the camera raises its exposure and gain itself.
- The frames get noisier rather than darker.

So: Vision isn't troubled by a dim frame, but the dark-room case is still to be tried for real.

### 6. Pictures on the wall, and how still people are
A face detector can't tell a photo from a person: a poster's face is a face. The guard learns pictures instead: a face that doesn't move at all for 8 seconds stops counting until it moves.

That only works if people are never that still. The spike measured how far a seated person's face moves between frames, and the longest run of frames below each threshold:

| Movement below (part of the frame) | Longest run at 2 fps | at 3 fps | at ~3.2 fps |
|---|---|---|---|
| 0.002 | 2.5 s | 1.0 s | 1.3 s |
| 0.003 | **4.5 s** | 1.7 s | 1.9 s |
| 0.004 | 5.0 s | 2.7 s | 4.4 s |
| 0.006 | 7.5 s | 4.0 s | **9.1 s** |

- The first threshold, 0.006, would have taken a quiet, seated person for a picture after 8 s. It is **0.003** now: the longest a real face stayed under it was 4.5 s, about half the 8 s needed.
- The owner (the largest face) is never taken for a picture whatever they do. Otherwise a still owner could be learned as a picture, and the onlooker would then count as the owner.
- How still Vision's box is on a real printed photo wasn't measured, so how quickly a poster is learned is part of the owner's test.

### 7. Glasses, angles
- The person in these runs wasn't wearing glasses.
- Their face was found at up to 60° of yaw.
- Vision's documentation and other reports say glasses don't hinder face rectangles, but that wasn't confirmed here.

## What the spike decided
- **Go**, as an experiment, off by default: 3 fps at 640×480, built-in camera only, frames in memory only.
- Counting needs a second face in 2 frames in a row; showing the screen again needs 3 s with one face or none.
- Faces under 0.5 confidence or narrower than 4.5% of the frame don't count; other faces count within ±40° of yaw.
- Pictures are faces still under 0.003 for 8 s, and the largest face is never one.
- "Only on battery power" is offered because of the cost.
- "Only on chosen Wi-Fi" is left for later: on macOS 14 and later, reading the network's name needs Location permission.

## Still to test (the owner, with the test build and a second person)
Watch Focal's menu ("Onlooker Guard: …") and the curtain. For each case, note whether the curtain went up and how fast.

1. **Over the shoulder:** someone stands behind and looks at the screen. Expected: hidden within about a second; shown again about 3 s after they step away.
2. **Walking past behind,** not looking (in profile). Expected: nothing.
3. **Walking past and glancing** at the screen. Expected: may hide, then show 3 s later.
4. **At an angle:** someone beside you, leaning in at 30–45°. Expected: hidden.
5. **Glasses:** the onlooker (and you) with glasses on. Expected: as without.
6. **A dark room** (lights off, the screen's light only), then dim lamplight. Expected: fewer detections; note what happens.
7. **A photo or poster** of a face behind you, or a face on a phone held still on a shelf. Expected: hidden at first, then shown again about 11 s later, and not hidden again while it stays put.
8. **The shortcut:** while hidden, press ⌃⌥⌘H. Expected: shown at once; the menu says it rests about 60 s; then it watches again.
9. **Sleep and lock:** lock the screen (⌃⌘Q) or close the lid. Expected: the camera light goes off; it comes back on after you unlock.

For numbers rather than impressions, the spike can run at the same time:

```
spikes/onlooker-guard/target/release/onlooker-guard watch --seconds 60
```

It prints each frame's faces and yaw, and keeps nothing.

## Windows (spike S14, 2026-12-21)

The Windows spike is in [spikes/onlooker-guard-windows/RESULT.md](../spikes/onlooker-guard-windows/RESULT.md). In short:
- **Windows' own onlooker detection** (Settings › Privacy & security › Presence sensing, read through `HumanPresenceSensorReading.OnlookerPresence`) needs a presence sensor. The test laptop has none, so it couldn't be tried. Where it works, it is preferred.
- **The camera path:** `Windows.Media.Capture` with a `Realtime` frame reader at 640×360, and `Windows.Media.FaceAnalysis.FaceDetector` on 2.5 frames a second.
  - **Cost:** 8.9% of one core, 47–51 MB, and about +1 W on battery (+11%) over 10 minutes, on an Intel Core Ultra 7 255H.
  - **Accuracy:** no false second face in 1,658 frames with one person.
  - **No head pose:** `FaceDetector` gives only boxes, with no confidence and no yaw, so "only faces looking at the screen" has nothing to go on there.
- **To test with a second person:** the same cases as on the Mac. Also, whether `FaceDetector` finds a face at an angle or in profile at all.

