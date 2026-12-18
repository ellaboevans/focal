//! The app strip on Windows (ADR-035): a small glass pill on the blur that
//! lists the apps behind it, each a chip that raises the app's front
//! window behind the blur. The same design as on macOS
//! (`crates/macos/src/panel/strip.rs`), drawn with Windows.UI.Composition.
//!
//! Every change moves. The glass grows from a dot and shrinks back to one.
//! Chips glide to new places, new ones rise in and leaving ones float off.
//! A clicked chip lights up at once. All of it runs as Composition
//! animations, on the system compositor rather than Focal's thread, so it
//! stays smooth however busy Focal is. Each chip's icon and name are
//! drawn once (Direct2D, DirectWrite) into a surface the compositor only
//! moves. With animation effects off (Settings › Accessibility › Visual
//! effects) every change goes straight to its end.
//!
//! The window sits directly below the window in use, on top of the
//! overlay, so it is part of the blur and never covers that window. It
//! never activates (ADR-033): a click on it leaves focus where it is,
//! until the chosen window is raised.

use std::cell::RefCell;
use std::time::Instant;

use windows::Foundation::{Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionDrawingSurface, CompositionEasingFunction, CompositionGraphicsDevice, CompositionShape,
    CompositionStretch, Compositor, ContainerVisual, SpriteVisual, Visual,
};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, HINSTANCE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DeviceContext,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dwm::{DWM_WINDOW_CORNER_PREFERENCE, DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateRoundRectRgn, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP,
    ReleaseDC, SetWindowRgn,
};
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::{Vector2, Vector3};

use crate::overlay::above;
use crate::{texture, windowlist};

pub const CLASS: PCWSTR = w!("FocalStrip");
/// The main window's timer for the end of a motion.
pub const TIMER: usize = 10;
/// The mouse left the window (asked for with `TrackMouseEvent`). Defined
/// in the bindings' Controls module, which Focal doesn't otherwise need.
pub const WM_MOUSELEAVE: u32 = 0x02A3;

/// An app behind the blur, as the strip shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub pid: i32,
    /// Its front window behind the blur: a click raises it.
    pub window: u64,
    pub name: String,
    /// How many of its windows are behind the blur.
    pub windows: usize,
}

/// What the strip is drawn for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// High contrast: stronger edges and secondary text.
    pub contrast: bool,
    /// Transparency effects are off: solid glass.
    pub solid: bool,
    /// The display's scale (1.0 at 100%).
    pub scale: f64,
}

// Sizes in DIPs, as on macOS in points.
const HEIGHT: f64 = 36.0;
const PAD: f64 = 4.0;
const GAP: f64 = 3.0;
const ICON: f64 = 18.0;
/// Longer names are cut short with an ellipsis.
const NAME_MAX: f64 = 110.0;
const BADGE: f64 = 16.0;
/// More apps than this are counted, not listed ("+3").
const MAX_APPS: usize = 6;
/// The glass when it is as small as it gets: it grows from this dot and
/// shrinks back to it.
const DOT: f64 = 10.0;
/// How far new chips rise into place, and leaving ones float off.
const RISE: f64 = 7.0;
const FLOAT: f64 = -6.0;
/// How long a chip stays lit after a click, if its app has not left the
/// list by then.
pub const CHOSEN_TIME: f64 = 1.2;
/// The key of the "+3" item.
const MORE: i32 = -1;

/// Colours, as `UI.Color` (sRGB bytes).
struct Palette {
    ink: Color,
    sub: Color,
    tile: Color,
    hover: Color,
    selected: Color,
    selected_ink: Color,
    track: Color,
    glass: Color,
    edge: Color,
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}

impl Palette {
    fn new(look: Look) -> Self {
        let mut p = if look.dark {
            Palette {
                ink: rgba(255, 255, 255, 255),
                sub: rgba(255, 255, 255, 178),
                tile: rgba(255, 255, 255, 26),
                hover: rgba(255, 255, 255, 48),
                selected: rgba(255, 255, 255, 225),
                selected_ink: rgba(22, 20, 28, 255),
                track: rgba(0, 0, 0, 60),
                glass: rgba(32, 32, 38, 140),
                edge: rgba(255, 255, 255, 38),
            }
        } else {
            Palette {
                ink: rgba(22, 20, 28, 255),
                sub: rgba(74, 70, 87, 255),
                tile: rgba(0, 0, 0, 12),
                hover: rgba(0, 0, 0, 26),
                selected: rgba(255, 255, 255, 255),
                selected_ink: rgba(22, 20, 28, 255),
                track: rgba(0, 0, 0, 20),
                glass: rgba(250, 250, 252, 160),
                edge: rgba(0, 0, 0, 24),
            }
        };
        if look.solid {
            p.glass.A = 245;
        }
        if look.contrast {
            p.edge = if look.dark { rgba(255, 255, 255, 140) } else { rgba(0, 0, 0, 140) };
            p.sub = p.ink;
        }
        p
    }
}

/// Sizes in whole pixels at scale `s`, so chips and text land on the pixel
/// grid (fractions blur them at 125% and 175%). The chip's height leaves
/// an even margin, so it centres exactly in the glass.
struct Px {
    height: f64,
    pad: f64,
    gap: f64,
    chip: f64,
}

fn px(s: f64) -> Px {
    let height = (HEIGHT * s).round();
    let pad = (PAD * s).round();
    Px { height, pad, gap: (GAP * s).round(), chip: height - 2.0 * pad }
}

fn d2d(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: f32::from(c.R) / 255.0, g: f32::from(c.G) / 255.0, b: f32::from(c.B) / 255.0, a: f32::from(c.A) / 255.0 }
}

fn ts(seconds: f64) -> TimeSpan {
    TimeSpan { Duration: (seconds * 10_000_000.0).round() as i64 }
}

fn h(s: &str) -> HSTRING {
    HSTRING::from(s)
}

fn v2(x: f64, y: f64) -> Vector2 {
    Vector2 { X: x as f32, Y: y as f32 }
}

fn v3(x: f64, y: f64) -> Vector3 {
    Vector3 { X: x as f32, Y: y as f32, Z: 0.0 }
}

/// Whether Windows' animation effects are on.
pub fn animations_on() -> bool {
    let mut on = windows::core::BOOL(1);
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    read.is_err() || on.as_bool()
}

/// The motion curves.
struct Curves {
    /// Glides and settles.
    smooth: CompositionEasingFunction,
    /// Settles a little past the end, then back.
    spring: CompositionEasingFunction,
    /// Gathers speed as it goes.
    away: CompositionEasingFunction,
}

impl Curves {
    fn new(c: &Compositor) -> Result<Self> {
        let bezier = |a: (f64, f64), b: (f64, f64)| -> Result<CompositionEasingFunction> {
            c.CreateCubicBezierEasingFunction(v2(a.0, a.1), v2(b.0, b.1))?.cast()
        };
        Ok(Self { smooth: bezier((0.4, 0.0), (0.2, 1.0))?, spring: bezier((0.3, 1.32), (0.5, 1.0))?, away: bezier((0.4, 0.0), (1.0, 1.0))? })
    }
}

/// A chip (or the "+3") in the strip.
struct Chip {
    /// The app's process, or `MORE`.
    key: i32,
    /// What it shows; when this changes, a new chip replaces the old one.
    sig: String,
    /// What a click raises (0 for "+3").
    window: u64,
    name: String,
    windows: usize,
    root: ContainerVisual,
    tile: CompositionColorBrush,
    surface: CompositionDrawingSurface,
    /// Its width, in pixels.
    width: f64,
    /// Where it goes: its left edge from the glass's centre, in pixels.
    x: f64,
    lit: bool,
    /// In the strip's visual tree.
    placed: bool,
}

/// What happens when the motion in progress ends.
enum Then {
    /// Fit the window to the glass at `RECT`.
    Settle(RECT),
    /// Grow at `RECT` (the strip moved there).
    Appear(RECT),
    Hide,
}

thread_local! {
    static DWRITE: RefCell<Option<IDWriteFactory>> = const { RefCell::new(None) };
}

fn dwrite() -> Result<IDWriteFactory> {
    DWRITE.with(|cell| {
        if let Some(f) = cell.borrow().as_ref() {
            return Ok(f.clone());
        }
        let f: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        *cell.borrow_mut() = Some(f.clone());
        Ok(f)
    })
}

/// `text` laid out on one line, cut short with an ellipsis past `max`
/// pixels, and its size.
fn layout(text: &str, size: f64, weight: DWRITE_FONT_WEIGHT, max: f64) -> Result<(IDWriteTextLayout, f64, f64)> {
    let f = dwrite()?;
    unsafe {
        let format = f.CreateTextFormat(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size as f32, w!("en-us"))?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let sign = f.CreateEllipsisTrimmingSign(&format)?;
        let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
        format.SetTrimming(&trimming, &sign)?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = f.CreateTextLayout(&wide, &format, max as f32, (size * 2.0) as f32)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m)?;
        Ok((layout, f64::from(m.width).ceil().min(max), f64::from(m.height)))
    }
}

/// An app icon's pixels, premultiplied BGRA, and its size.
fn icon_pixels(icon: HICON) -> Option<(Vec<u8>, u32, u32)> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let read = |bitmap: HBITMAP| -> Option<(Vec<u8>, i32, i32)> {
        if bitmap.is_invalid() {
            return None;
        }
        let mut bm = BITMAP::default();
        let got = unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut bm).cast())) };
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        if got == 0 || w <= 0 || h <= 0 || w > 512 || h > 1024 {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative: rows top to bottom.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = unsafe { GetDC(None) };
        let rows = unsafe { GetDIBits(dc, bitmap, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS) };
        unsafe { ReleaseDC(None, dc) };
        (rows > 0).then_some((px, w, h))
    };
    let colour = read(info.hbmColor);
    let mask = colour.as_ref().filter(|(px, _, _)| px.chunks(4).all(|p| p[3] == 0)).and_then(|_| read(info.hbmMask));
    unsafe {
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
    }
    let (mut px, w, h) = colour?;
    match mask {
        // An old icon without alpha: its mask says what shows (black).
        Some((m, _, _)) => {
            for (p, m) in px.chunks_mut(4).zip(m.chunks(4)) {
                p[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        None if px.chunks(4).all(|p| p[3] == 0) => return None,
        None => {}
    }
    for p in px.chunks_mut(4) {
        let a = u32::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u32::from(*c) * a + 127) / 255) as u8;
        }
    }
    Some((px, w as u32, h as u32))
}

/// How a chip's content is laid out, in pixels.
struct ChipLayout {
    text: IDWriteTextLayout,
    text_w: f64,
    text_h: f64,
    badge: Option<(IDWriteTextLayout, f64, f64)>,
    width: f64,
}

fn chip_layout(name: &str, windows: usize, more: bool, s: f64) -> Result<ChipLayout> {
    let (text, text_w, text_h) = layout(name, 12.0 * s, DWRITE_FONT_WEIGHT_MEDIUM, NAME_MAX * s)?;
    if more {
        return Ok(ChipLayout { text, text_w, text_h, badge: None, width: (text_w + 12.0 * s).ceil() });
    }
    let badge = (windows > 1).then(|| layout(&windows.to_string(), 11.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, BADGE * s)).transpose()?;
    let width = (6.0 + ICON + 6.0) * s + text_w + if badge.is_some() { (5.0 + BADGE + 7.0) * s } else { 12.0 * s };
    Ok(ChipLayout { text, text_w, text_h, badge, width: width.ceil() })
}

/// The colours a chip's content is drawn in.
#[derive(Clone, Copy)]
struct Inks {
    ink: Color,
    sub: Color,
    track: Color,
}

/// Draw a chip's icon, name and count into `surface` (sized for it).
fn draw_chip(surface: &CompositionDrawingSurface, l: &ChipLayout, icon: Option<&(Vec<u8>, u32, u32)>, more: bool, inks: Inks, s: f64) -> Result<()> {
    let Inks { ink, sub, track } = inks;
    let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
    let mut offset = POINT::default();
    unsafe {
        let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
        // The surface may sit inside a larger atlas: draw from its offset.
        let (x0, y0) = (f64::from(offset.x), f64::from(offset.y));
        let drawn = (|| -> Result<()> {
            // One unit per pixel: sizes are already scaled.
            dc.SetDpi(96.0, 96.0);
            dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            // Text on a transparent surface: greyscale, not ClearType.
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let chip_h = px(s).chip;
            let text_x = if more { 6.0 * s } else { (6.0 + ICON + 6.0) * s };
            if let Some((px, w, h)) = icon {
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let bitmap = dc.CreateBitmap(D2D_SIZE_U { width: *w, height: *h }, Some(px.as_ptr().cast()), w * 4, &props)?;
                let (ix, iy) = (x0 + 6.0 * s, y0 + (chip_h - ICON * s) / 2.0);
                let to = D2D_RECT_F { left: ix as f32, top: iy as f32, right: (ix + ICON * s) as f32, bottom: (iy + ICON * s) as f32 };
                dc.DrawBitmap(&bitmap, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
            }
            let brush = dc.CreateSolidColorBrush(&d2d(if more { sub } else { ink }), None)?;
            let origin = v2(x0 + text_x, y0 + (chip_h - l.text_h) / 2.0);
            dc.DrawTextLayout(origin, &l.text, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            if let Some((badge, bw, bh)) = &l.badge {
                // A pill behind the count.
                let (px, py) = (x0 + text_x + l.text_w + 5.0 * s, y0 + (chip_h - BADGE * s) / 2.0);
                let pill = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: px as f32, top: py as f32, right: (px + BADGE * s) as f32, bottom: (py + BADGE * s) as f32 },
                    radiusX: (BADGE * s / 2.0) as f32,
                    radiusY: (BADGE * s / 2.0) as f32,
                };
                dc.FillRoundedRectangle(&pill, &dc.CreateSolidColorBrush(&d2d(track), None)?);
                let count = dc.CreateSolidColorBrush(&d2d(sub), None)?;
                dc.DrawTextLayout(v2(px + (BADGE * s - bw) / 2.0, py + (BADGE * s - bh) / 2.0), badge, &count, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            Ok(())
        })();
        interop.EndDraw()?;
        drawn
    }
}

pub struct Strip {
    pub hwnd: HWND,
    /// Gets the end-of-motion timer.
    main: HWND,
    c: Compositor,
    _target: DesktopWindowTarget,
    device: Option<CompositionGraphicsDevice>,
    curves: Curves,
    glass: ContainerVisual,
    backdrop: SpriteVisual,
    tint: CompositionColorBrush,
    edge: CompositionColorBrush,
    layer: ContainerVisual,
    chips: Vec<Chip>,
    /// Chips floating off; each goes once its motion ends.
    leaving: Vec<ContainerVisual>,
    /// The next layout, from `prepare`, and its width: `show` puts it on
    /// screen.
    next: Option<(Vec<Chip>, f64)>,
    /// The glass's size once the motion in progress ends, in pixels.
    size: (f64, f64),
    /// Where the glass is going (screen pixels), or `None` while it is
    /// hidden or on its way out.
    at: Option<RECT>,
    then: Option<Then>,
    look: Option<Look>,
    chosen: Option<(i32, Instant)>,
    hover: Option<i32>,
    pressed: Option<i32>,
    tracking: bool,
    /// Set (from the compositor) when the graphics device is replaced, or
    /// here when drawing fails: the chips are drawn again.
    lost_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    lost: RefCell<bool>,
}

/// Register the strip's window class; `proc` handles its messages.
pub fn register(instance: HINSTANCE, proc: WNDPROC) -> Result<()> {
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let wc = WNDCLASSW { lpfnWndProc: proc, hInstance: instance, lpszClassName: CLASS, hCursor: cursor, ..Default::default() };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    Ok(())
}

impl Strip {
    pub fn new(c: &Compositor, instance: HINSTANCE, main: HWND) -> Result<Self> {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                w!("Apps behind the blur"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        unsafe {
            let on: i32 = 1;
            DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), size_of::<i32>() as u32)?;
            // The glass draws its own round shape: no corners or border
            // from Windows 11 on top (Windows 10 has neither: ignore it).
            let square = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const square).cast(), size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32);
        }
        crate::overlay::no_transitions(hwnd);
        // It is on the blur: in captures when the blur is (ADR-027).
        crate::capture::apply(hwnd);
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let full = Vector2 { X: 1.0, Y: 1.0 };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(full)?;
        // The glass: centred in the window, so a window that grows or
        // shrinks about its centre leaves it in place.
        let glass = c.CreateContainerVisual()?;
        glass.SetAnchorPoint(v2(0.5, 0.5))?;
        glass.SetRelativeOffsetAdjustment(Vector3 { X: 0.5, Y: 0.5, Z: 0.0 })?;
        glass.SetSize(v2(DOT, DOT))?;
        glass.SetOpacity(0.0)?;
        // A pill: its corners follow its size, on the compositor.
        let shape = c.CreateRoundedRectangleGeometry()?;
        let follow = |prop: &str, expr: &str| -> Result<()> {
            let a = c.CreateExpressionAnimationWithExpression(&h(expr))?;
            a.SetReferenceParameter(&h("g"), &glass)?;
            shape.StartAnimation(&h(prop), &a)
        };
        follow("Size", "g.Size")?;
        follow("CornerRadius", "Vector2(Min(g.Size.X, g.Size.Y) / 2, Min(g.Size.X, g.Size.Y) / 2)")?;
        glass.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
        // The host backdrop is the blurred screen behind; a tint over it
        // makes it glass. With transparency off it is solid.
        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetRelativeSizeAdjustment(full)?;
        backdrop.SetBrush(&c.CreateHostBackdropBrush()?)?;
        let tint = c.CreateColorBrushWithColor(rgba(32, 32, 38, 140))?;
        let tint_visual = c.CreateSpriteVisual()?;
        tint_visual.SetRelativeSizeAdjustment(full)?;
        tint_visual.SetBrush(&tint)?;
        // A hairline round the edge.
        let edge = c.CreateColorBrushWithColor(rgba(255, 255, 255, 38))?;
        let outline = c.CreateSpriteShapeWithGeometry(&shape)?;
        outline.SetStrokeBrush(&edge)?;
        outline.SetStrokeThickness(2.0)?;
        let edge_visual = c.CreateShapeVisual()?;
        edge_visual.SetRelativeSizeAdjustment(full)?;
        edge_visual.Shapes()?.Append(&outline.cast::<CompositionShape>()?)?;
        // Chips are placed from the glass's centre.
        let layer = c.CreateContainerVisual()?;
        layer.SetRelativeOffsetAdjustment(Vector3 { X: 0.5, Y: 0.5, Z: 0.0 })?;
        let children = glass.Children()?;
        children.InsertAtTop(&backdrop)?;
        children.InsertAtTop(&tint_visual)?;
        children.InsertAtTop(&layer)?;
        children.InsertAtTop(&edge_visual)?;
        root.Children()?.InsertAtTop(&glass)?;
        target.SetRoot(&root)?;
        // Chips are drawn on the GPU: without a device there is nothing to show.
        let device = texture::graphics_device(c)?;
        Ok(Self {
            hwnd,
            main,
            c: c.clone(),
            _target: target,
            device: Some(device),
            curves: Curves::new(c)?,
            glass,
            backdrop,
            tint,
            edge,
            layer,
            chips: Vec::new(),
            leaving: Vec::new(),
            next: None,
            size: (0.0, 0.0),
            at: None,
            then: None,
            look: None,
            chosen: None,
            hover: None,
            pressed: None,
            tracking: false,
            lost_flag: Default::default(),
            lost: RefCell::new(false),
        })
        .inspect(Strip::watch_device)
    }

    /// Whether the strip is showing, or on its way in.
    pub fn is_showing(&self) -> bool {
        self.at.is_some()
    }

    /// Whether the chips were drawn for another look than `look`.
    pub fn look_changed(&self, look: Look) -> bool {
        self.look.is_some_and(|l| l != look)
    }

    /// Whether a clicked chip is still lit after its time: the strip should
    /// be laid out again to dim it.
    pub fn stale(&self) -> bool {
        self.chosen.is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= CHOSEN_TIME) && self.chips.iter().any(|c| c.lit)
    }

    /// Lay out `apps` (never empty) for the next `show`, drawn for `look`,
    /// and return the glass's size in pixels. Chips that show the same as
    /// before are kept, so they can glide to their new places.
    pub fn prepare(&mut self, apps: &[Entry], look: Look) -> (f64, f64) {
        self.discard();
        let lost = std::mem::take(&mut *self.lost.borrow_mut());
        if lost {
            log::info!("app strip: the graphics device was replaced; drawing the chips again");
            self.device = texture::graphics_device(&self.c).inspect_err(|e| log::warn!("app strip: no graphics device: {e}")).ok();
            self.watch_device();
        }
        let relook = lost || self.look != Some(look);
        self.look = Some(look);
        let p = Palette::new(look);
        let s = look.scale;
        if self.chosen.is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= CHOSEN_TIME) {
            self.chosen = None;
        }
        if relook {
            self.paint_glass(&p);
        }
        let lit = self.chosen.map(|(pid, _)| pid);
        let mut wanted: Vec<(i32, String, u64, String, usize)> =
            apps.iter().take(MAX_APPS).map(|a| (a.pid, format!("{}\u{1}{}", a.name, a.windows), a.window, a.name.clone(), a.windows)).collect();
        if apps.len() > MAX_APPS {
            let rest: Vec<&str> = apps[MAX_APPS..].iter().map(|a| a.name.as_str()).collect();
            wanted.push((MORE, rest.join("\u{1}"), 0, format!("+{}", rest.len()), 0));
        }
        let mut chips = Vec::new();
        let old = std::mem::take(&mut self.chips);
        let mut old: Vec<Option<Chip>> = old.into_iter().map(Some).collect();
        for (key, sig, window, name, windows) in wanted {
            let reuse = (!relook).then(|| old.iter_mut().find(|c| c.as_ref().is_some_and(|c| c.key == key && c.sig == sig))).flatten().and_then(Option::take);
            let chip = match reuse {
                Some(mut c) => {
                    c.window = window;
                    Some(c)
                }
                None => self
                    .make_chip(key, sig, window, &name, windows, &p, s)
                    .inspect_err(|e| {
                        log::warn!("app strip: chip for {name} not drawn: {e}");
                        // Try a new device next time.
                        *self.lost.borrow_mut() = true;
                    })
                    .ok(),
            };
            if let Some(mut c) = chip {
                let on = lit == Some(key) && key != MORE;
                if c.lit != on {
                    self.set_lit(&mut c, on, &p, s);
                }
                chips.push(c);
            }
        }
        // What was not kept goes in `show`.
        self.chips = old.into_iter().flatten().collect();
        let m = px(s);
        let width = m.pad * 2.0 + chips.iter().map(|c| c.width).sum::<f64>() + m.gap * chips.len().saturating_sub(1) as f64;
        let size = (width.ceil(), m.height);
        self.next = Some((chips, size.0));
        size
    }

    /// Drop a layout from `prepare` that won't be shown (there was no room
    /// for it): the chips it kept from the strip on screen go back, so they
    /// still take clicks and are removed when the strip goes.
    pub fn discard(&mut self) {
        let Some((chips, _)) = self.next.take() else { return };
        self.chips.extend(chips.into_iter().filter(|c| c.placed));
    }

    /// Whether the chips need drawing again: the GPU device was replaced,
    /// which empties the surfaces they were drawn into.
    pub fn lost(&self) -> bool {
        if self.lost_flag.swap(false, std::sync::atomic::Ordering::Relaxed) {
            *self.lost.borrow_mut() = true;
        }
        *self.lost.borrow()
    }

    /// Hear when the graphics device is replaced (a driver update, a GPU
    /// reset, sometimes waking from sleep).
    fn watch_device(&self) {
        let Some(device) = &self.device else { return };
        let flag = self.lost_flag.clone();
        let handler = windows::Foundation::TypedEventHandler::new(move |_, _| {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        });
        if let Err(e) = device.RenderingDeviceReplaced(&handler) {
            log::debug!("app strip: device changes not watched: {e}");
        }
    }

    fn paint_glass(&self, p: &Palette) {
        let _ = self.tint.SetColor(p.glass);
        let _ = self.edge.SetColor(p.edge);
        let solid = self.look.is_some_and(|l| l.solid);
        let _ = self.backdrop.SetIsVisible(!solid);
    }

    #[allow(clippy::too_many_arguments)]
    fn make_chip(&self, key: i32, sig: String, window: u64, name: &str, windows: usize, p: &Palette, s: f64) -> Result<Chip> {
        let more = key == MORE;
        let device = self.device.as_ref().ok_or_else(|| windows::core::Error::new(E_FAIL, "no graphics device"))?;
        let l = chip_layout(name, windows, more, s)?;
        let (w, h) = (l.width, px(s).chip);
        let surface = device.CreateDrawingSurface(
            Size { Width: w as f32, Height: h as f32 },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let icon = (!more).then(|| self.icon(HWND(window as *mut _), key)).flatten();
        draw_chip(&surface, &l, icon.as_ref(), more, Inks { ink: p.ink, sub: p.sub, track: p.track }, s)?;
        let root = self.c.CreateContainerVisual()?;
        root.SetSize(v2(w, h))?;
        root.SetCenterPoint(Vector3 { X: (w / 2.0) as f32, Y: (h / 2.0) as f32, Z: 0.0 })?;
        // The tile behind: a pill of its own colour, so hovering and
        // lighting it are colour animations, not redraws.
        let tile = self.c.CreateColorBrushWithColor(if more { rgba(0, 0, 0, 0) } else { p.tile })?;
        let tile_visual = self.c.CreateSpriteVisual()?;
        tile_visual.SetSize(v2(w, h))?;
        tile_visual.SetBrush(&tile)?;
        let r = (h / 2.0) as f32;
        let round = Vector2 { X: r, Y: r };
        tile_visual.SetClip(&self.c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w as f32, h as f32, round, round, round, round)?)?;
        let content = self.c.CreateSpriteVisual()?;
        content.SetSize(v2(w, h))?;
        let brush = self.c.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        content.SetBrush(&brush)?;
        root.Children()?.InsertAtTop(&tile_visual)?;
        root.Children()?.InsertAtTop(&content)?;
        Ok(Chip { key, sig, window, name: name.to_string(), windows, root, tile, surface, width: w, x: 0.0, lit: false, placed: false })
    }

    /// The icon of `window`'s app, as pixels.
    fn icon(&self, window: HWND, pid: i32) -> Option<(Vec<u8>, u32, u32)> {
        let (icon, owned) = windowlist::icon(window, pid)?;
        let px = icon_pixels(icon);
        if owned {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
        px
    }

    /// Light a chip (its app is on its way) or dim it again.
    fn set_lit(&self, chip: &mut Chip, on: bool, p: &Palette, s: f64) {
        chip.lit = on;
        let ink = if on { p.selected_ink } else { p.ink };
        let sub = if on { p.selected_ink } else { p.sub };
        let redrawn = chip_layout(&chip.name, chip.windows, false, s).and_then(|l| {
            let icon = self.icon(HWND(chip.window as *mut _), chip.key);
            draw_chip(&chip.surface, &l, icon.as_ref(), false, Inks { ink, sub, track: p.track }, s)
        });
        if let Err(e) = redrawn {
            log::debug!("app strip: chip not redrawn: {e}");
        }
        let colour = if on {
            p.selected
        } else if self.hover == Some(chip.key) {
            p.hover
        } else {
            p.tile
        };
        self.colour(&chip.tile, colour, 0.16);
    }

    /// Show the layout from `prepare` with the glass at `frame` (screen
    /// pixels, the size `prepare` returned), moving from what shows now.
    pub fn show(&mut self, frame: RECT) {
        let Some((mut chips, width)) = self.next.take() else { return };
        let visible = unsafe { IsWindowVisible(self.hwnd) }.as_bool();
        // Same centre and top: where it was, even if an app joining or
        // leaving changed its width.
        let centre = |r: RECT| (r.left + r.right, r.top);
        let here = self.at.is_some_and(|at| {
            let (a, b) = (centre(at), centre(frame));
            (a.0 - b.0).abs() <= 2 && (a.1 - b.1).abs() <= 1
        });
        let s = self.look.map_or(1.0, |l| l.scale);
        let height = f64::from(frame.bottom - frame.top);
        // Where each chip goes, from the glass's centre.
        let mut goal = Vec::new();
        let m = px(s);
        let mut x = -width / 2.0 + m.pad;
        for c in &chips {
            goal.push(x);
            x += c.width + m.gap;
        }
        // What `prepare` did not keep floats off.
        let gone: Vec<Chip> = std::mem::take(&mut self.chips);
        let unchanged = gone.is_empty() && chips.iter().zip(&goal).all(|(c, x)| c.placed && (c.x - x).abs() < 0.5);
        for (c, x) in chips.iter_mut().zip(&goal) {
            c.x = *x;
        }
        if visible && here && unchanged && (width - self.size.0).abs() < 0.5 && self.then.is_none() {
            self.chips = chips;
            return;
        }
        let animate = animations_on();
        let (gw, _) = self.size;
        let room = |w: f64| (w.max(gw) * 1.08 + 8.0).ceil();
        unsafe {
            let _ = SetWindowRgn(self.hwnd, None, false);
        }
        if !visible {
            self.leaving.extend(gone.into_iter().map(|c| c.root));
            self.clear_leaving();
            self.frame_window(frame, room(width), height);
            self.chips = chips;
            let end = self.appear(width, height, s, animate);
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            }
            self.finish(end, Then::Settle(frame), animate);
        } else if !here {
            // Shrink away here, grow there. Chips that stay fade out with
            // the rest and fade in at their new places.
            let gone: Vec<ContainerVisual> = gone.into_iter().map(|c| c.root).collect();
            let views: Vec<ContainerVisual> = gone.iter().cloned().chain(chips.iter().filter(|c| c.placed).map(|c| c.root.clone())).collect();
            let end = self.vanish(&views, animate);
            self.leaving.extend(gone);
            self.chips = chips;
            self.finish(end, Then::Appear(frame), animate);
        } else {
            let current = self.window_rect();
            self.frame_window(frame, room(width).max(f64::from(current.right - current.left)), height);
            for g in gone {
                self.go_opacity(&g.root, &[(1.0, 0.0)], 0.2, 0.0, &self.curves.away, animate);
                let o = g.root.Offset().unwrap_or_default();
                self.go_offset(&g.root, &[(1.0, v3(f64::from(o.X), f64::from(o.Y) + FLOAT * s))], 0.2, 0.0, &self.curves.away, animate);
                self.leaving.push(g.root);
            }
            self.go_size(&self.glass, &[(1.0, v2(width, height))], 0.44, 0.0, &self.curves.spring, animate);
            self.go_opacity(&self.glass, &[(1.0, 1.0)], 0.12, 0.0, &self.curves.smooth, animate);
            let chip_h = px(s).chip;
            for c in &mut chips {
                if c.placed {
                    self.go_offset(&c.root, &[(1.0, v3(c.x, -chip_h / 2.0))], 0.42, 0.0, &self.curves.spring, animate);
                    self.go_opacity(&c.root, &[(1.0, 1.0)], 0.2, 0.0, &self.curves.smooth, animate);
                } else {
                    let _ = c.root.SetOpacity(0.0);
                    let _ = c.root.SetOffset(v3(c.x, -chip_h / 2.0 + RISE * s));
                    c.placed = self.layer.Children().and_then(|k| k.InsertAtTop(&c.root)).is_ok();
                    self.go_offset(&c.root, &[(1.0, v3(c.x, -chip_h / 2.0))], 0.32, 0.08, &self.curves.spring, animate);
                    self.go_opacity(&c.root, &[(1.0, 1.0)], 0.26, 0.08, &self.curves.smooth, animate);
                }
            }
            self.chips = chips;
            self.finish(0.44, Then::Settle(frame), animate);
        }
        self.size = (width, height);
        self.at = Some(frame);
        self.set_title();
    }

    /// Shrink away and hide.
    pub fn hide(&mut self) {
        self.discard();
        let visible = unsafe { IsWindowVisible(self.hwnd) }.as_bool();
        if !visible || (self.at.is_none() && self.then.is_some()) {
            self.at = None;
            return;
        }
        let animate = animations_on();
        let views: Vec<ContainerVisual> = self.chips.drain(..).map(|c| c.root).collect();
        unsafe {
            let _ = SetWindowRgn(self.hwnd, None, false);
        }
        let end = self.vanish(&views, animate);
        self.leaving.extend(views);
        self.at = None;
        self.size = (0.0, 0.0);
        self.hover = None;
        self.pressed = None;
        self.finish(end, Then::Hide, animate);
    }

    /// Hide now, without a motion: the displays are being rebuilt.
    pub fn hide_now(&mut self) {
        self.discard();
        self.then = None;
        unsafe {
            let _ = KillTimer(Some(self.main), TIMER);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.leaving.extend(self.chips.drain(..).map(|c| c.root));
        self.clear_leaving();
        let _ = self.glass.SetSize(v2(DOT, DOT));
        let _ = self.glass.SetOpacity(0.0);
        self.at = None;
        self.size = (0.0, 0.0);
    }

    /// The motion in progress ended (the main window's `TIMER`).
    pub fn motion_done(&mut self) {
        match self.then.take() {
            Some(Then::Settle(frame)) => {
                self.clear_leaving();
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, frame.left, frame.top, frame.right - frame.left, frame.bottom - frame.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    // Clicks only on the pill, not its corners.
                    let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
                    let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h);
                    let _ = SetWindowRgn(self.hwnd, Some(region), true);
                }
            }
            Some(Then::Appear(frame)) => {
                self.clear_leaving();
                let animate = animations_on();
                let s = self.look.map_or(1.0, |l| l.scale);
                let (width, height) = (f64::from(frame.right - frame.left), f64::from(frame.bottom - frame.top));
                self.frame_window(frame, (width * 1.08 + 8.0).ceil(), height);
                let end = self.appear(width, height, s, animate);
                self.finish(end, Then::Settle(frame), animate);
            }
            Some(Then::Hide) => {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.clear_leaving();
            }
            None => {}
        }
    }

    /// Grow from a dot: it rounds into a circle, then stretches to
    /// `width` with a little spring, and the chips rise in from the middle
    /// out as it reaches them. Returns how long it takes.
    fn appear(&mut self, width: f64, height: f64, s: f64, animate: bool) -> f64 {
        for prop in ["Size", "Opacity"] {
            let _ = self.glass.StopAnimation(&h(prop));
        }
        let _ = self.glass.SetSize(v2(DOT * s, DOT * s));
        let _ = self.glass.SetOpacity(0.0);
        let round = height.min(width);
        self.go_size_keys(&self.glass, &[(0.0, v2(DOT * s, DOT * s), None), (0.27, v2(round, height), Some(&self.curves.smooth)), (1.0, v2(width, height), Some(&self.curves.spring))], 0.52, animate);
        self.go_opacity(&self.glass, &[(1.0, 1.0)], 0.12, 0.0, &self.curves.smooth, animate);
        let chip_h = px(s).chip;
        let mut end: f64 = 0.52;
        let mut chips = std::mem::take(&mut self.chips);
        for (n, c) in chips.iter_mut().enumerate() {
            let from_middle = (c.x + c.width / 2.0).abs() / (width / 2.0).max(1.0);
            let delay = 0.14 + 0.2 * from_middle + 0.01 * n as f64;
            for prop in ["Offset", "Opacity", "Scale"] {
                let _ = c.root.StopAnimation(&h(prop));
            }
            let _ = c.root.SetOpacity(0.0);
            let _ = c.root.SetOffset(v3(c.x, -chip_h / 2.0 + RISE * s));
            let _ = c.root.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
            if !c.placed {
                c.placed = self.layer.Children().and_then(|k| k.InsertAtTop(&c.root)).is_ok();
            }
            self.go_offset(&c.root, &[(1.0, v3(c.x, -chip_h / 2.0))], 0.3, delay, &self.curves.spring, animate);
            self.go_opacity(&c.root, &[(1.0, 1.0)], 0.26, delay, &self.curves.smooth, animate);
            end = end.max(delay + 0.3);
        }
        self.chips = chips;
        end
    }

    /// Shrink to a dot, `views` fading as it goes, and fade the dot out.
    /// Returns how long it takes.
    fn vanish(&self, views: &[ContainerVisual], animate: bool) -> f64 {
        let s = self.look.map_or(1.0, |l| l.scale);
        let dot = DOT * s;
        self.go_size(&self.glass, &[(1.0, v2(dot, dot))], 0.22, 0.0, &self.curves.smooth, animate);
        self.go_opacity(&self.glass, &[(0.55, 1.0), (1.0, 0.0)], 0.22, 0.0, &self.curves.away, animate);
        for v in views {
            let o = v.Offset().unwrap_or_default();
            self.go_opacity(v, &[(1.0, 0.0)], 0.12, 0.0, &self.curves.away, animate);
            self.go_offset(v, &[(1.0, v3(f64::from(o.X), f64::from(o.Y) + FLOAT * s / 2.0))], 0.12, 0.0, &self.curves.away, animate);
        }
        0.22
    }

    /// Run `then` once the motion ends, `seconds` from now (at once
    /// without animation).
    fn finish(&mut self, seconds: f64, then: Then, animate: bool) {
        self.then = Some(then);
        if !animate {
            unsafe {
                let _ = KillTimer(Some(self.main), TIMER);
            }
            self.motion_done();
            return;
        }
        unsafe { SetTimer(Some(self.main), TIMER, (seconds * 1000.0).ceil() as u32 + 16, None) };
    }

    fn clear_leaving(&mut self) {
        if let Ok(children) = self.layer.Children() {
            for v in self.leaving.drain(..) {
                let _ = children.Remove(&v);
            }
        }
        self.leaving.clear();
    }

    /// Put the window round `frame`'s centre, `room` pixels wide, for a
    /// motion: the glass may grow past its final width as it settles.
    fn frame_window(&self, frame: RECT, room: f64, height: f64) {
        let fw = frame.right - frame.left;
        // As much wider as an even number of pixels, so the glass sits on
        // whole pixels in it and doesn't shift as the window settles.
        let mut w = (room.round() as i32).max(fw);
        w += (w - fw) % 2;
        let left = frame.left - (w - fw) / 2;
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, left, frame.top, w, height.round() as i32, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    fn window_rect(&self) -> RECT {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut r);
        }
        r
    }

    /// What Narrator reads for the window: the apps in it.
    fn set_title(&self) {
        let names: Vec<&str> = self.chips.iter().filter(|c| c.key != MORE).map(|c| c.name.as_str()).collect();
        let title = format!("Apps behind the blur: {}", names.join(", "));
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(title));
        }
    }

    /// Order directly below `below` (the window in use), which puts the
    /// strip on top of the overlay there. False if Windows refused (the
    /// window runs as administrator): the strip is hidden then.
    pub fn place(&mut self, below: u64) -> bool {
        if !unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
            return true;
        }
        let target = HWND(below as *mut _);
        if above(self.hwnd, &[]) == Some(target) {
            return true;
        }
        if windowlist::elevated(target) {
            self.hide_now();
            return false;
        }
        match unsafe { SetWindowPos(self.hwnd, Some(target), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) } {
            Ok(()) => true,
            Err(e) if e.code() == E_ACCESSDENIED => {
                self.hide_now();
                false
            }
            Err(e) => {
                log::debug!("app strip placement: {e}");
                true
            }
        }
    }

    /// The chip under `(x, y)` (window pixels), if it can be clicked.
    fn chip_at(&self, x: i32, y: i32) -> Option<&Chip> {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        let s = self.look.map_or(1.0, |l| l.scale);
        let (cx, cy) = (f64::from(r.right) / 2.0, f64::from(r.bottom) / 2.0);
        let (x, y) = (f64::from(x), f64::from(y));
        let chip_h = px(s).chip;
        self.chips.iter().filter(|c| c.key != MORE).find(|c| x >= cx + c.x && x < cx + c.x + c.width && y >= cy - chip_h / 2.0 && y < cy + chip_h / 2.0)
    }

    /// A mouse message on the strip. Returns the window to raise, if a
    /// chip was clicked: its app's pid and front window.
    pub fn mouse(&mut self, msg: u32, x: i32, y: i32) -> Option<(i32, u64)> {
        let look = self.look?;
        let p = Palette::new(look);
        let animate = animations_on();
        let under = self.chip_at(x, y).map(|c| c.key);
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                    self.tracking = unsafe { TrackMouseEvent(&mut t) }.is_ok();
                }
                self.set_hover(under, &p);
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.set_hover(None, &p);
            }
            WM_LBUTTONDOWN => {
                self.pressed = under;
                if let Some(c) = under.and_then(|k| self.chips.iter().find(|c| c.key == k)) {
                    unsafe {
                        let _ = SetCapture(self.hwnd);
                    }
                    self.go_scale(&c.root, 0.95, 0.1, &self.curves.smooth, animate);
                }
            }
            // Capture taken away mid-press (Alt-Tab, the strip hiding):
            // the press is off.
            WM_CAPTURECHANGED => {
                if let Some(c) = self.pressed.take().and_then(|k| self.chips.iter().find(|c| c.key == k)) {
                    self.go_scale(&c.root, 1.0, 0.3, &self.curves.spring, animate);
                }
            }
            WM_LBUTTONUP => {
                let pressed = self.pressed.take();
                unsafe {
                    let _ = ReleaseCapture();
                }
                if let Some(c) = pressed.and_then(|k| self.chips.iter().find(|c| c.key == k)) {
                    self.go_scale(&c.root, 1.0, 0.3, &self.curves.spring, animate);
                }
                if pressed.is_some() && pressed == under {
                    return self.chips.iter().find(|c| Some(c.key) == under).map(|c| (c.key, c.window));
                }
            }
            _ => {}
        }
        None
    }

    fn set_hover(&mut self, key: Option<i32>, p: &Palette) {
        if self.hover == key {
            return;
        }
        let before = std::mem::replace(&mut self.hover, key);
        for c in self.chips.iter().filter(|c| !c.lit && c.key != MORE && (Some(c.key) == before || Some(c.key) == key)) {
            self.colour(&c.tile, if Some(c.key) == key { p.hover } else { p.tile }, 0.12);
        }
    }

    /// Light up `pid`'s chip at once: the click registered, and its app is
    /// on its way. It dims if the app is still listed a moment later.
    pub fn chosen(&mut self, pid: i32) {
        self.chosen = Some((pid, Instant::now()));
        let Some(look) = self.look else { return };
        let p = Palette::new(look);
        if let Some(i) = self.chips.iter().position(|c| c.key == pid) {
            let mut chip = self.chips.remove(i);
            self.set_lit(&mut chip, true, &p, look.scale);
            self.chips.insert(i, chip);
        }
    }

    pub fn close(&mut self) {
        self.hide_now();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    // Motions. Each runs on the compositor; without animation effects the
    // value is set at once. An animation with no key at 0 starts from
    // where the property is, so a new motion picks up from an old one.

    fn go_size(&self, v: &impl Interface, keys: &[(f32, Vector2)], seconds: f64, delay: f64, curve: &CompositionEasingFunction, animate: bool) {
        let keys: Vec<(f32, Vector2, Option<&CompositionEasingFunction>)> = keys.iter().map(|(t, k)| (*t, *k, Some(curve))).collect();
        self.go_size_delayed(v, &keys, seconds, delay, animate);
    }

    fn go_size_keys(&self, v: &impl Interface, keys: &[(f32, Vector2, Option<&CompositionEasingFunction>)], seconds: f64, animate: bool) {
        self.go_size_delayed(v, keys, seconds, 0.0, animate);
    }

    fn go_size_delayed(&self, v: &impl Interface, keys: &[(f32, Vector2, Option<&CompositionEasingFunction>)], seconds: f64, delay: f64, animate: bool) {
        let Ok(visual) = v.cast::<Visual>() else { return };
        let run = || -> Result<()> {
            if !animate {
                let _ = visual.StopAnimation(&h("Size"));
                return visual.SetSize(keys.last().map_or(Vector2::default(), |k| k.1));
            }
            let a = self.c.CreateVector2KeyFrameAnimation()?;
            for (t, k, curve) in keys {
                match curve {
                    Some(e) => a.InsertKeyFrameWithEasingFunction(*t, *k, *e)?,
                    None => a.InsertKeyFrame(*t, *k)?,
                }
            }
            a.SetDuration(ts(seconds))?;
            if delay > 0.0 {
                a.SetDelayTime(ts(delay))?;
            }
            visual.StartAnimation(&h("Size"), &a)
        };
        if let Err(e) = run() {
            log::debug!("app strip: size not animated: {e}");
        }
    }

    fn go_offset(&self, v: &impl Interface, keys: &[(f32, Vector3)], seconds: f64, delay: f64, curve: &CompositionEasingFunction, animate: bool) {
        let Ok(visual) = v.cast::<Visual>() else { return };
        let run = || -> Result<()> {
            if !animate {
                let _ = visual.StopAnimation(&h("Offset"));
                return visual.SetOffset(keys.last().map_or(Vector3::default(), |k| k.1));
            }
            let a = self.c.CreateVector3KeyFrameAnimation()?;
            for (t, k) in keys {
                a.InsertKeyFrameWithEasingFunction(*t, *k, curve)?;
            }
            a.SetDuration(ts(seconds))?;
            if delay > 0.0 {
                a.SetDelayTime(ts(delay))?;
            }
            visual.StartAnimation(&h("Offset"), &a)
        };
        if let Err(e) = run() {
            log::debug!("app strip: offset not animated: {e}");
        }
    }

    fn go_opacity(&self, v: &impl Interface, keys: &[(f32, f32)], seconds: f64, delay: f64, curve: &CompositionEasingFunction, animate: bool) {
        let Ok(visual) = v.cast::<Visual>() else { return };
        let run = || -> Result<()> {
            if !animate {
                let _ = visual.StopAnimation(&h("Opacity"));
                return visual.SetOpacity(keys.last().map_or(1.0, |k| k.1));
            }
            let a = self.c.CreateScalarKeyFrameAnimation()?;
            for (t, k) in keys {
                a.InsertKeyFrameWithEasingFunction(*t, *k, curve)?;
            }
            a.SetDuration(ts(seconds))?;
            if delay > 0.0 {
                a.SetDelayTime(ts(delay))?;
            }
            visual.StartAnimation(&h("Opacity"), &a)
        };
        if let Err(e) = run() {
            log::debug!("app strip: opacity not animated: {e}");
        }
    }

    fn go_scale(&self, v: &impl Interface, to: f64, seconds: f64, curve: &CompositionEasingFunction, animate: bool) {
        let Ok(visual) = v.cast::<Visual>() else { return };
        let to = Vector3 { X: to as f32, Y: to as f32, Z: 1.0 };
        let run = || -> Result<()> {
            if !animate {
                let _ = visual.StopAnimation(&h("Scale"));
                return visual.SetScale(to);
            }
            let a = self.c.CreateVector3KeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, to, curve)?;
            a.SetDuration(ts(seconds))?;
            visual.StartAnimation(&h("Scale"), &a)
        };
        if let Err(e) = run() {
            log::debug!("app strip: scale not animated: {e}");
        }
    }

    fn colour(&self, brush: &CompositionColorBrush, to: Color, seconds: f64) {
        let run = || -> Result<()> {
            if !animations_on() {
                let _ = brush.StopAnimation(&h("Color"));
                return brush.SetColor(to);
            }
            let a = self.c.CreateColorKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, to, &self.curves.smooth)?;
            a.SetDuration(ts(seconds))?;
            brush.StartAnimation(&h("Color"), &a)
        };
        if let Err(e) = run() {
            log::debug!("app strip: colour not animated: {e}");
        }
    }
}
