//! How do Focal's lock windows behave when the desktop (Space) is switched?
//! Measured by pixels, since the window list's "on screen" flag turned out
//! to say yes for raised windows on every desktop:
//! - which window kinds stay on screen across a switch and which leave with
//!   their desktop (white squares, by level and collection behaviour);
//! - where a new window ordered in as the slide ends is shown;
//! - whether a blur window that stays on screen goes dark mid-slide (it
//!   sits over a white band that belongs to the first desktop).
//!
//! Switches desktops once with Ctrl-arrow (posted; needs Accessibility) and
//! back. Needs GL_TMP=<dir> and Screen Recording: it records eight seconds
//! of the test area to GL_TMP/gl-spaces.mov and prints what to measure in
//! it (RECT lines, for `spaces-measure.swift`). Delete the recording after.

use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSScreen, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize};

use crate::common;

type Behavior = NSWindowCollectionBehavior;

fn wait(seconds: f64) {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
}

/// Where the test windows go: under the menu bar of the main display.
struct Layout {
    left: f64,
    /// Cocoa y of the top of the usable area.
    top: f64,
    width: f64,
    primary_height: f64,
}

const SIZE: f64 = 90.0;
const PITCH: f64 = 115.0;

impl Layout {
    fn slot(&self, i: usize) -> NSRect {
        NSRect::new(NSPoint::new(self.left + 30.0 + i as f64 * PITCH, self.top - 20.0 - SIZE), NSSize::new(SIZE, SIZE))
    }
    fn band(&self) -> NSRect {
        NSRect::new(NSPoint::new(self.left, self.top - 400.0), NSSize::new(self.width, 240.0))
    }
    /// A Cocoa rect as `screencapture -R` wants it (top-left origin).
    fn region(&self, r: NSRect) -> String {
        format!("{:.0},{:.0},{:.0},{:.0}", r.origin.x, self.primary_height - (r.origin.y + r.size.height), r.size.width, r.size.height)
    }
}

fn window(mtm: MainThreadMarker, frame: NSRect, level: isize, behavior: Option<Behavior>) -> Retained<NSWindow> {
    let w = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false)
    };
    unsafe { w.setReleasedWhenClosed(false) };
    w.setBackgroundColor(Some(&NSColor::whiteColor()));
    w.setHasShadow(false);
    w.setLevel(level);
    if let Some(b) = behavior {
        w.setCollectionBehavior(b | Behavior::IgnoresCycle | Behavior::FullScreenAuxiliary);
    }
    w
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateKeyboardEvent(source: *const std::ffi::c_void, key: u16, down: bool) -> *mut std::ffi::c_void;
    fn CGEventSetFlags(event: *mut std::ffi::c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *mut std::ffi::c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const std::ffi::c_void);
}

/// Ctrl with an arrow key: 124 right, 123 left (the default "move a space" shortcuts).
fn ctrl_arrow(code: u16) {
    // Control, and the flags arrow keys carry on their own (fn, numeric pad).
    const FLAGS: u64 = 0x4_0000 | 0x80_0000 | 0x20_0000;
    for down in [true, false] {
        unsafe {
            let e = CGEventCreateKeyboardEvent(std::ptr::null(), code, down);
            CGEventSetFlags(e, FLAGS);
            CGEventPost(0, e);
            CFRelease(e);
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// Whether a desktop is sliding: a display-wide wallpaper window that is not at a display's origin.
fn sliding(primary_height: f64, displays: &[NSRect]) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
    common::windows(primary_height).iter().filter(|w| w.layer < 0).any(|w| {
        displays.iter().any(|d| near(w.frame.size.width, d.size.width)) && !displays.iter().any(|d| near(w.frame.origin.x, d.origin.x))
    })
}

/// Wait for a slide to start and end: (start, end), or `None` if none started within 2 s.
fn follow_slide(primary_height: f64, displays: &[NSRect], started: Instant) -> Option<(f64, f64)> {
    let mut began = None;
    let t0 = Instant::now();
    loop {
        wait(0.02);
        let t = started.elapsed().as_secs_f64();
        match (began, sliding(primary_height, displays)) {
            (None, true) => began = Some(t),
            (Some(b), false) => return Some((b, t)),
            (None, false) if t0.elapsed() > Duration::from_secs(2) => return None,
            _ => {}
        }
    }
}

pub fn run() {
    let Ok(dir) = std::env::var("GL_TMP") else {
        println!("set GL_TMP to a folder for the captures");
        return;
    };
    let mtm = MainThreadMarker::new().expect("main thread");
    NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    common::backstop(30);
    let primary_height = common::primary_height(mtm);
    let displays: Vec<NSRect> = NSScreen::screens(mtm).iter().map(|s| s.frame()).collect();
    let v = NSScreen::screens(mtm).firstObject().expect("a screen").visibleFrame();
    let layout = Layout { left: v.origin.x, top: v.origin.y + v.size.height, width: v.size.width, primary_height };

    // White squares, left to right. The first seven are shown before the switch.
    let per = Behavior::MoveToActiveSpace;
    let kinds: [(&str, isize, Option<Behavior>); 9] = [
        ("L0+Stationary", 0, Some(per | Behavior::Stationary)),
        ("L0+Transient", 0, Some(per | Behavior::Transient)),
        ("L0+plain", 0, Some(per)),
        ("L0+default", 0, None),
        ("L3+Stationary", 3, Some(per | Behavior::Stationary)),
        ("L19+Stationary", 19, Some(per | Behavior::Stationary)),
        ("L21+Stationary", 21, Some(per | Behavior::Stationary)),
        ("NEW-L0+Stationary", 0, Some(per | Behavior::Stationary)),
        ("NEW-L0+Transient", 0, Some(per | Behavior::Transient)),
    ];
    let squares: Vec<Retained<NSWindow>> = kinds.iter().enumerate().map(|(i, (_, level, b))| window(mtm, layout.slot(i), *level, *b)).collect();
    // A white band that belongs to this desktop, and blur windows over it.
    let band = window(mtm, layout.band(), 0, Some(per | Behavior::Stationary));
    band.orderFrontRegardless();
    for w in &squares[..7] {
        w.orderFrontRegardless();
    }
    let every = Behavior::CanJoinAllSpaces;
    let blur_kinds: [(&str, isize, Behavior); 5] = [
        ("blur-L21-all+Transient", 21, every | Behavior::Transient),
        ("blur-L21-all+Stationary", 21, every | Behavior::Stationary),
        ("blur-L21-all", 21, every),
        ("blur-L0+Stationary", 0, per | Behavior::Stationary),
        ("blur-L0+Transient", 0, per | Behavior::Transient),
    ];
    let blurs: Vec<Retained<NSWindow>> = blur_kinds
        .iter()
        .enumerate()
        .map(|(i, (_, level, b))| {
            let frame = NSRect::new(NSPoint::new(layout.left + 60.0 + i as f64 * 200.0, layout.band().origin.y + 50.0), NSSize::new(150.0, 140.0));
            let w = window(mtm, frame, *level, Some(*b));
            w.setOpaque(false);
            w.setBackgroundColor(Some(&NSColor::clearColor()));
            let view = NSVisualEffectView::initWithFrame(mtm.alloc(), NSRect::new(NSPoint::new(0.0, 0.0), frame.size));
            view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            view.setMaterial(NSVisualEffectMaterial::FullScreenUI);
            view.setState(NSVisualEffectState::Active);
            w.setContentView(Some(&view));
            w.orderFrontRegardless();
            w
        })
        .collect();
    wait(0.6);

    // A recording of the test area only: stills don't show the slide
    // (they draw every window where it belongs, not where it is mid-slide).
    let area = NSRect::new(NSPoint::new(layout.left, layout.top - 420.0), NSSize::new(1100.0_f64.min(layout.width), 420.0));
    let movie = format!("{dir}/gl-spaces.mov");
    let _ = std::fs::remove_file(&movie);
    let recorder = std::process::Command::new("/usr/sbin/screencapture").args(["-v", "-x", "-V", "9", "-R", &layout.region(area), &movie]).spawn();
    let started = Instant::now();
    wait(1.5);

    let mut slides = Vec::new();
    let mut there = None;
    for (code, name) in [(124u16, "Ctrl-Right"), (123, "Ctrl-Left")] {
        let pressed = started.elapsed().as_secs_f64();
        ctrl_arrow(code);
        if let Some((began, ended)) = follow_slide(primary_height, &displays, started) {
            println!("{name} pressed at {pressed:.2}s; slide seen from {began:.2}s to {ended:.2}s");
            slides.push((pressed, ended));
            there = Some(code);
            break;
        }
        println!("{name}: no desktop slid");
    }
    let Some(code) = there else {
        println!("no desktop to switch to with Ctrl-arrow: nothing learned");
        return;
    };
    // First look at the other desktop untouched, then order new windows in.
    wait(0.8);
    let listed = |w: &NSWindow| common::windows(primary_height).iter().any(|l| l.num == w.windowNumber() as i64);
    println!(
        "on the other desktop, listed as on screen: {}",
        kinds.iter().zip(&squares).map(|((name, ..), w)| format!("{name} {}", listed(w))).collect::<Vec<_>>().join(", ")
    );
    println!("  blurs: {}", blur_kinds.iter().zip(&blurs).map(|((name, ..), w)| format!("{name} {}", listed(w))).collect::<Vec<_>>().join(", "));
    println!("  band {}", listed(&band));
    for w in &squares[7..] {
        w.orderFrontRegardless();
    }
    println!("new squares ordered in at {:.2}s", started.elapsed().as_secs_f64());
    wait(0.6);
    let pressed = started.elapsed().as_secs_f64();
    ctrl_arrow(if code == 124 { 123 } else { 124 });
    match follow_slide(primary_height, &displays, started) {
        Some((began, ended)) => {
            println!("back: pressed at {pressed:.2}s; slide seen from {began:.2}s to {ended:.2}s");
            slides.push((pressed, ended));
        }
        None => println!("back: no desktop slid"),
    }
    wait(1.2);
    println!("windows taken away at {:.2}s", started.elapsed().as_secs_f64());
    band.orderOut(None);
    for w in squares.iter().chain(&blurs) {
        w.orderOut(None);
    }
    if let Ok(mut r) = recorder {
        let _ = r.wait();
    }
    // For the analysis: what to look at in the recording, in points from its top-left corner.
    let rel = |r: NSRect| format!("{:.0} {:.0} {:.0} {:.0}", r.origin.x - area.origin.x, (area.origin.y + area.size.height) - (r.origin.y + r.size.height), r.size.width, r.size.height);
    let inner = |r: NSRect, m: f64| NSRect::new(NSPoint::new(r.origin.x + m, r.origin.y + m), NSSize::new(r.size.width - 2.0 * m, r.size.height - 2.0 * m));
    println!("AREA {:.0} {:.0}", area.size.width, area.size.height);
    for (i, (name, ..)) in kinds.iter().enumerate() {
        println!("RECT {name} {}", rel(inner(layout.slot(i), 25.0)));
    }
    for ((name, ..), w) in blur_kinds.iter().zip(&blurs) {
        println!("RECT {name} {}", rel(inner(w.frame(), 45.0)));
    }
    let gap = NSRect::new(NSPoint::new(layout.left + 215.0, layout.band().origin.y + 90.0), NSSize::new(40.0, 60.0));
    println!("RECT band {}", rel(gap));
    // Nothing of ours: what the desktop itself shows there.
    let bare = NSRect::new(NSPoint::new(layout.left + 400.0, layout.top - 150.0), NSSize::new(300.0, 30.0));
    println!("RECT bare-desktop {}", rel(bare));
    for (a, b) in &slides {
        println!("SLIDE {a:.2} {b:.2}");
    }
}

/// `guest-lock spaces membership`: which ordinary-level (0) windows belong
/// to one desktop, by how they are ordered in and their collection
/// behaviour? And does Mission Control hide them? Uses the window list's
/// on-screen list, as Focal does to tell which desktop its blur is on.
pub fn membership() {
    use objc2_app_kit::NSWindowOrderingMode;
    let mtm = MainThreadMarker::new().expect("main thread");
    NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    common::backstop(30);
    let primary_height = common::primary_height(mtm);
    let displays: Vec<NSRect> = NSScreen::screens(mtm).iter().map(|s| s.frame()).collect();
    let v = NSScreen::screens(mtm).firstObject().expect("a screen").visibleFrame();
    let layout = Layout { left: v.origin.x, top: v.origin.y + v.size.height, width: v.size.width, primary_height };
    // The window in front on the main display: what Focal orders its blur against.
    let main = displays[0];
    let top = common::windows(primary_height).into_iter().find(|w| {
        w.layer == 0 && w.pid != common::own_pid() && w.frame.origin.x < main.origin.x + main.size.width && w.frame.origin.x + w.frame.size.width > main.origin.x
    });
    let Some(top) = top else {
        println!("no window on the main display to order against");
        return;
    };
    let per = Behavior::MoveToActiveSpace;
    let kinds: [(&str, Behavior, Option<NSWindowOrderingMode>); 6] = [
        ("Stationary, below the front window (as Focal's blur)", per | Behavior::Stationary, Some(NSWindowOrderingMode::Below)),
        ("Stationary, above the front window", per | Behavior::Stationary, Some(NSWindowOrderingMode::Above)),
        ("Transient, above the front window", per | Behavior::Transient, Some(NSWindowOrderingMode::Above)),
        ("Transient, below the front window", per | Behavior::Transient, Some(NSWindowOrderingMode::Below)),
        ("Stationary, ordered front", per | Behavior::Stationary, None),
        ("Transient, ordered front", per | Behavior::Transient, None),
    ];
    let windows: Vec<Retained<NSWindow>> = kinds
        .iter()
        .enumerate()
        .map(|(i, (_, b, order))| {
            let w = window(mtm, layout.slot(i), 0, Some(*b));
            w.setIgnoresMouseEvents(true);
            match order {
                Some(mode) => w.orderWindow_relativeTo(*mode, top.num as isize),
                None => w.orderFrontRegardless(),
            }
            w
        })
        .collect();
    wait(0.6);
    let report = |when: &str| {
        let list = common::windows(primary_height);
        println!("{when}:");
        for ((name, ..), w) in kinds.iter().zip(&windows) {
            println!("  {:<54} on screen: {}", name, list.iter().any(|l| l.num == w.windowNumber() as i64));
        }
    };
    report("on the first desktop");
    let started = Instant::now();
    let mut there = None;
    for code in [124u16, 123] {
        ctrl_arrow(code);
        if follow_slide(primary_height, &displays, started).is_some() {
            there = Some(code);
            break;
        }
    }
    let Some(code) = there else {
        println!("no desktop to switch to with Ctrl-arrow");
        return;
    };
    wait(0.6);
    report("on the next desktop");
    ctrl_arrow(if code == 124 { 123 } else { 124 });
    let _ = follow_slide(primary_height, &displays, started);
    wait(0.6);
    report("back on the first desktop");
    let _ = std::process::Command::new("/usr/bin/open").args(["-a", "Mission Control"]).status();
    wait(1.0);
    report("with Mission Control open");
    let _ = std::process::Command::new("/usr/bin/open").args(["-a", "Mission Control"]).status();
    wait(1.0);
    report("after Mission Control closed");
}

/// `guest-lock spaces key right|left`: press Ctrl with that arrow once, to
/// switch desktops from a script (needs Accessibility).
pub fn key(direction: Option<&str>) {
    match direction {
        Some("right") => ctrl_arrow(124),
        Some("left") => ctrl_arrow(123),
        _ => eprintln!("usage: guest-lock spaces key right|left"),
    }
}
