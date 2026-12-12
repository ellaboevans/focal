//! Does a click on a click catcher (a window at 1% alpha, level 17, set to
//! take mouse events) stop there, or does it set something off: another
//! app coming forward, or a WindowManager window (the "click wallpaper to
//! reveal desktop" feature), which Focal would read as Mission Control?
//! Posts one left click on a catcher in the main display's top-left
//! corner, then puts the pointer back. Posting needs Accessibility.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::cell::Cell;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize};

use crate::common;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, at: CGPoint, button: u32) -> *mut c_void;
    fn CGEventPost(tap: u32, event: *mut c_void);
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *mut c_void) -> CGPoint;
    fn CGWarpMouseCursorPosition(at: CGPoint) -> i32;
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

fn wait(seconds: f64) {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
}

pub fn run() {
    if unsafe { AXIsProcessTrusted() } == 0 {
        println!("posting a click needs Accessibility for this terminal");
        std::process::exit(1);
    }
    let mtm = MainThreadMarker::new().expect("main thread");
    NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    common::backstop(10);
    let primary_height = common::primary_height(mtm);
    let screen = objc2_app_kit::NSScreen::screens(mtm).firstObject().expect("a screen");
    let v = screen.visibleFrame();
    let frame = NSRect::new(NSPoint::new(v.origin.x + 20.0, v.origin.y + v.size.height - 220.0), NSSize::new(200.0, 200.0));
    let w = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false)
    };
    unsafe { w.setReleasedWhenClosed(false) };
    w.setOpaque(false);
    w.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.01)));
    w.setIgnoresMouseEvents(false);
    w.setLevel(17);
    w.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Transient | NSWindowCollectionBehavior::IgnoresCycle,
    );
    w.orderFrontRegardless();

    let ours = Rc::new(Cell::new(0));
    let theirs = Rc::new(Cell::new(0));
    let o = ours.clone();
    let local = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
        o.set(o.get() + 1);
        e.as_ptr()
    });
    let t = theirs.clone();
    let global = RcBlock::new(move |_e: NonNull<NSEvent>| t.set(t.get() + 1));
    let mask = NSEventMask::LeftMouseDown;
    let _l = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local) };
    let _g = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global);
    wait(0.5);

    let level19 = |h: f64| -> Vec<String> {
        common::windows(h).into_iter().filter(|w| w.layer == 19 || w.owner == "WindowManager").map(|w| format!("{} at {}", w.owner, w.layer)).collect()
    };
    let before_front = common::front().map(|f| f.1);
    let before_wm = level19(primary_height);
    println!("before: in front {before_front:?}; WindowManager or level-19 windows: {before_wm:?}");

    // The catcher's centre, in CoreGraphics coordinates (top-left origin).
    let at = CGPoint { x: frame.origin.x + 100.0, y: primary_height - (frame.origin.y + 100.0) };
    let back = unsafe {
        let e = CGEventCreate(std::ptr::null());
        let p = CGEventGetLocation(e);
        CFRelease(e);
        p
    };
    unsafe {
        // A move first, then down and up, at the session tap.
        for kind in [5u32, 1, 2] {
            let e = CGEventCreateMouseEvent(std::ptr::null(), kind, at, 0);
            CGEventPost(1, e);
            CFRelease(e);
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
    let mut seen = Vec::new();
    for _ in 0..20 {
        wait(0.05);
        for wm in level19(primary_height) {
            if !before_wm.contains(&wm) && !seen.contains(&wm) {
                seen.push(wm);
            }
        }
    }
    unsafe { CGWarpMouseCursorPosition(back) };
    println!("click on the catcher: it got {}, other apps got {}", ours.get(), theirs.get());
    println!("after: in front {:?}; new WindowManager or level-19 windows within 1 s: {seen:?}", common::front().map(|f| f.1));
}
