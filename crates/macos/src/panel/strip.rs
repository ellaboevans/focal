//! The app strip (ADR-035): a small glass bar on the blur that lists the
//! apps behind it, each a button that brings its app forward. It shares
//! the panel's glass, tiles and colours.
//!
//! Changes move (`Motion`): the glass grows from a dot and shrinks back
//! to one, chips glide to new places, new ones rise in and old ones float
//! off. Reduce Motion skips straight to the end.
//!
//! Its window sits at the normal level directly below the window in use,
//! on top of the overlay, so it is part of the blur and never covers that
//! window. Like the panel it is non-activating, and it cannot become key:
//! a click on it never takes focus from the user's app (ADR-033).

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSFontWeightMedium, NSFontWeightSemibold, NSGlassEffectView, NSImageView,
    NSNormalWindowLevel, NSPanel, NSRunningApplication, NSTextAlignment, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    NSWindowOrderingMode, NSWindowStyleMask,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSTimer, ns_string};
use objc2_quartz_core::CATransaction;

use super::{Content, Palette, Target, ax, ease, is_dark, label, paint_tile, rect, ticker, tile};
use crate::windowlist::directly_below;

/// An app behind the blur, as the strip shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct StripEntry {
    pub pid: i32,
    pub name: String,
    /// How many of its windows are behind the blur.
    pub windows: usize,
}

/// The glass bar's height; its width follows its apps.
const HEIGHT: CGFloat = 36.0;
/// Clear space round the glass inside the window, for the glass's own
/// soft shadow (as round the panel).
const MARGIN: CGFloat = 16.0;
const PAD: CGFloat = 4.0;
const GAP: CGFloat = 3.0;
const CHIP: CGFloat = HEIGHT - 2.0 * PAD;
const ICON: CGFloat = 18.0;
/// Longer names are cut short with an ellipsis.
const NAME_MAX: CGFloat = 110.0;
const BADGE: CGFloat = 16.0;
/// More apps than this are counted, not listed ("+3").
const MAX_APPS: usize = 6;

define_class!(
    /// A panel that never becomes key: the window in use keeps the keyboard.
    #[unsafe(super(NSPanel, objc2_app_kit::NSWindow, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalStrip"]
    struct StripWindow;

    impl StripWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }

        /// Stay where it is put: AppKit would push a window that starts
        /// in the menu bar's strip (the clear margin does) down below it.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain(&self, frame: NSRect, _screen: Option<&objc2_app_kit::NSScreen>) -> NSRect {
            frame
        }
    }
);

/// The glass when it is as small as it gets: a dot it grows from and
/// shrinks back to. Glass can't fade (below full opacity it loses its
/// blur, see `Fade` in the panel), so it changes size instead.
const DOT: CGFloat = 10.0;
/// How far new chips rise into place, and leaving ones float off.
const RISE: CGFloat = 7.0;
const FLOAT: CGFloat = -6.0;
/// How long a chip stays lit after it is clicked, if its app has not
/// come forward by then.
const CHOSEN_TIME: f64 = 1.2;
/// The key of the "+3" item.
const MORE: i32 = -1;

/// The motion curves, as `t` (0 to 1) to progress.
#[derive(Clone, Copy)]
enum Curve {
    /// Glides and settles (the panel's curve).
    Smooth,
    /// Settles a little past the end, then back: about 4% of the way.
    Spring,
    /// Gathers speed as it goes.
    Away,
}

impl Curve {
    fn at(self, t: f64) -> f64 {
        match self {
            Curve::Smooth => ease(t),
            // An ease-out with overshoot: 1 + 2u³ + u², u = t − 1.
            Curve::Spring => {
                let u = t - 1.0;
                1.0 + 2.0 * u * u * u + u * u
            }
            Curve::Away => t * t,
        }
    }
}

/// One change of a value, from `t0` to `t1` seconds into a motion.
#[derive(Clone, Copy)]
struct Seg {
    t0: f64,
    t1: f64,
    from: f64,
    to: f64,
    curve: Curve,
}

impl Seg {
    fn progress(&self, s: f64) -> f64 {
        if s <= self.t0 {
            0.0
        } else if s >= self.t1 {
            1.0
        } else {
            self.curve.at((s - self.t0) / (self.t1 - self.t0))
        }
    }

    fn value(&self, s: f64) -> f64 {
        self.from + (self.to - self.from) * self.progress(s)
    }
}

/// A value made of segments one after another: before the first it is
/// the first's start, after one ends it is that one's end.
fn value(segs: &[Seg], s: f64) -> f64 {
    let mut v = segs.first().map_or(0.0, |g| g.from);
    for g in segs {
        if s >= g.t0 {
            v = g.value(s);
        }
    }
    v
}

/// A chip moving within the glass. `x` is measured from the glass's
/// centre, so chips stay centred while the glass grows or shrinks; `y`
/// is an offset from the middle.
struct Track {
    view: Retained<NSView>,
    width: (CGFloat, CGFloat),
    x: (CGFloat, CGFloat),
    y: (CGFloat, CGFloat),
    alpha: (CGFloat, CGFloat),
    t0: f64,
    t1: f64,
    curve: Curve,
}

/// Everything that moves in one change of the strip, stepped at display
/// rate by the panel's `ticker`. Only frames and alpha change: no layout,
/// no drawing, so a step costs a few property sets on a handful of
/// layer-backed views, and nothing runs between motions.
struct Motion {
    window: Retained<NSPanel>,
    glass: Retained<NSView>,
    glass_fx: Option<Retained<NSGlassEffectView>>,
    content: Retained<Content>,
    duration: f64,
    width: Vec<Seg>,
    height: Vec<Seg>,
    tracks: Vec<Track>,
    /// Move the window here (its origin) this many seconds in: the strip
    /// shrinks away at one place and grows at the other.
    relocate: Option<(f64, NSPoint)>,
    relocated: Cell<bool>,
    /// The window's frame once it is over: just round the glass again.
    end_frame: NSRect,
    hide_at_end: bool,
    remove_at_end: Vec<Retained<NSView>>,
    done: Cell<bool>,
}

impl Motion {
    fn new(strip: &Strip, duration: f64, end_frame: NSRect) -> Self {
        Motion {
            window: strip.window.clone(),
            glass: strip.glass.clone(),
            glass_fx: strip.glass_fx.clone(),
            content: strip.content.clone(),
            duration,
            width: Vec::new(),
            height: Vec::new(),
            tracks: Vec::new(),
            relocate: None,
            relocated: Cell::new(false),
            end_frame,
            hide_at_end: false,
            remove_at_end: Vec::new(),
            done: Cell::new(false),
        }
    }

    /// Draw the motion at `t` (0 to 1); true once it is over.
    fn step(&self, t: f64) -> bool {
        if self.done.get() {
            return true;
        }
        let t = t.clamp(0.0, 1.0);
        let s = t * self.duration;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if let Some((at, origin)) = self.relocate
            && s >= at
            && !self.relocated.replace(true)
        {
            self.window.setFrameOrigin(origin);
        }
        if t >= 1.0 && !self.hide_at_end {
            self.window.setFrame_display(self.end_frame, false);
        }
        let w = value(&self.width, s).max(0.0);
        let h = value(&self.height, s).max(0.0);
        let room = self.window.frame().size.width;
        self.glass.setFrame(rect((room - w) / 2.0, MARGIN + (HEIGHT - h) / 2.0, w, h));
        let radius = w.min(h) / 2.0;
        match &self.glass_fx {
            Some(fx) => fx.setCornerRadius(radius),
            None => {
                if let Some(layer) = self.glass.layer() {
                    layer.setCornerRadius(radius);
                }
            }
        }
        self.content.setFrame(rect(0.0, 0.0, w, h));
        if let Some(layer) = self.content.layer() {
            layer.setCornerRadius(radius);
        }
        for tr in &self.tracks {
            // A track takes its view over when it starts: until then the
            // view is still fading out at its old place (see `show`), or
            // waiting unseen.
            if s < tr.t0 && tr.t0 > 0.0 {
                continue;
            }
            let p = if s >= tr.t1 {
                1.0
            } else {
                tr.curve.at((s - tr.t0) / (tr.t1 - tr.t0))
            };
            let mix = |(a, b): (CGFloat, CGFloat)| a + (b - a) * p;
            let cw = mix(tr.width);
            tr.view.setFrame(rect(w / 2.0 + mix(tr.x), (h - CHIP) / 2.0 + mix(tr.y), cw, CHIP));
            tr.view.setAlphaValue(mix(tr.alpha).clamp(0.0, 1.0));
        }
        if t >= 1.0 {
            for v in &self.remove_at_end {
                v.removeFromSuperview();
            }
            if self.hide_at_end {
                self.window.orderOut(None);
            }
            self.done.set(true);
        }
        CATransaction::commit();
        t >= 1.0
    }
}

/// A chip (or the "+3") in the strip.
struct Item {
    /// The app's process, or `MORE`.
    key: i32,
    /// What it shows; when this changes, a new view replaces the old one.
    sig: String,
    view: Retained<NSView>,
    width: CGFloat,
}

pub struct Strip {
    mtm: MainThreadMarker,
    window: Retained<NSPanel>,
    glass: Retained<NSView>,
    /// The glass, when it is Liquid Glass: its corners are set on it.
    glass_fx: Option<Retained<NSGlassEffectView>>,
    content: Retained<Content>,
    target: Retained<Target>,
    /// What the strip shows, or is on its way to showing, in order.
    items: Vec<Item>,
    /// Views fading out; each goes once its motion ends.
    leaving: Vec<Retained<NSView>>,
    /// The next layout, from `prepare`, and its width: `show` puts it on
    /// screen.
    next: Option<(Vec<Item>, CGFloat)>,
    /// The glass's width once the motion in progress ends.
    width: CGFloat,
    /// Where the glass is going (AppKit screen coordinates), or `None`
    /// while it is hidden or on its way out.
    at: Option<NSRect>,
    motion: Option<(Retained<NSTimer>, Rc<Motion>)>,
    /// The look the chips were drawn in: dark mode, more contrast.
    look: Option<(bool, bool)>,
    /// The app last clicked, and when.
    chosen: Option<(i32, Instant)>,
}

impl Strip {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = rect(0.0, 0.0, 200.0 + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN);
        let window: Retained<StripWindow> = unsafe {
            msg_send![
                super(mtm.alloc::<StripWindow>().set_ivars(())),
                initWithContentRect: frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        let window = Retained::into_super(window);
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        // Focal is never the active app: a panel hides itself otherwise.
        window.setHidesOnDeactivate(false);
        window.setBecomesKeyOnlyIfNeeded(true);
        // The overlay's level and Space rules (ADR-003): it is ordered
        // among other apps' windows, and belongs to one Space at a time.
        window.setFloatingPanel(false);
        window.setLevel(NSNormalWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setTitle(ns_string!("Apps behind the blur"));
        // In captures or not, with the blur it sits on (ADR-027).
        crate::capture::mark(&window);

        let glass_frame = rect(MARGIN, MARGIN, DOT, DOT);
        let content: Retained<Content> =
            unsafe { msg_send![super(mtm.alloc::<Content>().set_ivars(())), initWithFrame: rect(0.0, 0.0, DOT, DOT)] };
        // Chips are clipped to the glass's shape while it grows past them.
        content.setWantsLayer(true);
        if let Some(layer) = content.layer() {
            layer.setMasksToBounds(true);
        }
        let (glass, glass_fx): (Retained<NSView>, _) = if AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass = NSGlassEffectView::initWithFrame(mtm.alloc(), glass_frame);
            glass.setCornerRadius(DOT / 2.0);
            glass.setContentView(Some(&content));
            (Retained::into_super(glass.clone()), Some(glass))
        } else {
            let fx = NSVisualEffectView::initWithFrame(mtm.alloc(), glass_frame);
            fx.setMaterial(NSVisualEffectMaterial::Popover);
            fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            fx.setState(NSVisualEffectState::Active);
            fx.setWantsLayer(true);
            if let Some(layer) = fx.layer() {
                layer.setCornerRadius(DOT / 2.0);
                layer.setMasksToBounds(true);
            }
            fx.addSubview(&content);
            (Retained::into_super(fx), None)
        };
        if let Some(root) = window.contentView() {
            root.addSubview(&glass);
        }
        Self {
            mtm,
            window,
            glass,
            glass_fx,
            content,
            target: Target::new(mtm),
            items: Vec::new(),
            leaving: Vec::new(),
            next: None,
            width: 0.0,
            at: None,
            motion: None,
            look: None,
            chosen: None,
        }
    }

    pub fn number(&self) -> u64 {
        self.window.windowNumber() as u64
    }

    /// Mark the strip as captured or not, after the answer changed
    /// (`capture`).
    pub fn recapture(&self) {
        crate::capture::mark(&self.window);
    }

    /// Whether light or dark mode, or the contrast setting, changed since
    /// the chips were drawn.
    pub fn look_changed(&self) -> bool {
        self.look.is_some_and(|look| look != (is_dark(self.mtm), ax::more_contrast()))
    }

    /// Whether a clicked chip is still lit after its time: the strip should
    /// be laid out again to dim it.
    pub fn stale(&self) -> bool {
        self.chosen.is_some_and(|(pid, at)| {
            at.elapsed().as_secs_f64() >= CHOSEN_TIME && self.items.iter().any(|i| i.key == pid && i.sig.ends_with(LIT))
        })
    }

    /// Lay out `apps` (never empty) for the next `show`, and return the
    /// glass's size. Chips that show the same as before are kept, so they
    /// can glide to their new places.
    pub fn prepare(&mut self, apps: &[StripEntry]) -> (CGFloat, CGFloat) {
        let look = (is_dark(self.mtm), ax::more_contrast());
        let relook = self.look != Some(look);
        self.look = Some(look);
        let p = Palette::new(look.0, look.1);
        if self.chosen.is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= CHOSEN_TIME) {
            self.chosen = None;
        }
        let lit = self.chosen.map(|(pid, _)| pid);
        let mut wanted: Vec<(i32, String)> = apps
            .iter()
            .take(MAX_APPS)
            .map(|a| (a.pid, format!("{}\u{1}{}{}", a.name, a.windows, if lit == Some(a.pid) { LIT } else { "" })))
            .collect();
        if apps.len() > MAX_APPS {
            let rest: Vec<&str> = apps[MAX_APPS..].iter().map(|a| a.name.as_str()).collect();
            wanted.push((MORE, rest.join("\u{1}")));
        }
        let mut items = Vec::new();
        for (key, sig) in wanted {
            let reuse = (!relook).then(|| self.items.iter().find(|i| i.key == key && i.sig == sig)).flatten();
            let (view, width) = match reuse {
                Some(i) => (i.view.clone(), i.width),
                None if key == MORE => more_view(self.mtm, &apps[MAX_APPS..], &p),
                None => {
                    let app = apps.iter().find(|a| a.pid == key).expect("listed");
                    chip_view(self.mtm, &self.target, app, lit == Some(key), &p)
                }
            };
            items.push(Item { key, sig, view, width });
        }
        let width = PAD + items.iter().map(|i| i.width).sum::<CGFloat>() + GAP * (items.len().saturating_sub(1)) as CGFloat + PAD;
        self.next = Some((items, width));
        (width, HEIGHT)
    }

    /// Show the layout from `prepare` with the glass at `frame` (AppKit
    /// screen coordinates, the size `prepare` returned), moving from
    /// whatever shows now.
    pub fn show(&mut self, frame: NSRect) {
        let Some((items, width)) = self.next.take() else { return };
        let visible = self.window.isVisible();
        // Same centre and height: the strip is where it was, even if an
        // app joining or leaving changed its width.
        let here = self.at.is_some_and(|at| near(centre(at), centre(frame)));
        let unchanged = items.len() == self.items.len()
            && items.iter().zip(&self.items).all(|(a, b)| same(&a.view, &b.view));
        if visible && here && unchanged && (width - self.width).abs() < 0.5 && !self.moving() {
            return;
        }
        self.stop();
        // Where each chip goes, from the glass's centre.
        let mut x = -width / 2.0 + PAD;
        let mut goal = Vec::new();
        for i in &items {
            goal.push(x);
            x += i.width + GAP;
        }
        let shown: Vec<Retained<NSView>> = self.items.iter().map(|i| i.view.clone()).collect();
        let kept = |v: &Retained<NSView>| items.iter().any(|i| same(&i.view, v));
        let leaving: Vec<Retained<NSView>> = shown.iter().filter(|v| !kept(v)).cloned().collect();
        for v in &leaving {
            retire(v);
        }
        self.leaving.retain(|v| unsafe { v.superview() }.is_some());
        self.leaving.extend(leaving);
        let (gw, gh) = if visible { (self.glass.frame().size.width, self.glass.frame().size.height) } else { (DOT, DOT) };
        let centre = |r: NSRect| NSPoint::new(r.origin.x + r.size.width / 2.0, r.origin.y);
        let to = centre(frame);
        let window_at = |c: NSPoint, room: CGFloat| {
            NSRect::new(NSPoint::new(c.x - room / 2.0 - MARGIN, c.y - MARGIN), NSSize::new(room + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN))
        };
        let end_frame = window_at(to, width);
        let relocating = visible && !here;
        // Room for the glass at its widest, overshoot included.
        let room = gw.max(width) + (width - gw).abs() * 0.05 + 4.0;
        let mut m = Motion::new(self, 0.0, end_frame);

        if !visible {
            // Hidden: start as a dot where the strip goes. The window is
            // shown (ordered in) after this, already drawn as a dot.
            self.window.setFrame_display(window_at(to, room), false);
            m.duration = appear(&mut m, 0.0, DOT, DOT, width, &items, &goal);
            for i in &items {
                i.view.setAlphaValue(0.0);
                self.content.addSubview(&i.view);
            }
        } else if relocating {
            // Shrink away here, grow there.
            let room = gw.max(width) * 1.05 + 4.0;
            let from = self.window.frame();
            let from_centre = NSPoint::new(from.origin.x + from.size.width / 2.0, from.origin.y + MARGIN);
            self.window.setFrame_display(window_at(from_centre, room), false);
            let away = vanish(&mut m, 0.0, gw, gh, shown.iter().chain(&self.leaving));
            m.relocate = Some((away, window_at(to, room).origin));
            m.duration = appear(&mut m, away, DOT, DOT, width, &items, &goal);
            m.remove_at_end.extend(shown.iter().filter(|v| !kept(v)).cloned());
            // Chips kept from before fade out with the rest, jump with the
            // glass, and fade in at their new places like the new ones.
            for i in &items {
                if unsafe { i.view.superview() }.is_none() {
                    i.view.setAlphaValue(0.0);
                    self.content.addSubview(&i.view);
                }
            }
        } else {
            // In place: chips glide to their new places, new ones rise in,
            // and the glass follows the width.
            let from = self.window.frame();
            let from_centre = NSPoint::new(from.origin.x + from.size.width / 2.0, from.origin.y + MARGIN);
            self.window.setFrame_display(window_at(from_centre, room), false);
            m.duration = 0.44;
            m.width.push(Seg { t0: 0.0, t1: 0.44, from: gw, to: width, curve: Curve::Spring });
            m.height.push(Seg { t0: 0.0, t1: 0.22, from: gh, to: HEIGHT, curve: Curve::Smooth });
            for (i, x) in items.iter().zip(&goal) {
                let f = i.view.frame();
                if shown.iter().any(|v| same(v, &i.view)) {
                    m.tracks.push(Track {
                        view: i.view.clone(),
                        width: (f.size.width, i.width),
                        x: (f.origin.x - gw / 2.0, *x),
                        y: (f.origin.y - (gh - CHIP) / 2.0, 0.0),
                        alpha: (i.view.alphaValue(), 1.0),
                        t0: 0.0,
                        t1: 0.42,
                        curve: Curve::Spring,
                    });
                } else {
                    i.view.setAlphaValue(0.0);
                    self.content.addSubview(&i.view);
                    m.tracks.push(Track {
                        view: i.view.clone(),
                        width: (i.width, i.width),
                        x: (*x, *x),
                        y: (RISE, 0.0),
                        alpha: (0.0, 1.0),
                        t0: 0.08,
                        t1: 0.4,
                        curve: Curve::Spring,
                    });
                }
            }
            for v in &self.leaving {
                let f = v.frame();
                m.tracks.push(Track {
                    view: v.clone(),
                    width: (f.size.width, f.size.width),
                    x: (f.origin.x - gw / 2.0, f.origin.x - gw / 2.0),
                    y: (f.origin.y - (gh - CHIP) / 2.0, FLOAT),
                    alpha: (v.alphaValue(), 0.0),
                    t0: 0.0,
                    t1: 0.2,
                    curve: Curve::Away,
                });
            }
        }
        m.remove_at_end.extend(self.leaving.iter().cloned());
        self.items = items;
        self.width = width;
        self.at = Some(frame);
        self.run(m);
    }

    /// Shrink away and hide (at once with Reduce Motion).
    pub fn hide(&mut self) {
        self.next = None;
        if !self.window.isVisible() || (self.at.is_none() && self.moving()) {
            self.at = None;
            return;
        }
        self.stop();
        let size = self.glass.frame().size;
        let mut views: Vec<Retained<NSView>> = self.items.drain(..).map(|i| i.view).collect();
        views.append(&mut self.leaving);
        for v in &views {
            retire(v);
        }
        let mut m = Motion::new(self, 0.0, self.window.frame());
        m.duration = vanish(&mut m, 0.0, size.width, size.height, views.iter());
        m.hide_at_end = true;
        m.remove_at_end = views.clone();
        self.leaving = views;
        self.at = None;
        self.width = 0.0;
        self.run(m);
    }

    /// Hide now, without a motion: the displays are being rebuilt.
    pub fn hide_now(&mut self) {
        self.stop();
        self.next = None;
        for v in self.items.drain(..).map(|i| i.view).chain(self.leaving.drain(..)) {
            v.removeFromSuperview();
        }
        self.at = None;
        self.width = 0.0;
        self.window.orderOut(None);
    }

    /// Whether the strip is showing, or on its way in.
    pub fn is_showing(&self) -> bool {
        self.at.is_some()
    }

    /// Light up `pid`'s chip at once: the click registered, and its app is
    /// on its way. It goes when the app comes forward and leaves the list.
    pub fn chosen(&mut self, pid: i32) {
        self.chosen = Some((pid, Instant::now()));
        let Some(look) = self.look else { return };
        let p = Palette::new(look.0, look.1);
        let Some(i) = self.items.iter_mut().find(|i| i.key == pid) else { return };
        let Some(sig) = (!i.sig.ends_with(LIT)).then(|| format!("{}{LIT}", i.sig)) else { return };
        let Some(app) = entry_of(&i.sig, pid) else { return };
        let (view, width) = chip_view(self.mtm, &self.target, &app, true, &p);
        view.setFrame(NSRect::new(i.view.frame().origin, NSSize::new(width, CHIP)));
        view.setAlphaValue(i.view.alphaValue());
        self.content.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Above, Some(&i.view));
        i.view.removeFromSuperview();
        i.view = view;
        i.sig = sig;
        i.width = width;
        // Something is moving the old view: move the new one instead.
        if self.moving()
            && let Some(at) = self.at
        {
            let items: Vec<Item> = self.items.iter().map(|i| Item { key: i.key, sig: i.sig.clone(), view: i.view.clone(), width: i.width }).collect();
            self.next = Some((items, self.width));
            self.show(at);
        }
    }

    /// Whether a motion is in progress.
    fn moving(&self) -> bool {
        self.motion.as_ref().is_some_and(|(_, m)| !m.done.get())
    }

    fn stop(&mut self) {
        if let Some((timer, _)) = self.motion.take() {
            timer.invalidate();
        }
    }

    fn run(&mut self, m: Motion) {
        let m = Rc::new(m);
        if ax::reduce_motion() || m.duration <= 0.0 {
            // Reduce Motion: straight to the end.
            m.step(1.0);
            return;
        }
        m.step(0.0);
        let step = m.clone();
        let timer = ticker(m.duration, move |t| step.step(t));
        self.motion = Some((timer, m));
    }

    /// Order directly below `below` (the window in use), which puts the
    /// strip on top of the overlays there. `stack` is the last window list
    /// (`None`: it is out of date, so order anyway).
    pub fn place(&self, below: u64, stack: Option<&[u64]>) {
        let placed = self.window.isVisible() && stack.is_some_and(|s| directly_below(s, below, self.number(), &[]));
        if !placed {
            self.window.orderWindow_relativeTo(NSWindowOrderingMode::Below, below as isize);
        }
    }

    pub fn is_visible(&self) -> bool {
        self.window.isVisible()
    }

    pub fn close(&mut self) {
        self.hide_now();
        self.window.close();
    }
}

/// The end of a lit chip's `sig`.
const LIT: &str = "\u{1}lit";

/// Whether `a` and `b` are the same view.
fn same(a: &NSView, b: &NSView) -> bool {
    std::ptr::eq(a, b)
}

/// Whether two points are the same place, give or take rounding.
/// The middle of a rectangle's bottom edge: where a centred strip is.
fn centre(r: NSRect) -> NSPoint {
    NSPoint::new(r.origin.x + r.size.width / 2.0, r.origin.y)
}

fn near(a: NSPoint, b: NSPoint) -> bool {
    (a.x - b.x).abs() <= 1.0 && (a.y - b.y).abs() <= 1.0
}

/// A chip on its way out: no more clicks, and VoiceOver skips it.
fn retire(v: &NSView) {
    if let Some(c) = v.downcast_ref::<objc2_app_kit::NSControl>() {
        c.setEnabled(false);
    }
    v.setAccessibilityElement(false);
}

/// The app a chip's `sig` describes (name and window count), for drawing
/// it again lit.
fn entry_of(sig: &str, pid: i32) -> Option<StripEntry> {
    let mut parts = sig.split('\u{1}');
    let name = parts.next()?.to_string();
    let windows = parts.next()?.parse().ok()?;
    Some(StripEntry { pid, name, windows })
}

/// Grow from a dot (`w` by `h`) at `t0` seconds: it rounds into a circle,
/// then stretches to `width` with a little spring, and the chips fade in
/// one after another as it reaches them. Returns when it ends.
fn appear(m: &mut Motion, t0: f64, w: CGFloat, h: CGFloat, width: CGFloat, items: &[Item], goal: &[CGFloat]) -> f64 {
    m.height.push(Seg { t0, t1: t0 + 0.18, from: h, to: HEIGHT, curve: Curve::Smooth });
    m.width.push(Seg { t0, t1: t0 + 0.14, from: w, to: HEIGHT.max(w), curve: Curve::Smooth });
    m.width.push(Seg { t0: t0 + 0.1, t1: t0 + 0.52, from: HEIGHT.max(w), to: width, curve: Curve::Spring });
    let mut end = t0 + 0.52;
    for (n, (i, x)) in items.iter().zip(goal).enumerate() {
        // From the middle out: the glass reaches the middle chips first.
        let from_middle = (x + i.width / 2.0).abs() / (width / 2.0).max(1.0);
        let start = t0 + 0.14 + 0.2 * from_middle + 0.01 * n as f64;
        m.tracks.push(Track {
            view: i.view.clone(),
            width: (i.width, i.width),
            x: (*x, *x),
            y: (RISE, 0.0),
            alpha: (0.0, 1.0),
            t0: start,
            t1: start + 0.3,
            curve: Curve::Spring,
        });
        end = end.max(start + 0.3);
    }
    end
}

/// Shrink to a dot from `w` by `h`, starting at `t0` seconds, with
/// `views` fading as it goes. Returns when it ends.
fn vanish<'a>(m: &mut Motion, t0: f64, w: CGFloat, h: CGFloat, views: impl Iterator<Item = &'a Retained<NSView>>) -> f64 {
    m.width.push(Seg { t0, t1: t0 + 0.22, from: w, to: DOT, curve: Curve::Smooth });
    m.height.push(Seg { t0: t0 + 0.08, t1: t0 + 0.22, from: h, to: DOT, curve: Curve::Away });
    for v in views {
        let f = v.frame();
        m.tracks.push(Track {
            view: v.clone(),
            width: (f.size.width, f.size.width),
            x: (f.origin.x - w / 2.0, f.origin.x - w / 2.0),
            y: (f.origin.y - (h - CHIP) / 2.0, FLOAT / 2.0),
            alpha: (v.alphaValue(), 0.0),
            t0,
            t1: t0 + 0.12,
            curve: Curve::Away,
        });
    }
    t0 + 0.22
}

/// One app's chip, `lit` once clicked, and its width.
fn chip_view(mtm: MainThreadMarker, target: &Target, app: &StripEntry, lit: bool, p: &Palette) -> (Retained<NSView>, CGFloat) {
    let name = label(mtm, &app.name, 12.0, unsafe { NSFontWeightMedium });
    name.sizeToFit();
    let name_w = name.frame().size.width.ceil().min(NAME_MAX);
    let badge = app.windows > 1;
    let w = 6.0 + ICON + 6.0 + name_w + if badge { 5.0 + BADGE + 7.0 } else { 12.0 };
    let chip = tile(mtm, rect(0.0, 0.0, w, CHIP), target, sel!(stripPick:), &format!("Switch to {}", app.name));
    chip.setTag(app.pid as isize);
    let (ink, _) = paint_tile(&chip, lit, p);
    let icon = NSImageView::initWithFrame(mtm.alloc(), rect(6.0, (CHIP - ICON) / 2.0, ICON, ICON));
    let image = NSRunningApplication::runningApplicationWithProcessIdentifier(app.pid).and_then(|a| a.icon());
    icon.setImage(image.as_deref());
    chip.addSubview(&icon);
    name.setFrame(rect(6.0 + ICON + 6.0, (CHIP - 16.0) / 2.0, name_w, 16.0));
    name.setTextColor(Some(ink));
    chip.addSubview(&name);
    if badge {
        let b = label(mtm, &app.windows.to_string(), 11.0, unsafe { NSFontWeightSemibold });
        b.setAlignment(NSTextAlignment::Center);
        b.setTextColor(Some(if lit { ink } else { &p.sub }));
        // A pill behind the count.
        let pill = NSView::initWithFrame(mtm.alloc(), rect(6.0 + ICON + 6.0 + name_w + 5.0, (CHIP - BADGE) / 2.0, BADGE, BADGE));
        pill.setWantsLayer(true);
        if let Some(layer) = pill.layer() {
            layer.setCornerRadius(BADGE / 2.0);
            layer.setBackgroundColor(Some(&p.track));
        }
        b.setFrame(rect(0.0, 1.0, BADGE, 14.0));
        pill.addSubview(&b);
        chip.addSubview(&pill);
    }
    let spoken = match app.windows {
        1 => "1 window behind the blur".to_string(),
        n => format!("{n} windows behind the blur"),
    };
    chip.setAccessibilityHelp(Some(&NSString::from_str(&spoken)));
    chip.setToolTip(Some(&NSString::from_str(&format!("{}: {spoken}", app.name))));
    ax::quiet_children(&chip);
    (Retained::into_super(Retained::into_super(Retained::into_super(chip))), w)
}

/// The "+3" for the apps past `MAX_APPS`, and its width.
fn more_view(mtm: MainThreadMarker, rest: &[StripEntry], p: &Palette) -> (Retained<NSView>, CGFloat) {
    let names: Vec<&str> = rest.iter().map(|a| a.name.as_str()).collect();
    let more = label(mtm, &format!("+{}", rest.len()), 12.0, unsafe { NSFontWeightMedium });
    more.sizeToFit();
    let w = more.frame().size.width.ceil() + 12.0;
    let holder = NSView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, w, CHIP));
    more.setFrame(rect(6.0, (CHIP - 16.0) / 2.0, w - 12.0, 16.0));
    more.setTextColor(Some(&p.sub));
    holder.addSubview(&more);
    holder.setAccessibilityElement(true);
    holder.setAccessibilityLabel(Some(&NSString::from_str(&format!("And {}", names.join(", ")))));
    holder.setToolTip(Some(&NSString::from_str(&names.join(", "))));
    ax::decorative(&more);
    (holder, w)
}
