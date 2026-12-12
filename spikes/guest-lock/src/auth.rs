//! Q2: where does the system's unlock prompt (Touch ID, Apple Watch or the
//! login password) appear for an app that is never active, with the
//! barrier up? LocalAuthentication is called through the Objective-C
//! runtime; the app gets a yes or no and nothing else.

use std::ptr::NonNull;
use std::sync::Mutex;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSError, NSString, NSTimer};

use crate::barrier::{self, Barrier};
use crate::common::{self, Watch};

// Linked so the LAContext class is loaded.
#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

/// LAPolicyDeviceOwnerAuthentication: biometrics or watch, else the password.
const DEVICE_OWNER_AUTHENTICATION: isize = 2;

/// The reply, and when it came (seconds from the start). It arrives on a
/// queue of LocalAuthentication's own.
static REPLY: Mutex<Option<(String, f64)>> = Mutex::new(None);

pub fn run(seconds: u64) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    let policy = std::env::var("GL_POLICY").unwrap_or_else(|_| "prohibited".into());
    app.setActivationPolicy(match policy.as_str() {
        "accessory" => NSApplicationActivationPolicy::Accessory,
        _ => NSApplicationActivationPolicy::Prohibited,
    });
    common::backstop(seconds + 5);
    let primary_height = common::primary_height(mtm);
    let level = barrier::level_from_env();
    let barrier = std::env::var("GL_BARRIER_UP").is_ok().then(|| {
        let b = Barrier::new(mtm, level, barrier::kind_from_env());
        let hole = barrier::locked_window(primary_height)
            .and_then(|(n, _)| common::windows(primary_height).into_iter().find(|w| w.num == n))
            .map(|w| w.frame);
        b.set_hole(hole);
        b
    });
    println!("policy {policy}, barrier {}, level {level}", if barrier.is_some() { "up" } else { "not up" });
    let watch = std::cell::RefCell::new(Watch::new(primary_height));
    let started = Instant::now();

    let context: Retained<AnyObject> = unsafe { msg_send![AnyClass::get(c"LAContext").expect("LocalAuthentication is linked"), new] };
    let mut error: *mut NSError = std::ptr::null_mut();
    let can: bool = unsafe { msg_send![&*context, canEvaluatePolicy: DEVICE_OWNER_AUTHENTICATION, error: &mut error as *mut *mut NSError] };
    match unsafe { error.as_ref() } {
        Some(e) => println!("canEvaluatePolicy: {can} ({}, code {})", e.localizedDescription(), e.code()),
        None => println!("canEvaluatePolicy: {can}"),
    }

    // Ask a second in, so the barrier is on screen first.
    let ask = RcBlock::new(move |_t: NonNull<NSTimer>| {
        if std::env::var("GL_ACTIVATE").is_ok() {
            #[allow(deprecated)] // the plain "come forward now" call is what is being tested
            NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
            println!("[{:6.1}s] asked to become active", started.elapsed().as_secs_f64());
        }
        let reply = RcBlock::new(move |ok: Bool, error: *mut NSError| {
            let text = match unsafe { error.as_ref() } {
                _ if ok.as_bool() => "the owner was verified".to_string(),
                Some(e) => format!("not verified: {} (code {})", e.localizedDescription(), e.code()),
                None => "not verified".to_string(),
            };
            *REPLY.lock().unwrap() = Some((text, started.elapsed().as_secs_f64()));
        });
        let reason = NSString::from_str("end the guest lock");
        let _: () = unsafe {
            msg_send![&*context, evaluatePolicy: DEVICE_OWNER_AUTHENTICATION, localizedReason: &*reason, reply: &*reply]
        };
        println!("[{:6.1}s] asked the system to verify the owner; watch where the prompt shows", started.elapsed().as_secs_f64());
    });
    let _ask = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0, false, &ask) };

    let poll = RcBlock::new(move |_t: NonNull<NSTimer>| {
        let t = started.elapsed().as_secs_f64();
        let mut watch = watch.borrow_mut();
        watch.poll(t, primary_height, level);
        let reply = REPLY.lock().unwrap().clone();
        if let Some((text, at)) = reply {
            // Keep watching for two seconds: does the front app come back?
            if t - at > 2.0 {
                println!("--- S11 auth report ---");
                println!("reply after {at:.1}s: {text}");
                println!("in front at the end: {:?}", common::front().map(|f| f.1));
                println!("changes of the app in front: {:?}", watch.front_changes);
                println!("new windows above the normal level: {:?}", watch.appeared);
                std::process::exit(0);
            }
        } else if t > seconds as f64 {
            println!("no reply in {seconds}s");
            std::process::exit(1);
        }
    });
    let _poll = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.25, true, &poll) };
    let _keep = barrier;
    app.run();
}
