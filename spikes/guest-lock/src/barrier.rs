//! Q1: does an overlay above the Dock and menu bar, with a hole at the
//! locked window, keep clicks off everything else while the window stays
//! usable, and does the hole keep up as the window moves?
//!
//! The locked window is the one in front when the spike starts (run it
//! from a terminal: that window). Clicks the barrier takes are counted by
//! a local monitor; clicks that reach another app are counted by a global
//! one (no permission needed for mouse events), and those outside the hole
//! are leaks.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSScreen,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSTimer};
use objc2_quartz_core::{CAShapeLayer, CATransaction, kCAFillRuleEvenOdd};

use crate::common::{self, Watch};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Up to four windows per screen around the hole; no window over it.
    /// Hit-testing never depends on transparent pixels.
    Tiles,
    /// One window per screen with a transparent hole (ADR-003's mask).
    /// Clicks in the hole only pass if the system lets transparent pixels
    /// through, which has regressed before.
    Mask,
}

struct Screen {
    frame: NSRect,
    windows: Vec<Retained<NSWindow>>,
    mask: Option<Retained<CAShapeLayer>>,
}

pub struct Barrier {
    kind: Kind,
    pub level: i64,
    screens: Vec<Screen>,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w.max(0.0), h.max(0.0)))
}

/// `screen` minus `hole`, as up to four rectangles: above, below, left, right.
fn around(screen: NSRect, hole: Option<NSRect>) -> [NSRect; 4] {
    let (sx, sy, sw, sh) = (screen.origin.x, screen.origin.y, screen.size.width, screen.size.height);
    let empty = rect(sx, sy, 0.0, 0.0);
    let Some(h) = hole else { return [screen, empty, empty, empty] };
    // The hole, clipped to the screen.
    let x0 = h.origin.x.max(sx);
    let y0 = h.origin.y.max(sy);
    let x1 = (h.origin.x + h.size.width).min(sx + sw);
    let y1 = (h.origin.y + h.size.height).min(sy + sh);
    if x1 <= x0 || y1 <= y0 {
        return [screen, empty, empty, empty];
    }
    [
        rect(sx, y1, sw, sy + sh - y1),
        rect(sx, sy, sw, y0 - sy),
        rect(sx, y0, x0 - sx, y1 - y0),
        rect(x1, y0, sx + sw - x1, y1 - y0),
    ]
}

fn window(mtm: MainThreadMarker, frame: NSRect, level: i64) -> (Retained<NSWindow>, Retained<NSVisualEffectView>) {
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
    // The difference from Focal's overlay today: the barrier takes clicks.
    window.setIgnoresMouseEvents(false);
    window.setLevel(level as isize);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    let view = NSVisualEffectView::initWithFrame(mtm.alloc::<NSVisualEffectView>(), rect(0.0, 0.0, frame.size.width, frame.size.height));
    view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    view.setMaterial(NSVisualEffectMaterial::FullScreenUI);
    view.setState(NSVisualEffectState::Active);
    view.setWantsLayer(true);
    window.setContentView(Some(&view));
    (window, view)
}

impl Barrier {
    pub fn new(mtm: MainThreadMarker, level: i64, kind: Kind) -> Self {
        let screens = NSScreen::screens(mtm)
            .iter()
            .map(|s| {
                let frame = s.frame();
                match kind {
                    Kind::Tiles => Screen { frame, windows: (0..4).map(|_| window(mtm, frame, level).0).collect(), mask: None },
                    Kind::Mask => {
                        let (w, view) = window(mtm, frame, level);
                        let mask = CAShapeLayer::new();
                        mask.setFrame(rect(0.0, 0.0, frame.size.width, frame.size.height));
                        mask.setFillRule(unsafe { kCAFillRuleEvenOdd });
                        unsafe { view.layer().expect("layer-backed view").setMask(Some(&mask)) };
                        w.orderFrontRegardless();
                        Screen { frame, windows: vec![w], mask: Some(mask) }
                    }
                }
            })
            .collect();
        let barrier = Self { kind, level, screens };
        barrier.set_hole(None);
        barrier
    }

    /// Cover everything but `hole` (Cocoa global coordinates).
    pub fn set_hole(&self, hole: Option<NSRect>) {
        for s in &self.screens {
            match self.kind {
                Kind::Tiles => {
                    for (w, r) in s.windows.iter().zip(around(s.frame, hole)) {
                        if r.size.width < 1.0 || r.size.height < 1.0 {
                            w.orderOut(None);
                        } else {
                            w.setFrame_display(r, true);
                            w.orderFrontRegardless();
                        }
                    }
                }
                Kind::Mask => {
                    let path = CGMutablePath::new();
                    unsafe {
                        CGMutablePath::add_rect(Some(&path), std::ptr::null(), rect(0.0, 0.0, s.frame.size.width, s.frame.size.height));
                        if let Some(h) = hole {
                            let local = rect(h.origin.x - s.frame.origin.x, h.origin.y - s.frame.origin.y, h.size.width, h.size.height);
                            CGMutablePath::add_rect(Some(&path), std::ptr::null(), local);
                        }
                    }
                    CATransaction::begin();
                    CATransaction::setDisableActions(true);
                    s.mask.as_ref().expect("mask barrier").setPath(Some(&path));
                    CATransaction::commit();
                }
            }
        }
    }
}

pub fn kind_from_env() -> Kind {
    match std::env::var("GL_BARRIER").as_deref() {
        Ok("mask") => Kind::Mask,
        _ => Kind::Tiles,
    }
}

pub fn level_from_env() -> i64 {
    std::env::var("GL_LEVEL").ok().and_then(|v| v.parse().ok()).unwrap_or(25)
}

/// The front layer-0 window of the app in front: the window to lock to.
pub fn locked_window(primary_height: f64) -> Option<(i64, String)> {
    let (pid, _) = common::front()?;
    common::windows(primary_height).into_iter().find(|w| w.layer == 0 && w.pid == pid && w.pid != common::own_pid()).map(|w| (w.num, w.owner))
}

struct State {
    barrier: Barrier,
    watch: Watch,
    primary_height: f64,
    locked: Option<i64>,
    hole: Option<NSRect>,
    last_poll: Instant,
    started: Instant,
    seconds: u64,
    hole_moves: u32,
    blocked: u32,
    into_hole: u32,
    leaks: Vec<String>,
}

fn tick(s: &mut State) {
    let now = Instant::now();
    let t = s.started.elapsed().as_secs_f64();
    // Display rate while a button is down (a drag or resize), else 4 Hz (S2).
    if NSEvent::pressedMouseButtons() != 0 || now.duration_since(s.last_poll) >= Duration::from_millis(250) {
        s.last_poll = now;
        let list = common::windows(s.primary_height);
        let hole = s.locked.and_then(|n| list.iter().find(|w| w.num == n)).map(|w| w.frame);
        if hole != s.hole {
            if hole.is_none() {
                println!("[{t:6.1}s] the locked window is gone: everything is covered");
            }
            s.hole = hole;
            s.hole_moves += 1;
            s.barrier.set_hole(hole);
        }
        s.watch.poll(t, s.primary_height, s.barrier.level);
    }
    if s.started.elapsed() >= Duration::from_secs(s.seconds) {
        report(s);
        std::process::exit(0);
    }
}

fn report(s: &State) {
    println!("--- S11 barrier report (level {}) ---", s.barrier.level);
    println!("clicks the barrier took: {}", s.blocked);
    println!("clicks that reached the locked window: {}", s.into_hole);
    println!("clicks that reached something else (leaks): {}", s.leaks.len());
    for l in &s.leaks {
        println!("   {l}");
    }
    println!("hole updates: {}", s.hole_moves);
    println!("changes of the app in front: {:?}", s.watch.front_changes);
    println!("new windows above the normal level: {:?}", s.watch.appeared);
}

pub fn run(seconds: u64) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    // As Focal: never active (ADR-033).
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    common::backstop(seconds + 5);
    let primary_height = common::primary_height(mtm);
    let locked = locked_window(primary_height);
    let (kind, level) = (kind_from_env(), level_from_env());
    match &locked {
        Some((n, owner)) => println!("locked to window {n} of {owner}"),
        None => println!("no window in front: everything will be covered"),
    }
    println!(
        "barrier: {}, level {level}, {seconds}s. Ctrl-C in this window ends it early.",
        if kind == Kind::Tiles { "tiles" } else { "mask" }
    );
    let state = Rc::new(RefCell::new(State {
        barrier: Barrier::new(mtm, level, kind),
        watch: Watch::new(primary_height),
        primary_height,
        locked: locked.map(|l| l.0),
        hole: None,
        last_poll: Instant::now() - Duration::from_secs(1),
        started: Instant::now(),
        seconds,
        hole_moves: 0,
        blocked: 0,
        into_hole: 0,
        leaks: Vec::new(),
    }));

    let s = state.clone();
    let ours = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
        let mut s = s.borrow_mut();
        s.blocked += 1;
        let p = NSEvent::mouseLocation();
        println!("[{:6.1}s] barrier took a click at ({:.0}, {:.0})", s.started.elapsed().as_secs_f64(), p.x, p.y);
        e.as_ptr()
    });
    let mask = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let _local = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &ours) };

    let s = state.clone();
    let theirs = RcBlock::new(move |_e: NonNull<NSEvent>| {
        let mut s = s.borrow_mut();
        let p = NSEvent::mouseLocation();
        if s.hole.is_some_and(|h| common::contains(&h, p)) {
            s.into_hole += 1;
            return;
        }
        // What took it: the front-most window there that isn't ours.
        let hit = common::windows(s.primary_height)
            .into_iter()
            .find(|w| w.pid != common::own_pid() && common::contains(&w.frame, p))
            .map_or("nothing".to_string(), |w| format!("{} (level {})", w.owner, w.layer));
        let line = format!("at ({:.0}, {:.0}) on {hit}", p.x, p.y);
        println!("[{:6.1}s] LEAK: a click outside the hole reached another app {line}", s.started.elapsed().as_secs_f64());
        s.leaks.push(line);
    });
    let _global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &theirs);

    let s = state.clone();
    let timer = RcBlock::new(move |_t: NonNull<NSTimer>| tick(&mut s.borrow_mut()));
    let _timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0 / 60.0, true, &timer) };
    app.run();
}
