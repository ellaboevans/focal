//! What is on screen: app windows front to back, and the app in front.
//! The rules come from spike S5 (`spikes/windows-backdrop/RESULT.md`).

use focal_core::{App, Window};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PWSTR;

use crate::displays::to_rect;

/// What a foreground window is, for placing the overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The bare desktop (wallpaper and icons).
    Desktop,
    /// Taskbar, Start, search, Alt-Tab, Task View, flyouts, desktop
    /// switching: keep the previous target. Ordering below a topmost shell
    /// window would make the overlay topmost and cover every app.
    Shell,
    Normal,
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn kind(hwnd: HWND) -> Kind {
    let class = class_name(hwnd);
    // Variants carry suffixes, e.g. `XamlExplorerHostIslandWindow_WASDK`.
    if class.starts_with("XamlExplorerHostIslandWindow") {
        return Kind::Shell;
    }
    match class.as_str() {
        "Progman" | "WorkerW" => Kind::Desktop,
        "Shell_TrayWnd"
        | "Shell_SecondaryTrayWnd"
        | "Windows.UI.Core.CoreWindow"
        | "MultitaskingViewFrame"
        | "ForegroundStaging"
        | "TaskListThumbnailWnd"
        | "NotifyIconOverflowWindow"
        | "TopLevelWindowForOverflowXamlIsland"
        | "Xaml_WindowedPopupClass"
        | "#32768"
        | "VirtualDesktopHotkeySwitcher"
        | "VirtualDesktopGestureSwitcher"
        | "ApplicationManager_DesktopShellWindow" => Kind::Shell,
        _ => Kind::Normal,
    }
}

/// The window's visible frame, without the invisible resize borders.
pub fn frame(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let ok = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32) }.is_ok();
    if !ok {
        let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    }
    r
}

/// Hidden by DWM though "visible": on another virtual desktop, or a
/// suspended Store app.
fn cloaked(hwnd: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut c as *mut _ as *mut _, size_of::<u32>() as u32) }.is_ok() && c != 0
}

/// A window the user sees as an app window: visible, not minimised, not
/// cloaked, not a tool or always-on-top window, not the shell.
fn app_window(w: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() || cloaked(w) {
            return false;
        }
        let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0) != 0 {
            return false;
        }
    }
    let f = frame(w);
    kind(w) == Kind::Normal && f.right > f.left && f.bottom > f.top
}

pub fn pid_of(hwnd: HWND) -> i32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid as i32
}

/// Every app window, front to back, ours (`skip`) left out.
pub fn app_windows(skip: &[HWND]) -> Vec<Window> {
    let mut out = Vec::new();
    let Ok(mut w) = (unsafe { GetTopWindow(None) }) else { return out };
    for _ in 0..4096 {
        if w.is_invalid() {
            break;
        }
        if !skip.contains(&w) && app_window(w) {
            out.push(Window { id: w.0 as u64, pid: pid_of(w), frame: to_rect(frame(w)) });
        }
        w = match unsafe { GetWindow(w, GW_HWNDNEXT) } {
            Ok(n) => n,
            Err(_) => break,
        };
    }
    out
}

/// The foreground window, when it is always on top and covers a whole
/// monitor: a full-screen game, video player or slideshow (many set
/// `WS_EX_TOPMOST`). `app_windows` leaves topmost windows out, as they are
/// above the overlay anyway; this one goes in front of the list, so the
/// plan sees an app filling that display and hides its blur instead of
/// drawing it unseen. Other displays keep theirs.
pub fn full_screen_topmost(fg: HWND, monitors: &[RECT]) -> Option<Window> {
    unsafe {
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() || cloaked(fg) {
            return None;
        }
        if GetWindowLongW(fg, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
            return None;
        }
    }
    if kind(fg) != Kind::Normal {
        return None;
    }
    let f = frame(fg);
    let covers = |m: &RECT| f.left <= m.left && f.top <= m.top && f.right >= m.right && f.bottom >= m.bottom;
    monitors.iter().any(covers).then(|| Window { id: fg.0 as u64, pid: pid_of(fg), frame: to_rect(f) })
}

/// The program's file name (`chrome.exe`): the app ID on Windows.
pub fn exe_name(pid: i32) -> Option<String> {
    exe_path(pid)?.rsplit('\\').next().map(str::to_string)
}

/// The full path of the program process `pid` runs.
pub fn exe_path(pid: i32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid as u32) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) };
    unsafe {
        let _ = CloseHandle(process);
    }
    ok.ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

/// The app of process `pid`, named after its program (`chrome`).
pub fn app(pid: i32) -> App {
    let id = exe_name(pid);
    let name = id.as_deref().map(|n| n.strip_suffix(".exe").or_else(|| n.strip_suffix(".EXE")).unwrap_or(n).to_string());
    App { pid, id, name }
}

/// Whether `hwnd`'s process runs elevated. Focal can't order its overlay
/// below such a window (UIPI), so the blur pauses while one is in front.
pub fn elevated(hwnd: HWND) -> bool {
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid_of(hwnd) as u32) }) else { return false };
    let mut token = HANDLE::default();
    let mut out = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    let ok = unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok()
            && GetTokenInformation(token, TokenElevation, Some(&mut out as *mut _ as *mut _), size_of::<TOKEN_ELEVATION>() as u32, &mut len).is_ok()
    };
    unsafe {
        if !token.is_invalid() {
            let _ = CloseHandle(token);
        }
        let _ = CloseHandle(process);
    }
    ok && out.TokenIsElevated != 0
}
