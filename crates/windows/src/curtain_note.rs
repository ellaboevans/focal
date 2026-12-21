//! The note on the curtain the onlooker guard put up (ADR-044): "Someone
//! else is looking", at the top of each screen, so the owner knows why
//! everything went and what brings it back. One small window per screen,
//! drawn with GDI as Focal's other little windows are (`focus_ui`),
//! topmost, click-through and never focused. It goes when the guard's
//! curtain does.

use std::cell::RefCell;

use focal_core::onlooker::{NOTE, NOTE_DETAIL};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::displays::Screen;

const CLASS: PCWSTR = w!("FocalCurtainNote");

/// Sizes, in points (scaled for each display).
const WIDTH: i32 = 460;
const HEIGHT: i32 = 74;
const TOP: i32 = 28;
const PAD: i32 = 16;

struct Note {
    hwnd: HWND,
    scale: f64,
    dark: bool,
}

thread_local! {
    static NOTES: RefCell<Vec<Note>> = const { RefCell::new(Vec::new()) };
}

pub fn register(instance: HINSTANCE) -> Result<()> {
    let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: CLASS, hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? }, ..Default::default() };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    Ok(())
}

pub fn is_shown() -> bool {
    NOTES.with_borrow(|n| !n.is_empty())
}

pub fn hwnds() -> Vec<HWND> {
    NOTES.with_borrow(|n| n.iter().map(|n| n.hwnd).collect())
}

/// Show the note on every screen, in front of the curtain.
pub fn show(instance: HINSTANCE, screens: &[Screen], dark: bool) {
    hide();
    let mut made = Vec::new();
    for s in screens {
        let px = |v: i32| (f64::from(v) * s.scale).round() as i32;
        let (w, h) = (px(WIDTH).min(s.rect.right - s.rect.left), px(HEIGHT));
        let left = s.rect.left + (s.rect.right - s.rect.left - w) / 2;
        let top = s.work.top + px(TOP);
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let Ok(hwnd) = (unsafe { CreateWindowExW(ex, CLASS, w!("Focal: someone else is looking"), WS_POPUP, left, top, w, h, None, None, Some(instance), None) }) else {
            log::warn!("the curtain's note could not be made");
            continue;
        };
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 245, LWA_ALPHA);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32);
        }
        crate::overlay::no_transitions(hwnd);
        made.push(Note { hwnd, scale: s.scale, dark });
    }
    NOTES.with_borrow_mut(|n| *n = made);
    // In front of everything once; from then on the curtain goes below the
    // lowest note (`overlay::set_above_curtain`), so nothing of Focal's
    // covers it and it isn't raised again: no blinking.
    let notes = hwnds();
    for hwnd in &notes {
        unsafe {
            let _ = SetWindowPos(*hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
    // The first raised is the lowest.
    crate::overlay::set_above_curtain(notes.first().copied());
}

pub fn hide() {
    crate::overlay::set_above_curtain(None);
    for n in NOTES.with_borrow_mut(std::mem::take) {
        unsafe {
            let _ = DestroyWindow(n.hwnd);
        }
    }
}

fn font(scale: f64, size: f64, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -((size * scale).round() as i32),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

fn paint(hwnd: HWND) {
    let Some((scale, dark)) = NOTES.with_borrow(|n| n.iter().find(|n| n.hwnd == hwnd).map(|n| (n.scale, n.dark))) else { return };
    let rgb = |r: u8, g: u8, b: u8| COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16));
    let (back, text, dim) = if dark { (rgb(0x2c, 0x2c, 0x2c), rgb(0xff, 0xff, 0xff), rgb(0xc5, 0xc5, 0xc5)) } else { (rgb(0xf9, 0xf9, 0xf9), rgb(0x1a, 0x1a, 0x1a), rgb(0x5f, 0x5f, 0x5f)) };
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let brush = CreateSolidBrush(back);
        FillRect(dc, &client, brush);
        let _ = DeleteObject(brush.into());
        SetBkMode(dc, TRANSPARENT);
        let px = |v: i32| (f64::from(v) * scale).round() as i32;
        let line = |s: &str, f: HFONT, colour: COLORREF, top: i32, bottom: i32| {
            let old = SelectObject(dc, f.into());
            SetTextColor(dc, colour);
            let mut r = RECT { left: px(PAD), top, right: client.right - px(PAD), bottom };
            let mut wide: Vec<u16> = s.encode_utf16().collect();
            DrawTextW(dc, &mut wide, &mut r, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, old);
            let _ = DeleteObject(f.into());
        };
        line(NOTE, font(scale, 16.0, 600), text, px(10), px(34));
        line(NOTE_DETAIL, font(scale, 11.5, 400), dim, px(34), client.bottom - px(4));
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
