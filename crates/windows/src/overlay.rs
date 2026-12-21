//! The overlay windows (spike S6): click-through, never activated, drawn
//! only by the compositor. Each shows the host backdrop (the desktop behind
//! it, blurred by the system) through our own effects: extra Gaussian blur
//! and saturation. A tint layer goes on top, and the texture (grain, frost,
//! mist) on top of that. All go through two masks: a linear gradient that
//! limits them to a band along one edge when the gradient is on, and the
//! holes for windows under the overlay that stay sharp (app-wide focus,
//! app groups, pinned windows). Each display has two, which crossfade when the window to
//! keep sharp changes (`focal_core::fade`).

use std::cell::Cell;

use focal_core::color::{Rgb, TintColor};
use focal_core::plan::{GradientParams, MAX_RADIUS, MIN_RADIUS};
use focal_core::settings::{Edge, Texture};
use focal_core::plan::MaskStep;
use focal_core::{EffectParams, Fader};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionColorBrush, CompositionColorGradientStop, CompositionEffectBrush, CompositionEffectSourceParameter,
    CompositionLinearGradientBrush, CompositionMappingMode, CompositionMaskBrush, CompositionRadialGradientBrush, CompositionStretch, Compositor,
    ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{COLORREF, E_ACCESSDENIED, ERROR_INVALID_WINDOW_HANDLE, HINSTANCE, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

use crate::displays::Screen;
use crate::effect::{ALPHA_MASK, COLOR_MATRIX, Effect, GAUSSIAN_BLUR, Prop, SATURATION, Value};
use crate::{texture, windowlist};

/// The host backdrop comes already blurred by the system (spike S6), so
/// our own blur can only add to it. To get near the Mac's "0 is sharp",
/// the blur slider is split at this level (0–100):
/// - below it, the blurred backdrop fades in over the sharp screen, from
///   none at 0 to all of it here (a blend, not a lighter blur);
/// - above it, our Gaussian blur adds up to `MAX_EXTRA_STDDEV` on top.
///
/// 35 was picked by eye against 60 (about where the system blur matches
/// the Mac's radius): it keeps the blended range short (2026-12-07).
const BLUR_FLOOR: f64 = 35.0;
/// Direct2D standard deviation of our own blur at blur 100.
const MAX_EXTRA_STDDEV: f64 = 40.0;

thread_local! {
    /// A guest lock is on (ADR-038): the overlays take clicks.
    static LOCKED: Cell<bool> = const { Cell::new(false) };
}

/// Whether a guest lock is on, for the overlays' window procedure.
pub fn locked() -> bool {
    LOCKED.get()
}

thread_local! {
    /// The blur goes in front of every ordinary window when its plan says
    /// `below: None`: during a guest lock, and under the privacy curtain
    /// (`Plan::curtain`). Apart from `LOCKED`: the curtain lets clicks
    /// through, as the blur normally does.
    static ON_TOP: Cell<bool> = const { Cell::new(false) };
}

/// Put overlays with no window to go below in front of every ordinary
/// window (`true`), or just above the desktop.
pub fn set_on_top(on: bool) {
    ON_TOP.set(on);
}

thread_local! {
    /// Under the privacy curtain the blur goes higher still: in front of
    /// topmost windows too, the taskbar and full-screen ones included
    /// (`place_topmost`). Only while it's up: the curtain is not a lock,
    /// and nothing else covers the taskbar.
    static CURTAIN: Cell<bool> = const { Cell::new(false) };
}

/// Put overlays with no window to go below in front of topmost windows
/// too (`true`), for the privacy curtain.
pub fn set_curtain(on: bool) {
    CURTAIN.set(on);
}

thread_local! {
    /// Windows of Focal's that stay in front of the curtain: the onlooker
    /// guard's note (`curtain_note`). The curtain goes directly below the
    /// lowest of them instead of to the very top, so placing it again
    /// (another app's topmost window came forward, which happens every
    /// look while one is shown) never covers the note, not even for a
    /// frame: a note raised after the curtain each time blinks.
    static ABOVE_CURTAIN: Cell<Option<HWND>> = const { Cell::new(None) };
}

/// The window the curtain goes directly below while it is up (`None`: to
/// the top of the topmost windows).
pub fn set_above_curtain(hwnd: Option<HWND>) {
    ABOVE_CURTAIN.set(hwnd);
}

/// Guest Lock (ADR-038): during a lock the overlays take every click (and
/// each asks for the owner) instead of letting it through. A layered
/// window with `WS_EX_TRANSPARENT` passes clicks on whatever its hit test
/// says, so the style goes for the lock and comes back after it. Called
/// again after the overlays are rebuilt.
pub fn set_locked(overlays: &[DisplayOverlays], on: bool) {
    LOCKED.set(on);
    for hwnd in overlays.iter().flat_map(DisplayOverlays::hwnds) {
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let ex = if on { ex & !WS_EX_TRANSPARENT.0 } else { ex | WS_EX_TRANSPARENT.0 };
            SetWindowLongW(hwnd, GWL_EXSTYLE, ex as i32);
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
}

/// The core's blur radius as the slider level, 0–100.
fn slider_level(radius: f64) -> f64 {
    let t = ((radius - MIN_RADIUS) / (MAX_RADIUS - MIN_RADIUS)).clamp(0.0, 1.0);
    t.sqrt() * 100.0
}

/// For a blur radius: how much of the blurred backdrop shows (0–1), and
/// our extra blur on top of it.
fn backdrop_and_blur(radius: f64) -> (f64, f64) {
    let level = slider_level(radius);
    if level <= BLUR_FLOOR {
        (level / BLUR_FLOOR, 0.0)
    } else {
        (1.0, (level - BLUR_FLOOR) / (100.0 - BLUR_FLOOR) * MAX_EXTRA_STDDEV)
    }
}

pub const CLASS: PCWSTR = w!("FocalOverlay");

/// `image` with the holes cut out (`holed`), or as it is. The holes come
/// in as the source "holes": the hole picture, alpha from its red.
///
/// Holes are cut inside each layer's effect graph: a mask brush inside
/// another, or an effect brush as a mask, draws nothing.
fn cut(image: IGraphicsEffectSource, holed: bool) -> Result<IGraphicsEffect> {
    if !holed {
        return image.cast();
    }
    let picture: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("holes"))?.cast()?;
    // White shows the layer, black clears it.
    #[rustfmt::skip]
    let matrix = [
        1.0, 0.0, 0.0, 1.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 0.0,
        0.0, 0.0, 0.0, 0.0,
    ];
    let alpha = Effect::create(
        "HoleAlpha",
        COLOR_MATRIX,
        vec![
            Prop { name: "ColorMatrix", value: Value::Matrix(matrix) },
            // D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.
            Prop { name: "AlphaMode", value: Value::U32(1) },
            Prop { name: "ClampOutput", value: Value::Bool(true) },
        ],
        vec![picture],
    );
    Ok(Effect::create("Cut", ALPHA_MASK, vec![], vec![image, alpha.cast()?]))
}

/// The backdrop's effect graph: host backdrop → extra blur → saturation,
/// both animatable so changes need no rebuild.
fn effect_brush(c: &Compositor, holed: bool) -> Result<CompositionEffectBrush> {
    let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("backdrop"))?.cast()?;
    let blur = Effect::create(
        "Blur",
        GAUSSIAN_BLUR,
        vec![
            Prop { name: "BlurAmount", value: Value::F32(0.0) },
            // Speed over quality, and a hard border: no dark rim at the edges.
            Prop { name: "Optimization", value: Value::U32(1) },
            Prop { name: "BorderMode", value: Value::U32(1) },
        ],
        vec![source],
    );
    let saturation = Effect::create("Saturation", SATURATION, vec![Prop { name: "Saturation", value: Value::F32(1.0) }], vec![blur.cast()?]);
    let animatable: windows_collections::IIterable<HSTRING> =
        vec![HSTRING::from("Blur.BlurAmount"), HSTRING::from("Saturation.Saturation")].into();
    c.CreateEffectFactoryWithProperties(&cut(saturation.cast()?, holed)?, &animatable)?.CreateBrush()
}

/// The tint (source "tint", a colour brush), for the holed layer.
fn tint_brush(c: &Compositor, holed: bool) -> Result<CompositionEffectBrush> {
    let tint: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("tint"))?.cast()?;
    c.CreateEffectFactory(&cut(tint, holed)?)?.CreateBrush()
}

/// The texture layer's brush: the tile (source "tile") repeated across the
/// whole visual.
fn tiled_brush(c: &Compositor, holed: bool) -> Result<CompositionEffectBrush> {
    let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("tile"))?.cast()?;
    let wrap = Effect::create(
        "Tile",
        texture::BORDER,
        vec![Prop { name: "EdgeModeX", value: Value::U32(texture::WRAP) }, Prop { name: "EdgeModeY", value: Value::U32(texture::WRAP) }],
        vec![source],
    );
    c.CreateEffectFactory(&cut(wrap.cast()?, holed)?)?.CreateBrush()
}

/// Corner radius of the holes, in DIPs: a Windows 11 window's.
const WINDOW_RADIUS: f32 = 8.0;

/// How long a hole over the window just left is drawn before the overlay
/// moves below the new window (`Overlay::set_leaving`): two frames at 60 Hz.
const HOLE_FIRST: f64 = 0.034;

/// `source` shown only where `mask` is opaque.
fn masked(c: &Compositor, source: &CompositionBrush, mask: &CompositionBrush) -> Result<CompositionMaskBrush> {
    let brush = c.CreateMaskBrush()?;
    brush.SetSource(source)?;
    brush.SetMask(mask)?;
    Ok(brush)
}

/// How soft the reveal's edge is, in DIPs (as on macOS, in points).
pub const REVEAL_FEATHER: f64 = 160.0;

/// Where a show or hide that grows from the pointer has got to, for one
/// overlay: a circle about the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RevealCircle {
    /// The pointer, in screen pixels.
    pub origin: (f64, f64),
    /// Where the edge is; it softens over `feather` inside this.
    pub radius: f64,
    /// Every point of every display is within this of `origin`.
    pub reach: f64,
    pub feather: f64,
    /// The overlay shows inside the circle (it is turning on), or outside
    /// it (turning off, the clear circle growing).
    pub inside: bool,
}

/// The hole picture: a small visual tree, white where the overlay shows
/// and black in the holes, drawn into a surface (see `cut`). Steps
/// are painted in order with opaque colours, so a window above a hole
/// fills it back in (as the core's mask steps ask). The reveal from the
/// pointer goes on top: a radial gradient, clear where the overlay shows.
struct Holes {
    /// The tree drawn into the surface: a white background first.
    tree: ContainerVisual,
    background: SpriteVisual,
    /// The reveal: hidden unless one is running.
    circle: SpriteVisual,
    /// Over the window just left, its hole closing as it blurs
    /// (`Fader::moving`): hidden unless one is.
    leaving: SpriteVisual,
    ring: CompositionRadialGradientBrush,
    stops: Vec<CompositionColorGradientStop>,
    surface: windows::UI::Composition::CompositionVisualSurface,
    /// The display's top-left, in screen pixels.
    origin: (f64, f64),
    shown: std::cell::RefCell<Vec<MaskStep>>,
}

impl Holes {
    fn new(c: &Compositor, screen: &Screen) -> Result<Self> {
        let r = screen.rect;
        let size = Vector2 { X: (r.right - r.left) as f32, Y: (r.bottom - r.top) as f32 };
        let tree = c.CreateContainerVisual()?;
        tree.SetSize(size)?;
        let background = c.CreateSpriteVisual()?;
        background.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        background.SetBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 255, G: 255, B: 255 })?)?;
        tree.Children()?.InsertAtBottom(&background)?;
        let ring = c.CreateRadialGradientBrush()?;
        ring.SetMappingMode(CompositionMappingMode::Absolute)?;
        let mut stops = Vec::new();
        for _ in 0..4 {
            let stop = c.CreateColorGradientStop()?;
            ring.ColorStops()?.Append(&stop)?;
            stops.push(stop);
        }
        let circle = c.CreateSpriteVisual()?;
        circle.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        circle.SetBrush(&ring)?;
        circle.SetIsVisible(false)?;
        let leaving = c.CreateSpriteVisual()?;
        leaving.SetBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?)?;
        leaving.SetIsVisible(false)?;
        tree.Children()?.InsertAtTop(&leaving)?;
        tree.Children()?.InsertAtTop(&circle)?;
        let surface = c.CreateVisualSurface()?;
        surface.SetSourceVisual(&tree)?;
        surface.SetSourceSize(size)?;
        Ok(Self { tree, background, circle, leaving, ring, stops, surface, origin: (f64::from(r.left), f64::from(r.top)), shown: Default::default() })
    }

    /// Open a hole over `frame` (screen pixels), `open` of the way (1:
    /// the window shows sharp, 0: closed), or (`None`) none.
    fn set_leaving(&self, hole: Option<(RECT, f32)>, scale: f32) -> Result<()> {
        let Some((f, open)) = hole else { return self.leaving.SetIsVisible(false) };
        let (w, h) = ((f.right - f.left) as f32, (f.bottom - f.top) as f32);
        self.leaving.SetOffset(windows_numerics::Vector3 { X: (f64::from(f.left) - self.origin.0) as f32, Y: (f64::from(f.top) - self.origin.1) as f32, Z: 0.0 })?;
        self.leaving.SetSize(Vector2 { X: w, Y: h })?;
        let r = (WINDOW_RADIUS * scale).min(w / 2.0).min(h / 2.0);
        let round = Vector2 { X: r, Y: r };
        self.leaving.SetClip(&self.leaving.Compositor()?.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, round, round, round, round)?)?;
        self.leaving.SetOpacity(open.clamp(0.0, 1.0))?;
        self.leaving.SetIsVisible(true)
    }

    /// Show the reveal's circle, or (`None`) hide it.
    fn set_circle(&self, circle: Option<RevealCircle>) -> Result<()> {
        let Some(c) = circle else { return self.circle.SetIsVisible(false) };
        // A circle big enough that the whole display is inside it.
        let big = c.reach + c.feather;
        self.ring.SetEllipseCenter(Vector2 { X: (c.origin.0 - self.origin.0) as f32, Y: (c.origin.1 - self.origin.1) as f32 })?;
        self.ring.SetEllipseRadius(Vector2 { X: big as f32, Y: big as f32 })?;
        let inner = ((c.radius - c.feather).max(0.0) / big).min(1.0);
        let outer = (c.radius.max(0.0) / big).clamp(inner, 1.0);
        // Black clears the overlay: outside the circle while it turns on,
        // inside while it turns off.
        let (a, b) = if c.inside { (0, 255) } else { (255, 0) };
        for (stop, (offset, alpha)) in self.stops.iter().zip([(0.0, a), (inner, a), (outer, b), (1.0, b)]) {
            stop.SetOffset(offset as f32)?;
            stop.SetColor(Color { A: alpha, R: 0, G: 0, B: 0 })?;
        }
        self.circle.SetIsVisible(true)
    }

    /// A brush showing the picture, one per effect that uses it. Stretched
    /// over the overlay, so the holes line up whatever units the overlay's
    /// visuals use.
    fn picture(&self, c: &Compositor) -> Result<windows::UI::Composition::CompositionSurfaceBrush> {
        let brush = c.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        Ok(brush)
    }

    /// Paint `steps`, unless they are what is shown already.
    fn set(&self, c: &Compositor, steps: &[MaskStep], scale: f32) -> Result<()> {
        if self.shown.borrow().as_slice() == steps {
            return Ok(());
        }
        *self.shown.borrow_mut() = steps.to_vec();
        let children = self.tree.Children()?;
        children.RemoveAll()?;
        children.InsertAtBottom(&self.background)?;
        let white = c.CreateColorBrushWithColor(Color { A: 255, R: 255, G: 255, B: 255 })?;
        let black = c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?;
        for step in steps {
            let f = step.frame;
            let (w, h) = (f.w as f32, f.h as f32);
            let shape = c.CreateSpriteVisual()?;
            shape.SetOffset(windows_numerics::Vector3 { X: (f.x - self.origin.0) as f32, Y: (f.y - self.origin.1) as f32, Z: 0.0 })?;
            shape.SetSize(Vector2 { X: w, Y: h })?;
            shape.SetBrush(if step.clear { &black } else { &white })?;
            let r = (WINDOW_RADIUS * scale).min(w / 2.0).min(h / 2.0);
            let round = Vector2 { X: r, Y: r };
            shape.SetClip(&c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, round, round, round, round)?)?;
            children.InsertAtTop(&shape)?;
        }
        children.InsertAtTop(&self.leaving)?;
        children.InsertAtTop(&self.circle)?;
        Ok(())
    }
}

/// Shape `mask`: opaque all over, or the gradient's band, deepest at its
/// edge (stops from `GradientParams::stops`, shared with macOS).
fn shape_mask(c: &Compositor, mask: &CompositionLinearGradientBrush, gradient: Option<GradientParams>) -> Result<()> {
    let white = |a: f64| Color { A: (a.clamp(0.0, 1.0) * 255.0).round() as u8, R: 255, G: 255, B: 255 };
    let point = |x: f32, y: f32| Vector2 { X: x, Y: y };
    let stops = mask.ColorStops()?;
    stops.Clear()?;
    let (start, end, list) = match gradient {
        None => (point(0.0, 0.0), point(0.0, 1.0), vec![(0.0, 1.0), (1.0, 1.0)]),
        Some(g) => {
            // From the deepest edge across the screen (relative coordinates).
            let (start, end) = match g.edge {
                Edge::Top | Edge::None => (point(0.0, 0.0), point(0.0, 1.0)),
                Edge::Bottom => (point(0.0, 1.0), point(0.0, 0.0)),
                Edge::Left => (point(0.0, 0.0), point(1.0, 0.0)),
                Edge::Right => (point(1.0, 0.0), point(0.0, 0.0)),
            };
            (start, end, g.stops())
        }
    };
    mask.SetStartPoint(start)?;
    mask.SetEndPoint(end)?;
    for (d, a) in list {
        stops.Append(&c.CreateColorGradientStopWithOffsetAndColor(d as f32, white(a))?)?;
    }
    Ok(())
}

/// What `set_effect` last applied, to skip repeats.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    blur: f32,
    /// How much of the blurred backdrop shows.
    backdrop: f32,
    saturation: f32,
    blur_free: bool,
    tint: (u8, u8, u8, u8),
    gradient: Option<GradientParams>,
    texture: Texture,
    texture_alpha: f32,
}

pub enum Placed {
    Already,
    Moved,
    /// Windows refused: the window is elevated (UIPI).
    Denied,
}

pub struct Overlay {
    pub hwnd: HWND,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    backdrop: SpriteVisual,
    /// The backdrop's effect, without and (if they could be made) with the
    /// holes.
    effect: Vec<CompositionEffectBrush>,
    /// The tint's colour, likewise.
    tint: Vec<CompositionColorBrush>,
    tint_visual: SpriteVisual,
    /// Where the blur and tint show (the gradient).
    mask: CompositionLinearGradientBrush,
    texture: SpriteVisual,
    tiles: Vec<CompositionEffectBrush>,
    holes: Holes,
    /// Each layer's brush, without and with the holes: backdrop, tint,
    /// texture. The holes cost a surface and more effects, so only an
    /// overlay that has holes uses them.
    brushes: [[CompositionMaskBrush; 2]; 3],
    /// Whether the holed brushes could be made: without them, no holes
    /// and no reveal from the pointer.
    cuts: bool,
    /// What the holes picture has: holes, a reveal.
    has_holes: Cell<bool>,
    revealing: Cell<bool>,
    /// Whether the layers use the holed brushes.
    holed: Cell<bool>,
    look: Cell<Option<Look>>,
    level: Cell<f32>,
    denied: Cell<bool>,
    /// A line around the edge (hidden parts' "Show outlines"), once asked for.
    outline: std::cell::RefCell<Option<SpriteVisual>>,
    /// The window a closing hole is over, and when it was first drawn
    /// (`set_leaving`).
    leaving: Cell<Option<(u64, f64)>>,
    /// Where it was last placed: below this window (`None`: behind every
    /// window). `None` while hidden.
    placed: Cell<Option<Option<u64>>>,
    /// The effect last set, kept while it fades out.
    kept: Cell<Option<(EffectParams, Rgb)>>,
}

/// Show and hide window `hwnd` in place, without DWM's transitions: the
/// overlay is shown each time the blur turns on, and the system's open
/// animation would play across the whole screen, a shake before the blur
/// settles (as on the Mac, PR #86). Focal's own fades are its own visuals,
/// so they are unchanged. Every window Focal shows over the screen does
/// this when it is made; if Windows refuses, the window still works.
pub fn no_transitions(hwnd: HWND) {
    let on: i32 = 1;
    if let Err(e) = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, (&raw const on).cast(), size_of::<i32>() as u32) } {
        log::debug!("window transitions could not be turned off ({e})");
    }
}

impl Overlay {
    pub fn new(c: &Compositor, instance: HINSTANCE, screen: &Screen) -> Result<Self> {
        let r = screen.rect;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                w!("Focal overlay"),
                WS_POPUP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        // A layered window shows nothing until it has attributes; clicks
        // pass through only when it is layered (spike S6).
        unsafe {
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let on: i32 = 1;
            DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const i32 as *const _, size_of::<i32>() as u32)?;
        }
        no_transitions(hwnd);
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let full = Vector2 { X: 1.0, Y: 1.0 };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(full)?;
        root.SetOpacity(0.0)?;
        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetRelativeSizeAdjustment(full)?;
        let mask = c.CreateLinearGradientBrush()?;
        shape_mask(c, &mask, None)?;
        let gradient: CompositionBrush = mask.cast()?;
        let clear = Color { A: 0, R: 0, G: 0, B: 0 };
        // Without holes: the effect, the tint and the texture, each through
        // the gradient.
        let effect = effect_brush(c, false)?;
        effect.SetSourceParameter(&HSTRING::from("backdrop"), &c.CreateHostBackdropBrush()?)?;
        let tint = c.CreateColorBrushWithColor(clear)?;
        let tiles = tiled_brush(c, false)?;
        let plain = [masked(c, &effect.cast()?, &gradient)?, masked(c, &tint.cast()?, &gradient)?, masked(c, &tiles.cast()?, &gradient)?];
        // With holes: the same, cut inside each effect graph. Each effect
        // gets its own source brushes. If they can't be made, the overlay
        // still blurs, without holes.
        let holes = Holes::new(c, screen)?;
        let holed = (|| -> Result<_> {
            let effect = effect_brush(c, true)?;
            effect.SetSourceParameter(&HSTRING::from("backdrop"), &c.CreateHostBackdropBrush()?)?;
            let tint = c.CreateColorBrushWithColor(clear)?;
            let tint_cut = tint_brush(c, true)?;
            tint_cut.SetSourceParameter(&HSTRING::from("tint"), &tint)?;
            let tiles = tiled_brush(c, true)?;
            for b in [&effect, &tint_cut, &tiles] {
                b.SetSourceParameter(&HSTRING::from("holes"), &holes.picture(c)?)?;
            }
            let brushes = [masked(c, &effect.cast()?, &gradient)?, masked(c, &tint_cut.cast()?, &gradient)?, masked(c, &tiles.cast()?, &gradient)?];
            Ok((effect, tint, tiles, brushes))
        })()
        .inspect_err(|e| log::warn!("windows kept sharp beside the focused one won't show: {e}"))
        .ok();
        let cuts = holed.is_some();
        let (effect, tint, tiles, brushes) = match holed {
            Some((e, t, x, b)) => (vec![effect, e], vec![tint, t], vec![tiles, x], [[plain[0].clone(), b[0].clone()], [plain[1].clone(), b[1].clone()], [plain[2].clone(), b[2].clone()]]),
            None => (vec![effect], vec![tint], vec![tiles], [[plain[0].clone(), plain[0].clone()], [plain[1].clone(), plain[1].clone()], [plain[2].clone(), plain[2].clone()]]),
        };
        backdrop.SetBrush(&brushes[0][0])?;
        let tint_visual = c.CreateSpriteVisual()?;
        tint_visual.SetRelativeSizeAdjustment(full)?;
        tint_visual.SetBrush(&brushes[1][0])?;
        let texture = c.CreateSpriteVisual()?;
        texture.SetRelativeSizeAdjustment(full)?;
        texture.SetIsVisible(false)?;
        texture.SetBrush(&brushes[2][0])?;
        root.Children()?.InsertAtTop(&backdrop)?;
        root.Children()?.InsertAtTop(&tint_visual)?;
        root.Children()?.InsertAtTop(&texture)?;
        target.SetRoot(&root)?;
        Ok(Self {
            hwnd,
            compositor: c.clone(),
            _target: target,
            root,
            backdrop,
            effect,
            tint,
            tint_visual,
            mask,
            texture,
            tiles,
            holes,
            brushes,
            cuts,
            has_holes: Cell::new(false),
            revealing: Cell::new(false),
            holed: Cell::new(false),
            look: Cell::new(None),
            level: Cell::new(0.0),
            denied: Cell::new(false),
            outline: Default::default(),
            leaving: Cell::new(None),
            placed: Cell::new(None),
            kept: Cell::new(None),
        })
    }

    pub fn set_effect(&self, e: &EffectParams, accent: Rgb) {
        self.kept.set(Some((*e, accent)));
        let color = match e.tint {
            TintColor::Accent => accent,
            TintColor::Rgb(c) => c,
        };
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (backdrop, blur) = backdrop_and_blur(e.blur_radius);
        let look = Look {
            blur: blur as f32,
            backdrop: backdrop as f32,
            saturation: (1.0 - e.desaturate).clamp(0.0, 1.0) as f32,
            blur_free: e.blur_free,
            tint: (byte(e.tint_alpha), byte(color.r), byte(color.g), byte(color.b)),
            gradient: e.gradient,
            texture: e.texture,
            texture_alpha: e.texture_alpha.clamp(0.0, 1.0) as f32,
        };
        let before = self.look.replace(Some(look));
        if before == Some(look) {
            return;
        }
        if before.map(|b| b.gradient) != Some(look.gradient)
            && let Err(e) = shape_mask(&self.compositor, &self.mask, look.gradient)
        {
            log::warn!("gradient not applied: {e}");
        }
        if before.map(|b| (b.texture, b.texture_alpha)) != Some((look.texture, look.texture_alpha)) {
            self.set_texture(look.texture, look.texture_alpha, before.map(|b| b.texture) != Some(look.texture));
        }
        let applied = (|| -> Result<()> {
            for effect in &self.effect {
                let props = effect.Properties()?;
                props.InsertScalar(&HSTRING::from("Blur.BlurAmount"), look.blur)?;
                props.InsertScalar(&HSTRING::from("Saturation.Saturation"), look.saturation)?;
            }
            // Blur-free: no backdrop, only the tint. (The host backdrop
            // comes blurred, so there is no sharp-but-grey on Windows.)
            self.backdrop.SetIsVisible(!look.blur_free && look.backdrop > 0.0)?;
            self.backdrop.SetOpacity(look.backdrop)?;
            let (a, r, g, b) = look.tint;
            for tint in &self.tint {
                tint.SetColor(Color { A: a, R: r, G: g, B: b })?;
            }
            Ok(())
        })();
        if let Err(e) = applied {
            log::warn!("overlay effect not applied: {e}");
        }
    }

    /// Show texture `t` at `alpha`; `kind_changed`: load its tile.
    fn set_texture(&self, t: Texture, alpha: f32, kind_changed: bool) {
        let applied = (|| -> Result<()> {
            let tile = if t == Texture::None || alpha <= 0.0 { None } else { texture::surface(&self.compositor, t) };
            let Some(tile) = tile else {
                return self.texture.SetIsVisible(false);
            };
            if kind_changed || !self.texture.IsVisible()? {
                let brush = self.compositor.CreateSurfaceBrushWithSurface(&tile)?;
                for tiles in &self.tiles {
                    tiles.SetSourceParameter(&HSTRING::from("tile"), &brush)?;
                }
                // Drawn at `scale`: a visual that much larger (or smaller),
                // scaled back to cover the screen.
                let s = texture::scale(t);
                self.texture.SetRelativeSizeAdjustment(Vector2 { X: 1.0 / s, Y: 1.0 / s })?;
                self.texture.SetScale(windows_numerics::Vector3 { X: s, Y: s, Z: 1.0 })?;
            }
            self.texture.SetOpacity(alpha)?;
            self.texture.SetIsVisible(true)
        })();
        if let Err(e) = applied {
            log::warn!("texture not applied: {e}");
        }
    }

    /// Cut holes for windows under the overlay that stay sharp; no steps,
    /// no holes.
    pub fn set_holes(&self, steps: &[MaskStep]) {
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(self.hwnd) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        let applied = (|| -> Result<()> {
            self.holes.set(&self.compositor, steps, scale)?;
            self.has_holes.set(!steps.is_empty());
            self.use_holed()
        })();
        if let Err(e) = applied {
            log::warn!("holes not applied: {e}");
        }
    }

    /// Show only part of the overlay, a circle about the pointer, while it
    /// turns on or off (`None`: all of it).
    pub fn set_reveal(&self, circle: Option<RevealCircle>) {
        if circle.is_none() && !self.revealing.get() {
            return;
        }
        let applied = (|| -> Result<()> {
            self.holes.set_circle(circle)?;
            self.revealing.set(circle.is_some());
            self.use_holed()
        })();
        if let Err(e) = applied {
            log::warn!("reveal not drawn: {e}");
        }
    }

    /// Draw the window just left through a hole, `open` of the way, or
    /// (`None`) no hole. Returns whether the overlay may move below the new
    /// window yet: the hole has to be on screen first, or the window left
    /// would show blurred for a frame before it opens. A composition change
    /// lands a frame or two after it is made; moving the window is at once.
    /// Without holes (`cuts`), no hole: the window left is blurred at once.
    pub fn set_leaving(&self, leaving: Option<(u64, f64)>, now: f64) -> bool {
        let hole = leaving.filter(|_| self.cuts).and_then(|(id, open)| {
            let hwnd = HWND(id as *mut _);
            unsafe { IsWindow(Some(hwnd)) }.as_bool().then(|| (id, windowlist::frame(hwnd), open))
        });
        let Some((id, frame, open)) = hole else {
            if self.leaving.take().is_some() {
                let _ = self.holes.set_leaving(None, 1.0);
                let _ = self.use_holed();
            }
            return true;
        };
        let since = match self.leaving.get() {
            Some((was, t)) if was == id => t,
            _ => {
                self.leaving.set(Some((id, now)));
                now
            }
        };
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(self.hwnd) };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        if let Err(e) = self.holes.set_leaving(Some((frame, open as f32)), scale).and_then(|()| self.use_holed()) {
            log::warn!("the window left can't fade: {e}");
            return true;
        }
        now - since >= HOLE_FIRST
    }

    /// Draw a line in `color` around the edge, or (`None`) none: hidden
    /// parts' "Show outlines" (`hidden`).
    pub fn set_outline(&self, color: Option<Rgb>) {
        let applied = (|| -> Result<()> {
            let mut outline = self.outline.borrow_mut();
            let Some(c) = color else {
                if let Some(o) = outline.as_ref() {
                    o.SetIsVisible(false)?;
                }
                return Ok(());
            };
            if outline.is_none() {
                let edge = self.compositor.CreateNineGridBrush()?;
                edge.SetInsets(2.0)?;
                edge.SetIsCenterHollow(true)?;
                let sprite = self.compositor.CreateSpriteVisual()?;
                sprite.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
                sprite.SetBrush(&edge)?;
                self.root.Children()?.InsertAtTop(&sprite)?;
                *outline = Some(sprite);
            }
            let sprite = outline.as_ref().expect("made above");
            let edge: windows::UI::Composition::CompositionNineGridBrush = sprite.Brush()?.cast()?;
            let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            edge.SetSource(&self.compositor.CreateColorBrushWithColor(Color { A: 255, R: byte(c.r), G: byte(c.g), B: byte(c.b) })?)?;
            sprite.SetIsVisible(true)
        })();
        if let Err(e) = applied {
            log::warn!("outline not drawn: {e}");
        }
    }

    /// Whether this overlay can draw the reveal from the pointer.
    pub fn can_reveal(&self) -> bool {
        self.cuts
    }

    /// Use the holed brushes while the picture has holes or a reveal.
    fn use_holed(&self) -> Result<()> {
        let holed = self.has_holes.get() || self.revealing.get() || self.leaving.get().is_some();
        if self.holed.replace(holed) != holed {
            let i = usize::from(holed);
            self.backdrop.SetBrush(&self.brushes[0][i])?;
            self.tint_visual.SetBrush(&self.brushes[1][i])?;
            self.texture.SetBrush(&self.brushes[2][i])?;
        }
        Ok(())
    }

    /// The whole overlay's opacity, 0–1.
    pub fn set_alpha(&self, alpha: f64) {
        let alpha = alpha.clamp(0.0, 1.0) as f32;
        if self.level.get() != alpha {
            self.level.set(alpha);
            let _ = self.root.SetOpacity(alpha);
        }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) }.as_bool()
    }

    /// Order directly below window `below`, or just above the desktop
    /// when `None`. Showing a hidden window raises it to the top, so it is
    /// shown first and then placed (spike S5). Our windows in `between`
    /// (the app strip) may sit between the two.
    pub fn place(&self, below: Option<u64>, between: &[HWND]) -> Placed {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if below.is_none() && CURTAIN.get() {
            return self.place_topmost(between);
        }
        // Back from the curtain: placing a topmost window after an
        // ordinary one makes it ordinary, but `HWND_TOP` (a lock) wouldn't.
        if self.topmost() {
            unsafe {
                let _ = SetWindowPos(self.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
            }
        }
        if below.is_none() && ON_TOP.get() {
            return self.place_on_top(between);
        }
        let after = match below {
            Some(id) => {
                let target = HWND(id as *mut _);
                if windowlist::elevated(target) {
                    return self.refused(target);
                }
                target
            }
            None => match unsafe { FindWindowW(w!("Progman"), None) } {
                Ok(desktop) => match unsafe { GetWindow(desktop, GW_HWNDPREV) } {
                    Ok(above) if !above.is_invalid() => above,
                    _ => HWND_BOTTOM,
                },
                Err(_) => HWND_BOTTOM,
            },
        };
        unsafe {
            if !self.is_visible() {
                let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            } else if after == self.hwnd || above(self.hwnd, between) == Some(after) {
                return Placed::Already;
            }
            match SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, flags) {
                Ok(()) => {
                    if self.denied.replace(false) {
                        log::info!("blur back: the window in front can be blurred around again");
                    }
                    Placed::Moved
                }
                Err(e) if e.code() == E_ACCESSDENIED => self.refused(after),
                // The window closed since the last look; the next one
                // places the overlay again.
                Err(e) if e.code() == ERROR_INVALID_WINDOW_HANDLE.to_hresult() => {
                    log::debug!("overlay placement skipped: the window closed");
                    Placed::Already
                }
                Err(e) => {
                    log::warn!("overlay placement failed: {e}");
                    Placed::Moved
                }
            }
        }
    }

    /// During a lock with none of the locked windows on screen (minimised,
    /// on another desktop, the time limit ran out): in front of every
    /// ordinary window, so everything is covered. Windows that don't show
    /// (hidden, or on another desktop) are passed over when checking the
    /// order: S12 compared with the raw window above, found a cloaked one
    /// each time, and moved the blur 523 times in a minute.
    fn place_on_top(&self, between: &[HWND]) -> Placed {
        unsafe {
            if !self.is_visible() {
                let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            } else if shown_above(self.hwnd, between).is_none_or(|w| GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0) {
                return Placed::Already;
            }
            match SetWindowPos(self.hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) {
                Ok(()) => Placed::Moved,
                Err(e) => {
                    log::warn!("overlay placement failed: {e}");
                    Placed::Moved
                }
            }
        }
    }

    fn topmost(&self) -> bool {
        unsafe { GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
    }

    /// Under the privacy curtain: in front of every window, topmost ones
    /// too, so the taskbar and full-screen windows are blurred. Menus stay
    /// above it (the tray menu's Show Everything must be usable), and so
    /// do what Windows keeps above every app: Start, Alt+Tab, Task View,
    /// notifications and the lock screen. A window that comes forward is
    /// in front until the next look, within `CURTAIN_WATCH`.
    fn place_topmost(&self, between: &[HWND]) -> Placed {
        unsafe {
            let shown = self.is_visible();
            if !shown {
                let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            } else if self.topmost() && shown_above_but_menus(self.hwnd, between).is_none() {
                return Placed::Already;
            }
            // Below the guard's note, if it is up (still in the topmost
            // band: the note is topmost); else to the top.
            let after = ABOVE_CURTAIN.get().filter(|n| IsWindowVisible(*n).as_bool()).unwrap_or(HWND_TOPMOST);
            if let Err(e) = SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) {
                log::warn!("overlay placement failed: {e}");
            }
            raise_menus();
            Placed::Moved
        }
    }

    fn refused(&self, target: HWND) -> Placed {
        self.hide();
        if !self.denied.replace(true) {
            let name = windowlist::exe_name(windowlist::pid_of(target)).unwrap_or_else(|| "it".into());
            log::info!("blur paused: {name} runs as administrator, so Focal can't place the blur behind it");
        }
        Placed::Denied
    }

    pub fn hide(&self) {
        self.placed.set(None);
        if self.is_visible() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// The nearest window above `hwnd` that shows on this desktop, passing
/// over those in `between`.
fn shown_above(hwnd: HWND, between: &[HWND]) -> Option<HWND> {
    let mut w = hwnd;
    for _ in 0..1024 {
        w = unsafe { GetWindow(w, GW_HWNDPREV) }.ok().filter(|p| !p.is_invalid())?;
        if !between.contains(&w) && unsafe { IsWindowVisible(w) }.as_bool() && !windowlist::cloaked(w) {
            return Some(w);
        }
    }
    None
}

/// A menu (a context menu, the tray menu): class `#32768`.
fn is_menu(hwnd: HWND) -> bool {
    let mut class = [0u16; 8];
    let n = unsafe { GetClassNameW(hwnd, &mut class) };
    n > 0 && String::from_utf16_lossy(&class[..n as usize]) == "#32768"
}

/// The first window shown above `hwnd` that isn't ours or a menu.
fn shown_above_but_menus(hwnd: HWND, between: &[HWND]) -> Option<HWND> {
    let mut w = hwnd;
    for _ in 0..1024 {
        w = unsafe { GetWindow(w, GW_HWNDPREV) }.ok().filter(|p| !p.is_invalid())?;
        if !between.contains(&w) && unsafe { IsWindowVisible(w) }.as_bool() && !windowlist::cloaked(w) && !is_menu(w) {
            return Some(w);
        }
    }
    None
}

/// Menus that are open go back in front of the curtain.
fn raise_menus() {
    let mut after: Option<HWND> = None;
    for _ in 0..16 {
        let Ok(menu) = (unsafe { FindWindowExW(None, after, w!("#32768"), None) }) else { return };
        if menu.is_invalid() {
            return;
        }
        if unsafe { IsWindowVisible(menu) }.as_bool() {
            unsafe {
                let _ = SetWindowPos(menu, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        after = Some(menu);
    }
}

/// The window directly above `hwnd`, passing over those in `between`.
pub fn above(hwnd: HWND, between: &[HWND]) -> Option<HWND> {
    let mut w = hwnd;
    for _ in 0..8 {
        w = unsafe { GetWindow(w, GW_HWNDPREV) }.ok().filter(|p| !p.is_invalid())?;
        if !between.contains(&w) {
            return Some(w);
        }
    }
    None
}

/// A reveal from the pointer, the same for every display: where the
/// pointer was when it started, in screen pixels, how far it is to the
/// farthest display corner, and how soft the edge is (pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub origin: (f64, f64),
    pub reach: f64,
    pub feather: f64,
}

impl Sweep {
    /// From the pointer at `origin`, on a display at `scale`, across
    /// `screens`.
    pub fn new(origin: (f64, f64), scale: f64, screens: &[Screen]) -> Self {
        let reach = screens
            .iter()
            .flat_map(|s| {
                let r = s.rect;
                [(r.left, r.top), (r.right, r.top), (r.left, r.bottom), (r.right, r.bottom)]
                    .map(|(x, y)| (f64::from(x) - origin.0).hypot(f64::from(y) - origin.1))
            })
            .fold(0.0, f64::max);
        Self { origin, reach, feather: REVEAL_FEATHER * scale }
    }
}

/// A display's two overlay windows and the fades between them.
pub struct DisplayOverlays {
    pub display: u32,
    slots: [Overlay; 2],
    pub fader: Fader,
}

impl DisplayOverlays {
    pub fn new(c: &Compositor, instance: HINSTANCE, screen: &Screen) -> Result<Self> {
        let made = Self { display: screen.id, slots: [Overlay::new(c, instance, screen)?, Overlay::new(c, instance, screen)?], fader: Fader::moving() };
        // In screenshots, recordings and shares, or not (ADR-027). Here, not
        // in `Overlay::new`: hidden-part patches are overlays too, and are
        // always captured.
        made.apply_capture();
        Ok(made)
    }

    /// Captures now show the blur or leave it out (`capture`).
    pub fn apply_capture(&self) {
        for hwnd in self.hwnds() {
            crate::capture::apply(hwnd);
        }
    }

    pub fn hwnds(&self) -> [HWND; 2] {
        [self.slots[0].hwnd, self.slots[1].hwnd]
    }

    /// During a lock, where the blur takes clicks: `rects` (screen pixels,
    /// the display less the locked windows that show), so a click on a
    /// pinned window behind the one in front reaches it instead of asking
    /// for the owner. `None`: the whole window, as outside a lock. A window
    /// region also limits what is drawn, which changes nothing here: the
    /// parts left out are holes anyway.
    pub fn set_click_area(&self, origin: (i32, i32), rects: Option<&[focal_core::Rect]>) {
        use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn};
        for hwnd in self.hwnds() {
            unsafe {
                let Some(rects) = rects else {
                    let _ = SetWindowRgn(hwnd, None, true);
                    continue;
                };
                let area = CreateRectRgn(0, 0, 0, 0);
                for r in rects {
                    let (l, t) = ((r.x.round() as i32) - origin.0, (r.y.round() as i32) - origin.1);
                    let (rr, b) = (((r.x + r.w).round() as i32) - origin.0, ((r.y + r.h).round() as i32) - origin.1);
                    let part = CreateRectRgn(l, t, rr, b);
                    CombineRgn(Some(area), Some(area), Some(part), RGN_OR);
                    let _ = DeleteObject(part.into());
                }
                // The window owns the region from here on.
                if SetWindowRgn(hwnd, Some(area), true) == 0 {
                    let _ = DeleteObject(area.into());
                    log::warn!("guest lock: the blur's click area could not be set");
                }
            }
        }
    }

    /// Draw the fader's state at `now`. `mask`: the holes for the slot
    /// that follows the plan; a slot fading out keeps the holes it had.
    /// `reveal`: the pointer, if showing and hiding grow from it instead
    /// of fading. `reorder`: also put the tracking slot back below its
    /// window if the order changed (after an observation). Returns whether
    /// a window moved.
    /// `between`: our windows that may sit between an overlay and its window.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, now: f64, effect: &EffectParams, accent: Rgb, mask: &[MaskStep], reveal: Option<Sweep>, reorder: bool, between: &[HWND]) -> bool {
        let mut moved = false;
        for (o, v) in self.slots.iter().zip(self.fader.view(now)) {
            if v.level <= 0.0 {
                o.hide();
                o.set_reveal(None);
                o.set_alpha(0.0);
                continue;
            }
            // A slot fading out keeps the look it had, as it keeps its
            // holes: the curtain or a lock fades out as itself, not as the
            // weaker blur that follows it.
            let (effect, accent) = match o.kept.get() {
                Some(look) if !v.tracks => look,
                _ => (*effect, accent),
            };
            let effect = &effect;
            o.set_effect(effect, accent);
            // The window just left, through its closing hole; until the
            // hole is on screen, the overlay stays below it.
            let mut ready = true;
            if v.tracks {
                o.set_holes(mask);
                ready = o.set_leaving(v.leaving, now);
            }
            // A show or hide on its own sweeps from the pointer; a
            // crossfade between windows always fades. The shape before
            // the alpha: an overlay coming on screen must start empty.
            match reveal.filter(|_| v.alone && v.level < 1.0 && o.can_reveal()) {
                Some(s) => {
                    let span = s.reach + s.feather;
                    let (radius, inside) = if v.rising { (v.level * span, true) } else { ((1.0 - v.level) * span, false) };
                    o.set_reveal(Some(RevealCircle { origin: s.origin, radius, reach: s.reach, feather: s.feather, inside }));
                    o.set_alpha(effect.opacity);
                }
                None => {
                    o.set_reveal(None);
                    o.set_alpha(v.level * effect.opacity);
                }
            }
            if !o.is_visible() || (v.tracks && ready && (reorder || o.placed.get() != Some(v.below))) {
                let placed = o.place(v.below, between);
                if !matches!(placed, Placed::Denied) {
                    o.placed.set(Some(v.below));
                }
                moved |= matches!(placed, Placed::Moved);
            }
        }
        moved
    }

    pub fn close(&self) {
        for o in &self.slots {
            o.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use focal_core::plan::blur_radius;

    #[test]
    fn the_slider_fades_in_then_blurs() {
        assert!((slider_level(blur_radius(42)) - 42.0).abs() < 1e-9);
        let floor = BLUR_FLOOR;
        // 0: sharp. The floor: all of the system blur, nothing added.
        assert_eq!(backdrop_and_blur(blur_radius(0)), (0.0, 0.0));
        let (shown, extra) = backdrop_and_blur(blur_radius(floor as i64));
        assert!(shown > 0.95 && extra < 1.0, "{shown} {extra}");
        // Half-way to the floor: half of the backdrop.
        let (shown, _) = backdrop_and_blur(blur_radius((floor / 2.0) as i64));
        assert!((shown - 0.5).abs() < 0.05, "{shown}");
        assert_eq!(backdrop_and_blur(blur_radius(100)), (1.0, MAX_EXTRA_STDDEV));
    }
}
