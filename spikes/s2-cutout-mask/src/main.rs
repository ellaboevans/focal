//! Spike S2 (docs/09-roadmap.md): the S1 overlay, with a rounded hole cut
//! at the focused window through an even-odd CAShapeLayer mask. The window's
//! bounds come from the on-screen window list, which needs no permission.
//!
//! Usage:
//!   s2-cutout-mask [seconds] [corner-radius]          track the frontmost app's window
//!   s2-cutout-mask --self-test [seconds] [radius]     move our own test window in a
//!                                                      circle at 60 fps and measure how
//!                                                      far the window list lags behind
//!
//! Polling: every 120 Hz tick while a mouse button is down (drags), otherwise
//! every 250 ms. Self-test polls every tick. Prints stats at exit.
//! S2_SNAPSHOT_DIR=<dir> captures the main display 2 s in (test harness).

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("S2 is a macOS spike");
}

#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent,
        NSFloatingWindowLevel, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
        NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowCollectionBehavior,
        NSWindowStyleMask, NSWorkspace,
    };
    use objc2_core_foundation::{CFArray, CFString};
    use objc2_core_graphics::{
        CGMutablePath, CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds,
        kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
    };
    use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString, NSTimer, ns_string};
    use objc2_quartz_core::{CAShapeLayer, CATransaction, kCAFillRuleEvenOdd};

    struct Overlay {
        screen_frame: NSRect,
        mask: Retained<CAShapeLayer>,
    }

    enum Target {
        Frontmost,
        Window(i64),
    }

    struct State {
        overlays: Vec<Overlay>,
        primary_height: f64,
        radius: f64,
        own_pid: i32,
        target: Target,
        last_hole: Option<NSRect>,
        last_target: Option<i64>,
        full_us: Vec<u128>,
        single_us: Vec<u128>,
        last_poll: Instant,
        started: Instant,
        seconds: u64,
        test_window: Option<Retained<NSWindow>>,
        query_us: Vec<u128>,
        lag_px: Vec<f64>,
        polls: u64,
        polls_dragging: u64,
        mask_updates: u64,
        no_window: u64,
    }

    fn cf_key(key: &CFString) -> &NSString {
        // CFString and NSString are toll-free bridged.
        unsafe { &*(key as *const CFString as *const NSString) }
    }

    fn number(dict: &NSDictionary<NSString, AnyObject>, key: &NSString) -> Option<f64> {
        dict.objectForKey(key)?.downcast_ref::<NSNumber>().map(|n| n.doubleValue())
    }

    /// Front-to-back on-screen windows as (number, owner pid, layer, bounds in
    /// Cocoa global coordinates).
    fn window_list(primary_height: f64) -> Vec<(i64, i32, i64, NSRect)> {
        query(
            primary_height,
            CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
            0,
        )
    }

    /// Only the given window: the cheap query used while it is being dragged.
    fn single_window(primary_height: f64, num: i64) -> Vec<(i64, i32, i64, NSRect)> {
        query(primary_height, CGWindowListOption::OptionIncludingWindow, num as u32)
    }

    fn query(primary_height: f64, option: CGWindowListOption, relative: u32) -> Vec<(i64, i32, i64, NSRect)> {
        let Some(list) = CGWindowListCopyWindowInfo(option, relative) else {
            return Vec::new();
        };
        // CFArray of CFDictionary is toll-free bridged to NSArray of NSDictionary.
        let array: &NSArray<NSDictionary<NSString, AnyObject>> =
            unsafe { &*((&*list) as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
        let (k_num, k_pid, k_layer, k_bounds) = unsafe {
            (cf_key(kCGWindowNumber), cf_key(kCGWindowOwnerPID), cf_key(kCGWindowLayer), cf_key(kCGWindowBounds))
        };
        let mut out = Vec::new();
        for dict in array.iter() {
            let (Some(num), Some(pid), Some(layer)) =
                (number(&dict, k_num), number(&dict, k_pid), number(&dict, k_layer))
            else {
                continue;
            };
            let Some(bounds) = dict.objectForKey(k_bounds) else { continue };
            let bounds: &NSDictionary<NSString, AnyObject> =
                unsafe { &*(Retained::as_ptr(&bounds) as *const NSDictionary<NSString, AnyObject>) };
            let (Some(x), Some(y), Some(w), Some(h)) = (
                number(bounds, ns_string!("X")),
                number(bounds, ns_string!("Y")),
                number(bounds, ns_string!("Width")),
                number(bounds, ns_string!("Height")),
            ) else {
                continue;
            };
            // CG global space: origin at the primary display's top-left, y down.
            // Cocoa: origin at its bottom-left, y up.
            let rect = NSRect::new(NSPoint::new(x, primary_height - (y + h)), NSSize::new(w, h));
            out.push((num as i64, pid as i32, layer as i64, rect));
        }
        out
    }

    fn set_hole(state: &mut State, hole: Option<NSRect>) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for overlay in &state.overlays {
            let size = overlay.screen_frame.size;
            let path = CGMutablePath::new();
            unsafe {
                CGMutablePath::add_rect(Some(&path), std::ptr::null(), NSRect::new(NSPoint::new(0.0, 0.0), size));
                if let Some(h) = hole {
                    let local = NSRect::new(
                        NSPoint::new(h.origin.x - overlay.screen_frame.origin.x, h.origin.y - overlay.screen_frame.origin.y),
                        h.size,
                    );
                    CGMutablePath::add_rounded_rect(Some(&path), std::ptr::null(), local, state.radius, state.radius);
                }
            }
            overlay.mask.setPath(Some(&path));
        }
        CATransaction::commit();
        state.mask_updates += 1;
    }

    fn tick(state: &mut State) {
        let now = Instant::now();
        let dragging = NSEvent::pressedMouseButtons() != 0;

        // Self-test: move the test window along a circle at the tick rate.
        if let Some(win) = &state.test_window {
            let t = state.started.elapsed().as_secs_f64();
            let (cx, cy) = (500.0, 400.0);
            let angle = t * std::f64::consts::TAU / 2.0; // one lap every 2 s
            win.setFrameOrigin(NSPoint::new(cx + 220.0 * angle.cos(), cy + 220.0 * angle.sin()));
        }

        let self_test = state.test_window.is_some();
        let no_track = std::env::var("S2_NO_TRACK").is_ok();
        let due = !no_track
            && (self_test || dragging || now.duration_since(state.last_poll) >= Duration::from_millis(250));
        if due {
            state.last_poll = now;
            state.polls += 1;
            if dragging {
                state.polls_dragging += 1;
            }
            let front_pid = NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .map(|app| app.processIdentifier());
            // Fast path while moving: ask for the known target window only, and
            // re-check the full list every 30th poll in case focus changed.
            let fast = (dragging || self_test) && state.polls % 30 != 0;
            let q = Instant::now();
            let list = match (fast, state.last_target) {
                (true, Some(n)) => single_window(state.primary_height, n),
                _ => window_list(state.primary_height),
            };
            let us = q.elapsed().as_micros();
            state.query_us.push(us);
            if fast && state.last_target.is_some() { state.single_us.push(us) } else { state.full_us.push(us) }
            let found = list.iter().find(|(num, pid, layer, _)| match state.target {
                Target::Window(n) => *num == n,
                Target::Frontmost => *layer == 0 && Some(*pid) == front_pid && *pid != state.own_pid,
            });
            let hole = found.map(|(_, _, _, rect)| *rect);
            state.last_target = found.map(|(num, ..)| *num);
            if hole.is_none() {
                state.no_window += 1;
                if state.no_window <= 2 {
                    println!("no target: front pid {front_pid:?}, own pid {}; list:", state.own_pid);
                    for (num, pid, layer, r) in list.iter().take(8) {
                        println!(
                            "   win {num:6} pid {pid:6} layer {layer:4} origin ({:.0},{:.0}) size {:.0}x{:.0}",
                            r.origin.x, r.origin.y, r.size.width, r.size.height
                        );
                    }
                }
            }
            if let (Some(win), Some(reported)) = (&state.test_window, hole) {
                let actual = win.frame();
                let dx = actual.origin.x - reported.origin.x;
                let dy = actual.origin.y - reported.origin.y;
                state.lag_px.push((dx * dx + dy * dy).sqrt());
            }
            if hole != state.last_hole {
                if state.test_window.is_none() {
                    match found {
                        Some((num, pid, _, r)) => println!(
                            "hole -> win {num} pid {pid} origin ({:.0},{:.0}) size {:.0}x{:.0}",
                            r.origin.x, r.origin.y, r.size.width, r.size.height
                        ),
                        None => println!("hole -> none"),
                    }
                }
                state.last_hole = hole;
                set_hole(state, hole);
            }
        }

        if state.started.elapsed() >= Duration::from_secs(state.seconds) {
            report(state);
            std::process::exit(0);
        }
    }

    fn percentile(sorted: &[f64], p: f64) -> f64 {
        if sorted.is_empty() {
            return 0.0;
        }
        sorted[((sorted.len() - 1) as f64 * p).round() as usize]
    }

    fn report(state: &State) {
        let wall = state.started.elapsed().as_secs_f64();
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
        let cpu = usage.ru_utime.tv_sec as f64 + usage.ru_utime.tv_usec as f64 / 1e6
            + usage.ru_stime.tv_sec as f64 + usage.ru_stime.tv_usec as f64 / 1e6;
        let mut q: Vec<f64> = state.query_us.iter().map(|&u| u as f64).collect();
        q.sort_by(f64::total_cmp);
        let mean_q = q.iter().sum::<f64>() / q.len().max(1) as f64;
        println!("--- S2 report ---");
        println!("wall {wall:.1}s, process CPU {cpu:.2}s = {:.1}% of one core", 100.0 * cpu / wall);
        println!(
            "polls {} (while a mouse button was down: {}), mask updates {}, polls with no target window {}",
            state.polls, state.polls_dragging, state.mask_updates, state.no_window
        );
        println!(
            "window-list query: mean {mean_q:.0}us, p50 {:.0}us, p95 {:.0}us, max {:.0}us",
            percentile(&q, 0.5), percentile(&q, 0.95), percentile(&q, 1.0)
        );
        for (name, v) in [("full list", &state.full_us), ("single window", &state.single_us)] {
            let mut v: Vec<f64> = v.iter().map(|&u| u as f64).collect();
            v.sort_by(f64::total_cmp);
            if !v.is_empty() {
                println!("  {name}: n {}, p50 {:.0}us, p95 {:.0}us", v.len(), percentile(&v, 0.5), percentile(&v, 0.95));
            }
        }
        if !state.lag_px.is_empty() {
            let mut l = state.lag_px.clone();
            l.sort_by(f64::total_cmp);
            // Speed along the circle: 2*pi*220 pt per 2 s.
            let speed = std::f64::consts::TAU * 220.0 / 2.0;
            let frame_px = speed / 60.0;
            let exact = l.iter().filter(|&&v| v < 0.5).count();
            println!(
                "self-test lag (reported vs actual window origin): p50 {:.1}pt, p95 {:.1}pt, max {:.1}pt; exact {}/{}",
                percentile(&l, 0.5), percentile(&l, 0.95), percentile(&l, 1.0), exact, l.len()
            );
            println!("for scale: the test window moves {speed:.0} pt/s = {frame_px:.1} pt per 60 Hz frame");
        }
    }

    pub fn run() {
        let mut args: Vec<String> = std::env::args().skip(1).collect();
        let self_test = if let Some(i) = args.iter().position(|a| a == "--self-test") {
            args.remove(i);
            true
        } else {
            false
        };
        let seconds: u64 = args.first().and_then(|s| s.parse().ok()).unwrap_or(8);
        let radius: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(16.0);

        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        // Experiment: S2_POLICY=accessory (default) | prohibited, S2_DEACTIVATE=1.
        let policy = std::env::var("S2_POLICY").unwrap_or_else(|_| "prohibited".into());
        app.setActivationPolicy(match policy.as_str() {
            "accessory" => NSApplicationActivationPolicy::Accessory,
            _ => NSApplicationActivationPolicy::Prohibited,
        });
        let before = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
        println!("policy {policy}; frontmost before launch: pid {before:?}");

        let screens = NSScreen::screens(mtm);
        let primary_height = screens.firstObject().map(|s| s.frame().size.height).unwrap_or(0.0);

        // Diagnostic: `--list` prints the window list (front to back) and exits.
        if std::env::args().any(|a| a == "--list") {
            let front = NSWorkspace::sharedWorkspace().frontmostApplication();
            let front_pid = front.as_ref().map(|a| a.processIdentifier());
            println!("frontmost pid {front_pid:?}");
            for (i, (num, pid, layer, r)) in window_list(primary_height).iter().enumerate().take(25) {
                let mark = if Some(*pid) == front_pid { "<- frontmost app" } else { "" };
                println!(
                    "{i:2} win {num:6} pid {pid:6} layer {layer:4} origin ({:7.1},{:7.1}) size {:6.1}x{:6.1} {mark}",
                    r.origin.x, r.origin.y, r.size.width, r.size.height
                );
            }
            return;
        }
        let mut overlays = Vec::new();
        let mut windows = Vec::new();
        for screen in screens.iter() {
            let frame = screen.frame();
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
            window.setIgnoresMouseEvents(true);
            window.setLevel(NSFloatingWindowLevel);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
            let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);
            let view = NSVisualEffectView::initWithFrame(mtm.alloc::<NSVisualEffectView>(), bounds);
            view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            view.setMaterial(NSVisualEffectMaterial::FullScreenUI);
            view.setState(NSVisualEffectState::Active);
            view.setWantsLayer(true);
            let mask = CAShapeLayer::new();
            mask.setFrame(bounds);
            mask.setFillRule(unsafe { kCAFillRuleEvenOdd });
            let full = CGMutablePath::new();
            unsafe { CGMutablePath::add_rect(Some(&full), std::ptr::null(), bounds) };
            mask.setPath(Some(&full));
            let layer = view.layer().expect("layer-backed view");
            unsafe { layer.setMask(Some(&mask)) };
            window.setContentView(Some(&view));
            window.orderFrontRegardless();
            windows.push(window);
            overlays.push(Overlay { screen_frame: frame, mask });
        }

        let test_window = self_test.then(|| {
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    mtm.alloc::<NSWindow>(),
                    NSRect::new(NSPoint::new(500.0, 400.0), NSSize::new(560.0, 360.0)),
                    NSWindowStyleMask::Titled,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe { window.setReleasedWhenClosed(false) };
            window.setTitle(ns_string!("S2 test window"));
            window.setBackgroundColor(Some(&NSColor::systemOrangeColor()));
            window.orderFrontRegardless();
            window
        });
        let target = match &test_window {
            Some(w) => Target::Window(w.windowNumber() as i64),
            None => Target::Frontmost,
        };
        println!(
            "mode {}, {} overlays, radius {radius}, {seconds}s",
            if self_test { "self-test" } else { "track frontmost" },
            overlays.len()
        );

        let state = Rc::new(RefCell::new(State {
            overlays,
            primary_height,
            radius,
            own_pid: std::process::id() as i32,
            target,
            last_hole: None,
            last_target: None,
            full_us: Vec::new(),
            single_us: Vec::new(),
            last_poll: Instant::now() - Duration::from_secs(1),
            started: Instant::now(),
            seconds,
            test_window,
            query_us: Vec::new(),
            lag_px: Vec::new(),
            polls: 0,
            polls_dragging: 0,
            mask_updates: 0,
            no_window: 0,
        }));

        let timer_state = state.clone();
        let block = RcBlock::new(move |_timer: NonNull<NSTimer>| tick(&mut timer_state.borrow_mut()));
        let _timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            1.0 / std::env::var("S2_HZ").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(120.0),
            true,
            &block,
        ) };

        if let Ok(dir) = std::env::var("S2_SNAPSHOT_DIR") {
            let tag = if self_test { "self-test" } else { "track" };
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                let files = [format!("{dir}/{tag}-0.png"), format!("{dir}/{tag}-1.png")];
                let status = std::process::Command::new("screencapture").arg("-x").args(&files).status();
                println!("snapshot: {status:?} -> {files:?}");
            });
        }

        if std::env::var("S2_DEACTIVATE").is_ok() {
            let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
                let mtm = MainThreadMarker::new().unwrap();
                NSApplication::sharedApplication(mtm).deactivate();
                println!("deactivated");
            });
            let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.05, false, &block) };
        }
        let probe = RcBlock::new(move |_t: NonNull<NSTimer>| {
            let front = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
            println!("1s in: frontmost pid {front:?} (own {})", std::process::id());
        });
        let _p = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0, false, &probe) };

        let _keep = windows;
        app.run();
    }
}
