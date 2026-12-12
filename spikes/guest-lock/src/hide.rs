//! Q4: can an app that is never active hide another app, and ask the
//! locked app to come back to the front?

use std::time::Duration;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication};
use objc2_foundation::{NSDate, NSRunLoop, NSString};

use crate::common;

fn find(bundle_id: &str) -> Retained<NSRunningApplication> {
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle_id));
    apps.firstObject().unwrap_or_else(|| {
        eprintln!("{bundle_id} is not running");
        std::process::exit(1);
    })
}

/// Let notifications arrive: the app in front is only kept current by the run loop.
fn wait(seconds: f64) {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
}

fn front() -> String {
    common::front().map_or("nothing".into(), |f| f.1)
}

pub fn run(args: &[String]) {
    let Some(target) = args.first() else {
        eprintln!("usage: guest-lock hide <bundle-id to hide> [bundle-id to bring back]");
        std::process::exit(2);
    };
    let mtm = MainThreadMarker::new().expect("main thread");
    NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let app = find(target);
    wait(0.3);
    println!("before: {target} hidden {}, active {}, in front: {}", app.isHidden(), app.isActive(), front());
    let started = std::time::Instant::now();
    let accepted = app.hide();
    println!("hide() returned {accepted}");
    // GL_BACK=activate|open: how the second app is asked forward, at once
    // (as the feature's watchdog does). Default: after the timeline.
    let how = std::env::var("GL_BACK").unwrap_or_default();
    let back = args.get(1).map(|b| find(b));
    if let Some(back) = &back {
        match how.as_str() {
            "activate" => println!("activate() returned {}", back.activateWithOptions(NSApplicationActivationOptions::empty())),
            "open" => open(back),
            _ => {}
        }
    }
    // A timeline: every change of "hidden" and of the app in front, for 3 s.
    let mut last = (app.isHidden(), front());
    println!("[{:5.2}s] hidden {}, in front: {}", started.elapsed().as_secs_f64(), last.0, last.1);
    while started.elapsed().as_secs_f64() < 3.0 {
        wait(0.02);
        let now = (app.isHidden(), front());
        if now != last {
            println!("[{:5.2}s] hidden {}, in front: {}", started.elapsed().as_secs_f64(), now.0, now.1);
            last = now;
        }
    }
    if let (Some(back), "") = (&back, how.as_str()) {
        let accepted = back.activateWithOptions(NSApplicationActivationOptions::empty());
        wait(1.0);
        println!("activate() returned {accepted}; after 1s: active {}, in front: {}", back.isActive(), front());
    }
    // Leave things as they were.
    if app.isHidden() {
        app.unhide();
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Open the app again, as a click on its Dock icon does.
fn open(app: &NSRunningApplication) {
    let Some(url) = app.bundleURL() else { return };
    let configuration = objc2_app_kit::NSWorkspaceOpenConfiguration::configuration();
    objc2_app_kit::NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(&url, &configuration, None);
    println!("asked the workspace to open it");
}
