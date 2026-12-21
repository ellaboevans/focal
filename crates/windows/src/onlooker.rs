//! The onlooker guard on Windows (ADR-044; spike S14): the front camera
//! through `Windows.Media.Capture`, and `Windows.Media.FaceAnalysis
//! .FaceDetector` on at most `onlooker::FPS` frames a second. Only each
//! face's box reaches the engine (`focal_core::onlooker` decides); frames
//! are looked at in memory on the camera's own thread and let go. Nothing
//! about a frame is stored, sent or logged, and neither are face counts.
//!
//! The camera runs on a thread of its own, so opening and closing it (a
//! second or so) never holds up the blur. Faces go to the main window as
//! `WM_GUARD`.
//!
//! What decides whether the camera may run (`conditions`):
//! - **access:** Windows' camera privacy settings (Settings › Privacy &
//!   security › Camera, "Let desktop apps access your camera"). There is
//!   no prompt for a desktop app: if the setting is off, opening the
//!   camera is refused, and the guard says so.
//! - **battery:** `GetSystemPowerStatus`, for "only on battery".
//! - **the screen asleep, the lid closed or the PC locked:** the display
//!   state and lid switch notifications, and the session lock, folded into
//!   `Conditions::lid_open` ("the camera can be of use"). Sleep itself is
//!   the engine's `Suspension::Sleep`.
//!
//! `FaceDetector` reports boxes only: no confidence and no head pose
//! (S14). Each face goes to the engine with confidence 1 and no yaw, so
//! "only faces looking at the screen" can't tell a profile from a face
//! turned to the screen here; the detector mostly finds faces turned
//! towards the camera anyway.

use std::cell::Cell;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use focal_core::onlooker::{Access, Conditions, FPS, Face};
use windows::Devices::Enumeration::Panel;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Capture::Frames::{MediaFrameFormat, MediaFrameReader, MediaFrameReaderAcquisitionMode, MediaFrameSource, MediaFrameSourceGroup, MediaFrameSourceKind};
use windows::Media::Capture::{MediaCapture, MediaCaptureInitializationSettings, MediaCaptureMemoryPreference, MediaCaptureSharingMode, StreamingCaptureMode};
use windows::Media::FaceAnalysis::FaceDetector;
use windows::Media::MediaProperties::MediaEncodingSubtypes;
use windows::Win32::Foundation::{E_ACCESSDENIED, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Power::{GetSystemPowerStatus, POWERBROADCAST_SETTING, RegisterPowerSettingNotification, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemServices::{GUID_CONSOLE_DISPLAY_STATE, GUID_LIDSWITCH_STATE_CHANGE};
use windows::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_WINDOW_HANDLE, PostMessageW, WM_APP};
use windows::core::{HSTRING, w};

/// To the main window from the camera's thread. `wParam`: [`FRAME`] (the
/// faces wait in [`latest`]), or [`FAILED`] with `lParam` 1 when camera
/// access was refused.
pub const WM_GUARD: u32 = WM_APP + 55;
pub const FRAME: usize = 0;
pub const FAILED: usize = 1;

/// The smallest frame width taken: a face at the desk is about a tenth of
/// it (S14), well over `onlooker::MIN_WIDTH`.
const MIN_FRAME_WIDTH: u32 = 640;

/// The newest frame's faces, waiting for the main window.
static FACES: Mutex<Option<Vec<Face>>> = Mutex::new(None);

/// The newest frame's faces, if one came since the last call.
pub fn latest() -> Option<Vec<Face>> {
    FACES.lock().ok()?.take()
}

thread_local! {
    static DISPLAY_ON: Cell<bool> = const { Cell::new(true) };
    static LID_OPEN: Cell<bool> = const { Cell::new(true) };
    static SESSION_LOCKED: Cell<bool> = const { Cell::new(false) };
    /// Opening the camera was refused for want of access, since the guard
    /// was last turned on.
    static REFUSED: Cell<bool> = const { Cell::new(false) };
}

/// Ask Windows to say when the display sleeps or wakes and when the lid
/// closes or opens (`WM_POWERBROADCAST`, `PBT_POWERSETTINGCHANGE`). For
/// the life of the process; each says its current state at once.
pub fn listen(main: HWND) {
    for guid in [GUID_CONSOLE_DISPLAY_STATE, GUID_LIDSWITCH_STATE_CHANGE] {
        if let Err(e) = unsafe { RegisterPowerSettingNotification(HANDLE(main.0), &guid, DEVICE_NOTIFY_WINDOW_HANDLE) } {
            log::warn!("onlooker guard: a power notification is unavailable ({e})");
        }
    }
}

/// A `PBT_POWERSETTINGCHANGE` (`lparam`: a `POWERBROADCAST_SETTING`).
/// Returns whether it was one of ours.
pub fn power_setting(lparam: LPARAM) -> bool {
    let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
    if setting.DataLength < 4 {
        return false;
    }
    let value = unsafe { std::ptr::read_unaligned(setting.Data.as_ptr().cast::<u32>()) };
    if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
        // 0 off, 1 on, 2 dimmed: dimmed is still in use.
        DISPLAY_ON.set(value != 0);
        true
    } else if setting.PowerSetting == GUID_LIDSWITCH_STATE_CHANGE {
        LID_OPEN.set(value != 0);
        true
    } else {
        false
    }
}

pub fn session_locked(locked: bool) {
    SESSION_LOCKED.set(locked);
}

/// Opening the camera was refused (`true`), or the guard was turned off and
/// on again, which tries afresh (`false`).
pub fn set_refused(refused: bool) {
    REFUSED.set(refused);
}

/// What decides whether the camera may run, now.
pub fn conditions() -> Conditions {
    let access = if REFUSED.get() || camera_denied() { Access::Denied } else { Access::Granted };
    let mut power = SYSTEM_POWER_STATUS::default();
    let on_battery = match unsafe { GetSystemPowerStatus(&mut power) } {
        // 128: no battery; 255: unknown.
        Ok(()) if power.BatteryFlag & 128 == 0 && power.BatteryFlag != 255 => Some(power.ACLineStatus == 0),
        _ => None,
    };
    Conditions { access, on_battery, lid_open: DISPLAY_ON.get() && LID_OPEN.get() && !SESSION_LOCKED.get() }
}

/// Whether Windows' camera privacy settings keep desktop apps from the
/// camera: for everyone (the machine), for this user, or for desktop apps.
fn camera_denied() -> bool {
    const STORE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
    let read = |root: HKEY, key: &str| -> Option<String> {
        let key = HSTRING::from(key);
        let mut buf = [0u16; 32];
        let mut len = size_of_val(&buf) as u32;
        let e = unsafe { RegGetValueW(root, &key, w!("Value"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
        e.is_ok().then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    };
    let deny = |v: Option<String>| v.is_some_and(|v| v.eq_ignore_ascii_case("Deny"));
    deny(read(HKEY_LOCAL_MACHINE, STORE)) || deny(read(HKEY_CURRENT_USER, STORE)) || deny(read(HKEY_CURRENT_USER, &format!(r"{STORE}\NonPackaged")))
}

/// The camera while it runs. Dropping it (or [`Camera::stop`]) closes it
/// on its own thread.
pub struct Camera {
    stop: mpsc::Sender<()>,
}

impl Camera {
    /// Open the front camera and start looking, on a thread of its own.
    /// Failures arrive later as [`FAILED`].
    pub fn start(main: HWND) -> Camera {
        let (stop, stopped) = mpsc::channel();
        let main = main.0 as isize;
        let _ = std::thread::Builder::new().name("onlooker guard".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let post = move |what: usize, l: isize| unsafe {
                let _ = PostMessageW(Some(HWND(main as *mut _)), WM_GUARD, WPARAM(what), LPARAM(l));
            };
            match run(&stopped, move || post(FRAME, 0)) {
                Ok(()) => {}
                Err(e) => {
                    let denied = e.code() == E_ACCESSDENIED;
                    log::warn!("onlooker guard: the camera didn't start: {}", if denied { "access refused in Windows' camera privacy settings".to_string() } else { e.message() });
                    post(FAILED, isize::from(denied));
                }
            }
            unsafe { CoUninitialize() };
        });
        Camera { stop }
    }

    pub fn stop(self) {
        let _ = self.stop.send(());
    }
}

/// The front colour camera's source group: one on the front panel, else
/// the first colour camera there is.
fn front_camera() -> windows::core::Result<Option<MediaFrameSourceGroup>> {
    let mut first = None;
    for g in MediaFrameSourceGroup::FindAllAsync()?.join()? {
        let colour = g.SourceInfos()?.into_iter().find(|i| i.SourceKind().ok() == Some(MediaFrameSourceKind::Color));
        let Some(info) = colour else { continue };
        let panel = info.DeviceInformation().ok().and_then(|d| d.EnclosureLocation().ok()).and_then(|e| e.Panel().ok());
        if panel == Some(Panel::Front) {
            return Ok(Some(g));
        }
        first.get_or_insert(g);
    }
    Ok(first)
}

fn open(group: &MediaFrameSourceGroup, mode: MediaCaptureSharingMode) -> windows::core::Result<(MediaCapture, MediaFrameSource)> {
    let settings = MediaCaptureInitializationSettings::new()?;
    settings.SetSourceGroup(group)?;
    settings.SetSharingMode(mode)?;
    settings.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
    settings.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
    let capture = MediaCapture::new()?;
    capture.InitializeWithSettingsAsync(&settings)?.join()?;
    let source = capture
        .FrameSources()?
        .into_iter()
        .filter_map(|kv| kv.Value().ok())
        .find(|s| s.Info().and_then(|i| i.SourceKind()).ok() == Some(MediaFrameSourceKind::Color))
        .ok_or_else(|| windows::core::Error::new(windows::core::HRESULT(0x80004005u32 as i32), "the camera has no colour stream"))?;
    Ok((capture, source))
}

/// The smallest format at least [`MIN_FRAME_WIDTH`] wide, at its lowest
/// frame rate (S14: 640×360 at 15 fps on the test laptop).
fn smallest(source: &MediaFrameSource) -> windows::core::Result<Option<MediaFrameFormat>> {
    let key = |f: &MediaFrameFormat| -> Option<(u32, u32, u64)> {
        let v = f.VideoFormat().ok()?;
        let r = f.FrameRate().ok()?;
        let fps = f64::from(r.Numerator().ok()?) / f64::from(r.Denominator().ok()?.max(1));
        Some((v.Width().ok()?, v.Height().ok()?, (fps * 100.0) as u64))
    };
    let mut formats: Vec<(MediaFrameFormat, (u32, u32, u64))> = source.SupportedFormats()?.into_iter().filter_map(|f| key(&f).map(|k| (f, k))).filter(|(_, k)| k.0 >= MIN_FRAME_WIDTH).collect();
    formats.sort_by_key(|(_, (w, h, fps))| (u64::from(*w) * u64::from(*h), *fps));
    Ok(formats.into_iter().next().map(|(f, _)| f))
}

/// Open the camera and look until told to stop.
fn run(stopped: &mpsc::Receiver<()>, frame: impl Fn() + Send + 'static) -> windows::core::Result<()> {
    let Some(group) = front_camera()? else {
        return Err(windows::core::Error::new(windows::core::HRESULT(0x80004005u32 as i32), "no camera"));
    };
    // Exclusive, to choose a small format. If another app (a call) has
    // the camera, share it at the format that app chose.
    let (capture, source, shared) = match open(&group, MediaCaptureSharingMode::ExclusiveControl) {
        Ok((c, s)) => (c, s, false),
        Err(e) if e.code() == E_ACCESSDENIED => return Err(e),
        Err(_) => {
            let (c, s) = open(&group, MediaCaptureSharingMode::SharedReadOnly)?;
            (c, s, true)
        }
    };
    if !shared && let Some(format) = smallest(&source)? {
        source.SetFormatAsync(&format)?.join()?;
    }
    let detector = FaceDetector::CreateAsync()?.join()?;
    let wanted = if FaceDetector::IsBitmapPixelFormatSupported(BitmapPixelFormat::Gray8).unwrap_or(false) { BitmapPixelFormat::Gray8 } else { BitmapPixelFormat::Nv12 };
    let reader: MediaFrameReader = capture.CreateFrameReaderWithSubtypeAsync(&source, &MediaEncodingSubtypes::Nv12()?)?.join()?;
    // Only the newest frame: older ones are dropped, never queued.
    reader.SetAcquisitionMode(MediaFrameReaderAcquisitionMode::Realtime)?;
    let gap = Duration::from_secs_f64(1.0 / FPS);
    let last = Arc::new(Mutex::new(Instant::now() - gap));
    let token = reader.FrameArrived(&TypedEventHandler::new(move |r: windows::core::Ref<MediaFrameReader>, _| {
        let Some(r) = r.as_ref() else { return Ok(()) };
        let Ok(arrived) = r.TryAcquireLatestFrame() else { return Ok(()) };
        // At most `FPS` a second; one at a time (events can overlap).
        let Ok(mut l) = last.try_lock() else { return Ok(()) };
        if l.elapsed() < gap {
            return Ok(());
        }
        *l = Instant::now();
        let faces = (|| -> windows::core::Result<Vec<Face>> {
            let bitmap = arrived.VideoMediaFrame()?.SoftwareBitmap()?;
            let input = if bitmap.BitmapPixelFormat()? == wanted { bitmap.clone() } else { SoftwareBitmap::Convert(&bitmap, wanted)? };
            let (w, h) = (f64::from(input.PixelWidth()?), f64::from(input.PixelHeight()?));
            let found = detector.DetectFacesAsync(&input)?.join()?;
            let _ = input.Close();
            let _ = bitmap.Close();
            Ok(found
                .into_iter()
                .filter_map(|f| f.FaceBox().ok())
                .map(|b| Face { confidence: 1.0, yaw: None, x: f64::from(b.X) / w, y: f64::from(b.Y) / h, w: f64::from(b.Width) / w, h: f64::from(b.Height) / h })
                .collect())
        })();
        let _ = arrived.Close();
        if let Ok(faces) = faces
            && let Ok(mut slot) = FACES.lock()
        {
            *slot = Some(faces);
            frame();
        }
        Ok(())
    }))?;
    reader.StartAsync()?.join()?;
    log::info!("onlooker guard: the camera is on{}", if shared { " (shared with another app)" } else { "" });
    // Until told to stop, or the guard is gone.
    let _ = stopped.recv();
    let _ = reader.RemoveFrameArrived(token);
    let _ = reader.StopAsync().and_then(|op| op.join());
    let _ = reader.Close();
    let _ = capture.Close();
    if let Ok(mut slot) = FACES.lock() {
        *slot = None;
    }
    log::info!("onlooker guard: the camera is off");
    Ok(())
}
