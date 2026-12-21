# Spike S14: the onlooker guard on Windows: result

**Windows 11's onlooker detection: not readable on this laptop. Camera path: works, and is cheap enough for an off-by-default experiment.** Tested on 2026-12-21 on a Lenovo 21SR (Intel Core Ultra 7 255H, 16 logical processors), Windows 11 26H2 (build 26300), on battery. The second-person cases are still to do.

## 1. Windows' own presence sensing

- **The API is there.** `Windows.Devices.Sensors` has:
  - `HumanPresenceSensorReading.OnlookerPresence`
  - `HumanPresenceFeatures.IsOnlookerDetectionSupported`
  - `HumanPresenceSettings.IsOnlookerDetectionEnabled` and `OnlookerDetectionOptions` (the Settings › Privacy & security › Presence sensing page)
- **This laptop has no presence sensor.**
  - `HumanPresenceSettings.GetCurrentSettingsAsync()` reports an empty `SensorId`, with wake on approach, lock on leave, adaptive dimming and onlooker detection all off.
  - `HumanPresenceSensor.GetDefaultAsync()` returns no sensor.
  - So whether an unpackaged desktop app may read `OnlookerPresence` on a laptop that has a sensor couldn't be tested here.
- **Where it's possible, prefer the sensor.** It needs no camera stream of Focal's own: Windows does the detection and owns the light and the privacy prompt. The camera path below is the fallback, and the only path on this laptop. Reading the sensor stays to be tried on a laptop that has one: run `onlooker-guard-windows sensor` there.

## 2. The camera: `Windows.Media.Capture` with `FaceDetector`

**Setup**
- **Cameras:** the front camera appears twice, as "Integrated Camera" and "SpitCameraGroup", both front panel. Both offer 320×180 to 1920×1080 in NV12 and YUY2, at 15 or 30 fps. Nothing slower than 15 fps.
- **Format and frames:**
  - The spike takes the smallest format at least 640 wide, 640×360 NV12 at 15 fps.
  - The camera delivered 9.9 frames a second (indoor light).
  - The frame reader runs in `Realtime` mode, so only the newest frame is kept.
  - At most 3 frames a second go to `FaceDetector`, and in practice 2.5 did.
- **Sharing mode:**
  - `ExclusiveControl` is needed to set the format.
  - `SharedReadOnly` refused `SetFormatAsync` with 0x80070020, "used by another process".
  - During a call that has the camera, the guard could only share at the call's format: `--shared` is there for that, not yet measured.
- **No head pose:** `FaceDetector` gives only boxes, with no confidence and no yaw.
  - The core's `Face` gets confidence 1 and `yaw: None`.
  - `onlooker::Guard::others` counts a face with no yaw as looking, so "only faces looking at the screen" has no effect on Windows.
  - Whether `FaceDetector` finds profiles and faces at an angle at all is one of the second-person tests.

**Accuracy with one person at the desk**

| Run | Frames looked at | 1 face | 0 faces | 2+ faces | Detection, median / p95 | Face width, median |
|---|---|---|---|---|---|---|
| 60 s, plugged in | 149 | 149 | 0 | 0 | 17.4 / 22.0 ms | 0.109 of the frame |
| 10 min, on battery | 1,509 | 1,493 | 16 | 0 | 33.4 / 48.8 ms | 0.105 |

- **No false second face** in 1,658 frames.
- The face was about 2.3 times the core's `MIN_WIDTH` (0.045).
- **Detection is twice as slow on battery.** Power saving lowers the clocks.

**Cost over 10 minutes, on battery** (`measure.ps1`)
- Both phases ran with the screen on and the PC kept awake. The same apps were open: Chrome, VS Code and a terminal.
- First 10 minutes with the camera off, then 10 minutes with `watch --fps 3 --width 640`.

| | Camera off | Guard watching |
|---|---|---|
| Battery discharge, mean (median) | 11.4 W (11.0 W) | 12.2 W (12.2 W) |
| Charge used in 10 min | 1,840 mWh | 2,050 mWh (+210 mWh, about +1.3 W, +11%) |
| The spike's CPU | | 8.9% of one core (53.5 s in 603 s) |
| The spike's memory (working set) | | 47–51 MB, steady |
| Total CPU (all 16 processors) | 6.8% | 6.9% |

- **Where the camera work runs:** no camera service appeared among the top 12 processes (the smallest was 0.38% of a core). The Frame Server service stayed stopped, so the capture work is counted in the spike's own process.
- **Margin of error:** the discharge figures come from the battery's own reporting and move in steps. Background apps varied a little between phases (Chrome 2.9% and 3.2% of a core). About +1 W is the honest figure.

## What it means for the Windows guard
- **Detection:** the camera path, `MediaCapture` with a frame reader and `FaceDetector`, behind the same `[experimental]` flag, with the same rules as the Mac. Where Windows' presence sensor reports onlookers, use that instead, once tested on a laptop with a sensor.
- **Frames:** 640×360 is enough: a face at the desk is about 11% of the frame wide. Take at most 3 frames a second, from a `Realtime` reader.
- **Camera control:** open the camera with exclusive control so the format can be set. If another app has it, share it read only and take the frames as they come.
- **Settings:** no yaw on Windows. The "only faces looking at the screen" switch should be hidden or explained there.
- **When the camera stops:**
  - **the screen sleeps:** `GUID_CONSOLE_DISPLAY_STATE`
  - **the PC locks or switches user:** `WTS_SESSION_LOCK` and console disconnect, which Focal already receives
  - **sleep:** the PBT messages, which Focal hears on Modern Standby since #98
  - **"only on battery":** `GetSystemPowerStatus`

## With a second person (the built guard, 2026-12-21)
- A second person looking over the shoulder raised the curtain 8 times in two runs. It came down 3.6–21 s later, each time once only one face was left.
- No false second face was logged with one person.
- This doesn't cover walking past, a profile, an angle or glasses.

## Still to test
- A second person walking past, in profile, at an angle, or with glasses.
- A dark room.
- A picture on the wall.
- Sharing the camera with a call (`--shared`).
- A laptop with a presence sensor that supports onlooker detection.

## Run it

```
cargo build --release
target\release\onlooker-guard-windows.exe sensor
target\release\onlooker-guard-windows.exe formats
target\release\onlooker-guard-windows.exe watch --seconds 60 [--fps 3] [--width 640] [--shared] [--camera "Integrated"] [--quiet]
powershell -ExecutionPolicy Bypass -File measure.ps1
```

Nothing about a frame is written: `watch` prints only face counts, face widths and timings, and `measure.ps1` writes battery, CPU and memory samples.
