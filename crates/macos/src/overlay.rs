//! One overlay window per display (ADR-013): the system behind-window
//! material (ADR-004) with our radius and saturation on its backdrop layer
//! (S3), our own tint layer on top (ADR-014), placed at the normal window
//! level directly below a target window (ADR-003, S4). Each display has two,
//! so a change of window can crossfade (`focal_core::fade`).

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSNormalWindowLevel, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSString, ns_string};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGBlendMode, CGColor, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, CGPath,
};
use objc2_foundation::NSArray;
use objc2_quartz_core::{CAGradientLayer, CALayer, CATransaction};

use focal_core::color::Rgb;
use focal_core::settings::{Edge, Texture};
use focal_core::plan::MaskStep;
use focal_core::{EffectParams, Fader, GradientParams, Rect, Target, texture};

use crate::displays::Screen;
use crate::windowlist::directly_below;

/// What we set on the backdrop layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Backdrop {
    pub(crate) radius: f64,
    pub(crate) desaturate: f64,
    pub(crate) blur_free: bool,
    /// A graduated blur: the radius follows this gradient (spike S10).
    pub(crate) gradient: Option<GradientParams>,
}

/// Capture the background at full resolution for a graduated blur. The
/// material's own 1/8 scale is invisible under a uniform blur but leaves
/// the "sharp" end of a gradient soft (S10).
const GRADUATED_SCALE: f64 = 1.0;

pub struct EffectIvars {
    wanted: Cell<Option<Backdrop>>,
    /// The backdrop layer we last configured; macOS replaces it on
    /// appearance and material changes (S3).
    applied_to: Cell<usize>,
    /// Apple's saturation on the current backdrop (about 1.8–1.9), and the
    /// backdrop layer it was read from.
    stock_saturation: Cell<f64>,
    stock_from: Cell<usize>,
    /// The new layer's own filter list and capture scale, so we can swap
    /// the blur filter and put it back.
    stock_filters: std::cell::RefCell<Option<Retained<NSArray<AnyObject>>>>,
    stock_scale: Cell<f64>,
    /// The variableBlur filter for a gradient, made once per gradient.
    variable: std::cell::RefCell<Option<(GradientParams, Retained<AnyObject>)>>,
    /// Consecutive checks without a backdrop layer. The material builds its
    /// layers only after the window first draws, so early misses are normal.
    misses: Cell<u32>,
}

define_class!(
    // SAFETY: NSVisualEffectView has no subclassing requirements; we only
    // add behaviour after calling super.
    #[unsafe(super(NSVisualEffectView, NSView, objc2_app_kit::NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalEffectView"]
    #[ivars = EffectIvars]
    pub struct EffectView;

    impl EffectView {
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn did_change_appearance(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.ensure();
        }

        #[unsafe(method(layout))]
        fn layout(&self) {
            let _: () = unsafe { msg_send![super(self), layout] };
            self.ensure();
        }
    }
);

fn find_named(layer: &CALayer, name: &str) -> Option<Retained<CALayer>> {
    if layer.name().is_some_and(|n| n.to_string() == name) {
        return Some(layer.retain());
    }
    unsafe { layer.sublayers() }?.iter().find_map(|s| find_named(&s, name))
}

thread_local! {
    static WARNED: Cell<bool> = const { Cell::new(false) };
    static VARIABLE_WARNED: Cell<bool> = const { Cell::new(false) };
    static VARIABLE_AVAILABLE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// The view mask's alpha is the gradient's times this, capped at 1: opaque
/// wherever the graduated radius is above (1/3)³ ≈ 4% of the full radius.
const ROOT_BOOST: f64 = 3.0;

fn variable_blur_available() -> bool {
    VARIABLE_AVAILABLE.with(|c| {
        if let Some(known) = c.get() {
            return known;
        }
        let found = AnyClass::get(c"CAFilter").is_some_and(|cls| {
            let f: Option<Retained<AnyObject>> = unsafe { msg_send![cls, filterWithType: ns_string!("variableBlur")] };
            f.is_some()
        });
        c.set(Some(found));
        found
    })
}

/// variableBlur's mask: alpha is the share of the full radius. A strip
/// along the gradient's axis, stretched over the layer; rows top to bottom
/// as on screen (S10).
fn graduated_mask(g: &GradientParams) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    const LONG: usize = 256;
    const SHORT: usize = 4;
    let vertical = matches!(g.edge, Edge::Bottom | Edge::Top | Edge::None);
    let (w, h) = if vertical { (SHORT, LONG) } else { (LONG, SHORT) };
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let along = if vertical { y } else { x } as f64 / (LONG - 1) as f64;
            let d = match g.edge {
                Edge::Bottom | Edge::None => 1.0 - along,
                Edge::Top | Edge::Left => along,
                Edge::Right => 1.0 - along,
            };
            let a = (g.radius_at(d) * 255.0).round() as u8;
            px[(y * w + x) * 4 + 3] = a;
        }
    }
    let space = CGColorSpace::new_device_rgb()?;
    let ctx = unsafe {
        CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0)
    }?;
    CGBitmapContextCreateImage(Some(&ctx))
}

impl EffectView {
    pub(crate) fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(EffectIvars {
            wanted: Cell::new(None),
            applied_to: Cell::new(0),
            stock_saturation: Cell::new(1.8),
            stock_from: Cell::new(0),
            stock_filters: std::cell::RefCell::new(None),
            stock_scale: Cell::new(0.125),
            variable: std::cell::RefCell::new(None),
            misses: Cell::new(0),
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setMaterial(NSVisualEffectMaterial::FullScreenUI);
        view.setState(NSVisualEffectState::Active);
        view
    }

    pub(crate) fn set_wanted(&self, b: Backdrop) {
        if self.ivars().wanted.get() != Some(b) {
            self.ivars().wanted.set(Some(b));
            self.ivars().applied_to.set(0);
        }
        self.ensure();
    }

    /// Re-apply our values if the backdrop layer is new or our values
    /// changed. Cheap when nothing changed (a pointer compare).
    pub(crate) fn ensure(&self) {
        let Some(wanted) = self.ivars().wanted.get() else { return };
        let Some(root) = self.layer() else { return };
        let Some(backdrop) = find_named(&root, "backdrop") else {
            // The material builds its layers on first draw: a window that
            // has not been shown yet has none, and that is fine.
            if !self.window().is_some_and(|w| w.isVisible()) {
                return;
            }
            // ADR-004 self-check: fall back to the stock material. About 2 s
            // of 4 Hz checks before calling it missing.
            let misses = self.ivars().misses.get() + 1;
            self.ivars().misses.set(misses);
            if misses >= 8 && !WARNED.with(|w| w.replace(true)) {
                log::warn!("custom blur unavailable: the material has no backdrop layer on this macOS version");
            }
            return;
        };
        self.ivars().misses.set(0);
        let ptr = Retained::as_ptr(&backdrop) as usize;
        if self.ivars().applied_to.get() == ptr {
            return;
        }
        if self.ivars().stock_from.get() != ptr {
            // A new layer carries Apple's defaults: remember its saturation
            // before we overwrite it.
            let stock: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*backdrop, valueForKeyPath: ns_string!("filters.colorSaturate.inputAmount")] };
            if let Some(v) = stock.and_then(|s| s.downcast::<NSNumber>().ok()).map(|n| n.doubleValue())
                && v > 0.0
            {
                self.ivars().stock_saturation.set(v);
            }
            let filters: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![&*backdrop, filters] };
            *self.ivars().stock_filters.borrow_mut() = filters;
            let scale: Option<Retained<AnyObject>> = unsafe { msg_send![&*backdrop, valueForKey: ns_string!("scale")] };
            if let Some(v) = scale.and_then(|s| s.downcast::<NSNumber>().ok()).map(|n| n.doubleValue())
                && v > 0.0
            {
                self.ivars().stock_scale.set(v);
            }
            self.ivars().stock_from.set(ptr);
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // The material's own grey veil: our tint replaces it (S3, ADR-014).
        for name in ["fill", "tone"] {
            if let Some(l) = find_named(&root, name) {
                l.setOpacity(0.0);
            }
        }
        let hide_backdrop = wanted.blur_free && wanted.desaturate == 0.0;
        backdrop.setHidden(hide_backdrop);
        let radius = if wanted.blur_free { focal_core::plan::MIN_RADIUS } else { wanted.radius };
        let saturation = self.ivars().stock_saturation.get() * (1.0 - wanted.desaturate);
        // Graduated: swap the material's gaussianBlur for our variableBlur.
        // Otherwise put the stock list back (it may hold ours from before).
        let variable = wanted.gradient.and_then(|g| self.variable_filter(g));
        if let Some(stock) = self.ivars().stock_filters.borrow().as_ref() {
            let list: Vec<&AnyObject> = stock
                .iter()
                .map(|f| {
                    let name: Option<Retained<NSString>> = unsafe { msg_send![&*f, name] };
                    match &variable {
                        Some(v) if name.is_some_and(|n| n.to_string() == "gaussianBlur") => &**v as *const AnyObject,
                        _ => &*f as *const AnyObject,
                    }
                })
                // The stock array and our cache keep every object alive.
                .map(|p| unsafe { &*p })
                .collect();
            let filters = NSArray::from_slice(&list);
            let _: () = unsafe { msg_send![&*backdrop, setFilters: &*filters] };
        }
        let scale = if variable.is_some() { GRADUATED_SCALE } else { self.ivars().stock_scale.get() };
        let blur_key = if variable.is_some() {
            ns_string!("filters.variableBlur.inputRadius")
        } else {
            ns_string!("filters.gaussianBlur.inputRadius")
        };
        let r = NSNumber::new_f64(radius);
        let s = NSNumber::new_f64(saturation);
        let sc = NSNumber::new_f64(scale);
        unsafe {
            let _: () = msg_send![&*backdrop, setValue: &*r, forKeyPath: blur_key];
            let _: () = msg_send![&*backdrop, setValue: &*s, forKeyPath: ns_string!("filters.colorSaturate.inputAmount")];
            let _: () = msg_send![&*backdrop, setValue: &*sc, forKey: ns_string!("scale")];
        }
        CATransaction::commit();
        self.ivars().applied_to.set(ptr);
        log::debug!(
            "backdrop {ptr:#x}: radius {radius:.1}, saturation {saturation:.2}, hidden {hide_backdrop}, graduated {}, scale {scale}",
            variable.is_some()
        );
    }

    /// Core Animation's variableBlur, its radius following `g` through a
    /// mask image. `None` (with one warning) if this macOS lacks it: the
    /// gradient then falls back to blending blurred into sharp.
    fn variable_filter(&self, g: GradientParams) -> Option<Retained<AnyObject>> {
        if let Some((cached, f)) = self.ivars().variable.borrow().as_ref()
            && *cached == g
        {
            return Some(f.clone());
        }
        let made = AnyClass::get(c"CAFilter").and_then(|cls| {
            let f: Option<Retained<AnyObject>> = unsafe { msg_send![cls, filterWithType: ns_string!("variableBlur")] };
            f
        });
        let Some(filter) = made else {
            if !VARIABLE_WARNED.with(|w| w.replace(true)) {
                log::warn!("graduated blur unavailable (no variableBlur filter): the gradient blends blurred into sharp");
            }
            return None;
        };
        let mask = graduated_mask(&g)?;
        unsafe {
            let _: () = msg_send![&*filter, setName: ns_string!("variableBlur")];
            let _: () = msg_send![&*filter, setValue: as_object(&mask), forKey: ns_string!("inputMaskImage")];
            let yes = NSNumber::new_bool(true);
            let _: () = msg_send![&*filter, setValue: &*yes, forKey: ns_string!("inputNormalizeEdges")];
        }
        *self.ivars().variable.borrow_mut() = Some((g, filter.clone()));
        Some(filter)
    }
}

thread_local! {
    /// Whether the blur is in a guest lock (ADR-038): on top of every
    /// ordinary window instead of below the one in use. Read by every
    /// overlay, so pairs made for a new Space or display during a lock
    /// follow it too.
    static LOCKED: Cell<bool> = const { Cell::new(false) };
    /// Whether the blur goes in front of every ordinary window instead of
    /// below the one in use: during a guest lock, and while the privacy
    /// curtain is up (`Plan::curtain`). Apart from `LOCKED`: the curtain
    /// places the blur as a lock does, but stays out of Mission Control's
    /// way as the blur normally does.
    static ON_TOP: Cell<bool> = const { Cell::new(false) };
}

/// Put every overlay that follows the plan in front of every ordinary
/// window (`true`), or back below the window in use. Overlays fading out
/// stay where they are.
pub fn set_on_top(on: bool) {
    ON_TOP.with(|t| t.set(on));
}

/// How the blur takes part in Spaces and Mission Control. The blur is
/// always an ordinary-level window, kept by `DisplaySpaces` one pair per
/// Space, so a swipe to another desktop looks the same locked or not.
/// (For a while the lock raised it above the Dock. Spike S11, `guest-lock
/// spaces`: every raised window is on every desktop, and its blur goes
/// dead the moment a desktop starts to slide. That was a black screen on
/// every swipe.)
/// - Normally Stationary: Mission Control is handled by pausing the blur
///   (`Suspension::MissionControl`).
/// - In a guest lock, Transient: Mission Control itself hides it, in step
///   with its animation, and shows it again after (S11, `guest-lock mc`
///   and `spaces membership`). With holes at the locked windows, pausing a
///   quarter second late showed as a cut-out, then a blink.
fn collection_behavior(locked: bool) -> NSWindowCollectionBehavior {
    let mission_control = if locked { NSWindowCollectionBehavior::Transient } else { NSWindowCollectionBehavior::Stationary };
    NSWindowCollectionBehavior::MoveToActiveSpace
        | mission_control
        | NSWindowCollectionBehavior::IgnoresCycle
        | NSWindowCollectionBehavior::FullScreenAuxiliary
}

/// Put every overlay in or out of guest-lock mode (see `LOCKED`).
pub fn set_locked(spaces: &[DisplaySpaces], locked: bool) {
    if LOCKED.with(|l| l.replace(locked)) == locked {
        return;
    }
    for d in spaces {
        for set in &d.sets {
            for o in &set.slots {
                o.window.setCollectionBehavior(collection_behavior(locked));
            }
        }
    }
}

/// Mark every overlay, on every Space, as captured or not, after the
/// answer changed (`capture`). Overlays made later mark themselves.
pub fn recapture(spaces: &[DisplaySpaces]) {
    for d in spaces {
        for set in &d.sets {
            for o in &set.slots {
                crate::capture::mark(&o.window);
            }
        }
    }
}

pub struct Overlay {
    window: Retained<NSWindow>,
    /// The content view: its layer's mask draws the reveal from the
    /// pointer, apart from the holes and the gradient.
    reveal_view: Retained<NSView>,
    /// The display's frame in AppKit coordinates, to place the reveal.
    frame: NSRect,
    reveal_mask: std::cell::RefCell<Option<Retained<CAGradientLayer>>>,
    /// Holds the effect; its layer's mask cuts the app-wide holes, so the
    /// effect's own mask stays free for the gradient.
    container: Retained<NSView>,
    /// The display's frame in CoreGraphics coordinates, to place holes.
    display: Rect,
    last_mask: std::cell::RefCell<Vec<MaskStep>>,
    effect: Retained<EffectView>,
    tint: Retained<NSView>,
    texture: Retained<NSView>,
    last_tint: Cell<Option<(Rgb, f64)>>,
    last_gradient: Cell<Option<Option<GradientParams>>>,
    last_texture: Cell<Option<(Texture, f64)>>,
    /// The look last set, kept while it fades out.
    look: Cell<Option<(EffectParams, Rgb)>>,
}

thread_local! {
    /// One image per texture kind, shared by every overlay's tiles.
    static TILES: std::cell::RefCell<Vec<(Texture, objc2_core_foundation::CFRetained<CGImage>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn tile_image(t: Texture) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    if let Some(img) = TILES.with(|c| c.borrow().iter().find(|(k, _)| *k == t).map(|(_, i)| i.clone())) {
        return Some(img);
    }
    let n = texture::tile_size(t);
    let started = std::time::Instant::now();
    let mut px = texture::render(t);
    if px.is_empty() {
        return None;
    }
    let space = CGColorSpace::new_device_rgb()?;
    let ctx = unsafe {
        CGBitmapContextCreate(px.as_mut_ptr().cast(), n, n, 8, n * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0)
    }?;
    let img = CGBitmapContextCreateImage(Some(&ctx))?;
    log::debug!("texture {t:?}: {n}×{n} px in {:?}", started.elapsed());
    TILES.with(|c| c.borrow_mut().push((t, img.clone())));
    Some(img)
}

/// Cover `root` with tiles of texture `t`'s image, in place of what it
/// had: one shared image, so a tile costs a layer, not memory. Pixel for
/// pixel on a screen of this `scale`. Call inside a transaction.
pub(crate) fn tile_texture(root: &CALayer, t: Texture, scale: f64) {
    unsafe { root.setSublayers(None) };
    let Some(img) = tile_image(t) else { return };
    let side = texture::tile_size(t) as f64 / scale;
    let size = root.bounds().size;
    let (cols, rows) = ((size.width / side).ceil() as usize, (size.height / side).ceil() as usize);
    for y in 0..rows {
        for x in 0..cols {
            let tile = CALayer::new();
            tile.setFrame(CGRect::new(CGPoint::new(x as f64 * side, y as f64 * side), CGSize::new(side, side)));
            tile.setContentsScale(scale);
            unsafe { tile.setContents(Some(as_object(&img))) };
            root.addSublayer(&tile);
        }
    }
}

pub(crate) fn as_object<T: objc2_core_foundation::Type>(cf: &objc2_core_foundation::CFRetained<T>) -> &AnyObject {
    // CF types are toll-free bridged objects.
    unsafe { &*(objc2_core_foundation::CFRetained::as_ptr(cf).as_ptr() as *const AnyObject) }
}

/// A circle of the overlay shown while it turns on or off from the
/// pointer (F11), in AppKit screen coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RevealCircle {
    pub origin: (f64, f64),
    /// Where the edge is; it softens over `REVEAL_FEATHER` inside this.
    pub radius: f64,
    /// Every point of every display is within this of `origin`.
    pub reach: f64,
    /// The overlay shows inside the circle (it is turning on), or outside
    /// it (turning off, the clear circle growing).
    pub inside: bool,
}

/// How soft the reveal's edge is, in points.
pub const REVEAL_FEATHER: f64 = 160.0;

/// Corner radius of the holes: about a macOS 26 window's. A little larger
/// than a window's own corner blurs its corner pixels; smaller would let
/// the sharp desktop show past the corner.
pub(crate) const WINDOW_RADIUS: f64 = 16.0;

/// The app-wide hole mask for a display at `display` (CoreGraphics
/// coordinates), one alpha pixel per point: opaque where the overlay
/// shows, clear in the holes. `None` when there are no steps.
fn hole_mask(steps: &[MaskStep], display: Rect) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    if steps.is_empty() {
        return None;
    }
    let (w, h) = (display.w.ceil().max(1.0) as usize, display.h.ceil().max(1.0) as usize);
    let mut px = vec![0u8; w * h];
    let ctx = unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w, None, CGImageAlphaInfo::Only.0) }?;
    let c = Some(&*ctx);
    CGContext::set_gray_fill_color(c, 0.0, 1.0);
    CGContext::fill_rect(c, CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)));
    for step in steps {
        let f = step.frame;
        // CoreGraphics screen coordinates run down from the top; the
        // bitmap's run up from the bottom.
        let local = CGRect::new(
            CGPoint::new(f.x - display.x, display.h - (f.y - display.y) - f.h),
            CGSize::new(f.w, f.h),
        );
        let r = WINDOW_RADIUS.min(f.w / 2.0).min(f.h / 2.0);
        let path = unsafe { CGPath::with_rounded_rect(local, r, r, std::ptr::null()) };
        CGContext::set_blend_mode(c, if step.clear { CGBlendMode::Clear } else { CGBlendMode::Normal });
        CGContext::add_path(c, Some(&path));
        CGContext::fill_path(c);
    }
    CGBitmapContextCreateImage(c)
}

/// The blur's alpha mask for a gradient: deepest at `g.edge`. Layer
/// coordinates on macOS have their origin at the bottom left.
/// `boost` scales the alpha (capped at 1), to keep a layer fully opaque
/// over more of the gradient.
fn gradient_mask(g: &GradientParams, bounds: CGRect, boost: f64) -> Retained<CAGradientLayer> {
    let layer = CAGradientLayer::new();
    layer.setFrame(bounds);
    let stops = g.stops();
    let colors: Vec<_> = stops.iter().map(|(_, a)| CGColor::new_generic_gray(0.0, (a * boost).min(1.0))).collect();
    let objects: Vec<&AnyObject> = colors.iter().map(as_object).collect();
    let locations: Vec<Retained<NSNumber>> = stops.iter().map(|(d, _)| NSNumber::new_f64(*d)).collect();
    let (start, end) = match g.edge {
        Edge::Bottom | Edge::None => ((0.5, 0.0), (0.5, 1.0)),
        Edge::Top => ((0.5, 1.0), (0.5, 0.0)),
        Edge::Left => ((0.0, 0.5), (1.0, 0.5)),
        Edge::Right => ((1.0, 0.5), (0.0, 0.5)),
    };
    unsafe { layer.setColors(Some(&NSArray::from_slice(&objects))) };
    layer.setLocations(Some(&NSArray::from_retained_slice(&locations)));
    layer.setStartPoint(CGPoint::new(start.0, start.1));
    layer.setEndPoint(CGPoint::new(end.0, end.1));
    layer
}

impl Overlay {
    pub fn new(mtm: MainThreadMarker, screen: &Screen) -> Self {
        let frame = screen.frame;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc::<NSWindow>(),
                frame,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        // No open animation: newer macOS can scale an ordinary window in as
        // it appears, and the overlay appears on every turn-on and every
        // switch of window, so the whole blur would wobble into place.
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setIgnoresMouseEvents(true);
        // The blur is scenery: VoiceOver should go straight to the windows
        // behind it, not stop on a screen-sized Focal window.
        window.setAccessibilityElement(false);
        // Normal level: ordering relative to other apps' windows only works
        // within one level (S4), and only ordinary windows keep their blur
        // while desktops slide (S11).
        window.setLevel(NSNormalWindowLevel);
        // One Space per window, so each Space's blur slides with its
        // windows when Spaces change (a window on every Space stays put and
        // covers the incoming Space). Shown again, it moves to the active
        // Space. `DisplaySpaces` keeps one pair per Space.
        window.setCollectionBehavior(collection_behavior(LOCKED.with(Cell::get)));
        // In captures or not, as every window of the focus effect (ADR-027).
        crate::capture::mark(&window);
        let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);
        let reveal_view = NSView::initWithFrame(mtm.alloc::<NSView>(), bounds);
        reveal_view.setWantsLayer(true);
        reveal_view.setAccessibilityElement(false);
        let container = NSView::initWithFrame(mtm.alloc::<NSView>(), bounds);
        container.setWantsLayer(true);
        container.setAccessibilityElement(false);
        container.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        let effect = EffectView::new(mtm, bounds);
        effect.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        let tint = NSView::initWithFrame(mtm.alloc::<NSView>(), bounds);
        tint.setWantsLayer(true);
        tint.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        effect.addSubview(&tint);
        let texture = NSView::initWithFrame(mtm.alloc::<NSView>(), bounds);
        texture.setWantsLayer(true);
        effect.addSubview(&texture);
        container.addSubview(&effect);
        reveal_view.addSubview(&container);
        window.setContentView(Some(&reveal_view));
        effect.setAccessibilityElement(false);
        Self {
            window,
            reveal_view,
            frame,
            reveal_mask: std::cell::RefCell::new(None),
            container,
            display: screen.cg_frame,
            last_mask: std::cell::RefCell::new(Vec::new()),
            effect,
            tint,
            texture,
            last_tint: Cell::new(None),
            last_gradient: Cell::new(None),
            last_texture: Cell::new(None),
            look: Cell::new(None),
        }
    }

    pub fn number(&self) -> u64 {
        self.window.windowNumber() as u64
    }

    pub fn set_effect(&self, e: &EffectParams, accent: Rgb) {
        self.look.set(Some((*e, accent)));
        self.effect.set_wanted(Backdrop {
            radius: e.blur_radius,
            desaturate: e.desaturate,
            blur_free: e.blur_free,
            gradient: e.gradient,
        });
        let color = match e.tint {
            focal_core::color::TintColor::Accent => accent,
            focal_core::color::TintColor::Rgb(c) => c,
        };
        if self.last_tint.get() != Some((color, e.tint_alpha)) {
            self.last_tint.set(Some((color, e.tint_alpha)));
            let ns = NSColor::colorWithSRGBRed_green_blue_alpha(color.r, color.g, color.b, e.tint_alpha);
            if let Some(layer) = self.tint.layer() {
                CATransaction::begin();
                CATransaction::setDisableActions(true);
                layer.setBackgroundColor(Some(&ns.CGColor()));
                CATransaction::commit();
            }
        }
        if self.last_gradient.get() != Some(e.gradient) {
            self.last_gradient.set(Some(e.gradient));
            self.set_gradient(e.gradient);
        }
        if self.last_texture.get() != Some((e.texture, e.texture_alpha)) {
            let kind_changed = self.last_texture.get().map(|t| t.0) != Some(e.texture);
            self.last_texture.set(Some((e.texture, e.texture_alpha)));
            self.set_texture(e.texture, e.texture_alpha, kind_changed);
        }
    }

    /// Graduated (variableBlur available): the blur's own radius makes the
    /// gradient, so the view's mask stays opaque wherever the radius is
    /// noticeable and only fades where it is near nil. Blending there is
    /// invisible; blending further in shows a faint sharp copy over the blur
    /// (S10). The tint and texture get the plain gradient. Without
    /// variableBlur, one plain mask on the view fades everything.
    fn set_gradient(&self, g: Option<GradientParams>) {
        let Some(root) = self.effect.layer() else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let graduated = g.is_some() && variable_blur_available();
        let boost = if graduated { ROOT_BOOST } else { 1.0 };
        let mask = g.map(|g| gradient_mask(&g, root.bounds(), boost));
        unsafe { root.setMask(mask.as_deref().map(|m| &**m)) };
        for view in [&self.tint, &self.texture] {
            if let Some(layer) = view.layer() {
                let mask = g.filter(|_| graduated).map(|g| gradient_mask(&g, layer.bounds(), 1.0));
                unsafe { layer.setMask(mask.as_deref().map(|m| &**m)) };
            }
        }
        CATransaction::commit();
    }

    /// Cover the view with tiles of the texture image (`tile_texture`).
    fn set_texture(&self, t: Texture, alpha: f64, rebuild: bool) {
        let Some(root) = self.texture.layer() else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        root.setOpacity(alpha as f32);
        if rebuild {
            tile_texture(&root, t, self.window.backingScaleFactor());
        }
        CATransaction::commit();
    }

    fn set_alpha(&self, alpha: f64) {
        if (self.window.alphaValue() - alpha).abs() > 1e-4 {
            self.window.setAlphaValue(alpha);
        }
    }

    fn is_visible(&self) -> bool {
        self.window.isVisible()
    }

    /// Re-apply the backdrop values if macOS rebuilt the layer.
    pub fn ensure_effect(&self) {
        self.effect.ensure();
    }

    /// Show only part of the overlay, a circle about the pointer, while it
    /// turns on or off (`None`: all of it).
    pub fn set_reveal(&self, circle: Option<RevealCircle>) {
        let Some(layer) = self.reveal_view.layer() else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        match circle {
            None => {
                if self.reveal_mask.borrow_mut().take().is_some() {
                    unsafe { layer.setMask(None) };
                }
            }
            Some(c) => {
                let mask = self.reveal_mask.borrow_mut().get_or_insert_with(|| {
                    let g = CAGradientLayer::new();
                    g.setType(unsafe { objc2_quartz_core::kCAGradientLayerRadial });
                    g.setStartPoint(CGPoint::new(0.5, 0.5));
                    g.setEndPoint(CGPoint::new(1.0, 1.0));
                    unsafe { layer.setMask(Some(&g)) };
                    g
                }).clone();
                // A square big enough that the whole display is inside its
                // circle, centred on the pointer.
                let big = c.reach + REVEAL_FEATHER;
                let (cx, cy) = (c.origin.0 - self.frame.origin.x, c.origin.1 - self.frame.origin.y);
                mask.setFrame(CGRect::new(CGPoint::new(cx - big, cy - big), CGSize::new(2.0 * big, 2.0 * big)));
                let inner = ((c.radius - REVEAL_FEATHER).max(0.0) / big).min(1.0);
                let outer = (c.radius.max(0.0) / big).clamp(inner, 1.0);
                let (a, b) = if c.inside { (1.0, 0.0) } else { (0.0, 1.0) };
                let colors: Vec<_> = [a, a, b, b].iter().map(|&alpha| CGColor::new_generic_gray(0.0, alpha)).collect();
                let objects: Vec<&AnyObject> = colors.iter().map(as_object).collect();
                let locations: Vec<Retained<NSNumber>> = [0.0, inner, outer, 1.0].iter().map(|&d| NSNumber::new_f64(d)).collect();
                unsafe { mask.setColors(Some(&NSArray::from_slice(&objects))) };
                mask.setLocations(Some(&NSArray::from_retained_slice(&locations)));
            }
        }
        CATransaction::commit();
    }

    /// Cut holes for windows under the overlay that stay sharp (app-wide
    /// focus); no steps, no mask.
    pub fn set_mask(&self, steps: &[MaskStep]) {
        if self.last_mask.borrow().as_slice() == steps {
            return;
        }
        *self.last_mask.borrow_mut() = steps.to_vec();
        let Some(layer) = self.container.layer() else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        match hole_mask(steps, self.display) {
            Some(image) => {
                let mask = match layer.mask() {
                    Some(m) => m,
                    None => {
                        let m = CALayer::new();
                        unsafe { layer.setMask(Some(&m)) };
                        m
                    }
                };
                mask.setFrame(layer.bounds());
                unsafe { mask.setContents(Some(as_object(&image))) };
            }
            None => unsafe { layer.setMask(None) },
        }
        CATransaction::commit();
    }

    /// Order directly below `below` (or behind every window when `None`),
    /// unless the stack shows it is already there. Returns whether it moved.
    /// `front`: the frontmost window of another app on this overlay's
    /// display, if there is one, for when it goes on top (`ON_TOP`).
    pub fn place(&self, below: Option<u64>, stack: &[u64], ours: &[u64], front: Option<u64>) -> bool {
        let me = self.number();
        let visible = self.window.isVisible();
        // In a guest lock or under the curtain: in front of every other
        // ordinary window on its display. A window that comes forward (a
        // click on a locked window, something new) lands above it; the next
        // look at the stack puts it back on top. Ordered against that
        // display's front window, as below a window normally: never against
        // a window of another display, which could be on another Space.
        if ON_TOP.with(Cell::get) {
            let _ = ours;
            let at = |n: u64| stack.iter().position(|s| *s == n);
            let on_top = match (at(me), front.and_then(at)) {
                (Some(mine), Some(theirs)) => mine < theirs,
                // Nothing of another app on this display.
                (Some(_), None) => true,
                // Not on screen: not shown yet, or on another Space.
                (None, _) => false,
            };
            if visible && on_top {
                return false;
            }
            self.window.orderWindow_relativeTo(NSWindowOrderingMode::Above, front.map_or(0, |n| n as isize));
            return true;
        }
        match below {
            Some(target) => {
                if visible && directly_below(stack, target, me, ours) {
                    return false;
                }
                self.window.orderWindow_relativeTo(NSWindowOrderingMode::Below, target as isize);
            }
            None => {
                let at_back = stack.iter().rev().find(|n| !ours.contains(n) || **n == me) == Some(&me);
                if visible && at_back {
                    return false;
                }
                self.window.orderWindow_relativeTo(NSWindowOrderingMode::Below, 0);
            }
        }
        true
    }

    pub fn hide(&self) {
        if self.window.isVisible() {
            self.window.orderOut(None);
        }
    }

    pub fn close(&self) {
        self.window.orderOut(None);
        self.window.close();
    }
}

/// A display's two overlay windows and the fades between them.
pub struct DisplayOverlays {
    pub display: u32,
    slots: [Overlay; 2],
    pub fader: Fader,
}

impl DisplayOverlays {
    pub fn new(mtm: MainThreadMarker, screen: &Screen) -> Self {
        Self { display: screen.id, slots: [Overlay::new(mtm, screen), Overlay::new(mtm, screen)], fader: Fader::new() }
    }

    pub fn numbers(&self) -> [u64; 2] {
        [self.slots[0].number(), self.slots[1].number()]
    }

    /// Re-apply the backdrop values if macOS rebuilt the layer.
    pub fn ensure_effect(&self) {
        for o in &self.slots {
            o.ensure_effect();
        }
    }

    /// Draw the fader's state at `now`. `reorder`: also check placement
    /// against `stack` (after an observation); between observations, during
    /// a fade, only a window that is not on screen yet gets placed, since
    /// `stack` does not show our own latest moves. Returns whether a window
    /// moved.
    /// `mask`: the holes for the slot that follows the plan; a slot fading
    /// out keeps the holes it had. `reveal`: the pointer's position and
    /// the reach to every display's corners, if showing and hiding grow
    /// from the pointer instead of fading.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        now: f64,
        effect: &EffectParams,
        accent: Rgb,
        mask: &[MaskStep],
        reveal: Option<((f64, f64), f64)>,
        stack: &[u64],
        ours: &[u64],
        reorder: bool,
        front: Option<u64>,
    ) -> bool {
        let mut moved = false;
        for (o, v) in self.slots.iter().zip(self.fader.view(now)) {
            if v.level <= 0.0 {
                o.set_reveal(None);
                o.hide();
                continue;
            }
            // A slot fading out keeps the look it had, as it keeps its
            // holes: the curtain or a lock fades out as itself, not as the
            // weaker blur that follows it.
            let (effect, accent) = match o.look.get() {
                Some(look) if !v.tracks => look,
                _ => (*effect, accent),
            };
            let effect = &effect;
            o.set_effect(effect, accent);
            if v.tracks {
                o.set_mask(mask);
            }
            // A show or hide on its own sweeps from the pointer; a
            // crossfade between windows always fades.
            let sweep = reveal.filter(|_| v.alone && v.level < 1.0);
            // The shape before the alpha: a window coming on screen must
            // start faint or empty.
            match sweep {
                Some((origin, reach)) => {
                    let span = reach + REVEAL_FEATHER;
                    let (radius, inside) = if v.rising { (v.level * span, true) } else { ((1.0 - v.level) * span, false) };
                    o.set_reveal(Some(RevealCircle { origin, radius, reach, inside }));
                    o.set_alpha(effect.opacity);
                }
                None => {
                    o.set_reveal(None);
                    o.set_alpha(v.level * effect.opacity);
                }
            }
            if !o.is_visible() || (reorder && v.tracks) {
                moved |= o.place(v.below, stack, ours, front);
            }
        }
        moved
    }

    /// `Some(true)` if it shows on its display's current Space (it is in
    /// the on-screen window list), `Some(false)` if it shows on another
    /// Space, `None` if nothing shows. (`NSWindow.isOnActiveSpace` is no
    /// use here: it is false on every display but the focused one.)
    fn on_current_space(&self, on_screen: &[u64]) -> Option<bool> {
        let shown: Vec<&Overlay> = self.slots.iter().filter(|o| o.is_visible()).collect();
        (!shown.is_empty()).then(|| shown.iter().any(|o| on_screen.contains(&o.number())))
    }

    /// Bring an overlay on another Space up to date without moving it:
    /// new effect values, or ordered out if its fader says hidden.
    fn restyle(&self, now: f64, effect: &EffectParams, accent: Rgb) {
        for (o, v) in self.slots.iter().zip(self.fader.view(now)) {
            if v.level <= 0.0 {
                o.hide();
            } else if o.is_visible() {
                o.set_effect(effect, accent);
                o.set_alpha(v.level * effect.opacity);
            }
        }
    }

    pub fn close(&self) {
        for o in &self.slots {
            o.close();
        }
    }
}

/// A display's overlays: one pair for each Space they have been shown on.
/// Only the active Space's pair (`current`) follows the plan. The others
/// stay where they were, below their Space's front window, so going back
/// slides in a correct blur with no work from us. They are hidden when
/// the blur goes off, and reused once hidden.
pub struct DisplaySpaces {
    pub display: u32,
    screen: Screen,
    sets: Vec<DisplayOverlays>,
    current: usize,
}

impl DisplaySpaces {
    pub fn new(mtm: MainThreadMarker, screen: &Screen) -> Self {
        Self { display: screen.id, screen: screen.clone(), sets: vec![DisplayOverlays::new(mtm, screen)], current: 0 }
    }

    pub fn current(&self) -> &DisplayOverlays {
        &self.sets[self.current]
    }

    pub fn current_mut(&mut self) -> &mut DisplayOverlays {
        &mut self.sets[self.current]
    }

    pub fn numbers(&self) -> impl Iterator<Item = u64> + '_ {
        self.sets.iter().flat_map(DisplayOverlays::numbers)
    }

    pub fn ensure_effect(&self) {
        self.sets.iter().for_each(DisplayOverlays::ensure_effect);
    }

    /// After a Space change: take this Space's pair, or else a hidden one
    /// (it moves here when shown), or else a new one. Returns a note for
    /// the log when the pair changed.
    pub fn follow_space(&mut self, mtm: MainThreadMarker, now: f64, on_screen: &[u64]) -> Option<String> {
        let spaces: Vec<Option<bool>> = self.sets.iter().map(|s| s.on_current_space(on_screen)).collect();
        let here: Vec<usize> = (0..spaces.len()).filter(|&i| spaces[i] == Some(true)).collect();
        let pick = if here.contains(&self.current) {
            self.current
        } else if let Some(&i) = here.first() {
            i
        } else if let Some(i) = spaces.iter().position(Option::is_none) {
            i
        } else {
            self.sets.push(DisplayOverlays::new(mtm, &self.screen));
            self.sets.len() - 1
        };
        // Two pairs on one Space (a Space was removed and its windows moved
        // here): keep one.
        for &i in &here {
            if i != pick {
                self.sets[i].fader.set(Target::Hidden, now, 0.0);
            }
        }
        if pick == self.current {
            return None;
        }
        // The pair left behind stops where its fade was going.
        self.sets[self.current].fader.settle();
        let note = format!("pair {} → {} of {}", self.current, pick, self.sets.len());
        self.current = pick;
        if spaces.get(pick).copied().flatten().is_none() {
            // A hidden pair starts from nothing, whatever it showed before.
            self.sets[pick].fader = Fader::new();
        }
        Some(note)
    }

    /// A guest lock started or the desktop changed during one: the pairs
    /// left on other Spaces blur everything there (no holes for windows
    /// that were sharp when they were last drawn).
    pub fn blur_others(&self) {
        for (i, set) in self.sets.iter().enumerate() {
            if i != self.current {
                for o in set.slots.iter().filter(|o| o.is_visible()) {
                    o.set_mask(&[]);
                }
            }
        }
    }

    /// Hide the pairs on other Spaces (the blur is off or suspended).
    pub fn hide_others(&mut self, now: f64) {
        for (i, set) in self.sets.iter_mut().enumerate() {
            if i != self.current && set.fader.target() != Target::Hidden {
                set.fader.set(Target::Hidden, now, 0.0);
            }
        }
    }

    /// Bring the pairs on other Spaces up to date (effect, hiding).
    pub fn restyle_others(&self, now: f64, effect: &EffectParams, accent: Rgb) {
        for (i, set) in self.sets.iter().enumerate() {
            if i != self.current {
                set.restyle(now, effect, accent);
            }
        }
    }

    pub fn close(&self) {
        self.sets.iter().for_each(DisplayOverlays::close);
    }
}
