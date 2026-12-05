//! One overlay window per display (ADR-013): the system behind-window
//! material (ADR-004) with our radius and saturation on its backdrop layer
//! (S3), our own tint layer on top (ADR-014), placed at the normal window
//! level directly below a target window (ADR-003, S4). Each display has two,
//! so a change of window can crossfade (`focal_core::fade`).

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSNormalWindowLevel, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSNumber, NSPoint, NSRect, ns_string};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColor, CGColorSpace, CGImage, CGImageAlphaInfo,
};
use objc2_foundation::NSArray;
use objc2_quartz_core::{CAGradientLayer, CALayer, CATransaction};

use focal_core::color::Rgb;
use focal_core::settings::{Edge, Texture};
use focal_core::{EffectParams, Fader, GradientParams, texture};

use crate::displays::Screen;
use crate::windowlist::directly_below;

/// What we set on the backdrop layer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Backdrop {
    radius: f64,
    desaturate: f64,
    blur_free: bool,
}

pub struct EffectIvars {
    wanted: Cell<Option<Backdrop>>,
    /// The backdrop layer we last configured; macOS replaces it on
    /// appearance and material changes (S3).
    applied_to: Cell<usize>,
    /// Apple's saturation on the current backdrop (about 1.8–1.9), and the
    /// backdrop layer it was read from.
    stock_saturation: Cell<f64>,
    stock_from: Cell<usize>,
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
}

impl EffectView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(EffectIvars {
            wanted: Cell::new(None),
            applied_to: Cell::new(0),
            stock_saturation: Cell::new(1.8),
            stock_from: Cell::new(0),
            misses: Cell::new(0),
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setMaterial(NSVisualEffectMaterial::FullScreenUI);
        view.setState(NSVisualEffectState::Active);
        view
    }

    fn set_wanted(&self, b: Backdrop) {
        if self.ivars().wanted.get() != Some(b) {
            self.ivars().wanted.set(Some(b));
            self.ivars().applied_to.set(0);
        }
        self.ensure();
    }

    /// Re-apply our values if the backdrop layer is new or our values
    /// changed. Cheap when nothing changed (a pointer compare).
    fn ensure(&self) {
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
        let r = NSNumber::new_f64(radius);
        let s = NSNumber::new_f64(saturation);
        unsafe {
            let _: () = msg_send![&*backdrop, setValue: &*r, forKeyPath: ns_string!("filters.gaussianBlur.inputRadius")];
            let _: () = msg_send![&*backdrop, setValue: &*s, forKeyPath: ns_string!("filters.colorSaturate.inputAmount")];
        }
        CATransaction::commit();
        self.ivars().applied_to.set(ptr);
        log::debug!("backdrop {ptr:#x}: radius {radius:.1}, saturation {saturation:.2}, hidden {hide_backdrop}");
    }
}

pub struct Overlay {
    window: Retained<NSWindow>,
    effect: Retained<EffectView>,
    tint: Retained<NSView>,
    texture: Retained<NSView>,
    last_tint: Cell<Option<(Rgb, f64)>>,
    last_gradient: Cell<Option<Option<GradientParams>>>,
    last_texture: Cell<Option<(Texture, f64)>>,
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

fn as_object<T: objc2_core_foundation::Type>(cf: &objc2_core_foundation::CFRetained<T>) -> &AnyObject {
    // CF types are toll-free bridged objects.
    unsafe { &*(objc2_core_foundation::CFRetained::as_ptr(cf).as_ptr() as *const AnyObject) }
}

/// The blur's alpha mask for a gradient: deepest at `g.edge`. Layer
/// coordinates on macOS have their origin at the bottom left.
fn gradient_mask(g: &GradientParams, bounds: CGRect) -> Retained<CAGradientLayer> {
    let layer = CAGradientLayer::new();
    layer.setFrame(bounds);
    let stops = g.stops();
    let colors: Vec<_> = stops.iter().map(|(_, a)| CGColor::new_generic_gray(0.0, *a)).collect();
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
        window.setIgnoresMouseEvents(true);
        // Normal level: ordering relative to other apps' windows only works
        // within one level (S4).
        window.setLevel(NSNormalWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);
        let effect = EffectView::new(mtm, bounds);
        let tint = NSView::initWithFrame(mtm.alloc::<NSView>(), bounds);
        tint.setWantsLayer(true);
        tint.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        effect.addSubview(&tint);
        let texture = NSView::initWithFrame(mtm.alloc::<NSView>(), bounds);
        texture.setWantsLayer(true);
        effect.addSubview(&texture);
        window.setContentView(Some(&effect));
        Self {
            window,
            effect,
            tint,
            texture,
            last_tint: Cell::new(None),
            last_gradient: Cell::new(None),
            last_texture: Cell::new(None),
        }
    }

    pub fn number(&self) -> u64 {
        self.window.windowNumber() as u64
    }

    pub fn set_effect(&self, e: &EffectParams, accent: Rgb) {
        self.effect.set_wanted(Backdrop { radius: e.blur_radius, desaturate: e.desaturate, blur_free: e.blur_free });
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

    fn set_gradient(&self, g: Option<GradientParams>) {
        let Some(layer) = self.effect.layer() else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let mask = g.map(|g| gradient_mask(&g, layer.bounds()));
        unsafe { layer.setMask(mask.as_deref().map(|m| &**m)) };
        CATransaction::commit();
    }

    /// Cover the view with tiles of the texture image: one shared image, so
    /// a tile costs a layer, not memory. Pixel for pixel on this screen.
    fn set_texture(&self, t: Texture, alpha: f64, rebuild: bool) {
        let Some(root) = self.texture.layer() else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        root.setOpacity(alpha as f32);
        if rebuild {
            unsafe { root.setSublayers(None) };
            if let Some(img) = tile_image(t) {
                let scale = self.window.backingScaleFactor();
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

    /// Order directly below `below` (or behind every window when `None`),
    /// unless the stack shows it is already there. Returns whether it moved.
    pub fn place(&self, below: Option<u64>, stack: &[u64], ours: &[u64]) -> bool {
        let me = self.number();
        let visible = self.window.isVisible();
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
    pub fn draw(&self, now: f64, effect: &EffectParams, accent: Rgb, stack: &[u64], ours: &[u64], reorder: bool) -> bool {
        let mut moved = false;
        for (o, v) in self.slots.iter().zip(self.fader.view(now)) {
            if v.level <= 0.0 {
                o.hide();
                continue;
            }
            o.set_effect(effect, accent);
            // Alpha first: a window coming on screen must start faint.
            o.set_alpha(v.level * effect.opacity);
            if !o.is_visible() || (reorder && v.tracks) {
                moved |= o.place(v.below, stack, ours);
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
