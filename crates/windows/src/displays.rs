//! The monitors, in physical pixels (the process is per-monitor DPI aware,
//! so window frames are in the same units).

use focal_core::{Display, Rect};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::BOOL;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Its place in the enumeration. Overlays are rebuilt whenever the
    /// monitors change, so this only has to be stable between changes.
    pub id: u32,
    pub rect: RECT,
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<RECT>) };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
            list.push(info.rcMonitor);
        }
        true.into()
    }
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut rects as *mut _ as isize));
    }
    rects.into_iter().enumerate().map(|(i, rect)| Screen { id: i as u32, rect }).collect()
}

/// The part of `screen` clear of the taskbar. Read when asked: the
/// taskbar can move or hide at any time.
pub fn work_area(screen: &Screen) -> RECT {
    let monitor = unsafe { MonitorFromRect(&screen.rect, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() { info.rcWork } else { screen.rect }
}

/// `screen`'s scale: 1 at 96 DPI (100%), 1.5 at 150%.
pub fn scale(screen: &Screen) -> f64 {
    let monitor = unsafe { MonitorFromRect(&screen.rect, MONITOR_DEFAULTTONEAREST) };
    let (mut x, mut y) = (96u32, 96u32);
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_err() || x == 0 {
        x = 96;
    }
    f64::from(x) / 96.0
}

pub fn to_rect(r: RECT) -> Rect {
    Rect::new(f64::from(r.left), f64::from(r.top), f64::from(r.right - r.left), f64::from(r.bottom - r.top))
}

pub fn as_displays(screens: &[Screen]) -> Vec<Display> {
    screens.iter().map(|s| Display { id: s.id, frame: to_rect(s.rect) }).collect()
}
