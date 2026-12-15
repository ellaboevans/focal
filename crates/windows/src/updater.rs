//! Updates through WinSparkle (ADR-036), the Windows form of the Mac's
//! Sparkle. WinSparkle.dll is installed next to focal.exe and loaded at
//! run time, so a build without it still works: Check for Updates then
//! opens the changelog in the browser, as before.
//!
//! WinSparkle's own scheduled check always opens its window when it finds
//! an update. Focal shouldn't put a window in front of the app in use
//! unasked, so, as on the Mac, a found update is only a reminder: Focal
//! reads the feed itself once a day, and when it offers a newer version
//! the tray icon gets a dot and the menu says "Update to Focal x.y.z…".
//! Only a click opens WinSparkle, which shows the notes, downloads the
//! installer, checks its signature and runs it silently. The installer
//! quits Focal, updates it and starts it again (focal.iss).

use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use focal_core::updates;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{HSTRING, PCSTR, PCWSTR, w};

/// Posted to the main window when the daily check finds an update, so the
/// tray shows it.
pub const WM_UPDATE_FOUND: u32 = WM_APP + 4;
/// Posted to the main window, from this or the settings process, to check
/// now (Check for Updates…).
pub const WM_CHECK_UPDATES: u32 = WM_APP + 5;

/// Where WinSparkle keeps "Skip This Version" and its other state, under
/// HKEY_CURRENT_USER.
const REGISTRY_PATH: &str = "Software\\Focal\\WinSparkle";
/// The first check after Focal starts waits this long, so it never slows
/// a login.
const FIRST_CHECK: Duration = Duration::from_secs(90);

type Void = unsafe extern "C" fn();
type SetStr = unsafe extern "C" fn(*const c_char);
type SetKey = unsafe extern "C" fn(*const c_char) -> c_int;
type SetDetails = unsafe extern "C" fn(*const u16, *const u16, *const u16);
type SetInt = unsafe extern "C" fn(c_int);

/// The few WinSparkle functions Focal calls.
struct WinSparkle {
    init: Void,
    cleanup: Void,
    check_with_ui: Void,
}

static SPARKLE: OnceLock<Option<WinSparkle>> = OnceLock::new();
static MAIN: AtomicIsize = AtomicIsize::new(0);
static AUTOMATIC: AtomicBool = AtomicBool::new(true);
static WAITING: Mutex<Option<String>> = Mutex::new(None);
/// The last check a phone asked for (ADR-037): when, in Unix seconds, and
/// how it went.
static QUIET: Mutex<Option<(u64, Quiet)>> = Mutex::new(None);

/// How a check a phone asked for went.
#[derive(Clone, Debug, PartialEq)]
pub enum Quiet {
    Checking,
    Done,
    Failed(String),
}

fn proc<T: Copy>(lib: HMODULE, name: &[u8]) -> Option<T> {
    let f = unsafe { GetProcAddress(lib, PCSTR(name.as_ptr())) }?;
    // SAFETY: `T` is the function's C signature from winsparkle.h.
    Some(unsafe { std::mem::transmute_copy::<_, T>(&f) })
}

fn exe_dir() -> Option<std::path::PathBuf> {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
    (n > 0 && n < buf.len()).then(|| std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(Into::into))?
}

fn load() -> Option<WinSparkle> {
    let path = exe_dir()?.join("WinSparkle.dll");
    if !path.exists() {
        log::info!("updates: no WinSparkle.dll next to focal.exe; Check for Updates opens the changelog");
        return None;
    }
    let lib = match unsafe { LoadLibraryExW(&HSTRING::from(path.as_os_str()), None, LOAD_WITH_ALTERED_SEARCH_PATH) } {
        Ok(lib) => lib,
        Err(e) => {
            log::error!("updates: could not load WinSparkle.dll: {e}");
            return None;
        }
    };
    let sparkle = WinSparkle {
        init: proc(lib, b"win_sparkle_init\0")?,
        cleanup: proc(lib, b"win_sparkle_cleanup\0")?,
        check_with_ui: proc(lib, b"win_sparkle_check_update_with_ui\0")?,
    };
    let feed: SetStr = proc(lib, b"win_sparkle_set_appcast_url\0")?;
    let key: SetKey = proc(lib, b"win_sparkle_set_eddsa_public_key\0")?;
    let details: SetDetails = proc(lib, b"win_sparkle_set_app_details\0")?;
    let registry: SetStr = proc(lib, b"win_sparkle_set_registry_path\0")?;
    let automatic: SetInt = proc(lib, b"win_sparkle_set_automatic_check_for_updates\0")?;
    let c = |s: &str| CString::new(s).unwrap_or_default();
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (company, app, version) = (wide("Evans Elabo"), wide("Focal"), wide(env!("CARGO_PKG_VERSION")));
    unsafe {
        feed(c(updates::WINDOWS_FEED).as_ptr());
        if key(c(updates::public_key()).as_ptr()) != 1 {
            log::error!("updates: WinSparkle refused the update key; updates are off");
            return None;
        }
        details(company.as_ptr(), app.as_ptr(), version.as_ptr());
        registry(c(REGISTRY_PATH).as_ptr());
        // Focal's own check finds updates (see the module comment);
        // WinSparkle only acts on a click.
        automatic(0);
        (sparkle.init)();
    }
    Some(sparkle)
}

/// Start WinSparkle and the daily check. `automatic` is the
/// `check_for_updates` setting.
pub fn start(main: HWND, automatic: bool) {
    MAIN.store(main.0 as isize, Ordering::Relaxed);
    AUTOMATIC.store(automatic, Ordering::Relaxed);
    if SPARKLE.get_or_init(load).is_none() {
        return;
    }
    log::info!("updates: WinSparkle started; daily checks {}", if automatic { "on" } else { "off" });
    let spawned = std::thread::Builder::new().name("focal-updates".into()).spawn(|| {
        std::thread::sleep(FIRST_CHECK);
        loop {
            if AUTOMATIC.load(Ordering::Relaxed) {
                check_quietly();
            }
            std::thread::sleep(Duration::from_secs(updates::CHECK_INTERVAL));
        }
    });
    if let Err(e) = spawned {
        log::error!("updates: could not start the daily check: {e}");
    }
}

/// Follow the `check_for_updates` setting after a change.
pub fn follow(automatic: bool) {
    if AUTOMATIC.swap(automatic, Ordering::Relaxed) != automatic {
        log::info!("updates: daily checks {}", if automatic { "on" } else { "off" });
    }
}

/// The version a daily check found, until the person opens it.
pub fn waiting() -> Option<String> {
    WAITING.lock().ok().and_then(|w| w.clone())
}

/// The daily check, on its own thread: read the feed, and if it offers a
/// version newer than this one that wasn't skipped, remind.
fn check_quietly() {
    // Offline, say: try again tomorrow, quietly.
    if let Err(e) = look() {
        log::info!("updates: could not read the feed: {e}");
    }
}

/// Read the feed; remind of a newer version that wasn't skipped.
fn look() -> Result<(), String> {
    let feed = fetch(updates::WINDOWS_FEED)?;
    let Some(newest) = updates::newest(&feed) else { return Ok(()) };
    if !updates::is_newer(&newest, env!("CARGO_PKG_VERSION")) || skipped().as_deref() == Some(newest.as_str()) {
        return Ok(());
    }
    log::info!("updates: Focal {newest} is available");
    if let Ok(mut w) = WAITING.lock() {
        *w = Some(newest);
    }
    post(WM_UPDATE_FOUND);
    Ok(())
}

/// Whether this copy can check for updates itself (WinSparkle is here).
pub fn available() -> bool {
    SPARKLE.get().is_some_and(Option::is_some)
}

/// The last check a phone asked for.
pub fn quiet() -> Option<(u64, Quiet)> {
    QUIET.lock().ok().and_then(|q| q.clone())
}

/// Look for a new version now without showing anything on this PC, for a
/// phone (ADR-037). An update it finds becomes the one `waiting`, with the
/// tray's dot, as for the daily check. `now` is in Unix seconds.
pub fn check_for_phone(now: u64) -> Result<(), String> {
    if !available() {
        return Err("This copy of Focal can't check for updates itself".into());
    }
    if matches!(quiet(), Some((at, Quiet::Checking)) if now.saturating_sub(at) < 45) {
        return Err("Focal is already checking".into());
    }
    let set = |q: Quiet| {
        if let Ok(mut slot) = QUIET.lock() {
            *slot = Some((now, q));
        }
    };
    set(Quiet::Checking);
    log::info!("updates: checking now, quietly");
    let spawned = std::thread::Builder::new().name("focal-update-check".into()).spawn(move || {
        let outcome = look();
        if let Ok(mut slot) = QUIET.lock() {
            *slot = Some((now, outcome.map_or_else(Quiet::Failed, |()| Quiet::Done)));
        }
    });
    if let Err(e) = spawned {
        set(Quiet::Failed(e.to_string()));
    }
    Ok(())
}

/// The version "Skip This Version" was chosen for, in WinSparkle's window.
fn skipped() -> Option<String> {
    let mut buf = [0u16; 64];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(REGISTRY_PATH),
            w!("SkipThisVersion"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    read.is_ok().then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

fn post(message: u32) {
    let main = HWND(MAIN.load(Ordering::Relaxed) as *mut c_void);
    if !main.is_invalid() {
        let _ = unsafe { PostMessageW(Some(main), message, WPARAM(0), LPARAM(0)) };
    }
}

/// "Check for Updates…": WinSparkle's check, with its window, or the
/// changelog without WinSparkle. With an update waiting, this shows it.
pub fn check_now() {
    match SPARKLE.get().and_then(Option::as_ref) {
        Some(s) => {
            if let Ok(mut w) = WAITING.lock() {
                *w = None;
            }
            post(WM_UPDATE_FOUND);
            unsafe { (s.check_with_ui)() };
        }
        None => crate::app::open_link(&focal_core::controller::updates_url()),
    }
}

/// Before Focal quits: let WinSparkle finish (it waits for its threads),
/// for up to `STOP_WAIT`. A check or download still under way can keep it
/// longer; quitting doesn't wait for that.
pub fn stop() {
    let Some(s) = SPARKLE.get().and_then(Option::as_ref) else { return };
    let cleanup = s.cleanup;
    let (tx, rx) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().name("focal-updates-stop".into()).spawn(move || {
        unsafe { cleanup() };
        let _ = tx.send(());
    });
    if started.is_err() || rx.recv_timeout(STOP_WAIT).is_err() {
        log::warn!("updates: WinSparkle didn't finish within {} s; quitting anyway", STOP_WAIT.as_secs());
    }
}

const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// GET `url` over HTTPS with Windows' own HTTP stack, as text. Small
/// files only: the feed.
fn fetch(url: &str) -> Result<String, String> {
    let rest = url.strip_prefix("https://").ok_or("not an https URL")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let agent = HSTRING::from(format!("Focal/{} (Windows)", env!("CARGO_PKG_VERSION")));
    let handles = Handles::default();
    unsafe {
        let session = WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        let session = handles.keep(session).ok_or("WinHttpOpen failed")?;
        let _ = WinHttpSetTimeouts(session, 10_000, 10_000, 15_000, 15_000);
        let connect = handles.keep(WinHttpConnect(session, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0)).ok_or("could not connect")?;
        let request = WinHttpOpenRequest(connect, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE);
        let request = handles.keep(request).ok_or("could not open the request")?;
        WinHttpSendRequest(request, None, None, 0, 0, 0).map_err(|e| e.to_string())?;
        WinHttpReceiveResponse(request, std::ptr::null_mut()).map_err(|e| e.to_string())?;
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let mut read = 0u32;
            WinHttpReadData(request, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read).map_err(|e| e.to_string())?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > 1 << 20 {
                return Err("the feed is too large".into());
            }
        }
        String::from_utf8(body).map_err(|_| "the feed is not UTF-8".to_string())
    }
}

/// WinHTTP handles, closed in reverse order when dropped.
#[derive(Default)]
struct Handles(std::cell::RefCell<Vec<*mut c_void>>);

impl Handles {
    fn keep(&self, handle: *mut c_void) -> Option<*mut c_void> {
        (!handle.is_null()).then(|| {
            self.0.borrow_mut().push(handle);
            handle
        })
    }
}

impl Drop for Handles {
    fn drop(&mut self) {
        for h in self.0.borrow_mut().drain(..).rev() {
            let _ = unsafe { WinHttpCloseHandle(h) };
        }
    }
}
