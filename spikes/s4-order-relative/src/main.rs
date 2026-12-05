//! Spike S4 (docs/09-roadmap.md): instead of S2's cut-out mask, put the
//! overlay at the normal window level and order it directly below another
//! process's window. Does macOS honour that, and does the order hold?
//!
//! Usage:
//!   s4-order-relative selftest    spawn helper processes with plain windows and
//!                                 check the stacking order after each step
//!   s4-order-relative track [s]   keep the overlay directly below the frontmost
//!                                 app's front window for s seconds
//!   s4-order-relative helper <x> <y> <r> <g> <b> <seconds> [move]
//!                                 (internal) one coloured window in its own process
//!
//! S4_SNAPSHOT_DIR=<dir> captures the screens at the key steps (test harness).

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("S4 is a macOS spike");
}

#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor,
        NSNormalWindowLevel, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
        NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowCollectionBehavior,
        NSWindowOrderingMode, NSWindowStyleMask, NSWorkspace,
    };
    use objc2_core_foundation::{CFArray, CFString};
    use objc2_core_graphics::{
        CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowLayer, kCGWindowNumber,
        kCGWindowOwnerPID,
    };
    use objc2_foundation::{NSArray, NSDate, NSDictionary, NSRunLoop, NSNumber, NSPoint, NSRect, NSSize, NSString, NSTimer, ns_string};

    fn cf_key(key: &CFString) -> &NSString {
        unsafe { &*(key as *const CFString as *const NSString) }
    }

    fn number(dict: &NSDictionary<NSString, AnyObject>, key: &NSString) -> Option<f64> {
        dict.objectForKey(key)?.downcast_ref::<NSNumber>().map(|n| n.doubleValue())
    }

    /// Front-to-back on-screen windows as (number, pid, layer).
    fn stack() -> Vec<(i64, i32, i64)> {
        let Some(list) = CGWindowListCopyWindowInfo(
            CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
            0,
        ) else {
            return Vec::new();
        };
        let array: &NSArray<NSDictionary<NSString, AnyObject>> =
            unsafe { &*((&*list) as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
        let (k_num, k_pid, k_layer) =
            unsafe { (cf_key(kCGWindowNumber), cf_key(kCGWindowOwnerPID), cf_key(kCGWindowLayer)) };
        array
            .iter()
            .filter_map(|d| {
                Some((number(&d, k_num)? as i64, number(&d, k_pid)? as i32, number(&d, k_layer)? as i64))
            })
            .collect()
    }

    /// Normal-layer windows only, front to back, as labels.
    fn describe_stack(labels: &[(i64, &str)]) -> String {
        stack()
            .iter()
            .filter(|(_, _, layer)| *layer == 0)
            .take(8)
            .map(|(num, pid, _)| {
                labels
                    .iter()
                    .find(|(n, _)| n == num)
                    .map(|(_, l)| l.to_string())
                    .unwrap_or_else(|| format!("other(pid {pid})"))
            })
            .collect::<Vec<_>>()
            .join(" > ")
    }

    /// True if every overlay sits directly below `target` in the normal layer.
    fn directly_below(target: i64, overlays: &[i64]) -> bool {
        let normal: Vec<i64> = stack().into_iter().filter(|w| w.2 == 0).map(|w| w.0).collect();
        let Some(t) = normal.iter().position(|&n| n == target) else { return false };
        // Overlays (one per screen) may sit in either order right below the target.
        let below: Vec<i64> = normal.iter().skip(t + 1).take(overlays.len()).copied().collect();
        overlays.iter().all(|o| below.contains(o))
    }

    /// Poll the window list until the overlays sit directly below `target`,
    /// spinning the run loop meanwhile; returns the wait in ms, or None after 1 s.
    fn wait_applied(target: i64, overlays: &[i64]) -> Option<f64> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            if directly_below(target, overlays) {
                return Some(start.elapsed().as_secs_f64() * 1000.0);
            }
            // Let the run loop turn: AppKit sends window ordering to the window
            // server from the run loop, so a plain sleep here would block it.
            let until = NSDate::dateWithTimeIntervalSinceNow(0.001);
            NSRunLoop::currentRunLoop().runUntilDate(&until);
        }
        None
    }

    fn after(seconds: f64, f: impl Fn() + 'static) {
        let block = RcBlock::new(move |_t: NonNull<NSTimer>| f());
        let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) };
    }

    fn snapshot(tag: &str) {
        if let Ok(dir) = std::env::var("S4_SNAPSHOT_DIR") {
            let files = [format!("{dir}/{tag}-0.png"), format!("{dir}/{tag}-1.png")];
            let ok = Command::new("screencapture").arg("-x").args(&files).status().is_ok_and(|s| s.success());
            println!("    snapshot {tag}: {}", if ok { "ok" } else { "failed" });
        }
    }

    fn make_overlays(mtm: MainThreadMarker) -> Vec<Retained<NSWindow>> {
        NSScreen::screens(mtm)
            .iter()
            .map(|screen| {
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
                // Normal level: relative ordering only works among windows of one level.
                window.setLevel(NSNormalWindowLevel);
                window.setCollectionBehavior(
                    NSWindowCollectionBehavior::CanJoinAllSpaces
                        | NSWindowCollectionBehavior::Stationary
                        | NSWindowCollectionBehavior::IgnoresCycle
                        | NSWindowCollectionBehavior::FullScreenAuxiliary,
                );
                let view = NSVisualEffectView::initWithFrame(
                    mtm.alloc::<NSVisualEffectView>(),
                    NSRect::new(NSPoint::new(0.0, 0.0), frame.size),
                );
                view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                view.setMaterial(NSVisualEffectMaterial::FullScreenUI);
                view.setState(NSVisualEffectState::Active);
                window.setContentView(Some(&view));
                window.orderFrontRegardless();
                window
            })
            .collect()
    }

    fn order_below(overlays: &[Retained<NSWindow>], target: i64) {
        for o in overlays {
            o.orderWindow_relativeTo(NSWindowOrderingMode::Below, target as isize);
        }
    }

    /// Start a helper process and read its window number from its stdout.
    fn spawn_helper(args: &[&str]) -> (Child, i64) {
        let exe = std::env::current_exe().unwrap();
        let mut child = Command::new(exe)
            .arg("helper")
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn helper");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let num = line.trim().strip_prefix("window ").and_then(|n| n.parse().ok()).expect("helper window number");
        (child, num)
    }

    fn helper(mtm: MainThreadMarker, args: &[String]) {
        let f = |i: usize, d: f64| args.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
        let (x, y, r, g, b, seconds) = (f(0, 200.0), f(1, 200.0), f(2, 1.0), f(3, 0.5), f(4, 0.0), f(5, 10.0));
        let moving = args.get(6).is_some_and(|a| a == "move");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc::<NSWindow>(),
                NSRect::new(NSPoint::new(x, y), NSSize::new(420.0, 280.0)),
                NSWindowStyleMask::Titled,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(ns_string!("S4 helper"));
        window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0)));
        window.orderFrontRegardless();
        println!("window {}", window.windowNumber());
        let w = window.clone();
        let start = Instant::now();
        let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
            let t = start.elapsed().as_secs_f64();
            if t > seconds {
                std::process::exit(0);
            }
            if moving {
                w.setFrameOrigin(NSPoint::new(x + 150.0 * t.sin(), y + 80.0 * (t * 1.3).cos()));
            }
        });
        let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0 / 60.0, true, &block) };
        let _keep = window;
        app.run();
    }

    pub fn run() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mtm = MainThreadMarker::new().expect("main thread");
        let mode = args.first().map(String::as_str).unwrap_or("selftest");
        if mode == "helper" {
            return helper(mtm, &args[1..]);
        }
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        let overlays = make_overlays(mtm);
        let overlay_nums: Vec<i64> = overlays.iter().map(|w| w.windowNumber() as i64).collect();
        println!("overlays: {overlay_nums:?}");

        match mode {
            "track" => track(overlays, overlay_nums, args.get(1).and_then(|s| s.parse().ok()).unwrap_or(6.0)),
            _ => selftest(overlays, overlay_nums),
        }
        app.run();
    }

    fn selftest(overlays: Vec<Retained<NSWindow>>, overlay_nums: Vec<i64>) {
        // Helper A: orange, moves around after a while. Helper B: blue, appears later.
        let (a_child, a) = spawn_helper(&["250", "300", "1", "0.55", "0", "11", "move"]);
        println!("helper A window {a}");
        let overlays = Rc::new(overlays);
        let nums = Rc::new(overlay_nums);
        let children = Rc::new(RefCell::new(vec![a_child]));
        let b_num = Rc::new(RefCell::new(0i64));
        let labels = {
            let nums = nums.clone();
            move |a: i64, b: i64| {
                let mut l: Vec<(i64, &'static str)> = vec![(a, "A"), (b, "B")];
                for n in nums.iter() {
                    l.push((*n, "overlay"));
                }
                l
            }
        };

        let (o, n, lab) = (overlays.clone(), nums.clone(), labels.clone());
        after(0.8, move || {
            println!("step 1: order overlay below A");
            println!("    before: {}", describe_stack(&lab(a, 0)));
            order_below(&o, a);
            println!("    after:  {}", describe_stack(&lab(a, 0)));
            println!("    directly below A: {}", directly_below(a, &n));
        });
        after(1.6, || snapshot("1-below-A"));

        let (ch, bn, lab, n) = (children.clone(), b_num.clone(), labels.clone(), nums.clone());
        after(2.2, move || {
            let (b_child, b) = spawn_helper(&["700", "420", "0.2", "0.45", "1", "9"]);
            ch.borrow_mut().push(b_child);
            *bn.borrow_mut() = b;
            println!("step 2: helper B opened (window {b}), no re-order yet");
            println!("    stack:  {}", describe_stack(&lab(a, b)));
            println!("    overlay still directly below A: {}", directly_below(a, &n));
        });

        let (o, n, bn, lab) = (overlays.clone(), nums.clone(), b_num.clone(), labels.clone());
        after(3.2, move || {
            let b = *bn.borrow();
            println!("step 3: order overlay below B");
            order_below(&o, b);
            println!("    applied after: {:?} ms", wait_applied(b, &n));
            println!("    stack:  {}", describe_stack(&lab(a, b)));
        });
        after(4.0, || snapshot("3-below-B"));

        // A keeps moving (its helper animates from the start); re-check order over time.
        for (i, t) in [5.0, 6.5, 8.0].into_iter().enumerate() {
            let (n, bn, lab) = (nums.clone(), b_num.clone(), labels.clone());
            after(t, move || {
                let b = *bn.borrow();
                println!("step 4.{i} ({t}s, A moving): stack {}", describe_stack(&lab(a, b)));
                println!("    still directly below B: {}", directly_below(b, &n));
            });
        }
        let (o, n, bn, lab) = (overlays.clone(), nums.clone(), b_num.clone(), labels.clone());
        after(8.5, move || {
            let b = *bn.borrow();
            // The lowest normal-level window that isn't ours: the overlay must move
            // down past everything above it.
            let me = std::process::id() as i32;
            let Some((t, pid)) = stack()
                .into_iter()
                .filter(|w| w.2 == 0 && w.1 != me && w.0 != a && w.0 != b)
                .last()
                .map(|w| (w.0, w.1))
            else {
                println!("step 5: no other window found");
                return;
            };
            println!("step 5: order overlay down, below the lowest other window {t} (pid {pid})");
            println!("    before: {}", describe_stack(&lab(a, b)));
            order_below(&o, t);
            println!("    applied after: {:?} ms", wait_applied(t, &n));
            println!("    after:  {}", describe_stack(&lab(a, b)));
        });
        after(9.2, || snapshot("5-below-terminal"));
        let ch = children.clone();
        after(9.8, move || {
            for c in ch.borrow_mut().iter_mut() {
                let _ = c.kill();
            }
            std::process::exit(0);
        });
        let _keep = overlays;
    }

    fn track(overlays: Vec<Retained<NSWindow>>, nums: Vec<i64>, seconds: f64) {
        let current = Rc::new(RefCell::new(0i64));
        let checks = Rc::new(RefCell::new((0u32, 0u32)));
        let overlays = Rc::new(overlays);
        let start = Instant::now();
        let (o, cur, chk) = (overlays.clone(), current.clone(), checks.clone());
        let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
            let front_pid = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
            let target = stack().into_iter().find(|w| w.2 == 0 && Some(w.1) == front_pid).map(|w| w.0);
            if let Some(t) = target {
                if t != *cur.borrow() {
                    order_below(&o, t);
                    *cur.borrow_mut() = t;
                    println!("ordered below window {t} (pid {front_pid:?})");
                }
                let mut c = chk.borrow_mut();
                c.0 += 1;
                if directly_below(t, &nums) {
                    c.1 += 1;
                }
            }
            if start.elapsed() > Duration::from_secs_f64(seconds) {
                let c = chk.borrow();
                println!("checks: overlay directly below the front window in {}/{}", c.1, c.0);
                std::process::exit(0);
            }
        });
        let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.25, true, &block) };
        after(1.5, || snapshot("track"));
        let _keep = overlays;
    }
}
