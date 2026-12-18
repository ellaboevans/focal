//! "Hide Part of This Window": the layer for drawing hidden parts
//! (`focal_core::hidden`) over the window in front.
//!
//! One topmost layered window per display, drawn with GDI into a
//! per-pixel-alpha bitmap: everything dims but the window being drawn
//! over, which shows through (alpha 1, not 0, so the layer still takes the
//! clicks there). Drag a box over the window; Delete or Backspace removes
//! the box under the pointer; Escape, Return or **Done** finishes. The
//! layer takes the keyboard while it is up, which leaves the window where
//! it is in the order: Focal's own windows never count as the app in front.
//!
//! What is done here is sent to the controller (`HideEvent`), which turns a
//! box into a setting: the app and the box's place in the window, nothing
//! of what is under it.

use std::cell::RefCell;
use std::collections::VecDeque;

use focal_core::color::Rgb;
use focal_core::geometry::Rect;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::displays::Screen;

const CLASS: PCWSTR = w!("FocalHideDraw");

/// Something done in the layer, for the controller (`app::hide_part_event`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HideEvent {
    /// A box was drawn (screen pixels), already inside the window.
    Drawn(Rect),
    /// Delete: remove the box under the pointer (screen pixels).
    Delete((f64, f64)),
    Done,
}

/// The layer's message to the controller's window: an event is waiting.
pub const WM_HIDE_EVENT: u32 = WM_APP + 52;

/// How much the rest of the screen dims (0–255).
const DIM: u8 = 120;
/// The instructions' height, and the space around them (points).
const BAR_H: i32 = 40;
const BAR_PAD: i32 = 14;
const DONE_W: i32 = 76;

const HINT: &str = "Drag over the parts to hide. Delete removes the box under the pointer. Esc or Done finishes.";

struct Layer {
    hwnd: HWND,
    rect: RECT,
    scale: f64,
}

struct State {
    main: HWND,
    layers: Vec<Layer>,
    /// The window drawn over (screen pixels).
    frame: RECT,
    /// Its boxes, as they are now (screen pixels).
    boxes: Vec<RECT>,
    /// A box being drawn: where the press was, and where the pointer is.
    drag: Option<(POINT, POINT)>,
    /// The instructions and the Done button (screen pixels).
    bar: RECT,
    done: RECT,
    accent: Rgb,
    events: VecDeque<HideEvent>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub fn register(instance: HINSTANCE) -> Result<()> {
    let wc = WNDCLASSW {
        lpfnWndProc: Some(layer_proc),
        hInstance: instance,
        lpszClassName: CLASS,
        hCursor: unsafe { LoadCursorW(None, IDC_CROSS)? },
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    Ok(())
}

/// The layer, while it is up.
pub struct HideDraw {
    /// The window drawn over, and its app.
    pub target: u64,
    pub app: String,
    /// The display it is on.
    pub display: u32,
    /// Its scale (`hidden::place`).
    pub scale: f64,
}

impl HideDraw {
    /// Put the layer up over every display, with the window at `frame`
    /// (screen pixels) clear, its `boxes` outlined.
    #[allow(clippy::too_many_arguments)]
    pub fn open(instance: HINSTANCE, main: HWND, screens: &[Screen], display: u32, target: u64, app: String, frame: RECT, boxes: Vec<RECT>, accent: Rgb) -> Option<Self> {
        let home = screens.iter().find(|s| s.id == display)?;
        let scale = home.scale;
        let (bar, done) = bar_for(home, frame);
        let mut layers = Vec::new();
        for s in screens {
            let r = s.rect;
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                    CLASS,
                    &HSTRING::from(format!("Hide part of this window. {HINT}")),
                    WS_POPUP,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    None,
                    None,
                    Some(instance),
                    None,
                )
            };
            match hwnd {
                Ok(h) => {
                    crate::overlay::no_transitions(h);
                    layers.push(Layer { hwnd: h, rect: r, scale: s.scale });
                }
                Err(e) => log::warn!("hide part: a layer could not be made: {e}"),
            }
        }
        if layers.is_empty() {
            return None;
        }
        let first = layers.iter().find(|l| l.rect == home.rect).map_or(layers[0].hwnd, |l| l.hwnd);
        STATE.with_borrow_mut(|s| *s = Some(State { main, layers, frame, boxes, drag: None, bar, done, accent, events: VecDeque::new() }));
        paint_all();
        STATE.with_borrow(|s| {
            for l in s.iter().flat_map(|s| &s.layers) {
                unsafe {
                    let _ = ShowWindow(l.hwnd, SW_SHOWNA);
                }
            }
        });
        // The keys come to the layer: Escape, Return, Delete.
        unsafe {
            let _ = SetForegroundWindow(first);
            let _ = SetFocus(Some(first));
        }
        Some(Self { target, app, display, scale })
    }

    /// The window moved, or its boxes changed: draw them where they are.
    pub fn show(&self, screens: &[Screen], frame: RECT, boxes: Vec<RECT>) {
        let changed = STATE.with_borrow_mut(|s| {
            let Some(s) = s.as_mut() else { return false };
            if s.frame == frame && s.boxes == boxes {
                return false;
            }
            if s.frame != frame
                && let Some(home) = screens.iter().find(|sc| sc.id == self.display)
            {
                (s.bar, s.done) = bar_for(home, frame);
            }
            s.frame = frame;
            s.boxes = boxes;
            true
        });
        if changed {
            paint_all();
        }
    }

    /// The window drawn over, as the layer has it (screen pixels).
    pub fn frame(&self) -> RECT {
        STATE.with_borrow(|s| s.as_ref().map(|s| s.frame).unwrap_or_default())
    }

    /// Take the layer down, and give the keyboard back to the window.
    pub fn close(self) {
        let state = STATE.with_borrow_mut(Option::take);
        for l in state.iter().flat_map(|s| &s.layers) {
            unsafe {
                let _ = DestroyWindow(l.hwnd);
            }
        }
        let target = HWND(self.target as *mut _);
        unsafe {
            if IsWindow(Some(target)).as_bool() {
                let _ = SetForegroundWindow(target);
            }
        }
    }
}

/// The next thing done in the layer, if any.
pub fn next_event() -> Option<HideEvent> {
    STATE.with_borrow_mut(|s| s.as_mut().and_then(|s| s.events.pop_front()))
}

/// Whether `hwnd` is one of the layer's windows.
pub fn hwnds() -> Vec<HWND> {
    STATE.with_borrow(|s| s.iter().flat_map(|s| &s.layers).map(|l| l.hwnd).collect())
}

/// Where the instructions go on the window's display: centred at the top
/// of the window, or of the display if the window reaches it.
fn bar_for(home: &Screen, frame: RECT) -> (RECT, RECT) {
    let px = |v: i32| (f64::from(v) * home.scale).round() as i32;
    let width = px(BAR_PAD * 2 + 640 + DONE_W);
    let height = px(BAR_H);
    let centre = (frame.left.max(home.work.left) + frame.right.min(home.work.right)) / 2;
    let left = (centre - width / 2).clamp(home.work.left + px(8), (home.work.right - width - px(8)).max(home.work.left));
    let top = (frame.top + px(12)).max(home.work.top + px(12));
    let bar = RECT { left, top, right: left + width, bottom: top + height };
    let done = RECT { left: bar.right - px(DONE_W) - px(6), top: bar.top + px(6), right: bar.right - px(6), bottom: bar.bottom - px(6) };
    (bar, done)
}

fn paint_all() {
    STATE.with_borrow(|s| {
        let Some(s) = s.as_ref() else { return };
        for l in &s.layers {
            paint(s, l);
        }
    });
}

/// Draw layer `l` from the state: dim, the window clear, its boxes, a box
/// being drawn, and the instructions.
fn paint(s: &State, l: &Layer) {
    let (w, h) = (l.rect.right - l.rect.left, l.rect.bottom - l.rect.top);
    if w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            return;
        };
        let old = SelectObject(dc, bitmap.into());
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        // Premultiplied BGRA.
        let argb = |a: u8, r: u8, g: u8, b: u8| -> u32 {
            let m = |c: u8| (u32::from(c) * u32::from(a) / 255) as u8;
            u32::from_be_bytes([a, m(r), m(g), m(b)])
        };
        px.fill(argb(DIM, 0, 0, 0));
        let local = |r: RECT| RECT { left: r.left - l.rect.left, top: r.top - l.rect.top, right: r.right - l.rect.left, bottom: r.bottom - l.rect.top };
        let fill = |px: &mut [u32], r: RECT, c: u32| {
            let r = local(r);
            let (x0, x1) = (r.left.clamp(0, w), r.right.clamp(0, w));
            let (y0, y1) = (r.top.clamp(0, h), r.bottom.clamp(0, h));
            for y in y0..y1 {
                px[(y * w + x0) as usize..(y * w + x1) as usize].fill(c);
            }
        };
        let edge = |px: &mut [u32], r: RECT, t: i32, c: u32| {
            fill(px, RECT { bottom: r.top + t, ..r }, c);
            fill(px, RECT { top: r.bottom - t, ..r }, c);
            fill(px, RECT { right: r.left + t, ..r }, c);
            fill(px, RECT { left: r.right - t, ..r }, c);
        };
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (ar, ag, ab) = (byte(s.accent.r), byte(s.accent.g), byte(s.accent.b));
        let line = ((2.0 * l.scale).round() as i32).max(1);
        // The window shows through; alpha 1 still takes the clicks.
        fill(px, s.frame, argb(1, 0, 0, 0));
        edge(px, s.frame, line, argb(255, ar, ag, ab));
        let drawing = s.drag.map(|(a, b)| clamp(norm(a, b), s.frame));
        for b in s.boxes.iter().chain(drawing.as_ref()) {
            fill(px, *b, argb(70, ar, ag, ab));
            edge(px, *b, line, argb(255, ar, ag, ab));
        }
        // The instructions, on the window's display.
        if intersects(s.bar, l.rect) {
            fill(px, s.bar, argb(255, 32, 32, 32));
            fill(px, s.done, argb(255, ar, ag, ab));
            let font = CreateFontW(-((13.0 * l.scale).round() as i32), 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let old_font = SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            let pad = (f64::from(BAR_PAD) * l.scale).round() as i32;
            let mut text = local(RECT { left: s.bar.left + pad, right: s.done.left - pad / 2, ..s.bar });
            let mut hint: Vec<u16> = HINT.encode_utf16().collect();
            DrawTextW(dc, &mut hint, &mut text, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            let mut done = local(s.done);
            let mut label: Vec<u16> = "Done".encode_utf16().collect();
            DrawTextW(dc, &mut label, &mut done, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(dc, old_font);
            let _ = DeleteObject(font.into());
            // GDI leaves the alpha of what it draws at 0: the bar is opaque.
            let b = local(s.bar);
            for y in b.top.clamp(0, h)..b.bottom.clamp(0, h) {
                for x in b.left.clamp(0, w)..b.right.clamp(0, w) {
                    px[(y * w + x) as usize] |= 0xFF00_0000;
                }
            }
        }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let at = POINT { x: l.rect.left, y: l.rect.top };
        let size = SIZE { cx: w, cy: h };
        let from = POINT::default();
        if let Err(e) = UpdateLayeredWindow(l.hwnd, Some(screen), Some(&at), Some(&size), Some(dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA) {
            log::debug!("hide part: the layer could not be drawn: {e}");
        }
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

fn norm(a: POINT, b: POINT) -> RECT {
    RECT { left: a.x.min(b.x), top: a.y.min(b.y), right: a.x.max(b.x), bottom: a.y.max(b.y) }
}

fn clamp(r: RECT, to: RECT) -> RECT {
    RECT { left: r.left.clamp(to.left, to.right), top: r.top.clamp(to.top, to.bottom), right: r.right.clamp(to.left, to.right), bottom: r.bottom.clamp(to.top, to.bottom) }
}

fn intersects(a: RECT, b: RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn inside(p: POINT, r: RECT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

/// Queue `event` for the controller and tell it.
fn send(event: HideEvent) {
    let main = STATE.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        s.events.push_back(event);
        Some(s.main)
    });
    if let Some(main) = main {
        unsafe {
            let _ = PostMessageW(Some(main), WM_HIDE_EVENT, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe extern "system" fn layer_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let p = cursor();
            let (in_done, in_frame) = STATE.with_borrow(|s| s.as_ref().map_or((false, false), |s| (inside(p, s.done), inside(p, s.frame))));
            if in_done {
                send(HideEvent::Done);
            } else if in_frame {
                STATE.with_borrow_mut(|s| {
                    if let Some(s) = s.as_mut() {
                        s.drag = Some((p, p));
                    }
                });
                unsafe { SetCapture(hwnd) };
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let p = cursor();
            let dragging = STATE.with_borrow_mut(|s| match s.as_mut().and_then(|s| s.drag.as_mut()) {
                Some((_, end)) => {
                    *end = p;
                    true
                }
                None => false,
            });
            if dragging {
                paint_all();
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let drawn = STATE.with_borrow_mut(|s| {
                let s = s.as_mut()?;
                let (a, b) = s.drag.take()?;
                Some(clamp(norm(a, b), s.frame))
            });
            unsafe {
                let _ = ReleaseCapture();
            }
            if let Some(r) = drawn {
                paint_all();
                send(HideEvent::Drawn(Rect::new(f64::from(r.left), f64::from(r.top), f64::from(r.right - r.left), f64::from(r.bottom - r.top))));
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = VIRTUAL_KEY(wparam.0 as u16);
            if matches!(vk, VK_ESCAPE | VK_RETURN) {
                send(HideEvent::Done);
            } else if matches!(vk, VK_DELETE | VK_BACK) {
                let p = cursor();
                send(HideEvent::Delete((f64::from(p.x), f64::from(p.y))));
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let p = cursor();
            let over_window = STATE.with_borrow(|s| s.as_ref().is_some_and(|s| inside(p, s.frame) && !inside(p, s.done)));
            unsafe {
                if let Ok(c) = LoadCursorW(None, if over_window { IDC_CROSS } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
            }
            LRESULT(1)
        }
        // The layer is drawn with UpdateLayeredWindow: nothing to paint.
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
