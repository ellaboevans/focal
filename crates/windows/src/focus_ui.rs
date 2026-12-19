//! Focus sessions on Windows (ADR-043): the question asked when the blur
//! is turned off during a session, the small window that asks how long a
//! Custom… session is, and the sound when a session is done.
//!
//! Both windows sit near the tray, are drawn with GDI as the drawing
//! layer's instructions are (`hide_draw`), in the system's light or dark
//! colours with the accent for the main button. The question is topmost
//! and never takes the focus: the app in front keeps the keyboard, and the
//! blur stays as it is while it shows. It goes by itself after
//! `focus::ASK_FOR` seconds, as Keep Focusing. Custom… takes the keyboard:
//! it was clicked for.
//!
//! What is chosen goes to the controller as `WM_FOCUS`.

use std::cell::{Cell, RefCell};

use focal_core::color::Rgb;
use focal_core::focus;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::displays::Screen;

const ASK_CLASS: PCWSTR = w!("FocalFocusAsk");
const CUSTOM_CLASS: PCWSTR = w!("FocalFocusCustom");

/// The message to the controller's window: `wParam` says what was chosen
/// (`KEEP`, `END`, or `START` with the minutes in `lParam`).
pub const WM_FOCUS: u32 = WM_APP + 54;
pub const KEEP: usize = 0;
pub const END: usize = 1;
pub const START: usize = 2;

/// The question's own timer: it goes by itself.
const TIMER_ASK: usize = 1;

/// Sizes, in points (scaled for the display).
const WIDTH: i32 = 320;
const PAD: i32 = 16;
const BUTTON_W: i32 = 116;
const BUTTON_H: i32 = 30;
const GAP: i32 = 8;
/// From the corner of the screen's work area, by the tray.
const MARGIN: i32 = 12;
const ASK_H: i32 = 104;
const CUSTOM_H: i32 = 172;
/// Custom…: the field, and the line under it (the hint, or what was
/// wrong with the length), two lines tall.
const FIELD_TOP: i32 = 48;
const FIELD_H: i32 = 30;
const LINE_H: i32 = 34;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Ask,
    Custom,
}

/// One of the two windows, while it is up.
struct Panel {
    hwnd: HWND,
    kind: Kind,
    /// Its display's scale.
    scale: f64,
    dark: bool,
    accent: Rgb,
    /// The buttons (client pixels), the main one first.
    buttons: [(RECT, &'static str); 2],
    hover: Option<usize>,
    pressed: Option<usize>,
    tracking: bool,
    title_font: HFONT,
    font: HFONT,
    small_font: HFONT,
    /// Custom…: the text field, the box drawn round it, its background,
    /// and what was wrong with the last length tried.
    edit: Option<HWND>,
    field: RECT,
    field_brush: HBRUSH,
    error: Option<String>,
}

thread_local! {
    static ASK: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static CUSTOM: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static MAIN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// The text field's own window procedure (`edit_proc` goes first).
    static EDIT_PROC: Cell<isize> = const { Cell::new(0) };
}

fn slot(kind: Kind) -> &'static std::thread::LocalKey<RefCell<Option<Panel>>> {
    match kind {
        Kind::Ask => &ASK,
        Kind::Custom => &CUSTOM,
    }
}

/// Run `f` on the window's state, if it is up (and not busy).
fn with<R>(kind: Kind, f: impl FnOnce(&mut Panel) -> R) -> Option<R> {
    slot(kind).with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Register the two windows' classes. `main`: the controller's window,
/// which is told what was chosen.
pub fn register(instance: HINSTANCE, main: HWND) -> Result<()> {
    MAIN.set(main);
    for (class, proc) in [(ASK_CLASS, ask_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (CUSTOM_CLASS, custom_proc)] {
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
            ..Default::default()
        };
        if unsafe { RegisterClassW(&wc) } == 0 {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

/// "End your focus session?", near the tray, without taking the focus.
/// Nothing if it is showing already.
pub fn ask(instance: HINSTANCE, screens: &[Screen], dark: bool, accent: Rgb) {
    if ASK.with_borrow(Option::is_some) {
        return;
    }
    let Some(panel) = open(Kind::Ask, instance, screens, dark, accent) else {
        // Nobody can be asked: the blur goes off, as it would from the
        // command line, and the session with it.
        tell(END, 0);
        return;
    };
    let hwnd = panel.hwnd;
    ASK.with_borrow_mut(|s| *s = Some(panel));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNA);
        SetTimer(Some(hwnd), TIMER_ASK, (focus::ASK_FOR * 1000.0) as u32, None);
    }
    log::info!("focus: asking whether to end the session");
}

/// Take the question down, if it is up.
pub fn close_ask() {
    close(Kind::Ask);
}

/// Custom…: ask how long, near the tray. Brought to the front if it is up.
pub fn ask_minutes(instance: HINSTANCE, screens: &[Screen], dark: bool, accent: Rgb) {
    if let Some(Some(hwnd)) = CUSTOM.with(|s| s.try_borrow().ok().map(|s| s.as_ref().map(|p| p.hwnd))) {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    let Some(panel) = open(Kind::Custom, instance, screens, dark, accent) else { return };
    let (hwnd, edit) = (panel.hwnd, panel.edit);
    CUSTOM.with_borrow_mut(|s| *s = Some(panel));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(edit);
    }
}

/// Take both windows down (Focal is quitting).
pub fn close_all() {
    close(Kind::Ask);
    close(Kind::Custom);
}

/// The soft sound at the end of a session: Windows' own calendar
/// notification, played without waiting. Never the default beep: if the
/// file isn't there, nothing plays.
pub fn play_done_sound() {
    let windir = std::env::var_os("WINDIR").filter(|d| !d.is_empty()).unwrap_or_else(|| "C:\\Windows".into());
    let path = std::path::Path::new(&windir).join("Media").join("Windows Notify Calendar.wav");
    let played = unsafe { PlaySoundW(&HSTRING::from(path.as_os_str()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
    if !played.as_bool() {
        log::debug!("focus: the sound could not be played ({})", path.display());
    }
}

/// Where a window `width` × `height` points goes: in the corner of the
/// main screen's work area by the tray, at the end of the taskbar.
fn near_tray(screens: &[Screen], width: i32, height: i32) -> Option<(RECT, f64)> {
    let s = screens.iter().find(|s| s.rect.left == 0 && s.rect.top == 0).or_else(|| screens.first())?;
    let px = |v: i32| (f64::from(v) * s.scale).round() as i32;
    let (w, h, m) = (px(width), px(height), px(MARGIN));
    let (r, work) = (s.rect, s.work);
    // The taskbar is where the work area stops short of the screen.
    let left = if work.left > r.left { work.left + m } else { work.right - w - m };
    let top = if work.top > r.top { work.top + m } else { work.bottom - h - m };
    Some((RECT { left, top, right: left + w, bottom: top + h }, s.scale))
}

fn font(scale: f64, size: f64, weight: FONT_WEIGHT) -> HFONT {
    unsafe {
        CreateFontW(
            -((size * scale).round() as i32),
            0,
            0,
            0,
            weight.0 as i32,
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

/// Make the window of `kind`, laid out for its display, not shown yet.
fn open(kind: Kind, instance: HINSTANCE, screens: &[Screen], dark: bool, accent: Rgb) -> Option<Panel> {
    let height = if kind == Kind::Ask { ASK_H } else { CUSTOM_H };
    let (frame, scale) = near_tray(screens, WIDTH, height)?;
    let px = |v: i32| (f64::from(v) * scale).round() as i32;
    let (class, title, ex, style) = match kind {
        Kind::Ask => (ASK_CLASS, focus::ASK_TITLE, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP),
        Kind::Custom => (CUSTOM_CLASS, focus::FOCUS_FOR, WS_EX_TOPMOST | WS_EX_TOOLWINDOW, WS_POPUP | WS_CLIPCHILDREN),
    };
    let hwnd = unsafe {
        CreateWindowExW(ex, class, &HSTRING::from(title), style, frame.left, frame.top, frame.right - frame.left, frame.bottom - frame.top, None, None, Some(instance), None)
    }
    .inspect_err(|e| log::warn!("focus: a window could not be made: {e}"))
    .ok()?;
    crate::overlay::no_transitions(hwnd);
    let round = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32);
    }
    // The buttons along the bottom right, the main one first.
    let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
    let (bw, bh) = (px(BUTTON_W), px(BUTTON_H));
    let top = h - px(PAD) - bh;
    let second = RECT { left: w - px(PAD) - bw, top, right: w - px(PAD), bottom: top + bh };
    let first = RECT { left: second.left - px(GAP) - bw, right: second.left - px(GAP), ..second };
    let labels = match kind {
        Kind::Ask => [focus::KEEP, focus::END],
        Kind::Custom => ["Start", "Cancel"],
    };
    let mut panel = Panel {
        hwnd,
        kind,
        scale,
        dark,
        accent,
        buttons: [(first, labels[0]), (second, labels[1])],
        hover: None,
        pressed: None,
        tracking: false,
        title_font: font(scale, 15.0, FW_SEMIBOLD),
        font: font(scale, 13.0, FW_NORMAL),
        small_font: font(scale, 12.0, FW_NORMAL),
        edit: None,
        field: RECT::default(),
        field_brush: HBRUSH::default(),
        error: None,
    };
    if kind == Kind::Custom {
        let field = RECT { left: px(PAD), top: px(FIELD_TOP), right: w - px(PAD), bottom: px(FIELD_TOP + FIELD_H) };
        let text_h = px(18);
        let edit = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                None,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                field.left + px(8),
                field.top + (field.bottom - field.top - text_h) / 2,
                field.right - field.left - px(16),
                text_h,
                Some(hwnd),
                None,
                Some(instance),
                None,
            )
        };
        match edit {
            Ok(edit) => unsafe {
                SendMessageW(edit, WM_SETFONT, Some(WPARAM(panel.font.0 as usize)), Some(LPARAM(1)));
                let own = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize);
                EDIT_PROC.set(own);
                panel.edit = Some(edit);
            },
            Err(e) => {
                log::warn!("focus: the length field could not be made: {e}");
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                free(&panel);
                return None;
            }
        }
        panel.field = field;
        panel.field_brush = unsafe { CreateSolidBrush(inks(dark).field) };
    }
    Some(panel)
}

/// Delete what a window drew with.
fn free(p: &Panel) {
    unsafe {
        for f in [p.title_font, p.font, p.small_font] {
            let _ = DeleteObject(f.into());
        }
        if !p.field_brush.is_invalid() {
            let _ = DeleteObject(p.field_brush.into());
        }
    }
}

fn close(kind: Kind) {
    let Some(panel) = slot(kind).with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take())) else { return };
    unsafe {
        if kind == Kind::Ask {
            let _ = KillTimer(Some(panel.hwnd), TIMER_ASK);
        }
        let _ = DestroyWindow(panel.hwnd);
    }
    free(&panel);
}

/// Tell the controller what was chosen.
fn tell(what: usize, minutes: u32) {
    unsafe {
        let _ = PostMessageW(Some(MAIN.get()), WM_FOCUS, WPARAM(what), LPARAM(minutes as isize));
    }
}

/// A button was clicked.
fn chosen(kind: Kind, button: usize) {
    match (kind, button) {
        (Kind::Ask, b) => {
            log::info!("focus: {}", if b == 0 { "keep focusing" } else { "end the session" });
            tell(if b == 0 { KEEP } else { END }, 0);
            close(Kind::Ask);
        }
        (Kind::Custom, 0) => submit(),
        (Kind::Custom, _) => close(Kind::Custom),
    }
}

/// Custom…'s Start, or Enter: start a session of the length typed, or
/// say why it isn't one.
fn submit() {
    let Some(Some(edit)) = with(Kind::Custom, |p| p.edit) else { return };
    let text = unsafe {
        let mut buf = vec![0u16; GetWindowTextLengthW(edit).max(0) as usize + 1];
        let n = GetWindowTextW(edit, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    };
    match focus::parse_minutes(&text) {
        Ok(minutes) => {
            tell(START, minutes);
            close(Kind::Custom);
        }
        Err(why) => {
            if let Some(hwnd) = with(Kind::Custom, |p| {
                p.error = Some(why);
                p.hwnd
            }) {
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, true);
                }
            }
        }
    }
}

/// The colours, as Windows' own light and dark panels.
struct Inks {
    back: COLORREF,
    text: COLORREF,
    dim: COLORREF,
    border: COLORREF,
    button: COLORREF,
    hover: COLORREF,
    field: COLORREF,
    error: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

fn inks(dark: bool) -> Inks {
    if dark {
        Inks {
            back: rgb(0x2c, 0x2c, 0x2c),
            text: rgb(0xff, 0xff, 0xff),
            dim: rgb(0xc5, 0xc5, 0xc5),
            border: rgb(0x45, 0x45, 0x45),
            button: rgb(0x3a, 0x3a, 0x3a),
            hover: rgb(0x48, 0x48, 0x48),
            field: rgb(0x1f, 0x1f, 0x1f),
            error: rgb(0xff, 0xa3, 0x6b),
        }
    } else {
        Inks {
            back: rgb(0xf9, 0xf9, 0xf9),
            text: rgb(0x1a, 0x1a, 0x1a),
            dim: rgb(0x5f, 0x5f, 0x5f),
            border: rgb(0xd5, 0xd5, 0xd5),
            button: rgb(0xff, 0xff, 0xff),
            hover: rgb(0xf0, 0xf0, 0xf0),
            field: rgb(0xff, 0xff, 0xff),
            error: rgb(0xb3, 0x47, 0x00),
        }
    }
}

/// Draw the window: its title, the field and the line under it
/// (Custom…), and the buttons. Into a bitmap first, so a hover doesn't
/// flicker.
fn paint(hwnd: HWND, p: &Panel) {
    let ink = inks(p.dark);
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (ar, ag, ab) = (byte(p.accent.r), byte(p.accent.g), byte(p.accent.b));
    let accent = rgb(ar, ag, ab);
    // A little lighter (dark mode) or darker under the pointer.
    let shade = |c: u8| if p.dark { c.saturating_add(24) } else { c.saturating_sub(20) };
    let accent_hover = rgb(shade(ar), shade(ag), shade(ab));
    let light_accent = 0.299 * p.accent.r + 0.587 * p.accent.g + 0.114 * p.accent.b > 0.6;
    let on_accent = if light_accent { rgb(0, 0, 0) } else { rgb(0xff, 0xff, 0xff) };
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(hwnd, &mut ps);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let (w, h) = (client.right, client.bottom);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bitmap.into());
        let px = |v: i32| (f64::from(v) * p.scale).round() as i32;
        let radius = px(8);
        // A filled box with rounded corners and an edge.
        let round_rect = |r: RECT, fill: COLORREF, edge: COLORREF| {
            let brush = CreateSolidBrush(fill);
            let pen = CreatePen(PS_SOLID, 1, edge);
            let (ob, op) = (SelectObject(dc, brush.into()), SelectObject(dc, pen.into()));
            let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
            SelectObject(dc, ob);
            SelectObject(dc, op);
            let _ = DeleteObject(brush.into());
            let _ = DeleteObject(pen.into());
        };
        let text = |s: &str, font: HFONT, colour: COLORREF, mut r: RECT, format: DRAW_TEXT_FORMAT| {
            let of = SelectObject(dc, font.into());
            SetTextColor(dc, colour);
            let mut wide: Vec<u16> = s.encode_utf16().collect();
            DrawTextW(dc, &mut wide, &mut r, format | DT_NOPREFIX);
            SelectObject(dc, of);
        };
        let back = CreateSolidBrush(ink.back);
        FillRect(dc, &client, back);
        let _ = DeleteObject(back.into());
        let edge = CreateSolidBrush(ink.border);
        FrameRect(dc, &client, edge);
        let _ = DeleteObject(edge.into());
        SetBkMode(dc, TRANSPARENT);
        let title = match p.kind {
            Kind::Ask => focus::ASK_TITLE,
            Kind::Custom => focus::FOCUS_FOR,
        };
        let title_bottom = if p.kind == Kind::Ask { p.buttons[0].0.top - px(GAP) } else { p.field.top - px(GAP) };
        text(title, p.title_font, ink.text, RECT { left: px(PAD), top: px(PAD) - px(2), right: w - px(PAD), bottom: title_bottom }, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS);
        if p.kind == Kind::Custom {
            round_rect(p.field, ink.field, accent);
            let line = RECT { left: px(PAD), top: p.field.bottom + px(6), right: w - px(PAD), bottom: p.field.bottom + px(6) + px(LINE_H) };
            match &p.error {
                Some(why) => text(why, p.small_font, ink.error, line, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS),
                None => {
                    let hint = format!("Minutes, from 1 to {}: 40, 90 or 1h30", focus::MAX_MINUTES);
                    text(&hint, p.small_font, ink.dim, line, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS);
                }
            }
        }
        for (i, (r, label)) in p.buttons.iter().enumerate() {
            let lit = p.hover == Some(i);
            if i == 0 {
                round_rect(*r, if lit { accent_hover } else { accent }, if lit { accent_hover } else { accent });
                text(label, p.font, on_accent, *r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            } else {
                round_rect(*r, if lit { ink.hover } else { ink.button }, ink.border);
                text(label, p.font, ink.text, *r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }
        let _ = BitBlt(screen, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY);
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &ps);
    }
}

fn button_at(p: &Panel, x: i32, y: i32) -> Option<usize> {
    p.buttons.iter().position(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
}

fn point(lparam: LPARAM) -> POINT {
    POINT { x: i32::from((lparam.0 & 0xffff) as u16 as i16), y: i32::from(((lparam.0 >> 16) & 0xffff) as u16 as i16) }
}

unsafe extern "system" fn ask_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // A click never brings it, or Focal, to the front.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER if wparam.0 == TIMER_ASK => {
            log::info!("focus: no answer; keeping the session");
            chosen(Kind::Ask, 0);
            LRESULT(0)
        }
        _ => unsafe { panel_proc(Kind::Ask, hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn custom_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_SETFOCUS => {
            if let Some(Some(edit)) = with(Kind::Custom, |p| p.edit) {
                unsafe {
                    let _ = SetFocus(Some(edit));
                }
            }
            LRESULT(0)
        }
        // Clicked away from, as a flyout: cancelled. After this message,
        // not during it.
        WM_ACTIVATE if (wparam.0 & 0xffff) as u32 == WA_INACTIVE => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(IDCANCEL.0 as usize), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let (id, code) = ((wparam.0 & 0xffff) as i32, ((wparam.0 >> 16) & 0xffff) as u32);
            if code == EN_CHANGE {
                // Typing again: the hint comes back.
                if with(Kind::Custom, |p| p.error.take().is_some()) == Some(true) {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, true);
                    }
                }
            } else if id == IDOK.0 {
                submit();
            } else if id == IDCANCEL.0 {
                close(Kind::Custom);
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let ink = with(Kind::Custom, |p| (inks(p.dark), p.field_brush));
            match ink {
                Some((ink, brush)) => unsafe {
                    let dc = HDC(wparam.0 as *mut _);
                    SetTextColor(dc, ink.text);
                    SetBkColor(dc, ink.field);
                    LRESULT(brush.0 as isize)
                },
                None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            }
        }
        _ => unsafe { panel_proc(Kind::Custom, hwnd, msg, wparam, lparam) },
    }
}

/// What both windows do: draw, light a button under the pointer, and
/// act on a click.
unsafe fn panel_proc(kind: Kind, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let painted = slot(kind).with(|s| match s.try_borrow().ok().as_deref() {
                Some(Some(p)) => {
                    paint(hwnd, p);
                    true
                }
                _ => false,
            });
            if painted { LRESULT(0) } else { unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) } }
        }
        // `paint` draws every pixel.
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let p = point(lparam);
            let changed = with(kind, |s| {
                if !s.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    s.tracking = unsafe { TrackMouseEvent(&mut t) }.is_ok();
                }
                let hover = button_at(s, p.x, p.y);
                std::mem::replace(&mut s.hover, hover) != hover
            });
            if changed == Some(true) {
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        crate::strip::WM_MOUSELEAVE => {
            if with(kind, |s| {
                s.tracking = false;
                s.hover.take().is_some()
            }) == Some(true)
            {
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let p = point(lparam);
            if with(kind, |s| {
                s.pressed = button_at(s, p.x, p.y);
                s.pressed.is_some()
            }) == Some(true)
            {
                unsafe { SetCapture(hwnd) };
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let p = point(lparam);
            unsafe {
                let _ = ReleaseCapture();
            }
            let clicked = with(kind, |s| s.pressed.take().filter(|b| button_at(s, p.x, p.y) == Some(*b))).flatten();
            if let Some(b) = clicked {
                chosen(kind, b);
            }
            LRESULT(0)
        }
        // Laid out by Focal for the display's scale.
        WM_DPICHANGED => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The length field: Enter starts, Escape cancels (as the window's OK and
/// Cancel), without the beep a field makes for keys it doesn't take.
unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = wparam.0 as u16;
    match msg {
        WM_KEYDOWN if key == VK_RETURN.0 || key == VK_ESCAPE.0 => {
            let id = if key == VK_RETURN.0 { IDOK } else { IDCANCEL };
            unsafe {
                if let Ok(parent) = GetParent(hwnd) {
                    let _ = PostMessageW(Some(parent), WM_COMMAND, WPARAM(id.0 as usize), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_CHAR if wparam.0 == 0x0d || wparam.0 == 0x1b => LRESULT(0),
        _ => unsafe {
            let own: WNDPROC = std::mem::transmute::<isize, WNDPROC>(EDIT_PROC.get());
            CallWindowProcW(own, hwnd, msg, wparam, lparam)
        },
    }
}
