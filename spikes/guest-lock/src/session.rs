//! Q5: which signal reliably says "the owner signed back in" after the Mac
//! was locked (Ctrl-Cmd-Q), so the guest lock can end? Logs every
//! candidate with its time: lock the Mac, wait a few seconds, sign in.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::Instant;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSWorkspace};
use objc2_foundation::{NSDictionary, NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNumber, NSString, NSTimer};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> *mut c_void;
}

/// The session dictionary's "screen is locked" flag (an undocumented key),
/// or `None` when there is no session dictionary.
fn screen_locked() -> Option<bool> {
    let raw = unsafe { CGSessionCopyCurrentDictionary() };
    let dict: Retained<NSDictionary<NSString, AnyObject>> = unsafe { Retained::from_raw(raw.cast()) }?;
    let locked = dict.objectForKey(&NSString::from_str("CGSSessionScreenIsLocked"));
    Some(locked.and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.boolValue())).unwrap_or(false))
}

pub fn run(seconds: u64) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    crate::common::backstop(seconds + 5);
    let started = Instant::now();
    let log = move |what: &str| println!("[{:6.1}s] {what}", started.elapsed().as_secs_f64());

    let observe = |center: &NSNotificationCenter, name: &'static str| {
        let block = RcBlock::new(move |_n: NonNull<NSNotification>| log(name));
        unsafe { center.addObserverForName_object_queue_usingBlock(Some(&NSString::from_str(name)), None, None, &block) }
    };
    let distributed = NSDistributedNotificationCenter::defaultCenter();
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    let _observers = [
        // Undocumented, widely used.
        observe(&distributed, "com.apple.screenIsLocked"),
        observe(&distributed, "com.apple.screenIsUnlocked"),
        observe(&distributed, "com.apple.screensaver.didstart"),
        observe(&distributed, "com.apple.screensaver.didstop"),
        // Documented; Focal observes these today.
        observe(&workspace, "NSWorkspaceSessionDidResignActiveNotification"),
        observe(&workspace, "NSWorkspaceSessionDidBecomeActiveNotification"),
        observe(&workspace, "NSWorkspaceScreensDidSleepNotification"),
        observe(&workspace, "NSWorkspaceScreensDidWakeNotification"),
        observe(&workspace, "NSWorkspaceWillSleepNotification"),
        observe(&workspace, "NSWorkspaceDidWakeNotification"),
    ];

    let last = std::cell::Cell::new(screen_locked());
    log(&format!("session dictionary says locked: {:?}. Lock the Mac now (Ctrl-Cmd-Q), then sign back in.", last.get()));
    let poll = RcBlock::new(move |_t: NonNull<NSTimer>| {
        let now = screen_locked();
        if now != last.replace(now) {
            log(&format!("session dictionary: locked = {now:?} (polled twice a second)"));
        }
        if started.elapsed().as_secs() >= seconds {
            println!("--- S11 session: done; compare the times above ---");
            std::process::exit(0);
        }
    });
    let _poll = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.5, true, &poll) };
    app.run();
}
