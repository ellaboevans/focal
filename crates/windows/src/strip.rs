//! The app strip (ADR-035): a small glass bar on the blur that lists the
//! apps behind it. A click on one brings its front window forward. The
//! same design as on macOS, and the same motion: the timings come from
//! `focal_core::strip::motion`, which this file only draws.
//!
//! Two windows, both directly below the window in use and above the
//! overlay, so the strip is part of the blur and never covers that window:
//! - the one that draws is the overlay's kind (spike S6): click-through,
//!   never activated, drawn only by the compositor. It spans the row the
//!   strip sits in and the glass moves inside it, so nothing about the
//!   window changes while the strip animates;
//! - an invisible one over the glass takes the clicks. It never activates
//!   either, so the app in use keeps the keyboard (ADR-033).
//!
//! Each chip (icon, name, count) is drawn once with Direct2D into a
//! Composition surface; moving and fading it is then the compositor's work.

use std::collections::HashMap;
use std::time::Instant;

use focal_core::strip::StripApp;
use focal_core::strip::motion::{CHIP, Frame, GAP, Goal, HEIGHT, PAD, Timeline, glass_width};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionColorBrush, CompositionDrawingSurface, CompositionGraphicsDevice, Compositor, ContainerVisual, SpriteVisual};
use windows::Win32::Foundation::{COLORREF, E_ACCESSDENIED, HINSTANCE, HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    ID2D1DeviceContext,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HGDIOBJ, SelectObject,
};
use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

use crate::{env, texture, windowlist};

pub const CLASS: PCWSTR = w!("FocalStrip");

/// Sizes within a chip, in DIPs (the macOS strip's, in points).
const ICON: f64 = 18.0;
/// Longer names are cut short with an ellipsis.
const NAME_MAX: f64 = 110.0;
const BADGE: f64 = 16.0;
/// More apps than this are counted, not listed ("+3").
const MAX_APPS: usize = 6;
/// How long a chip stays lit after it is clicked, if its app has not come
/// forward by then.
const CHOSEN_TIME: f64 = 1.2;
/// The key of the "+3" item.
const MORE: i32 = -1;

/// What decides the strip's colours: dark mode, a high-contrast theme, and
/// transparency effects turned off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub dark: bool,
    pub contrast: bool,
    pub solid: bool,
}

/// Where the strip is: the row of the display it sits in (physical pixels)
/// and that display's scale (1 at 96 DPI).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub scale: f64,
}

impl Row {
    /// The row as the motion's place: its centre and top.
    fn place(&self) -> (f64, f64) {
        (f64::from(self.left) + f64::from(self.width) / 2.0, f64::from(self.top))
    }

    fn height(&self) -> i32 {
        (HEIGHT * self.scale).ceil() as i32
    }
}

fn rgba(r: u8, g: u8, b: u8, a: f64) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: f32::from(r) / 255.0, g: f32::from(g) / 255.0, b: f32::from(b) / 255.0, a: a as f32 }
}

/// Colours for dark or light glass (the macOS panel's).
struct Palette {
    /// The tint over the glass's blur.
    plate: Color,
    ink: D2D1_COLOR_F,
    sub: D2D1_COLOR_F,
    chip: D2D1_COLOR_F,
    chip_edge: D2D1_COLOR_F,
    /// A clicked chip, and the text on it.
    lit: D2D1_COLOR_F,
    lit_ink: D2D1_COLOR_F,
    /// The pill behind a window count.
    track: D2D1_COLOR_F,
}

impl Palette {
    fn new(look: Look) -> Self {
        // Without transparency effects (or for more contrast) the plate is
        // nearly opaque: the names must read over whatever is behind.
        let plate_alpha = if look.solid || look.contrast { 242 } else { 150 };
        let dark_ink = rgba(22, 20, 28, 1.0);
        let mut p = if look.dark {
            Self {
                plate: Color { A: plate_alpha, R: 30, G: 30, B: 34 },
                ink: rgba(255, 255, 255, 1.0),
                sub: rgba(255, 255, 255, 0.7),
                chip: rgba(255, 255, 255, 0.10),
                chip_edge: rgba(255, 255, 255, 0.12),
                lit: rgba(255, 255, 255, 0.88),
                lit_ink: dark_ink,
                track: rgba(0, 0, 0, 0.22),
            }
        } else {
            Self {
                plate: Color { A: plate_alpha, R: 246, G: 246, B: 248 },
                ink: dark_ink,
                sub: rgba(74, 70, 87, 1.0),
                chip: rgba(0, 0, 0, 0.045),
                chip_edge: rgba(0, 0, 0, 0.05),
                lit: rgba(255, 255, 255, 1.0),
                lit_ink: dark_ink,
                track: rgba(0, 0, 0, 0.07),
            }
        };
        if look.contrast {
            p.chip_edge = if look.dark { rgba(255, 255, 255, 0.5) } else { rgba(0, 0, 0, 0.45) };
            p.sub = p.ink;
            p.track = if look.dark { rgba(0, 0, 0, 0.45) } else { rgba(0, 0, 0, 0.16) };
        }
        p
    }
}

/// An app's icon: `side` by `side` pixels, BGRA, premultiplied.
struct Icon {
    side: i32,
    pixels: Vec<u8>,
}

/// What is known about a process: its program's path and its name.
struct AppInfo {
    path: Option<String>,
    name: Option<String>,
    icon: Option<Icon>,
}

/// The program's description from its version resource ("Google Chrome"
/// for `chrome.exe`): the name people know the app by.
fn description(path: &str) -> Option<String> {
    let wide = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(&wide, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(&wide, None, size, data.as_mut_ptr().cast()) }.ok()?;
    // The words at `ptr`, copied out: the block is not aligned for u16.
    let words = |ptr: *mut core::ffi::c_void, count: usize| -> Vec<u16> {
        (0..count).map(|i| unsafe { (ptr as *const u16).add(i).read_unaligned() }).collect()
    };
    let mut ptr = std::ptr::null_mut();
    let mut len = 0u32;
    let found = unsafe { VerQueryValueW(data.as_ptr().cast(), w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len) };
    if !found.as_bool() || ptr.is_null() || len < 4 {
        return None;
    }
    // Language and code page pairs: the first with a description wins.
    for pair in words(ptr, len as usize / 2).as_chunks::<2>().0 {
        let key = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", pair[0], pair[1]));
        let mut text = std::ptr::null_mut();
        let mut chars = 0u32;
        let found = unsafe { VerQueryValueW(data.as_ptr().cast(), &key, &mut text, &mut chars) };
        if found.as_bool() && !text.is_null() && chars > 0 {
            let name = String::from_utf16_lossy(&words(text, chars as usize));
            let name = name.trim_matches('\0').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// The window's title, for apps that share a host process (Store apps in
/// `ApplicationFrameHost.exe`): there the title is the app's name.
fn title(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 128];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    let text = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The program's icon, drawn `side` pixels square.
fn icon(path: &str, side: i32) -> Option<Icon> {
    let mut info = SHFILEINFOW::default();
    let got = unsafe {
        SHGetFileInfoW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON)
    };
    if got == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            // Top-down rows.
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = None;
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        // The section starts cleared, so the icon's own alpha is what ends
        // up in it.
        if let Ok(bitmap) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let before = SelectObject(dc, HGDIOBJ(bitmap.0));
            if DrawIconEx(dc, 0, 0, info.hIcon, side, side, 0, None, DI_NORMAL).is_ok() && !bits.is_null() {
                let _ = GdiFlush();
                pixels = Some(std::slice::from_raw_parts(bits as *const u8, (side * side * 4) as usize).to_vec());
            }
            SelectObject(dc, before);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        let _ = DeleteDC(dc);
        let _ = DestroyIcon(info.hIcon);
    }
    let mut pixels = pixels?;
    // An old icon without an alpha channel: what was drawn is opaque.
    if pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        for p in pixels.as_chunks_mut::<4>().0 {
            if p[0] != 0 || p[1] != 0 || p[2] != 0 {
                p[3] = 255;
            }
        }
    }
    Some(Icon { side, pixels })
}

/// What a chip shows.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    name: String,
    /// How many of the app's windows are behind the blur.
    windows: usize,
}

/// Draws chips: the shared graphics device and the fonts.
struct Painter {
    device: CompositionGraphicsDevice,
    dwrite: IDWriteFactory,
    name: IDWriteTextFormat,
    count: IDWriteTextFormat,
}

impl Painter {
    fn new(c: &Compositor) -> Result<Self> {
        let device = texture::device(c).ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let format = |weight: DWRITE_FONT_WEIGHT, size: f32| -> Result<IDWriteTextFormat> {
            unsafe {
                let f = dwrite.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                // Centred on the chip's middle line.
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(f)
            }
        };
        let name = format(DWRITE_FONT_WEIGHT_NORMAL, 12.0)?;
        unsafe {
            let dots = dwrite.CreateEllipsisTrimmingSign(&name)?;
            let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            name.SetTrimming(&trimming, &dots)?;
        }
        let count = format(DWRITE_FONT_WEIGHT_SEMI_BOLD, 11.0)?;
        unsafe { count.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)? };
        Ok(Self { device, dwrite, name, count })
    }

    /// `text` laid out in a box, and how wide it came out.
    fn layout(&self, text: &str, format: &IDWriteTextFormat, width: f64, height: f64) -> Result<(IDWriteTextLayout, f64)> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe { self.dwrite.CreateTextLayout(&wide, format, width as f32, height as f32)? };
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { layout.GetMetrics(&mut m)? };
        Ok((layout, f64::from(m.width).ceil().min(width)))
    }

    /// A surface `width` by `CHIP` DIPs at `scale`, drawn by `draw` in DIPs.
    fn surface(&self, width: f64, scale: f64, draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<(CompositionDrawingSurface, Vector2)> {
        let size = Vector2 { X: (width * scale).ceil() as f32, Y: (CHIP * scale).ceil() as f32 };
        let surface =
            self.device.CreateDrawingSurface(Size { Width: size.X, Height: size.Y }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut offset = POINT::default();
        unsafe {
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
            let k = scale as f32;
            dc.SetDpi(96.0 * k, 96.0 * k);
            // The surface may be part of a larger one: draw at its offset.
            dc.SetTransform(&Matrix3x2::translation(offset.x as f32 / k, offset.y as f32 / k));
            dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            // ClearType needs an opaque background; the chip has none.
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let drawn = draw(&dc);
            // The context is shared with the texture tiles: leave it as found.
            dc.SetTransform(&Matrix3x2::identity());
            dc.SetDpi(96.0, 96.0);
            interop.EndDraw()?;
            drawn?;
        }
        Ok((surface, size))
    }

    /// One app's chip, `lit` once clicked: its surface, its size in pixels
    /// and its width in DIPs.
    fn chip(&self, entry: &Entry, icon: Option<&Icon>, lit: bool, p: &Palette, scale: f64) -> Result<(CompositionDrawingSurface, Vector2, f64)> {
        let (name, name_w) = self.layout(&entry.name, &self.name, NAME_MAX, CHIP)?;
        let badge = entry.windows > 1;
        let text_x = 6.0 + ICON + 6.0;
        let width = text_x + name_w + if badge { 5.0 + BADGE + 7.0 } else { 12.0 };
        let count = if badge { Some(self.layout(&entry.windows.to_string(), &self.count, BADGE, BADGE)?.0) } else { None };
        let (surface, size) = self.surface(width, scale, |dc| unsafe {
            let brush = |c: &D2D1_COLOR_F| dc.CreateSolidColorBrush(c, None);
            let pill = |x: f64, y: f64, w: f64, h: f64, inset: f64| D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: (x + inset) as f32, top: (y + inset) as f32, right: (x + w - inset) as f32, bottom: (y + h - inset) as f32 },
                radiusX: (h / 2.0) as f32,
                radiusY: (h / 2.0) as f32,
            };
            let body = pill(0.0, 0.0, width, CHIP, 0.5);
            dc.FillRoundedRectangle(&body, &brush(if lit { &p.lit } else { &p.chip })?);
            dc.DrawRoundedRectangle(&body, &brush(&p.chip_edge)?, 1.0, None);
            if let Some(icon) = icon {
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let side = icon.side as u32;
                let bitmap = dc.CreateBitmap(D2D_SIZE_U { width: side, height: side }, Some(icon.pixels.as_ptr().cast()), side * 4, &props)?;
                let top = (CHIP - ICON) / 2.0;
                let to = D2D_RECT_F { left: 6.0, top: top as f32, right: (6.0 + ICON) as f32, bottom: (top + ICON) as f32 };
                dc.DrawBitmap(&bitmap, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
            let ink = brush(if lit { &p.lit_ink } else { &p.ink })?;
            dc.DrawTextLayout(Vector2 { X: text_x as f32, Y: 0.0 }, &name, &ink, D2D1_DRAW_TEXT_OPTIONS_NONE);
            if let Some(count) = &count {
                let (x, y) = (text_x + name_w + 5.0, (CHIP - BADGE) / 2.0);
                dc.FillRoundedRectangle(&pill(x, y, BADGE, BADGE, 0.0), &brush(&p.track)?);
                let colour = brush(if lit { &p.lit_ink } else { &p.sub })?;
                dc.DrawTextLayout(Vector2 { X: x as f32, Y: y as f32 }, count, &colour, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            Ok(())
        })?;
        Ok((surface, size, width))
    }

    /// The "+3" for the apps past `MAX_APPS`.
    fn more(&self, count: usize, p: &Palette, scale: f64) -> Result<(CompositionDrawingSurface, Vector2, f64)> {
        let (text, text_w) = self.layout(&format!("+{count}"), &self.name, NAME_MAX, CHIP)?;
        let width = text_w + 12.0;
        let (surface, size) = self.surface(width, scale, |dc| unsafe {
            let sub = dc.CreateSolidColorBrush(&p.sub, None)?;
            dc.DrawTextLayout(Vector2 { X: 6.0, Y: 0.0 }, &text, &sub, D2D1_DRAW_TEXT_OPTIONS_NONE);
            Ok(())
        })?;
        Ok((surface, size, width))
    }
}

/// A chip (or the "+3") on the strip.
#[derive(Clone)]
struct Chip {
    /// Its ID in the motion.
    id: u64,
    /// The app's process, or `MORE`.
    key: i32,
    entry: Entry,
    lit: bool,
    /// In DIPs.
    width: f64,
    /// The window a click brings forward.
    window: u64,
    visual: SpriteVisual,
}

pub struct Strip {
    /// The window that draws, and the one that takes clicks.
    visual: HWND,
    input: HWND,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    glass: ContainerVisual,
    plate: CompositionColorBrush,
    /// Holds the chips, inside the glass.
    layer: ContainerVisual,
    /// Made when the strip is first wanted, so Focal starts no graphics
    /// device for a strip that is off. `Some(None)`: it could not be made,
    /// so no chips can be drawn and there is no strip.
    painter: Option<Option<Painter>>,
    apps: HashMap<i32, AppInfo>,
    /// What the strip shows, or is on its way to showing, in order.
    items: Vec<Chip>,
    /// The next layout, from `prepare`: `show` puts it on screen.
    next: Option<Vec<Chip>>,
    /// Every chip on the glass, leaving ones included.
    visuals: Vec<(u64, SpriteVisual)>,
    next_id: u64,
    /// The frame last drawn (`None`: hidden).
    frame: Option<Frame>,
    /// The motion running, and when it began (`None`: it is to be drawn
    /// at its end, without moving).
    motion: Option<(Timeline, Option<Instant>)>,
    /// Where the drawing window is, and where the strip is going (`None`:
    /// it is hidden or on its way out).
    at: Option<Row>,
    goal: Option<Row>,
    /// What the chips were drawn for.
    look: Option<Look>,
    scale: f64,
    /// The app last clicked, and when.
    chosen: Option<(i32, Instant)>,
    /// The chip the mouse button went down on.
    pressed: Option<i32>,
}

impl Strip {
    pub fn new(c: &Compositor, instance: HINSTANCE) -> Result<Self> {
        let window = |ex: WINDOW_EX_STYLE, name: PCWSTR| unsafe {
            CreateWindowExW(ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, CLASS, name, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)
        };
        // The overlay's styles (spike S6): layered so clicks pass through.
        let visual = window(WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("Focal app strip"))?;
        unsafe {
            SetLayeredWindowAttributes(visual, COLORREF(0), 255, LWA_ALPHA)?;
            let on: i32 = 1;
            DwmSetWindowAttribute(visual, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const i32 as *const _, size_of::<i32>() as u32)?;
        }
        // Nothing is ever drawn in this one: it is only somewhere to click.
        let input = window(WINDOW_EX_STYLE(0), w!("Apps behind the blur"))?;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(visual, false)? };
        let full = Vector2 { X: 1.0, Y: 1.0 };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(full)?;
        let glass = c.CreateContainerVisual()?;
        // The blurred screen behind the window, then a tint: frosted glass.
        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetRelativeSizeAdjustment(full)?;
        backdrop.SetBrush(&c.CreateHostBackdropBrush()?)?;
        let plate = c.CreateColorBrushWithColor(Color { A: 0, R: 0, G: 0, B: 0 })?;
        let tint = c.CreateSpriteVisual()?;
        tint.SetRelativeSizeAdjustment(full)?;
        tint.SetBrush(&plate)?;
        let layer = c.CreateContainerVisual()?;
        layer.SetRelativeSizeAdjustment(full)?;
        glass.Children()?.InsertAtTop(&backdrop)?;
        glass.Children()?.InsertAtTop(&tint)?;
        glass.Children()?.InsertAtTop(&layer)?;
        root.Children()?.InsertAtTop(&glass)?;
        target.SetRoot(&root)?;
        Ok(Self {
            visual,
            input,
            compositor: c.clone(),
            _target: target,
            glass,
            plate,
            layer,
            painter: None,
            apps: HashMap::new(),
            items: Vec::new(),
            next: None,
            visuals: Vec::new(),
            next_id: 1,
            frame: None,
            motion: None,
            at: None,
            goal: None,
            look: None,
            scale: 1.0,
            chosen: None,
            pressed: None,
        })
    }

    /// The strip's windows, top one first.
    pub fn hwnds(&self) -> [HWND; 2] {
        [self.input, self.visual]
    }

    /// Whether the colours the chips were drawn in are out of date.
    pub fn look_changed(&self, look: Look) -> bool {
        self.look.is_some_and(|l| l != look)
    }

    /// Whether a clicked chip is still lit after its time: the strip should
    /// be laid out again to dim it.
    pub fn stale(&self) -> bool {
        self.chosen.is_some_and(|(pid, at)| at.elapsed().as_secs_f64() >= CHOSEN_TIME && self.items.iter().any(|c| c.key == pid && c.lit))
    }

    /// The name and icon of process `pid`, whose front window is `window`.
    fn describe(&mut self, pid: i32, window: u64, icon_side: i32) -> String {
        // Processes come and go: don't keep every one ever seen.
        if self.apps.len() > 64 && !self.apps.contains_key(&pid) {
            self.apps.clear();
        }
        let info = self.apps.entry(pid).or_insert_with(|| {
            let path = windowlist::exe_path(pid);
            let name = path.as_deref().and_then(description);
            AppInfo { path, name, icon: None }
        });
        if info.icon.as_ref().is_none_or(|i| i.side != icon_side) {
            info.icon = info.path.as_deref().and_then(|p| icon(p, icon_side));
        }
        let file = info.path.as_deref().and_then(|p| p.rsplit('\\').next()).unwrap_or_default();
        // Store apps all run in one host: the window's title names the app.
        let hosted = file.eq_ignore_ascii_case("ApplicationFrameHost.exe").then(|| title(HWND(window as *mut _))).flatten();
        let stem = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file);
        hosted.or_else(|| info.name.clone()).unwrap_or_else(|| if stem.is_empty() { "App".into() } else { stem.to_string() })
    }

    /// A visual showing `surface`, `size` pixels.
    fn sprite(&self, surface: &CompositionDrawingSurface, size: Vector2) -> Result<SpriteVisual> {
        let v = self.compositor.CreateSpriteVisual()?;
        v.SetSize(size)?;
        v.SetBrush(&self.compositor.CreateSurfaceBrushWithSurface(surface)?)?;
        Ok(v)
    }

    /// Lay out `apps` for the next `show`, drawn for `look` on a display
    /// at `scale`. Returns the glass's size in DIPs, or `None` if nothing
    /// could be drawn. Chips that show the same as before are kept, so
    /// they can glide to their new places.
    pub fn prepare(&mut self, apps: &[StripApp], look: Look, scale: f64) -> Option<(f64, f64)> {
        if self.painter.is_none() {
            let made = Painter::new(&self.compositor).inspect_err(|e| log::warn!("the app strip is unavailable: {e}")).ok();
            self.painter = Some(made);
        }
        self.painter.as_ref()?.as_ref()?;
        let redraw = self.look != Some(look) || self.scale != scale;
        self.look = Some(look);
        self.scale = scale;
        let p = Palette::new(look);
        if self.chosen.is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= CHOSEN_TIME) {
            self.chosen = None;
        }
        let lit = self.chosen.map(|(pid, _)| pid);
        let icon_side = (ICON * scale).round() as i32;
        let mut next: Vec<Chip> = Vec::new();
        for app in apps.iter().take(MAX_APPS) {
            let entry = Entry { name: self.describe(app.pid, app.front, icon_side), windows: app.windows };
            let want_lit = lit == Some(app.pid);
            let kept = (!redraw).then(|| self.items.iter().find(|c| c.key == app.pid && c.entry == entry).cloned()).flatten();
            let painter = self.painter.as_ref()?.as_ref()?;
            let icon = self.apps.get(&app.pid).and_then(|i| i.icon.as_ref());
            let chip = match kept {
                Some(mut chip) => {
                    chip.window = app.front;
                    // Lit or dimmed in place: the same chip, drawn again.
                    if chip.lit != want_lit
                        && let Ok((surface, _, _)) = painter.chip(&entry, icon, want_lit, &p, scale)
                        && let Ok(brush) = self.compositor.CreateSurfaceBrushWithSurface(&surface)
                        && chip.visual.SetBrush(&brush).is_ok()
                    {
                        chip.lit = want_lit;
                    }
                    Some(chip)
                }
                None => painter
                    .chip(&entry, icon, want_lit, &p, scale)
                    .and_then(|(surface, size, width)| Ok((self.sprite(&surface, size)?, width)))
                    .inspect_err(|e| log::warn!("app strip: {} not drawn: {e}", entry.name))
                    .ok()
                    .map(|(visual, width)| {
                        let id = self.next_id;
                        self.next_id += 1;
                        Chip { id, key: app.pid, entry, lit: want_lit, width, window: app.front, visual }
                    }),
            };
            next.extend(chip);
        }
        if apps.len() > MAX_APPS && !next.is_empty() {
            let entry = Entry { name: String::new(), windows: apps.len() - MAX_APPS };
            let kept = (!redraw).then(|| self.items.iter().find(|c| c.key == MORE && c.entry == entry).cloned()).flatten();
            let chip = kept.or_else(|| {
                let (surface, size, width) = self.painter.as_ref()?.as_ref()?.more(entry.windows, &p, scale).ok()?;
                let visual = self.sprite(&surface, size).ok()?;
                let id = self.next_id;
                self.next_id += 1;
                Some(Chip { id, key: MORE, entry, lit: false, width, window: 0, visual })
            });
            next.extend(chip);
        }
        if next.is_empty() {
            return None;
        }
        let _ = self.plate.SetColor(p.plate);
        let width = glass_width(next.iter().map(|c| c.width));
        self.next = Some(next);
        Some((width, HEIGHT))
    }

    /// Show the layout from `prepare` in `row`, moving from whatever shows
    /// now.
    pub fn show(&mut self, row: Row) {
        let Some(next) = self.next.take() else { return };
        // Up to date first, so the new motion starts from what is drawn.
        self.step();
        let goal = Goal { place: row.place(), chips: next.iter().map(|c| (c.id, c.width)).collect() };
        let settled = self.motion.is_none() && self.goal == Some(row) && self.frame.as_ref() == Some(&goal.frame());
        if !settled {
            if self.frame.is_none() {
                // Hidden: the window goes to its row before it shows.
                self.move_to(row);
            }
            for chip in &next {
                if !self.visuals.iter().any(|(id, _)| *id == chip.id) {
                    let added = chip.visual.SetOpacity(0.0).and_then(|()| self.layer.Children()?.InsertAtTop(&chip.visual));
                    if let Err(e) = added {
                        log::warn!("app strip: chip not shown: {e}");
                    }
                    self.visuals.push((chip.id, chip.visual.clone()));
                }
            }
        }
        self.items = next;
        self.goal = Some(row);
        self.cover(&goal, row);
        if !settled {
            self.start(Timeline::show(self.frame.as_ref(), &goal));
        }
    }

    /// Shrink away and hide (at once if Windows' animations are off).
    pub fn hide(&mut self) {
        self.next = None;
        self.step();
        if self.goal.take().is_none() {
            return;
        }
        self.items.clear();
        self.pressed = None;
        unsafe {
            let _ = ShowWindow(self.input, SW_HIDE);
        }
        match self.frame.clone() {
            Some(now) => self.start(Timeline::hide(&now)),
            None => self.hide_now(),
        }
    }

    /// Hide now, without a motion: the displays are being rebuilt.
    pub fn hide_now(&mut self) {
        self.motion = None;
        self.next = None;
        self.goal = None;
        self.frame = None;
        self.items.clear();
        self.pressed = None;
        for (_, v) in self.visuals.drain(..) {
            if let Ok(children) = self.layer.Children() {
                let _ = children.Remove(&v);
            }
        }
        unsafe {
            let _ = ShowWindow(self.input, SW_HIDE);
            let _ = ShowWindow(self.visual, SW_HIDE);
        }
    }

    /// Whether the strip is showing, or on its way in.
    pub fn is_showing(&self) -> bool {
        self.goal.is_some()
    }

    /// Whether a motion is running: `step` should be called at frame rate.
    pub fn animating(&self) -> bool {
        self.motion.is_some()
    }

    fn start(&mut self, timeline: Timeline) {
        // Animations off (Windows' Reduce Motion): straight to the end.
        let began = env::animations_enabled().then(Instant::now);
        self.motion = Some((timeline, began));
        self.step();
    }

    /// Draw the motion as it is now. Returns whether it is still running.
    pub fn step(&mut self) -> bool {
        let Some((timeline, began)) = &self.motion else { return false };
        let s = began.map_or(f64::INFINITY, |b| b.elapsed().as_secs_f64());
        let frame = timeline.at(s);
        let over = s >= timeline.duration();
        let hides = timeline.hides();
        if let Err(e) = self.draw(&frame) {
            log::warn!("app strip not drawn: {e}");
        }
        self.frame = Some(frame);
        if over {
            self.motion = None;
            if hides {
                self.hide_now();
            } else if let Some(frame) = &self.frame {
                // The chips that left are gone.
                let layer = self.layer.clone();
                self.visuals.retain(|(id, v)| {
                    let stays = frame.chips.iter().any(|(c, _)| c == id);
                    if !stays && let Ok(children) = layer.Children() {
                        let _ = children.Remove(v);
                    }
                    stays
                });
            }
        }
        !over
    }

    /// Put the drawing window in `row`.
    fn move_to(&mut self, row: Row) {
        if self.at != Some(row) {
            self.at = Some(row);
            unsafe {
                let _ = SetWindowPos(self.visual, None, row.left, row.top, row.width, row.height(), SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    /// Put the click window over where the glass will rest.
    fn cover(&self, goal: &Goal, row: Row) {
        let width = (goal.width() * row.scale).ceil() as i32;
        let left = row.left + ((f64::from(row.width) - goal.width() * row.scale) / 2.0).round() as i32;
        unsafe {
            let _ = SetWindowPos(self.input, None, left, row.top, width, row.height(), SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    fn draw(&mut self, frame: &Frame) -> Result<()> {
        // The row the frame is in: where the strip is going, or still
        // where it was (it moves by shrinking away there first).
        let row = match (self.goal, self.at) {
            (Some(goal), _) if goal.place() == frame.place => goal,
            (_, Some(at)) => at,
            (Some(goal), None) => goal,
            (None, None) => return Ok(()),
        };
        self.move_to(row);
        let k = row.scale;
        let (w, h) = (frame.width * k, frame.height * k);
        // On whole pixels, so the names stay crisp.
        let left = ((f64::from(row.width) - w) / 2.0).round();
        let top = ((f64::from(row.height()) - h) / 2.0).round();
        self.glass.SetOffset(Vector3 { X: left as f32, Y: top as f32, Z: 0.0 })?;
        self.glass.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
        let r = (w.min(h) / 2.0) as f32;
        let round = Vector2 { X: r, Y: r };
        self.glass.SetClip(&self.compositor.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w as f32, h as f32, round, round, round, round)?)?;
        for (id, pose) in &frame.chips {
            let Some((_, v)) = self.visuals.iter().find(|(v, _)| v == id) else { continue };
            let x = ((frame.width / 2.0 + pose.x) * k).round();
            let y = (((frame.height - CHIP) / 2.0 + pose.y) * k).round();
            v.SetOffset(Vector3 { X: x as f32, Y: y as f32, Z: 0.0 })?;
            v.SetOpacity(pose.alpha as f32)?;
        }
        Ok(())
    }

    /// Order directly below `below` (the window in use): the click window,
    /// then the drawing one, both above the overlays there. A hidden
    /// window is shown first: showing raises it (spike S5).
    pub fn place(&mut self, below: HWND) {
        if self.frame.is_none() && self.motion.is_none() {
            return;
        }
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let mut after = below;
        // On its way out, only the drawing window is left.
        let both = [self.input, self.visual];
        let windows = if self.goal.is_some() { &both[..] } else { &both[1..] };
        for &hwnd in windows {
            unsafe {
                let shown = IsWindowVisible(hwnd).as_bool();
                if !shown {
                    let _ = ShowWindow(hwnd, SW_SHOWNA);
                }
                if (!shown || GetWindow(hwnd, GW_HWNDPREV).ok() != Some(after))
                    && let Err(e) = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, flags)
                {
                    // An elevated window (UIPI), or one that just closed:
                    // without its place the strip would sit on top.
                    if e.code() == E_ACCESSDENIED {
                        log::info!("app strip hidden: Focal can't place it behind a window that runs as administrator");
                    }
                    self.hide_now();
                    return;
                }
            }
            after = hwnd;
        }
    }

    /// The chip at a point of the click window (its own pixels).
    fn hit(&self, x: i32) -> Option<&Chip> {
        let x = f64::from(x) / self.goal?.scale;
        let mut left = PAD;
        for chip in &self.items {
            if x >= left && x < left + chip.width {
                return (chip.key != MORE).then_some(chip);
            }
            left += chip.width + GAP;
        }
        None
    }

    /// The mouse button went down at `x` in the click window.
    pub fn press(&mut self, x: i32) {
        self.pressed = self.hit(x).map(|c| c.key);
    }

    /// The button came up at `x`. On the chip it went down on, that chip
    /// lights up at once (the click registered, and its app is on its
    /// way), and the window to bring forward is returned.
    pub fn release(&mut self, x: i32) -> Option<HWND> {
        let pressed = self.pressed.take()?;
        let chip = self.hit(x).filter(|c| c.key == pressed)?;
        let (pid, window) = (chip.key, HWND(chip.window as *mut _));
        self.chosen = Some((pid, Instant::now()));
        let (look, scale) = (self.look?, self.scale);
        let p = Palette::new(look);
        if let Some(chip) = self.items.iter_mut().find(|c| c.key == pid && !c.lit)
            && let Some(Some(painter)) = &self.painter
            && let Ok((surface, _, _)) = painter.chip(&chip.entry, self.apps.get(&pid).and_then(|i| i.icon.as_ref()), true, &p, scale)
            && let Ok(brush) = self.compositor.CreateSurfaceBrushWithSurface(&surface)
            && chip.visual.SetBrush(&brush).is_ok()
        {
            chip.lit = true;
        }
        Some(window)
    }

    pub fn close(&mut self) {
        self.hide_now();
        unsafe {
            let _ = DestroyWindow(self.input);
            let _ = DestroyWindow(self.visual);
        }
    }
}

/// Bring `window` forward, as a click on its taskbar button does. Windows
/// lets the process that got the last click do this.
pub fn bring_forward(window: HWND) {
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        if !SetForegroundWindow(window).as_bool() {
            log::info!("app strip: Windows turned the switch down; trying the task switcher's way");
            SwitchToThisWindow(window, true);
        }
    }
}
