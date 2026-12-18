//! Hidden parts on screen (`focal_core::hidden`): each box is a small
//! window of the look's blur, at the ordinary window level, ordered
//! directly above the window it covers with `orderWindow:relativeTo:`
//! (ADR-003's order-relative placement, S4; the blur itself sits directly
//! below a window the same way). So it is part of that window's place in
//! the stack: a window in front covers it, and it shows whether the blur
//! is on or off. Clicks pass through it.
//!
//! Like Guest Lock's click catchers over a browser's controls (`barrier`,
//! `page`), a patch follows its window from the window list: no
//! permission, but read, not pushed. Two ways:
//! - [`Patches::update`], from a whole look at the screen (`app` looks ten
//!   times a second while a window with hidden parts may show): which
//!   patches there are, where, and their place in the window order.
//! - [`Patches::track`], every display frame while a covered window moves:
//!   only the covered windows are looked up (`windowlist::frames_of`, a
//!   fraction of a whole look) and their patches moved at once, on the
//!   main thread, each where `focal_core::hidden::lead` says its window
//!   will be when the patch shows. It keeps the box's size: nothing
//!   stretches, and nothing trails behind.
//!
//! A box is drawn as one patch per display it reaches, as the blur is
//! one window per display (ADR-013): a window of ours that straddles two
//! displays jumps by the other display's origin for a frame. Every piece
//! is covered, even where "Displays have separate Spaces" shows a window
//! on one display only: which one can't be told from the window list
//! (while it is dragged across, both), and a patch too many hides nothing
//! that should show.
//!
//! A patch is on one Space, its window's: it slides away with it, and
//! Mission Control hides it (`Transient`). When its window leaves the
//! screen it is ordered out, unless it left with it for another Space.

use std::cell::Cell;
use std::collections::HashMap;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSNormalWindowLevel, NSView, NSWindow,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CACornerMask, CATransaction};

use focal_core::color::{Rgb, TintColor};
use focal_core::hidden::{self, Hidden, Motion};
use focal_core::settings::Texture;
use focal_core::{EffectParams, Rect, Snapshot};

use crate::displays::{self, Screen};
use crate::overlay::{Backdrop, EffectView, WINDOW_RADIUS, tile_texture};
use crate::windowlist::directly_above;

/// The most patches on screen at once: each is a window. Front windows
/// first; enough for every box of ten windows of an app that has as many
/// boxes as it can (`focal_core::hidden::MAX_PER_APP`).
const MAX_PATCHES: usize = 240;
/// How many windows are kept ready for the next patch.
const SPARE: usize = 8;
/// A patch's texture is laid out for its size rounded up to this (points).
const TEXTURE_STEP: f64 = 256.0;
/// "Show outlines": how thick a patch's outline is, in points.
const OUTLINE: f64 = 2.0;

/// One box over one window.
struct PatchWindow {
    window: Retained<NSWindow>,
    /// The content view: its layer rounds the corners that are the
    /// window's own, and draws the outline.
    root: Retained<NSView>,
    effect: Retained<EffectView>,
    tint: Retained<NSView>,
    texture: Retained<NSView>,
    /// The window it covers, which box of it, and on which display.
    target: u64,
    part: Hidden,
    display: u32,
    /// Where it was last put (CoreGraphics coordinates).
    frame: Cell<Option<Rect>>,
    tinted: Cell<Option<(Rgb, f64)>>,
    /// The texture drawn, and the size its tiles cover.
    textured: Cell<Option<(Texture, f64, f64)>>,
    texture_alpha: Cell<Option<f64>>,
    corners: Cell<Option<CACornerMask>>,
    outlined: Cell<Option<(bool, Rgb)>>,
}

impl PatchWindow {
    fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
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
        // In place at once, like the blur: it must never grow into view
        // over what it hides.
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        // What is under it stays usable: it only can't be read.
        window.setIgnoresMouseEvents(true);
        // Scenery to VoiceOver, as the blur is: the window under it reads
        // as it always does.
        window.setAccessibilityElement(false);
        // Always in screenshots, recordings and shares, whatever the
        // blur's setting says (`capture`): what it hides stays private in
        // them too.
        // The ordinary level: ordering against another app's window only
        // works within one level (S4).
        window.setLevel(NSNormalWindowLevel);
        // On its window's Space only, and moved to the active one when it
        // is ordered again there (its window was moved). Transient: Mission
        // Control and Show Desktop hide it with their own animation, where
        // it would otherwise stay put over windows that have moved (S11).
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        let fill = NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable;
        let root = NSView::initWithFrame(mtm.alloc::<NSView>(), frame);
        root.setWantsLayer(true);
        root.setAccessibilityElement(false);
        if let Some(layer) = root.layer() {
            layer.setMasksToBounds(true);
        }
        let effect = EffectView::new(mtm, frame);
        effect.setAutoresizingMask(fill);
        effect.setAccessibilityElement(false);
        let tint = NSView::initWithFrame(mtm.alloc::<NSView>(), frame);
        tint.setWantsLayer(true);
        tint.setAutoresizingMask(fill);
        effect.addSubview(&tint);
        let texture = NSView::initWithFrame(mtm.alloc::<NSView>(), frame);
        texture.setWantsLayer(true);
        texture.setAutoresizingMask(fill);
        effect.addSubview(&texture);
        root.addSubview(&effect);
        window.setContentView(Some(&root));
        Self {
            window,
            root,
            effect,
            tint,
            texture,
            target: 0,
            part: Hidden::default(),
            display: 0,
            frame: Cell::new(None),
            tinted: Cell::new(None),
            textured: Cell::new(None),
            texture_alpha: Cell::new(None),
            corners: Cell::new(None),
            outlined: Cell::new(None),
        }
    }

    fn number(&self) -> u64 {
        self.window.windowNumber() as u64
    }

    /// Put it at `rect` over a window at `over` (CoreGraphics
    /// coordinates), looking like `effect`.
    fn show(&self, screen: &Screen, rect: Rect, over: Rect, effect: &EffectParams, accent: Rgb, outlines: bool) {
        self.move_to(screen, rect, over);
        self.effect.set_wanted(Backdrop { radius: effect.blur_radius, desaturate: effect.desaturate, blur_free: effect.blur_free, gradient: None });
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let color = match effect.tint {
            TintColor::Accent => accent,
            TintColor::Rgb(c) => c,
        };
        if self.tinted.get() != Some((color, effect.tint_alpha)) {
            self.tinted.set(Some((color, effect.tint_alpha)));
            let ns = NSColor::colorWithSRGBRed_green_blue_alpha(color.r, color.g, color.b, effect.tint_alpha);
            if let Some(layer) = self.tint.layer() {
                layer.setBackgroundColor(Some(&ns.CGColor()));
            }
        }
        if let Some(layer) = self.texture.layer() {
            if self.texture_alpha.get() != Some(effect.texture_alpha) {
                self.texture_alpha.set(Some(effect.texture_alpha));
                layer.setOpacity(effect.texture_alpha as f32);
            }
            // Tiles for the size it is: again when the texture changes, or
            // the patch outgrows them. Laid out a size step larger than
            // needed, so a window resized by dragging doesn't lay them out
            // again at every step.
            let covered = self.textured.get().is_some_and(|(t, w, h)| t == effect.texture && w >= rect.w && h >= rect.h);
            if !covered {
                let step = |v: f64| (v / TEXTURE_STEP).ceil().max(1.0) * TEXTURE_STEP;
                let bounds = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(step(rect.w), step(rect.h)));
                self.texture.setFrame(bounds);
                layer.setBounds(bounds);
                tile_texture(&layer, effect.texture, self.window.backingScaleFactor());
                self.textured.set(Some((effect.texture, bounds.size.width, bounds.size.height)));
            }
        }
        if self.outlined.get() != Some((outlines, accent))
            && let Some(layer) = self.root.layer()
        {
            self.outlined.set(Some((outlines, accent)));
            layer.setBorderWidth(if outlines { OUTLINE } else { 0.0 });
            let edge = NSColor::colorWithSRGBRed_green_blue_alpha(accent.r, accent.g, accent.b, 1.0);
            layer.setBorderColor(Some(&edge.CGColor()));
        }
        CATransaction::commit();
    }

    /// Put it at `rect` over a window at `over` (CoreGraphics
    /// coordinates), as it looks now: all a window on the move needs.
    fn move_to(&self, screen: &Screen, rect: Rect, over: Rect) {
        if self.frame.get() != Some(rect) {
            // Not drawn again here: a move needs no drawing, and a resize
            // is drawn with the next frame anyway. Drawing at once made
            // each step of a drag wait for the blur to render.
            self.window.setFrame_display(displays::to_cocoa(screen, rect), false);
            self.frame.set(Some(rect));
        }
        // A box in a corner of its window is rounded as the window is,
        // so no blur shows past the window's own corner.
        let corners = shared_corners(rect, over);
        if self.corners.get() != Some(corners)
            && let Some(layer) = self.root.layer()
        {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            self.corners.set(Some(corners));
            layer.setMaskedCorners(corners);
            layer.setCornerRadius(if corners.0 == 0 { 0.0 } else { WINDOW_RADIUS.min(rect.w / 2.0).min(rect.h / 2.0) });
            CATransaction::commit();
        }
    }

    /// Order it directly above its window, unless the stack shows it is
    /// there already. Returns whether it moved.
    fn place(&self, stack: &[u64], ours: &[u64]) -> bool {
        if self.window.isVisible() && directly_above(stack, self.target, self.number(), ours) {
            return false;
        }
        self.window.orderWindow_relativeTo(NSWindowOrderingMode::Above, self.target as isize);
        true
    }

    fn hide(&self) {
        if self.window.isVisible() {
            self.window.orderOut(None);
        }
        // Shown again, it is put and ordered afresh.
        self.frame.set(None);
    }

    fn close(&self) {
        self.window.orderOut(None);
        self.window.close();
    }
}

/// The corners of `rect` that are corners of the window at `over` (both
/// CoreGraphics coordinates, y down), as a layer's (y up).
fn shared_corners(rect: Rect, over: Rect) -> CACornerMask {
    const SLACK: f64 = 0.5;
    let near = |a: f64, b: f64| (a - b).abs() <= SLACK;
    let (left, right) = (near(rect.x, over.x), near(rect.x + rect.w, over.x + over.w));
    let (top, bottom) = (near(rect.y, over.y), near(rect.y + rect.h, over.y + over.h));
    let mut mask = CACornerMask(0);
    for (shared, corner) in [
        (left && top, CACornerMask::LayerMinXMaxYCorner),
        (right && top, CACornerMask::LayerMaxXMaxYCorner),
        (left && bottom, CACornerMask::LayerMinXMinYCorner),
        (right && bottom, CACornerMask::LayerMaxXMinYCorner),
    ] {
        if shared {
            mask |= corner;
        }
    }
    mask
}

/// What [`Patches::track`] saw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tracked {
    /// A covered window moved or changed size.
    pub moved: bool,
    /// A whole look at the screen is needed.
    pub needs_look: bool,
}

/// Every hidden part on screen.
pub struct Patches {
    /// Over windows on screen now.
    live: Vec<PatchWindow>,
    /// Still showing, on another Space with their windows.
    parked: Vec<PatchWindow>,
    /// Ordered out, ready for the next box.
    spare: Vec<PatchWindow>,
    /// How each covered window is moving, to lead a moving one.
    motions: HashMap<u64, Motion>,
    /// "Show outlines" in More settings: each patch is outlined.
    outlines: bool,
    /// When a covered window last moved (the adapter's clock).
    moved_at: f64,
    /// The cap on patches was reached, and said.
    capped: bool,
}

impl Patches {
    pub fn new() -> Self {
        Self { live: Vec::new(), parked: Vec::new(), spare: Vec::new(), motions: HashMap::new(), outlines: false, moved_at: f64::NEG_INFINITY, capped: false }
    }

    /// Whether a window with hidden parts is on screen.
    pub fn showing(&self) -> bool {
        !self.live.is_empty()
    }

    /// When a covered window last moved or changed size.
    pub fn moved_at(&self) -> f64 {
        self.moved_at
    }

    pub fn outlines(&self) -> bool {
        self.outlines
    }

    pub fn set_outlines(&mut self, on: bool) {
        self.outlines = on;
    }

    /// The window numbers of the patches that show, here or on another
    /// Space: they are ours, wherever another of Focal's windows checks
    /// its own place in the stack.
    pub fn numbers(&self) -> impl Iterator<Item = u64> + '_ {
        self.live.iter().chain(&self.parked).map(PatchWindow::number)
    }

    /// The windows whose patches wait with them on another Space: the
    /// caller asks whether they still exist (`forget`).
    pub fn parked_targets(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.parked.iter().map(|p| p.target).collect();
        ids.dedup();
        ids
    }

    /// These windows closed while out of sight: their patches go.
    pub fn forget(&mut self, closed: &[u64]) {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.parked).into_iter().partition(|p| closed.contains(&p.target));
        self.parked = kept;
        for p in gone {
            self.retire(p);
        }
    }

    /// Re-apply the backdrop values if macOS rebuilt a patch's layer.
    pub fn ensure_effect(&self) {
        for p in self.live.iter().chain(&self.parked) {
            p.effect.ensure();
        }
    }

    fn retire(&mut self, p: PatchWindow) {
        p.hide();
        if self.spare.len() < SPARE {
            self.spare.push(p);
        } else {
            p.close();
        }
    }

    /// Cover what `hidden` says for `snapshot`: a patch over each box of
    /// each window on screen, directly above that window in `stack` (the
    /// window list's order, ours included). `effect` is the look as a
    /// hidden part draws it (`focal_core::hidden::effect`). `observed`:
    /// when `snapshot` was read. While [`track`](Self::track) follows a
    /// moving window, its readings are newer than a whole look, which
    /// takes a while to come back: those stand, and the patch is never put
    /// back where the window was.
    #[allow(clippy::too_many_arguments)] // one observation, piece by piece
    pub fn update(
        &mut self,
        mtm: MainThreadMarker,
        screens: &[Screen],
        snapshot: &Snapshot,
        hidden: &[Hidden],
        stack: &[u64],
        effect: &EffectParams,
        accent: Rgb,
        observed: f64,
        now: f64,
    ) {
        let wanted = hidden::patches(snapshot, hidden);
        // Any screen places a rectangle: both coordinate spaces are global.
        let Some(screen) = screens.first() else { return };
        // How each covered window is moving, from this look at it.
        let mut motions: HashMap<u64, Motion> = HashMap::new();
        for w in snapshot.windows.iter().filter(|w| wanted.iter().any(|p| p.window == w.id)) {
            let mut motion = self.motions.get(&w.id).copied().unwrap_or_else(|| Motion::new(w.frame, observed));
            if motion.look(w.frame, observed) {
                self.moved_at = now;
            }
            motions.insert(w.id, motion);
        }
        self.motions = motions;
        let before = self.live.len();
        let mut old: Vec<PatchWindow> = std::mem::take(&mut self.live);
        old.append(&mut self.parked);
        let mut live = Vec::with_capacity(wanted.len());
        'boxes: for p in &wanted {
            let (Some(part), Some(motion)) = (hidden.get(p.entry), self.motions.get(&p.window)) else { continue };
            // A window on the move is covered ahead of itself (`hidden::lead`).
            let over = motion.frame();
            let rect = hidden::lead(part, motion, now).unwrap_or(p.rect);
            for (display, piece) in hidden::per_display(rect, &snapshot.displays) {
                if live.len() >= MAX_PATCHES {
                    // Said once, not at every look.
                    if !std::mem::replace(&mut self.capped, true) {
                        log::warn!("hidden parts: more than {MAX_PATCHES} patches on screen; the windows furthest back go without");
                    }
                    break 'boxes;
                }
                let patch = match old.iter().position(|o| o.target == p.window && o.display == display && o.part == *part) {
                    Some(i) => old.swap_remove(i),
                    None => {
                        let mut made = self.spare.pop().unwrap_or_else(|| PatchWindow::new(mtm));
                        made.target = p.window;
                        made.part = part.clone();
                        made.display = display;
                        made
                    }
                };
                patch.show(screen, piece, over, effect, accent, self.outlines);
                live.push(patch);
            }
        }
        let ours: Vec<u64> = live.iter().map(PatchWindow::number).collect();
        let moved = live.iter().filter(|p| p.place(stack, &ours)).count();
        if moved > 0 {
            log::debug!("hidden parts: {moved} of {} ordered above their windows", live.len());
        }
        if live.len() != before {
            log::debug!("hidden parts: {} on screen", live.len());
        }
        self.live = live;
        for p in old {
            // Its window is off the screen. If the patch is too (it still
            // shows, but not here), both are on another Space: it waits
            // there, over its window. Otherwise the window was minimised,
            // hidden or closed, or the box was removed: it goes.
            let away = p.window.isVisible() && !stack.contains(&p.number()) && !stack.contains(&p.target);
            if away && hidden.contains(&p.part) {
                self.parked.push(p);
            } else {
                self.retire(p);
            }
        }
    }

    /// Every display frame while a covered window moves: look up only the
    /// covered windows, and move each patch to where its window will be
    /// when it shows (`focal_core::hidden::lead`). `displays` cut a box
    /// into one piece per display. Returns what was seen: whether any
    /// covered window moved, and whether a whole look is needed (a window
    /// went, or a box now reaches a display it had no piece on, or left
    /// one): `update` makes and retires patches; this only moves them.
    pub fn track(&mut self, screens: &[Screen], displays: &[focal_core::Display], now: f64) -> Tracked {
        let mut seen = Tracked::default();
        let Some(screen) = screens.first() else { return seen };
        let mut targets: Vec<u64> = self.live.iter().map(|p| p.target).collect();
        targets.sort_unstable();
        targets.dedup();
        let frames = crate::windowlist::frames_of(&targets);
        for id in &targets {
            let Some((_, frame)) = frames.iter().find(|(f, _)| f == id) else {
                // Minimised, hidden, closed, or off to another Space.
                seen.needs_look = true;
                continue;
            };
            let motion = self.motions.entry(*id).or_insert_with(|| Motion::new(*frame, now));
            if motion.look(*frame, now) {
                seen.moved = true;
                self.moved_at = now;
            }
        }
        for p in &self.live {
            let Some(motion) = self.motions.get(&p.target) else { continue };
            if !frames.iter().any(|(f, _)| *f == p.target) {
                continue;
            }
            let Some(rect) = hidden::lead(&p.part, motion, now) else {
                p.hide();
                seen.needs_look = true;
                continue;
            };
            let pieces = hidden::per_display(rect, displays);
            match pieces.iter().find(|(d, _)| *d == p.display) {
                Some((_, piece)) => p.move_to(screen, *piece, motion.frame()),
                // The box has left this display: its piece goes now, and
                // the look tidies up.
                None => {
                    p.hide();
                    seen.needs_look = true;
                }
            }
            // A display the box reaches with no piece of it there yet.
            let have = |d: u32| self.live.iter().any(|o| o.target == p.target && o.part == p.part && o.display == d);
            if pieces.iter().any(|(d, _)| !have(*d)) {
                seen.needs_look = true;
            }
        }
        seen
    }

    /// The displays changed: where a patch is on screen is worked out
    /// afresh at the next look.
    pub fn displays_changed(&self) {
        for p in self.live.iter().chain(&self.parked) {
            p.frame.set(None);
        }
    }

    /// Take every patch off the screen (Focal is quitting).
    pub fn close(&mut self) {
        for p in self.live.drain(..).chain(self.parked.drain(..)).chain(self.spare.drain(..)) {
            p.close();
        }
        self.motions.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_in_a_windows_corner_is_rounded_with_it() {
        let over = Rect::new(100.0, 50.0, 1200.0, 900.0);
        // The whole left edge: both left corners (a layer's y runs up).
        let sidebar = Rect::new(100.0, 50.0, 260.0, 900.0);
        assert_eq!(shared_corners(sidebar, over), CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMinXMinYCorner);
        // The bottom right corner only.
        let badge = Rect::new(1100.0, 900.0, 200.0, 50.0);
        assert_eq!(shared_corners(badge, over), CACornerMask::LayerMaxXMinYCorner);
        // Inside the window: square.
        assert_eq!(shared_corners(Rect::new(400.0, 300.0, 200.0, 100.0), over), CACornerMask(0));
        // The whole window: all four.
        assert_eq!(shared_corners(over, over).0.count_ones(), 4);
    }
}
