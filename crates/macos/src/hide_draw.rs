//! "Hide Part of This Window": the layer for drawing hidden parts
//! (`focal_core::hidden`). It covers the window in front's screen, dimmed
//! everywhere but that window; a drag over the window draws a box, Delete
//! removes the boxes under the pointer, and Escape, Return, Done or the
//! command that started it ends it. The other screens are dimmed too, and take no clicks meanwhile.
//!
//! It is a non-activating panel, like the quick panel: it takes the keys
//! without taking focus from the app whose window is drawn over
//! (ADR-033). The layer only shows the boxes and reports what was done
//! (`app::hide_part_event`); the controller turns a drawn box into a
//! setting, and the patch itself shows under the layer at once (`hidden`).

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSButton, NSColor, NSEvent, NSFont, NSFontWeightMedium, NSPanel, NSStatusWindowLevel,
    NSTextField, NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, ns_string};
use objc2_quartz_core::{CAShapeLayer, CATransaction, kCAFillRuleEvenOdd};

use focal_core::color::Rgb;
use focal_core::hidden::MIN_DRAWN;
use focal_core::Rect;

use crate::app;
use crate::displays::Screen;
use crate::overlay::WINDOW_RADIUS;

/// What was done in the layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HideEvent {
    /// A box was drawn (CoreGraphics coordinates), inside the window.
    Drawn(Rect),
    /// Delete was pressed: remove the boxes under the pointer.
    Delete,
    /// Escape, Return or Done.
    Done,
}

/// How dark everything but the window is; darker with Increase Contrast.
const DIM: f64 = 0.45;
const DIM_CONTRAST: f64 = 0.62;
/// The bar with the hint and Done: its height, and how far it keeps from
/// the window and the screen's edges.
const BAR_HEIGHT: f64 = 40.0;
const BAR_GAP: f64 = 12.0;
const HINT: &str = "Drag a box over what to hide. Delete removes the box under the pointer.";

const KEY_RETURN: u16 = 36;
const KEY_ENTER: u16 = 76;
const KEY_DELETE: u16 = 51;
const KEY_FORWARD_DELETE: u16 = 117;
const KEY_ESCAPE: u16 = 53;

define_class!(
    /// A panel that can be key without activating Focal, so the keys reach
    /// the layer while the app drawn over stays in front.
    #[unsafe(super(NSPanel, NSWindow, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalHideDrawPanel"]
    struct DrawPanel;

    impl DrawPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }
    }
);

/// A place on screen, in CoreGraphics coordinates.
type Point = (f64, f64);

pub struct DrawIvars {
    /// The screen's top-left corner (CoreGraphics coordinates), and its
    /// height: the view's own coordinates run up from its bottom left.
    origin: Cell<(f64, f64)>,
    height: Cell<f64>,
    /// The window drawn over, and the boxes it has (CoreGraphics).
    window: Cell<Rect>,
    boxes: RefCell<Vec<Rect>>,
    /// A drag in progress: where it started and where it is.
    drag: Cell<Option<(Point, Point)>>,
    /// Where the bar is, so a press on it draws nothing.
    bar: Cell<Rect>,
    dim: Retained<CAShapeLayer>,
    edge: Retained<CAShapeLayer>,
    saved: Retained<CAShapeLayer>,
    current: Retained<CAShapeLayer>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements; these only read the
    // event they are given and the view's own state.
    #[unsafe(super(NSView, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalHideDrawView"]
    #[ivars = DrawIvars]
    struct DrawView;

    impl DrawView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// A drag can start anywhere but the bar: one started just outside
        /// the window and dragged in is cut at its edge, which is the easy
        /// way to hide a strip flush with an edge. What is kept is only
        /// ever the part inside the window (`dragged`).
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let p = self.point(event);
            let iv = self.ivars();
            if !iv.bar.get().contains(p) {
                iv.drag.set(Some((p, p)));
                self.redraw();
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let iv = self.ivars();
            if let Some((start, _)) = iv.drag.get() {
                iv.drag.set(Some((start, self.point(event))));
                self.redraw();
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let iv = self.ivars();
            let Some((start, _)) = iv.drag.take() else { return };
            let drawn = dragged(start, self.point(event), iv.window.get());
            self.redraw();
            // A click, or a box too small to be meant, draws nothing.
            if let Some(rect) = drawn {
                app::hide_part_event(HideEvent::Drawn(rect));
            }
        }

        /// Every key ends here: none reaches the app under the layer.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            match event.keyCode() {
                KEY_ESCAPE | KEY_RETURN | KEY_ENTER => app::hide_part_event(HideEvent::Done),
                KEY_DELETE | KEY_FORWARD_DELETE => app::hide_part_event(HideEvent::Delete),
                _ => {}
            }
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel(&self, _sender: Option<&AnyObject>) {
            app::hide_part_event(HideEvent::Done);
        }

        /// The Done button.
        #[unsafe(method(done:))]
        fn done(&self, _sender: Option<&AnyObject>) {
            app::hide_part_event(HideEvent::Done);
        }
    }
);

/// The box dragged from `a` to `b` over a window at `window`: the part of
/// it inside the window, if that is big enough to be meant.
fn dragged(a: (f64, f64), b: (f64, f64), window: Rect) -> Option<Rect> {
    let rect = Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
    rect.intersection(&window).filter(|r| r.w >= MIN_DRAWN && r.h >= MIN_DRAWN)
}

/// Where the bar goes (its top-left corner, CoreGraphics coordinates),
/// for a window at `window` on a screen whose usable part is `usable`:
/// centred under the window if there is room, else over it, else along
/// the window's own bottom edge. Kept on the screen sideways.
fn bar_origin(window: Rect, usable: Rect, width: f64) -> (f64, f64) {
    let x = (window.x + (window.w - width) / 2.0).clamp(usable.x + BAR_GAP, (usable.x + usable.w - width - BAR_GAP).max(usable.x + BAR_GAP));
    let below = window.y + window.h + BAR_GAP;
    let above = window.y - BAR_GAP - BAR_HEIGHT;
    let y = if below + BAR_HEIGHT + BAR_GAP <= usable.y + usable.h {
        below
    } else if above >= usable.y + BAR_GAP {
        above
    } else {
        (window.y + window.h).min(usable.y + usable.h) - BAR_GAP - BAR_HEIGHT
    };
    (x, y)
}

fn colour(c: Rgb, alpha: f64) -> CFRetained<CGColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(c.r, c.g, c.b, alpha).CGColor().into()
}

impl DrawView {
    fn new(mtm: MainThreadMarker, screen: &Screen, accent: Rgb) -> Retained<Self> {
        let contrast = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast();
        let dim = CAShapeLayer::new();
        dim.setFillRule(unsafe { kCAFillRuleEvenOdd });
        dim.setFillColor(Some(&colour(Rgb { r: 0.0, g: 0.0, b: 0.0 }, if contrast { DIM_CONTRAST } else { DIM })));
        let edge = CAShapeLayer::new();
        edge.setFillColor(None);
        edge.setStrokeColor(Some(&colour(accent, 1.0)));
        edge.setLineWidth(if contrast { 3.0 } else { 2.0 });
        let saved = CAShapeLayer::new();
        saved.setFillColor(Some(&colour(accent, 0.22)));
        saved.setStrokeColor(Some(&colour(accent, 1.0)));
        saved.setLineWidth(if contrast { 2.5 } else { 1.5 });
        let current = CAShapeLayer::new();
        current.setFillColor(Some(&colour(accent, 0.3)));
        current.setStrokeColor(Some(&colour(Rgb { r: 1.0, g: 1.0, b: 1.0 }, 0.95)));
        current.setLineWidth(if contrast { 2.5 } else { 1.5 });
        let this = mtm.alloc::<Self>().set_ivars(DrawIvars {
            origin: Cell::new((screen.cg_frame.x, screen.cg_frame.y)),
            height: Cell::new(screen.cg_frame.h),
            window: Cell::new(Rect::default()),
            boxes: RefCell::new(Vec::new()),
            drag: Cell::new(None),
            bar: Cell::new(Rect::default()),
            dim: dim.clone(),
            edge: edge.clone(),
            saved: saved.clone(),
            current: current.clone(),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), screen.frame.size);
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            for l in [&dim, &edge, &saved, &current] {
                l.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(frame.size.width, frame.size.height)));
                layer.addSublayer(l);
            }
        }
        // VoiceOver: what this is and how to leave it. Drawing needs the
        // pointer; removing is also in More settings, by app.
        view.setAccessibilityElement(true);
        unsafe { view.setAccessibilityRole(Some(objc2_app_kit::NSAccessibilityGroupRole)) };
        view.setAccessibilityLabel(Some(ns_string!("Hide part of this window")));
        view.setAccessibilityHelp(Some(ns_string!(
            "Drag over the window to draw a box that stays blurred. Delete removes the box under the pointer. Escape or Done finishes."
        )));
        view
    }

    /// An event's place, in CoreGraphics coordinates.
    fn point(&self, event: &NSEvent) -> (f64, f64) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        let (ox, oy) = self.ivars().origin.get();
        (ox + p.x, oy + self.ivars().height.get() - p.y)
    }

    /// A rectangle in CoreGraphics coordinates, in the view's own.
    fn local(&self, r: Rect) -> CGRect {
        let (ox, oy) = self.ivars().origin.get();
        CGRect::new(CGPoint::new(r.x - ox, self.ivars().height.get() - (r.y - oy) - r.h), CGSize::new(r.w, r.h))
    }

    /// Draw the dim with the window cut out of it, the window's outline,
    /// its boxes and the box being dragged.
    fn redraw(&self) {
        let iv = self.ivars();
        let window = iv.window.get();
        let none = std::ptr::null();
        let radius = WINDOW_RADIUS.min(window.w / 2.0).min(window.h / 2.0);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let dim = CGMutablePath::new();
        let edge = CGMutablePath::new();
        unsafe {
            CGMutablePath::add_rect(Some(&dim), none, self.bounds());
            if window.w > 0.0 && window.h > 0.0 {
                CGMutablePath::add_rounded_rect(Some(&dim), none, self.local(window), radius, radius);
                CGMutablePath::add_rounded_rect(Some(&edge), none, self.local(window), radius, radius);
            }
        }
        iv.dim.setPath(Some(&dim));
        iv.edge.setPath(Some(&edge));
        let saved = CGMutablePath::new();
        for b in iv.boxes.borrow().iter() {
            unsafe { CGMutablePath::add_rect(Some(&saved), none, self.local(*b)) };
        }
        iv.saved.setPath(Some(&saved));
        let current = CGMutablePath::new();
        if let Some((a, b)) = iv.drag.get() {
            // Shown as it will be kept: only the part inside the window.
            let rect = Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
            if let Some(r) = rect.intersection(&window) {
                unsafe { CGMutablePath::add_rect(Some(&current), none, self.local(r)) };
            }
        }
        iv.current.setPath(Some(&current));
        CATransaction::commit();
    }
}

/// The drawing layer while it is up.
pub struct HideDraw {
    panel: Retained<NSPanel>,
    view: Retained<DrawView>,
    bar: Retained<NSView>,
    /// The dims over the other screens.
    dims: Vec<Retained<NSWindow>>,
    /// The part of the screen clear of the menu bar and the Dock.
    usable: Rect,
    /// The window drawn over, its app, and the screen the layer is on.
    pub target: u64,
    pub app: String,
    pub screen: u32,
}

fn behaviour() -> NSWindowCollectionBehavior {
    // On whichever Space the window is on, over a full-screen app too.
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::Transient
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::IgnoresCycle
}

/// The hint and Done, on a dark pill that reads over anything.
fn bar(mtm: MainThreadMarker, view: &DrawView) -> Retained<NSView> {
    let hint = NSTextField::labelWithString(&NSString::from_str(HINT), mtm);
    hint.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightMedium })));
    hint.setTextColor(Some(&NSColor::whiteColor()));
    hint.sizeToFit();
    let done = unsafe { NSButton::buttonWithTitle_target_action(ns_string!("Done"), Some(view), Some(sel!(done:)), mtm) };
    done.setAccessibilityHelp(Some(ns_string!("Finishes hiding parts of this window. Escape does the same.")));
    done.sizeToFit();
    let (hint_size, done_size) = (hint.frame().size, done.frame().size);
    let width = 16.0 + hint_size.width + 14.0 + done_size.width + 10.0;
    let bar = NSView::initWithFrame(mtm.alloc::<NSView>(), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, BAR_HEIGHT)));
    bar.setWantsLayer(true);
    if let Some(layer) = bar.layer() {
        layer.setCornerRadius(BAR_HEIGHT / 2.0);
        layer.setBackgroundColor(Some(&colour(Rgb { r: 0.08, g: 0.08, b: 0.09 }, 0.92)));
    }
    hint.setFrameOrigin(NSPoint::new(16.0, (BAR_HEIGHT - hint_size.height) / 2.0));
    done.setFrameOrigin(NSPoint::new(16.0 + hint_size.width + 14.0, (BAR_HEIGHT - done_size.height) / 2.0));
    bar.addSubview(&hint);
    bar.addSubview(&done);
    bar
}

impl HideDraw {
    /// Put the layer up over `screen`, for window `target` of `app` at
    /// `frame` with `boxes` (CoreGraphics coordinates). `usable`: the
    /// screen clear of the menu bar and the Dock; `others`: the other
    /// screens, which are dimmed.
    #[allow(clippy::too_many_arguments)] // what to draw over, piece by piece
    pub fn open(mtm: MainThreadMarker, screen: &Screen, others: &[&Screen], usable: Rect, target: u64, app: String, frame: Rect, boxes: Vec<Rect>, accent: Rgb) -> Self {
        let panel: Retained<DrawPanel> = unsafe {
            msg_send![
                super(mtm.alloc::<DrawPanel>().set_ivars(())),
                initWithContentRect: screen.frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        let panel: Retained<NSPanel> = Retained::into_super(panel);
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        // Every click and drag is the layer's, over the window too, where
        // it is fully transparent. Left unset, the window server hit-tests
        // by alpha, and a drag over the window went to the app under it.
        panel.setIgnoresMouseEvents(false);
        panel.setHasShadow(false);
        panel.setHidesOnDeactivate(false);
        panel.setFloatingPanel(true);
        // After setFloatingPanel, which sets the floating level: above
        // every window, the Dock and the menu bar, as the quick panel is.
        panel.setLevel(NSStatusWindowLevel);
        panel.setCollectionBehavior(behaviour());
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setTitle(ns_string!("Hide Part of This Window"));
        let view = DrawView::new(mtm, screen, accent);
        let bar = bar(mtm, &view);
        view.addSubview(&bar);
        panel.setContentView(Some(&view));
        let contrast = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast();
        let dims = others
            .iter()
            .map(|s| {
                let w = unsafe {
                    NSWindow::initWithContentRect_styleMask_backing_defer(
                        mtm.alloc::<NSWindow>(),
                        s.frame,
                        NSWindowStyleMask::Borderless,
                        NSBackingStoreType::Buffered,
                        false,
                    )
                };
                unsafe { w.setReleasedWhenClosed(false) };
                w.setOpaque(false);
                w.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, if contrast { DIM_CONTRAST } else { DIM })));
                w.setHasShadow(false);
                w.setAnimationBehavior(NSWindowAnimationBehavior::None);
                // It takes clicks, and does nothing with them: a click on
                // another screen would bring another app forward.
                w.setIgnoresMouseEvents(false);
                w.setAccessibilityElement(false);
                w.setLevel(NSStatusWindowLevel);
                w.setCollectionBehavior(behaviour());
                w.orderFrontRegardless();
                w
            })
            .collect();
        let draw = Self { panel, view, bar, dims, usable, target, app, screen: screen.id };
        draw.show(frame, boxes);
        draw.panel.makeKeyAndOrderFront(None);
        draw.panel.makeFirstResponder(Some(&draw.view));
        draw
    }

    /// The window drawn over is at `frame`, with `boxes`.
    pub fn show(&self, frame: Rect, boxes: Vec<Rect>) {
        let iv = self.view.ivars();
        if iv.window.get() == frame && *iv.boxes.borrow() == boxes {
            return;
        }
        iv.window.set(frame);
        *iv.boxes.borrow_mut() = boxes;
        let width = self.bar.frame().size.width;
        let (x, y) = bar_origin(frame, self.usable, width);
        let at = Rect::new(x, y, width, BAR_HEIGHT);
        iv.bar.set(at);
        self.bar.setFrame(self.view.local(at));
        self.view.redraw();
    }

    /// Where the window drawn over was last seen.
    pub fn frame(&self) -> Rect {
        self.view.ivars().window.get()
    }

    pub fn close(&self) {
        for w in self.dims.iter() {
            w.orderOut(None);
            w.close();
        }
        self.panel.orderOut(None);
        self.panel.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_is_a_box_inside_the_window() {
        let window = Rect::new(100.0, 50.0, 1200.0, 900.0);
        // Any direction; the same box.
        let want = Some(Rect::new(200.0, 100.0, 300.0, 150.0));
        assert_eq!(dragged((200.0, 100.0), (500.0, 250.0), window), want);
        assert_eq!(dragged((500.0, 250.0), (200.0, 100.0), window), want);
        assert_eq!(dragged((500.0, 100.0), (200.0, 250.0), window), want);
        // Past the window's edge: cut at the edge.
        assert_eq!(dragged((1200.0, 900.0), (1500.0, 1200.0), window), Some(Rect::new(1200.0, 900.0, 100.0, 50.0)));
        // A click, or a sliver: no box.
        assert_eq!(dragged((300.0, 300.0), (300.0, 300.0), window), None);
        assert_eq!(dragged((300.0, 300.0), (304.0, 500.0), window), None);
    }

    #[test]
    fn the_bar_goes_where_there_is_room() {
        let usable = Rect::new(0.0, 38.0, 1710.0, 1000.0);
        // Room under the window: centred there.
        let window = Rect::new(400.0, 100.0, 800.0, 600.0);
        assert_eq!(bar_origin(window, usable, 500.0), (550.0, 712.0));
        // None under it (it reaches the Dock), room over it.
        let window = Rect::new(400.0, 200.0, 800.0, 838.0);
        assert_eq!(bar_origin(window, usable, 500.0), (550.0, 148.0));
        // A window as tall as the screen: inside it, along its bottom.
        let window = Rect::new(0.0, 38.0, 1710.0, 1000.0);
        assert_eq!(bar_origin(window, usable, 500.0), (605.0, 986.0));
        // A window half off the screen's left: the bar stays on the screen.
        let window = Rect::new(-500.0, 100.0, 600.0, 400.0);
        assert_eq!(bar_origin(window, usable, 500.0).0, 12.0);
    }
}
