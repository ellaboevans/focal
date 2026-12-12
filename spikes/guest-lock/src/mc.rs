//! Does Mission Control hide a raised window marked Transient, in step with
//! its own animation, while a Stationary one stays (the lock's glitch)?
//! Two small windows at level 16 in the main display's top-left corner:
//! A Stationary (as the lock was), B Transient. Opens Mission Control,
//! samples both for 2 s, closes it again. Needs no permission.

use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSWindow, NSWindowCollectionBehavior,
    NSWindowOcclusionState, NSWindowStyleMask,
};
use objc2_core_foundation::{CFArray, CFString};
use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowAlpha, kCGWindowIsOnscreen};
use objc2_foundation::{NSArray, NSDate, NSDictionary, NSNumber, NSPoint, NSRect, NSRunLoop, NSSize, NSString};

use crate::common;

fn window(mtm: MainThreadMarker, x: f64, top: f64, transient: bool) -> Retained<NSWindow> {
    let frame = NSRect::new(NSPoint::new(x, top - 120.0), NSSize::new(120.0, 120.0));
    let w = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(mtm.alloc(), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false)
    };
    unsafe { w.setReleasedWhenClosed(false) };
    let colour = if transient { NSColor::systemBlueColor() } else { NSColor::systemRedColor() };
    w.setBackgroundColor(Some(&colour));
    w.setLevel(16);
    let exposé = if transient { NSWindowCollectionBehavior::Transient } else { NSWindowCollectionBehavior::Stationary };
    w.setCollectionBehavior(
        NSWindowCollectionBehavior::MoveToActiveSpace | exposé | NSWindowCollectionBehavior::IgnoresCycle | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    w.orderFrontRegardless();
    w
}

fn cf_key(key: &CFString) -> &NSString {
    unsafe { &*(key as *const CFString as *const NSString) }
}

/// The window server's view of one window: listed as on screen, and its alpha.
fn server(num: u32) -> String {
    let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, num) else { return "gone".into() };
    let array: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*((&*list) as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
    let Some(d) = array.firstObject() else { return "gone".into() };
    let get = |k: &CFString| d.objectForKey(cf_key(k)).and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.doubleValue()));
    let on = unsafe { get(kCGWindowIsOnscreen) }.unwrap_or(0.0) != 0.0;
    let alpha = unsafe { get(kCGWindowAlpha) }.unwrap_or(-1.0);
    format!("on-screen {on}, alpha {alpha:.2}")
}

fn state(w: &NSWindow) -> String {
    let visible = w.occlusionState().contains(NSWindowOcclusionState::Visible);
    format!("{}; AppKit visible {visible}", server(w.windowNumber() as u32))
}

fn mission_control(primary_height: f64) -> bool {
    common::windows(primary_height)
        .iter()
        .any(|w| w.layer == 19 && (w.owner == "WindowManager" || w.owner == "Dock") && w.frame.size.width >= 400.0 && w.frame.size.height >= 400.0)
}

fn wait(seconds: f64) {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
}

fn toggle_mission_control() {
    let _ = std::process::Command::new("/usr/bin/open").args(["-a", "Mission Control"]).status();
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    common::backstop(15);
    let primary_height = common::primary_height(mtm);
    let screen = objc2_app_kit::NSScreen::screens(mtm).firstObject().expect("a screen").visibleFrame();
    let top = screen.origin.y + screen.size.height - 20.0;
    let a = window(mtm, screen.origin.x + 20.0, top, false);
    let b = window(mtm, screen.origin.x + 160.0, top, true);
    wait(0.6);
    println!("before: A (Stationary, red): {}", state(&a));
    println!("before: B (Transient, blue): {}", state(&b));
    let started = Instant::now();
    toggle_mission_control();
    let mut last = String::new();
    while started.elapsed() < Duration::from_millis(2000) {
        wait(0.05);
        let now = format!("MC {} | A {} | B {}", mission_control(primary_height), state(&a), state(&b));
        if now != last {
            println!("[{:4.2}s] {now}", started.elapsed().as_secs_f64());
            last = now;
        }
    }
    toggle_mission_control();
    wait(1.2);
    let still = mission_control(primary_height);
    println!("after closing: MC {still} | A {} | B {}", state(&a), state(&b));
    if still {
        println!("Mission Control is still open: press Escape");
    }
}
