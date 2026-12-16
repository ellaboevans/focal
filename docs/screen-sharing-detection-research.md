# Detecting screen sharing automatically: research note

Prepared 15 December 2026. Research only: no code was written or run for this note, so nothing in it has been tried on a Mac or a PC, apart from the Windows measurements added on 16 December ([Measured on Windows 11](#measured-on-windows-11)). Platform facts are from the sources in [Sources](#sources), marked `[M1]`, `[W1]` and so on; anything that could not be confirmed is in [Not confirmed](#not-confirmed). Automatic detection is **not** part of Presenter Mode yet: Presenter Mode is a manual switch (`crates/core/src/presenter.rs`), and this note is input for a later spike.

**How far to trust it:** most of what is known here comes from other projects' code, issues and write-ups, not from Apple or Microsoft. A source marked † was seen only as a search result's summary: the page itself was not opened, so treat what it is cited for as a lead. The three sources the recommendations rest on ([M1], [W5], [A1]) were looked up a second time when the note was reviewed, and say what is reported here.

**The question:** how could Focal find out that the screen is being shared or recorded, or that the user is in a video call, on macOS 14 and later and on Windows 11, within Focal's rules (no permissions by default, no network, private APIs are a risk)?

---

## Summary

- **Neither platform has a documented API that says "another app is capturing the screen".** No such call was found in ScreenCaptureKit or `Windows.Graphics.Capture`; developers asking Apple for one got no answer in the threads found [M4][M9][W4].
- **macOS has a private flag that does exactly this, with no permission.** `CGSIsScreenWatcherPresent` (also exported as `SLSIsScreenWatcherPresent`) is what Catalyst's `UIScreen.isCaptured` is built on. Two open-source apps reported it working in 2026, one with Zoom sharing and one with a `screencapture` recording [M1][M2][M3]. It is private, and it cannot say which app is capturing.
- **Windows keeps an undocumented record of capture sessions in the registry, readable without elevation.** The `graphicsCaptureProgrammatic` and `graphicsCaptureWithoutBorder` keys under `ConsentStore` hold a start and stop time per app; a stop time of zero means a capture is open [W5][W6]. Microsoft does not document this. **On the one Windows 11 build measured (26300), they recorded neither a Meet share in Chrome nor a Snipping Tool recording** ([Measured on Windows 11](#measured-on-windows-11)).
- **What is documented only covers mirroring and presentation settings**, not sharing in a call: `CGDisplayIsInMirrorSet` on the Mac [M10], `QueryDisplayConfig` and `SHQueryUserNotificationState` on Windows [W1][W2][W3].
- **Camera or microphone in use is readable without permission on both platforms**, but it means "in a call", not "sharing" [M12][M13][W7].
- **Recognising each meeting app by its windows works but is fragile**, and on the Mac the window titles it relies on need Screen Recording permission [M7][M14][W8].
- **Muzzle's author says it uses a private Apple API that reports when sharing starts.** Which one is not published [A1][A2].

**What a spike should test first:**

1. **Mac: the screen-watcher flag**, looked up with `dlsym` so a missing symbol just switches the feature off. It is the only signal found that covers sharing and recording with no prompt. The spike must measure false positives (DisplayLink, screenshot tools).
2. **Windows: the `ConsentStore` capture keys**, watched with `RegNotifyChangeKeyValue`. Same reasons: one signal for many apps, no prompt, no elevation. The spike must handle the browser picker, which opens a capture before anything is shared [W5]. Measure first whether they record anything on current builds: on build 26300 they didn't; the share bar windows did ([Measured on Windows 11](#measured-on-windows-11)).
3. **Both: the documented mirroring signal** (`CGDisplayIsInMirrorSet`, `QueryDisplayConfig`). It carries no private-API risk and covers projectors, which the first two may not.

Camera or microphone in use is the fallback if either of the first two fails: public on the Mac, but a much weaker signal.

---

## What detection has to tell us

- **Screen share or recording** is the case that matters: someone else can see the screen. A signal for this can turn Presenter Mode on.
- **Mirroring or a projector** is the same risk in a room.
- **"In a call"** (camera or microphone in use) is weaker: most calls share nothing. It suits a prompt ("turn on Presenter Mode?"), not an automatic switch.
- **Do Not Disturb or Focus** says the user wants quiet, not that anyone is watching.
- **A miss is worse than a false alarm.** A false alarm blurs more than needed; a miss shows the screen. But a signal that is always on (see DisplayLink below) makes the feature useless.
- **Detection must also report the end**, so Presenter Mode can be switched back.

---

## macOS 14 and later

| Approach | Detects | Public or private | Permission | Reliability |
|---|---|---|---|---|
| `CGSIsScreenWatcherPresent` / `SLSIsScreenWatcherPresent` | Share and recording (any capturer) | **Private** (SkyLight) | None reported [M2] | Reported working in 2026 [M2][M3]; cannot name the app; DisplayLink-style drivers may keep it on [M5][M6] |
| `CGSRegisterNotifyProc`, events 1502 and 1503 | Start and end of capture | **Private** | Not stated | Shown on Big Sur in 2021 [M1]; no newer report found |
| Unified log stream (`LoggingSupport.framework`) | Recording by `screencapture` | **Private** framework | Not stated | Slack's capture logged nothing in MacPaw's test [M1] |
| `CGDisplayIsInMirrorSet`, `CGDisplayMirrorsDisplay`, reconfiguration callback | Display mirroring | Public [M10] | None reported | Stable API; does not see sharing in a call |
| CoreMediaIO `kCMIODevicePropertyDeviceIsRunningSomewhere` | Camera in use (in a call) | Public | None [M12][M13] | One 2026 prototype never saw it report running [M13] |
| CoreAudio `kAudioDevicePropertyDeviceIsRunningSomewhere` | Microphone in use (in a call) | Public | None [M12][M13] | Works; also true for dictation or voice notes; cannot name the app |
| `CGWindowListCopyWindowInfo`: owner, layer, bounds | A meeting app has windows open | Public | None, but see notes | Not enough alone to tell sharing from "Zoom is open" [M2] |
| `CGWindowListCopyWindowInfo`: window titles | Zoom, Teams and browser share bars | Public | **Screen Recording** [M7] | Per app, breaks when apps rename windows; misses Discord [M14] |
| Reading the system's sharing indicator | Share and recording | No API found | **Screen Recording** (YellowDot's method) [M8] | Fragile; indicator reported stuck on after sharing ends [M9] |
| ScreenCaptureKit, `CGDisplayStream` | Nothing about other apps | Public | Screen Recording to capture | Not a detector [M4][M11] |
| `INFocusStatusCenter` | A Focus is on | Public [M15] | Prompt, and an entitlement | Does not indicate sharing |

Notes:

- **The private flag.** MacPaw found it by tracing `UIScreen.isCaptured` in Catalyst, and says it "works just fine in a plain Cocoa AppKit app" [M1]. maclens reported no → yes → no around a Zoom share on macOS 26.6.1, with no permission [M2]. ThockBox reported true during a `screencapture` recording, polls every 2 seconds, and found no notification [M3]. Both look the symbol up with `dlsym`.
- **Known false positives for any "screen is captured" signal.** DisplayLink and Silicon Motion (InstantView) drive external monitors through the screen capture API, so the system shows "Currently Sharing" all the time [M5][M6]. A Ghostty commenter raised apps that capture the screen regularly [M5].
- **`UIScreen.isCaptured` itself** is Mac Catalyst only (13.1+) and covers recording, mirroring and AirPlay [M16]. Focal is not a Catalyst app.
- **The system indicator.** Since macOS 14, every `SCStream` appears in a Video menu bar item [M11]. No public API to read it was found. YellowDot finds the icon by an internal name, and its author says that needs Screen Recording permission [M8].
- **Window list without permission.** The call does not prompt; titles (`kCGWindowName`) are withheld without Screen Recording. Sources **disagree** on owner names: one says they are also withheld on some releases, another that they are returned [M7]. The spike must check this on each macOS version.
- **Window titles with permission.** Zoom's share windows are reported as `zoom share statusbar window` and `zoom share toolbar window`, Teams' as `Screen sharing toolbar`, and browsers show an "<site> is sharing your screen" bubble [M14]. Discord shows no such window [M14].
- **Mirroring.** Display reconfiguration callbacks also fire when an AirPlay or Sidecar session starts [M10].
- **Camera and microphone.** These are property reads, not capture sessions, which is why no permission applies [M12]. Reported caveats: a headset can read as in use during playback only, and change listeners are unreliable, so projects poll [M12]. Per-process attribution (`kAudioProcessPropertyIsRunningInput`) exists on newer releases; sources give macOS 14 and 14.2 [M12].
- **Focus.** `INFocusStatusCenter` needs the user's authorisation. Third-party reports say it also needs an entitlement, and **disagree** on which one [M15]. The old `dndstart`/`dndend` distributed notifications are reported dead on recent macOS [M15].
- **The system's own setting.** System Settings → Notifications has "when mirroring or sharing the display: Notifications Off / Allow Notifications" [M17]. So macOS itself knows; no API that exposes that state was found.
- **`NSWindow.sharingType = .none`** is not a way round this: Apple calls it "a legacy constant that macOS no longer uses" [M18].

---

## Windows 11

| Approach | Detects | Documented by Microsoft | Permission | Reliability |
|---|---|---|---|---|
| `ConsentStore\graphicsCaptureProgrammatic` and `graphicsCaptureWithoutBorder` (`LastUsedTimeStop` = 0) | Share and recording through Windows Graphics Capture | **No** | None; HKCU, no elevation [W5] | Names the app; the picker counts as a capture; older Desktop Duplication tools do not register [W5] |
| `ConsentStore\webcam` and `microphone` (`LastUsedTimeStop` = 0) | Camera or microphone in use (in a call) | **No** | None for HKCU [W7] | Used by several tools; packaged apps sit outside `NonPackaged` [W7] |
| `SHQueryUserNotificationState` | Presentation settings on, full screen, exclusive Direct3D | Yes [W1] | None | Stable; does not see sharing or Do Not Disturb [W9] |
| `QueryDisplayConfig` (`DISPLAYCONFIG_TOPOLOGY_CLONE`) | Display duplicated (Win+P) | Yes [W2] | None | Stable; does not see sharing in a call |
| Windows Graphics Capture API | Nothing about other apps | Yes [W4] | Not applicable | No call lists other processes' sessions |
| WNF state `WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED` | Do Not Disturb or Focus on | **No** [W9] | None reported | Undocumented; does not indicate sharing |
| `Windows.UI.Shell.FocusSessionManager` | A Focus session is active | Yes [W10] | None stated | May be unavailable; does not indicate sharing |
| Per-app windows and processes | Zoom, Teams, browser share bars | No (app internals) | None | Works today; breaks when apps change [W8] |

Notes:

- **The capture keys.** Path: `HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\graphicsCaptureProgrammatic\[NonPackaged\]<app>`, and the same under `graphicsCaptureWithoutBorder`. Each app has `LastUsedTimeStart` and `LastUsedTimeStop` (FILETIME); stop is zero while a capture is open. HDR Switch watches them with `RegNotifyChangeKeyValue` and reports reacting "in a few hundred milliseconds" with no elevation; it lists Discord, Chrome, Edge, OBS, Teams, Zoom and Slack as registering there [W5]. A Rust crate uses the same keys [W6].
- **Their traps, as measured by HDR Switch against Chrome [W5]:** opening the share picker already writes a start time (the picker draws live thumbnails); pressing Share ends that capture and starts a new one about 3 seconds later; sharing a tab never produces the second capture. Windows does not say which display is captured. A crashed app can leave a stale entry [W6].
- **What they miss.** Only captures made through Windows Graphics Capture are recorded: Desktop Duplication and GDI captures are reported not to appear [W5][W12]. A third project applies the same test to Discord alone [W12].
- **Camera and microphone keys.** Same store, same start/stop values; a stop of zero means in use [W7]. No Microsoft documentation of these values was found.
- **`SHQueryUserNotificationState`.** `QUNS_PRESENTATION_MODE` means the user turned on Windows presentation settings; `QUNS_BUSY` means a full-screen app or presentation settings; `QUNS_RUNNING_D3D_FULL_SCREEN` means exclusive Direct3D. Windows sends `WM_SETTINGCHANGE` when presentation settings change, but nothing when a full-screen app starts or stops [W1]. One project measured that it returns "accepts notifications" with Do Not Disturb on [W9].
- **Presentation settings** (`presentationsettings.exe`, Mobility Center) are switched on by hand, so they say nothing unless the user already acted. A policy can turn the feature off [W3].
- **Duplication.** `QueryDisplayConfig` with `QDC_DATABASE_CURRENT` returns the current topology, including clone [W2]. Windows' own Do Not Disturb has an automatic rule "When duplicating the display" [W11].
- **Capture sessions.** The Graphics Capture documentation describes the yellow border drawn around a captured item [W4]. The border is for the user; no documented call was found that lists sessions or reports the border. The separate `graphicsCaptureWithoutBorder` capability shows that apps can capture without it [W5].
- **Do Not Disturb.** The WNF state is read with `NtQueryWnfStateData`; the name comes from reverse engineering, and a Microsoft Q&A answer uses the same undocumented route [W9]. `FocusSessionManager` is the documented API, but Microsoft warns that it may not be available even where Focus exists [W10].

## Measured on Windows 11

Measured on 16 December 2026 on one PC: Windows 11 26H2, build 26300, with the current Chrome and Snipping Tool. A watcher script compared, every 250 ms, the `ConsentStore` capture keys (both), the visible, uncloaked top-level windows (process, class, title) and `SHQueryUserNotificationState`, and logged each change with the time. It only read; it needed no elevation.

| Test | Windows that appeared and went with it | Capture keys |
|---|---|---|
| Meet in Chrome, sharing the entire screen, about 4½ minutes | `chrome.exe`, class `Chrome_WidgetWin_1`, titled `meet.google.com is sharing your screen.`: shown as sharing started, gone as it stopped | No change |
| Snipping Tool, recording the screen, about 40 seconds | `SnippingTool.exe`: `XamlWindow` titled `Recording toolbar`, and a `RecordingAreaIndicatorWindow`, for exactly the recording | No change |
| Teams, Zoom, OBS, Edge; sharing one window or one tab | Not measured: Teams was skipped, Zoom and OBS aren't installed on that PC | Not measured |

What it showed:

- **The capture keys recorded neither capture.** Both keys exist, but their newest entries (Slack, Snipping Tool, Chrome) were from November. Neither the Meet share nor the recording added or updated an entry, and no stop time was ever zero. On this build they don't tell that a capture is open. They may record only some captures (perhaps an app's first, or one without the yellow border); that wasn't established. This differs from [W5] and [W6], so the keys need checking on other builds before a spike relies on them.
- **Each app's own indicator window tracked its capture,** within the 250 ms poll at both ends: Chrome's bar, and Snipping Tool's toolbar and area indicator. Listing windows needs no permission on Windows. These signals are per app, and Chrome's title is localised [W6].
- **`NarratorHelperWindow` (`svchost.exe`) is not a signal.** It came and went with Chrome's bar and Snipping Tool's toolbar, but also with Snipping Tool's selection overlay before any recording.
- **`SHQueryUserNotificationState` doesn't see sharing.** It read "accepts notifications" through the share and the recording, and "busy" only for moments (0.4 to 4 s) while a full-screen overlay opened.
- **Presenter Mode during the Meet share** (manual, as built): the viewer, on a phone, saw the whole screen with the window in use sharp and everything else blurred, across both screens as windows moved between them.

---

## Recognising each app

All of this comes from other projects' code and issues, not from the vendors. Each item can break with an app update.

- **Zoom, Windows.** `CptHost.exe` ("Zoom Sharing Host") runs for the whole meeting, so the process alone means "in a meeting". Its window is titled `sharing frame` while sharing and `unsharing frame` otherwise [W8]. One crate still treats the process alone as sharing [W6].
- **Teams, Windows.** The new Teams (`ms-teams.exe`) starts no extra process, but shows a `ScreenBorderWindow` only while sharing [W8].
- **Browsers (Meet and others), Windows.** Chrome and Edge show a bar titled "… is sharing your screen"; one crate matches it in four languages, so the title is localised [W6]. Chrome's bar always sits on the primary display [W5].
- **Mac.** The window names above ([M14]) need Screen Recording permission. Zoom's helper processes have no windows of their own on the Mac [M14].
- **Slack huddles.** Only "in a huddle" detection was found (window title `Huddles - <workspace> - Slack` in a browser), nothing specific to sharing [A4].
- **Discord.** No share indicator window on the Mac [M14]; on Windows it registers a capture in `ConsentStore` [W5].

---

## What other apps do

- **Muzzle** (Mac, turns on Do Not Disturb while sharing).
  - Its author told Built In that when macOS begins screen sharing, "Apple uses something called a private API to disclose that event", and that this triggers Muzzle [A1]. The API is not named anywhere found.
  - Its help page says the app "sits 100% idle until a screen-sharing session starts or ends" and "does absolutely no polling", and mentions "some secret sauce in macOS" found in place of `mach_override` [A2]. So detection is event-driven.
  - It asks for **Accessibility** permission, but for switching Do Not Disturb, not for detection [A2].
  - Its site lists Slack, Join Me, Google Hangouts, Zoom and BlueJeans [A2]. The last release listed is 1.9, June 2021, and the newest macOS named in the notes is Big Sur [A2].
- **maclens and ThockBox** (Mac, open source): the private screen-watcher flag through `dlsym` [M2][M3].
- **Omi** (Mac, open source): share-indicator window titles for Zoom, Teams and browsers [M14].
- **Ghostty** (Mac terminal): discussed mirroring, the Catalyst property and Do Not Disturb as signals for delaying update prompts; commenters raised the DisplayLink problem [M5].
- **HDR Switch** and the **is-screen-sharing** crate (Windows, open source): the `ConsentStore` capture keys, plus share-bar windows in the crate [W5][W6].
- **bellwether** (Windows, open source): process list plus the Zoom and Teams windows above, and `SHQueryUserNotificationState` for full screen [W8].
- **The operating systems.** macOS can turn notifications off "when mirroring or sharing the display" [M17]. Windows can turn on Do Not Disturb "when duplicating the display" [W11].
- **Zoom** has its own "Silence system notifications when sharing desktop" setting, described as Windows only [A3].

---

## What a spike should measure

- **Coverage, per signal and per app.** Zoom, Teams, Meet in Chrome, Safari and Edge, Slack huddles, Discord; share of a whole screen, of one window and of one tab; the system recorder (Cmd-Shift-5, Snipping Tool, Game Bar), OBS, Loom; AirPlay, Sidecar and a projector.
- **False positives.** DisplayLink or InstantView docks, screenshot tools, window switchers and colour pickers, remote-desktop tools, the browser's share picker opened and cancelled, a stale `ConsentStore` entry after a crash. Record how long each signal stays on.
- **Latency.** Time from "Share" to the signal, and from "Stop" to its end. Polling (2 s in ThockBox) against events (`CGSRegisterNotifyProc`, `RegNotifyChangeKeyValue`).
- **Permission prompts.** Confirm that no Screen Recording, Accessibility, Camera or Microphone prompt appears, and that nothing new shows under Privacy & Security, on a clean user account.
- **Idle cost.** CPU with the detector on and nothing being shared.
- **Versions.** macOS 14, 15 and the current release; Windows 11 23H2 and later. Check that the private symbol resolves on each, and what the window list returns for owner names without permission.
- **Notarisation.** Submit a build that resolves the private symbol with `dlsym` and record the result.
- **Failure behaviour.** With the symbol or the registry key missing, the feature must switch itself off and say so.

---

## Not confirmed

- Which private API Muzzle uses, and whether Muzzle still works on macOS 14 or later.
- Whether `CGSIsScreenWatcherPresent` turns true for AirPlay mirroring, for a share of a single window, or for a share of a browser tab. The reports found cover Zoom sharing and a `screencapture` recording only.
- Whether the `CGSRegisterNotifyProc` events (1502, 1503) still fire on macOS 14 or later. The only source is from 2021.
- Whether notarisation objects to a private SkyLight symbol resolved at run time. No source was found either way.
- Whether `CGDisplayIsInMirrorSet` is true for an AirPlay mirror, and whether the mirroring calls need no permission (none is reported; not tested).
- Whether window owner names are readable without Screen Recording on macOS 14 and 15. Sources disagree [M7].
- Whether a share toolbar can be recognised without titles, from owner, layer and bounds alone.
- Where Windows presentation settings keep their on/off state in the registry. No source was found; `SHQueryUserNotificationState` is the documented way to read it.
- Whether any public API lists Desktop Duplication clients. None was found; this is absence of evidence.
- Whether Windows' `ConsentStore` capture keys record shares on any current Windows 11 build. The sources are two third-party projects; on build 26300 they recorded neither a Meet share nor a Snipping Tool recording ([Measured on Windows 11](#measured-on-windows-11)).
- Which captures the `ConsentStore` capture keys do record, and when.
- Whether `FocusSessionManager` works from an unpackaged Win32 process, and whether it reports Do Not Disturb or only Focus sessions.
- Whether the macOS "notifications off when sharing" setting changes anything an app can read.
- Whether `UIScreen.isCaptured` is deprecated. Apple's documentation data appeared to say so; it was not cross-checked.
- How a browser shows that a single tab is being shared. One blog post says it uses different, in-page UI from the "is sharing your screen" bar; it was not read.
- Everything cited to a source marked †.

---

## Sources

macOS:

- **[M1]** MacPaw, [Detecting Screen Capture in macOS and iOS](https://macpaw.tech/research/is-mac-screen-captured/) (2021; read through the Internet Archive): `CGSIsScreenWatcherPresent`, `CGSRegisterNotifyProc` codes 1502/1503, log streams, Slack logging nothing.
- **[M2]** maclens, [issue #28](https://github.com/amrakshay/maclens/issues/28): `SLSIsScreenWatcherPresent` with Zoom on macOS 26.6.1, no permission; owner names without permission; window list not enough alone.
- **[M3]** ThockBox, [pull request #100](https://github.com/Bruno-Alumn/ThockBox/pull/100): `CGSIsScreenWatcherPresent` via `dlsym`, 2-second poll, no notification found.
- **[M4]** Apple, [ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit) and [SCShareableContent](https://developer.apple.com/documentation/screencapturekit/scshareablecontent): displays, apps and windows your app can capture; nothing about other apps' streams.
- **[M5]** Ghostty, [discussion #9056](https://github.com/ghostty-org/ghostty/discussions/9056): candidate signals, DisplayLink and regular-capture false positives.
- **[M6]** Plugable, [InstantView and Screen Recording](https://kb.plugable.com/docking-stations/macos-instantview-and-screen-recording-troubleshooting): the purple "Currently Sharing" indicator appears for a display driver.
- **[M7]** Rayglott, [issue #2](https://github.com/hosseinsamooni/Rayglott/issues/2): titles withheld without Screen Recording, owner names version-dependent; yabai, [issue #278](https://github.com/asmvik/yabai/issues/278) †: titles on Catalina. An Apple forum post † reports the opposite on owner names; its address was not kept.
- **[M8]** YellowDot, [release notes v2.4](https://github.com/FuzzyIdeas/YellowDot/releases): finds the indicator by the `AudioVideoModule` name; needs Screen Recording.
- **[M9]** Apple Developer Forums, [How to detect screen sharing on macOS?](https://developer.apple.com/forums/thread/667549) (unanswered in the text found); Apple Community, ["Currently Sharing" never goes away](https://discussions.apple.com/thread/255984680) †.
- **[M10]** Apple, [CGDisplayIsInMirrorSet](https://developer.apple.com/documentation/coregraphics/cgdisplayisinmirrorset(_:)) and [CGDisplayMirrorsDisplay](https://developer.apple.com/documentation/coregraphics/cgdisplaymirrorsdisplay(_:)); Nonstrict, [Display reconfigurations on macOS](https://nonstrict.eu/blog/2023/display-reconfigurations-on-macos/) †: callbacks on AirPlay and Sidecar.
- **[M11]** Apple, [What's new in ScreenCaptureKit (WWDC23)](https://developer.apple.com/videos/play/wwdc2023/10136/): every `SCStream` shows in the Video menu bar item; Chromium, [issue 40273487](https://issues.chromium.org/issues/40273487) †: `CGDisplayStream` deprecated in macOS 14.
- **[M12]** [How sigstop knows you are on a call, with zero permissions](https://dev.to/mohamedelshesheny/how-sigstop-knows-you-are-on-a-call-with-zero-permissions-1kfj); shepetal, [pull request #169](https://github.com/backant-io/shepetal/pull/169) †; [on-air](https://github.com/neilmurrayee/on-air) †: the two "running somewhere" properties, no permission, caveats (the caveats are from the two † sources).
- **[M13]** ficha, [pull request #49](https://github.com/lucastkacz/ficha/pull/49): microphone verified, camera never seen running, macOS 26.
- **[M14]** Omi, [issue #12105](https://github.com/BasedHardware/omi/issues/12105): share-indicator window names; Discord has none. meeting-capture, [issue #28](https://github.com/ericboehs/meeting-capture/issues/28) †: the Zoom names on Zoom 7.1.9.
- **[M15]** Apple, [INFocusStatusCenter](https://developer.apple.com/documentation/intents/infocusstatuscenter); Checkpoint, [issue #2](https://github.com/rkrevolution/Checkpoint/issues/2) † and Mattermost desktop, [pull request #4022](https://github.com/mattermost/desktop/pull/4022) †: entitlement and prompt reports, and the dead `dndstart`/`dndend` notifications.
- **[M16]** Apple, [UIScreen.isCaptured](https://developer.apple.com/documentation/uikit/uiscreen/iscaptured): Mac Catalyst only; recording, mirroring, AirPlay.
- **[M17]** Apple Support, [Change Notifications settings on Mac](https://support.apple.com/guide/mac-help/change-notifications-settings-on-mac-mchl205da693/mac): the mirroring or sharing setting.
- **[M18]** Apple, [NSWindow.SharingType.none](https://developer.apple.com/documentation/appkit/nswindow/sharingtype-swift.enum/none).

Windows:

- **[W1]** Microsoft, [SHQueryUserNotificationState](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shqueryusernotificationstate) and [QUERY_USER_NOTIFICATION_STATE](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ne-shellapi-query_user_notification_state).
- **[W2]** Microsoft, [QueryDisplayConfig](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-querydisplayconfig); Microsoft Q&A, [identifying a cloned monitor](https://learn.microsoft.com/en-us/answers/questions/326122/can-external-monitor-adapterid-be-used-to-identify) †.
- **[W3]** Microsoft, [Policy CSP: ADMX_MobilePCPresentationSettings](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-mobilepcpresentationsettings) †.
- **[W4]** Microsoft, [Screen capture](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/screen-capture) and [Windows.Graphics.Capture](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture): the yellow border; no session listing.
- **[W5]** [HDR Switch README](https://github.com/preunec-gmbh/hdr-switch): the capture keys, `RegNotifyChangeKeyValue`, the Chrome picker sequence, apps that register.
- **[W6]** [is-screen-sharing](https://github.com/pleahmacaka/is-screen-sharing) (README and `src/win.rs`): the same keys, share-bar titles, `cpthost.exe`.
- **[W7]** David Arno, [Using the registry to monitor webcam and microphone use](https://davidarno.org/using-the-registry-to-monitor-webcam-and-microphone-use/); Velociraptor, [Windows.Registry.CapabilityAccessManager](https://docs.velociraptor.app/exchange/artifacts/pages/windows.registry.capabilityaccessmanager/) †.
- **[W8]** bellwether, [pull request #7](https://github.com/Fanzoo/bellwether/pull/7): `CptHost.exe` and its frames, Teams' `ScreenBorderWindow`.
- **[W9]** klepsydra, [issue #48](https://github.com/ajbarea/klepsydra/issues/48): WNF state measured, `SHQueryUserNotificationState` blind to Do Not Disturb; Microsoft Q&A, [How to programmatically determine Do Not Disturb mode status?](https://learn.microsoft.com/en-us/answers/questions/2182613/how-to-programmatically-determine-do-not-disturb-m) †; Rafael Rivera, [gist](https://gist.github.com/riverar/980120d7e3a13ed8b1d665cf974c8e31) †.
- **[W10]** Microsoft, [Detect and react to focus session state](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/applifecycle/focus-session).
- **[W11]** Microsoft Support, [Notifications and Do Not Disturb in Windows](https://support.microsoft.com/en-us/windows/notifications-and-do-not-disturb-in-windows-feeca47f-0baf-5680-16f0-8801db1a8466).
- **[W12]** [streaming-indicator-for-discord](https://github.com/tallcat4/streaming-indicator-for-discord) †: the same `LastUsedTimeStop` = 0 test, for Discord; Sentinel, [release 3.9.2](https://github.com/Gorstaks/Sentinel/releases/tag/v3.9.2) †: Desktop Duplication and GDI captures are not recorded there.

Apps:

- **[A1]** Built In, [How to Make Zoom Video Conferencing Less Awkward](https://builtin.com/remote-work/work-from-home-zoom-meetings): interview with Muzzle's author. Muzzle's own issue tracker ([issue #90](https://github.com/bdkjones/MuzzleApp/issues/90) †, seen through a mirror) says switching Do Not Disturb goes through the accessibility layer, for want of an API.
- **[A2]** Muzzle, [home page](https://muzzleapp.com/), [help](https://muzzleapp.com/help) and [release notes](https://muzzleapp.com/updates).
- **[A3]** Zoom Support, [Changing settings in the desktop app](https://support.zoom.com/hc/en/article?id=zm_kb&sysparm_article=KB0060612) † (the page could not be fetched).
- **[A4]** screenpipe, [pull request #6992](https://github.com/screenpipe/screenpipe/pull/6992) †.
