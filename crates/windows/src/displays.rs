//! The monitors, in physical pixels (the process is per-monitor DPI aware,
//! so window frames are in the same units).

use focal_core::{Display, Rect};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::BOOL;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Its place in the enumeration. Overlays are rebuilt whenever the
    /// monitors change, so this only has to be stable between changes.
    pub id: u32,
    pub rect: RECT,
    /// The part clear of the taskbar.
    pub work: RECT,
    /// Its scale: 1.0 at 96 DPI (100%), 1.5 at 150%.
    pub scale: f64,
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<(RECT, RECT, f64)>) };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
            let (mut x, mut y) = (96u32, 96u32);
            let scale = if unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_ok() && x > 0 { f64::from(x) / 96.0 } else { 1.0 };
            list.push((info.rcMonitor, info.rcWork, scale));
        }
        true.into()
    }
    let mut found: Vec<(RECT, RECT, f64)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found.into_iter().enumerate().map(|(i, (rect, work, scale))| Screen { id: i as u32, rect, work, scale }).collect()
}

pub fn to_rect(r: RECT) -> Rect {
    Rect::new(f64::from(r.left), f64::from(r.top), f64::from(r.right - r.left), f64::from(r.bottom - r.top))
}

pub fn as_displays(screens: &[Screen]) -> Vec<Display> {
    screens.iter().map(|s| Display { id: s.id, frame: to_rect(s.rect) }).collect()
}
