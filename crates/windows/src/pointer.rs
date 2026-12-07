//! The pointer, for the gestures (shake to toggle, Shift-shake to peek,
//! Corner Peek): where it is, whether a button or Shift is down. Sampled on
//! a timer, as on macOS; reading the pointer needs no permission.
//!
//! The shake detector's thresholds are in points, so positions are given
//! in DIPs too (physical pixels over the display's scale); Corner Peek's
//! zone is tested in physical pixels against the display rectangles.

use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetCursorPos, IsWindowVisible};
use windows::core::w;

/// Sampling while the pointer moves. Windows timers run on a 15.6 ms tick,
/// so this gives about 64 Hz; the shake detector copes (see the tests).
pub const SAMPLE_FAST_MS: u32 = 8;
/// Sampling while it is still.
pub const SAMPLE_SLOW_MS: u32 = 66;
/// Still for this long (ms): drop to the slow rate.
pub const IDLE_MS: f64 = 500.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    /// Physical pixels, screen coordinates.
    pub x: i32,
    pub y: i32,
    /// DIPs: physical pixels over the scale of the display it is on.
    pub dip: (f64, f64),
    /// That display's scale (1 at 96 DPI).
    pub scale: f64,
    pub buttons: bool,
    pub shift: bool,
}

fn down(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(i32::from(key.0)) } as u16 & 0x8000) != 0
}

/// The pointer now, or `None` if Windows won't say (on the secure desktop,
/// for instance).
pub fn read() -> Option<Pointer> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    let monitor = unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) };
    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_err() || dpi_x == 0 {
        dpi_x = 96;
    }
    let scale = f64::from(dpi_x) / 96.0;
    Some(Pointer {
        x: p.x,
        y: p.y,
        dip: (f64::from(p.x) / scale, f64::from(p.y) / scale),
        scale,
        buttons: [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2].into_iter().any(down),
        shift: down(VK_SHIFT),
    })
}

/// Whether something is being dragged with a picture under the pointer:
/// files from File Explorer or the desktop, and most apps' drags. Windows
/// has no drag pasteboard to look at, as macOS has; while a drag is on,
/// the shell shows its image in a window of this class (not documented,
/// but long-standing). Cheap: a few top-level windows are looked at.
pub fn drag_image_shown() -> bool {
    let mut after = None;
    while let Ok(h) = unsafe { FindWindowExW(None, after, w!("SysDragImage"), None) } {
        if h.is_invalid() {
            break;
        }
        if unsafe { IsWindowVisible(h) }.as_bool() {
            return true;
        }
        after = Some(h);
    }
    false
}

#[cfg(test)]
mod tests {
    use focal_core::shake::{Config, Sample, detect};

    /// A side-to-side shake sampled at Windows' 64 Hz timer rate, with the
    /// timer's jitter: the default sensitivity still catches it, quickly.
    #[test]
    fn a_shake_sampled_at_64_hz_is_caught() {
        for (amplitude, hz) in [(120.0, 4.0), (300.0, 5.0), (80.0, 5.0)] {
            let samples: Vec<Sample> = (0..80)
                .map(|i| {
                    // 15.6 ms ticks, a millisecond or so either way.
                    let t = i as f64 * 15.625 + if i % 3 == 0 { 1.2 } else { -0.6 };
                    let x = 500.0 + amplitude * (t / 1000.0 * hz * std::f64::consts::TAU).sin();
                    Sample { t, x, y: 400.0, buttons: false, shift: false }
                })
                .collect();
            let d = detect(Config::for_sensitivity(5), &samples);
            assert!(!d.is_empty(), "{amplitude} pt at {hz} Hz: no detection");
            assert!(d[0].t < 900.0, "{amplitude} pt at {hz} Hz: too slow ({})", d[0].t);
        }
    }

    #[test]
    fn slow_pointer_moves_at_64_hz_are_not_a_shake() {
        let samples: Vec<Sample> = (0..300)
            .map(|i| {
                let t = i as f64 * 15.625;
                let x = 500.0 + 300.0 * (t / 1000.0 * 0.6 * std::f64::consts::TAU).sin();
                Sample { t, x, y: 400.0, buttons: false, shift: false }
            })
            .collect();
        assert!(detect(Config::for_sensitivity(5), &samples).is_empty());
    }
}
