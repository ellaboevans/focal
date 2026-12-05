//! Spike S9 (docs/09-roadmap.md, ADR-033): the overlay process runs with the
//! Prohibited activation policy so it never takes focus. Can it still own a
//! menu-bar item with a working menu, and how should Settings be shown?
//!
//!   (a) switch this process to Accessory while Settings is open, then back
//!   (b) run Settings as a separate process (spikes/s9-settings-slint)
//!
//! Usage:
//!   s9-menubar-shell [auto]        automated run of every check (about 25 s)
//!   s9-menubar-shell manual [s]    menu-bar item for s seconds (default 120);
//!                                  use its menu by hand, every step is logged
//!
//! S9_SETTINGS_BIN=<path> points at the Slint binary (default: the sibling
//! spike's release build). S9_SNAPSHOT_DIR=<dir> captures the screens.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("S9 is a macOS spike");
}

#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::{Cell, RefCell};
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::ptr::NonNull;
    use std::sync::mpsc;
    use std::time::Instant;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
        NSBackingStoreType, NSColor, NSEventMask, NSMenu, NSMenuItem, NSNormalWindowLevel,
        NSRunningApplication, NSScreen, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
        NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
        NSVisualEffectView, NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode,
        NSWindowStyleMask, NSWorkspace,
    };
    use objc2_core_foundation::{CFArray, CFString};
    use objc2_core_graphics::{
        CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowLayer, kCGWindowNumber,
        kCGWindowOwnerPID,
    };
    use objc2_foundation::{
        NSArray, NSDate, NSDefaultRunLoopMode, NSDictionary, NSNumber, NSObjectProtocol, NSPoint,
        NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer, ns_string,
    };

    // ---------- window list (as in S2/S4) ----------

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

    fn directly_below(target: i64, overlays: &[i64]) -> bool {
        let normal: Vec<i64> = stack().into_iter().filter(|w| w.2 == 0).map(|w| w.0).collect();
        let Some(t) = normal.iter().position(|&n| n == target) else { return false };
        let below: Vec<i64> = normal.iter().skip(t + 1).take(overlays.len()).copied().collect();
        overlays.iter().all(|o| below.contains(o))
    }

    // ---------- shared state ----------

    thread_local! {
        static START: Instant = Instant::now();
        static OVERLAYS: RefCell<Vec<Retained<NSWindow>>> = const { RefCell::new(Vec::new()) };
        static SETTINGS: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
        static CHILD: RefCell<Option<Child>> = const { RefCell::new(None) };
        static SETTINGS_OPEN_A: Cell<bool> = const { Cell::new(false) };
        static LAST_FRONT: Cell<i32> = const { Cell::new(0) };
    }

    fn log(msg: impl AsRef<str>) {
        let t = START.with(|s| s.elapsed().as_secs_f64());
        println!("[{t:7.3}] {}", msg.as_ref());
    }

    fn own_pid() -> i32 {
        std::process::id() as i32
    }

    fn front() -> (i32, String) {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| (a.processIdentifier(), a.localizedName().map(|n| n.to_string()).unwrap_or_default()))
            .unwrap_or((0, "?".into()))
    }

    fn front_app() -> Option<Retained<NSRunningApplication>> {
        NSWorkspace::sharedWorkspace().frontmostApplication()
    }

    fn overlay_nums() -> Vec<i64> {
        OVERLAYS.with(|o| o.borrow().iter().map(|w| w.windowNumber() as i64).collect())
    }

    fn overlays_on_screen() -> bool {
        let nums = overlay_nums();
        let s = stack();
        !nums.is_empty() && nums.iter().all(|n| s.iter().any(|w| w.0 == *n))
    }

    fn snapshot(tag: &str) {
        if let Ok(dir) = std::env::var("S9_SNAPSHOT_DIR") {
            let files = [format!("{dir}/{tag}-0.png"), format!("{dir}/{tag}-1.png")];
            let ok = Command::new("screencapture").arg("-x").args(&files).status().is_ok_and(|s| s.success());
            log(format!("    snapshot {tag}: {}", if ok { "ok" } else { "failed" }));
        }
    }

    /// Run the event loop (events and default-mode timers) until `cond` holds.
    /// Returns the wait in ms, or None after `timeout` seconds.
    fn pump_until(mtm: MainThreadMarker, timeout: f64, cond: impl Fn() -> bool) -> Option<f64> {
        let app = NSApplication::sharedApplication(mtm);
        let start = Instant::now();
        loop {
            if cond() {
                return Some(start.elapsed().as_secs_f64() * 1000.0);
            }
            if start.elapsed().as_secs_f64() > timeout {
                return None;
            }
            let until = NSDate::dateWithTimeIntervalSinceNow(0.002);
            if let Some(ev) =
                app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), unsafe { NSDefaultRunLoopMode }, true)
            {
                app.sendEvent(&ev);
            }
        }
    }

    fn pump(mtm: MainThreadMarker, seconds: f64) {
        pump_until(mtm, seconds, || false);
    }

    fn ms(v: Option<f64>) -> String {
        v.map(|m| format!("{m:.0} ms")).unwrap_or_else(|| "NO (timed out)".into())
    }

    // ---------- overlays: normal level, kept below the focused window (S4) ----------

    fn make_overlays(mtm: MainThreadMarker) {
        let windows: Vec<Retained<NSWindow>> = NSScreen::screens(mtm)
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
            .collect();
        OVERLAYS.with(|o| *o.borrow_mut() = windows);
    }

    /// The frontmost app's front normal window, never an overlay.
    fn focus_target() -> Option<i64> {
        let pid = front().0;
        let nums = overlay_nums();
        stack().into_iter().find(|w| w.1 == pid && w.2 == 0 && !nums.contains(&w.0)).map(|w| w.0)
    }

    /// Every 100 ms: keep the overlays directly below the focused window, log
    /// focus changes, and finish a policy-switch Settings session (option a)
    /// once its window has closed.
    fn start_tracker(mtm: MainThreadMarker) {
        let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
            let (pid, name) = front();
            if LAST_FRONT.with(|l| l.replace(pid)) != pid {
                log(format!("  focus -> {name} (pid {pid}{})", if pid == own_pid() { ", us" } else { "" }));
            }
            let visible = OVERLAYS.with(|o| o.borrow().first().is_some_and(|w| w.isVisible()));
            if visible && let Some(target) = focus_target() {
                let nums = overlay_nums();
                if !directly_below(target, &nums) {
                    OVERLAYS.with(|o| {
                        for w in o.borrow().iter() {
                            w.orderWindow_relativeTo(NSWindowOrderingMode::Below, target as isize);
                        }
                    });
                }
            }
            if SETTINGS_OPEN_A.with(|s| s.get())
                && !SETTINGS.with(|s| s.borrow().as_ref().is_some_and(|w| w.isVisible()))
            {
                SETTINGS_OPEN_A.with(|s| s.set(false));
                let app = NSApplication::sharedApplication(mtm);
                let ok = app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
                log(format!("(a) Settings closed: policy -> Prohibited ({ok}), front now {}", front().1));
            }
            if let Some(status) = CHILD.with(|c| c.borrow_mut().as_mut().and_then(|ch| ch.try_wait().ok().flatten())) {
                CHILD.with(|c| *c.borrow_mut() = None);
                log(format!("(b) Settings process exited ({status}), front now {}", front().1));
            }
        });
        let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.1, true, &block) };
    }

    fn toggle_overlays() {
        OVERLAYS.with(|o| {
            for w in o.borrow().iter() {
                if w.isVisible() { w.orderOut(None) } else { w.orderFrontRegardless() }
            }
        });
        log(format!("toggle: overlays visible = {}", OVERLAYS.with(|o| o.borrow()[0].isVisible())));
    }

    // ---------- Settings, option (a): policy switch in this process ----------

    fn settings_window(mtm: MainThreadMarker) -> Retained<NSWindow> {
        SETTINGS.with(|s| {
            s.borrow_mut()
                .get_or_insert_with(|| {
                    let w = unsafe {
                        NSWindow::initWithContentRect_styleMask_backing_defer(
                            mtm.alloc::<NSWindow>(),
                            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(520.0, 420.0)),
                            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable,
                            NSBackingStoreType::Buffered,
                            false,
                        )
                    };
                    unsafe { w.setReleasedWhenClosed(false) };
                    w.setTitle(ns_string!("Focal Settings (spike, option a)"));
                    w.center();
                    w
                })
                .clone()
        })
    }

    /// Returns (policy switch ok, wait for us to be frontmost, method used).
    fn open_settings_a(mtm: MainThreadMarker) -> (bool, Option<f64>, &'static str) {
        let app = NSApplication::sharedApplication(mtm);
        let ok = app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let w = settings_window(mtm);
        w.makeKeyAndOrderFront(None);
        app.activate();
        SETTINGS_OPEN_A.with(|s| s.set(true));
        let me = own_pid();
        let wait = pump_until(mtm, 1.0, || front().0 == me);
        if wait.is_some() {
            return (ok, wait, "activate()");
        }
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        let wait2 = pump_until(mtm, 1.0, || front().0 == me);
        (ok, wait2.map(|m| m + 1000.0), "activateIgnoringOtherApps(true)")
    }

    // ---------- Settings, option (b): separate process ----------

    fn settings_bin() -> String {
        std::env::var("S9_SETTINGS_BIN").unwrap_or_else(|_| {
            let exe = std::env::current_exe().unwrap();
            // spikes/s9-menubar-shell/target/release/<exe> -> spikes/s9-settings-slint/...
            let spikes = exe.ancestors().nth(4).unwrap().to_path_buf();
            spikes.join("s9-settings-slint/target/release/s9-settings-slint").display().to_string()
        })
    }

    fn spawn_settings_b(close_after: Option<f64>) -> Option<(Child, mpsc::Receiver<String>)> {
        let mut cmd = Command::new(settings_bin());
        if let Some(s) = close_after {
            cmd.args(["--close-after", &s.to_string()]);
        }
        let mut child = cmd.stdout(Stdio::piped()).spawn().map_err(|e| log(format!("(b) cannot start {}: {e}", settings_bin()))).ok()?;
        let out = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        Some((child, rx))
    }

    fn rss_mb(pid: u32) -> Option<f64> {
        let out = Command::new("ps").args(["-o", "rss=", "-p", &pid.to_string()]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok().map(|kb| kb / 1024.0)
    }

    // ---------- menu-bar item ----------

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FocalS9MenuTarget"]
        struct MenuTarget;

        impl MenuTarget {
            #[unsafe(method(toggle:))]
            fn toggle(&self, _sender: Option<&AnyObject>) {
                toggle_overlays();
            }

            #[unsafe(method(settingsA:))]
            fn settings_a(&self, _sender: Option<&AnyObject>) {
                log(format!("menu: Settings (a), front before: {}", front().1));
                let (ok, wait, how) = open_settings_a(self.mtm());
                log(format!("(a) policy -> Accessory ({ok}); we became frontmost: {} via {how}", ms(wait)));
            }

            #[unsafe(method(settingsB:))]
            fn settings_b(&self, _sender: Option<&AnyObject>) {
                log(format!("menu: Settings (b), front before: {}", front().1));
                if CHILD.with(|c| c.borrow().is_some()) {
                    log("(b) already running");
                    return;
                }
                if let Some((child, _rx)) = spawn_settings_b(None) {
                    log(format!("(b) started pid {}", child.id()));
                    CHILD.with(|c| *c.borrow_mut() = Some(child));
                }
            }

            #[unsafe(method(quit:))]
            fn quit(&self, _sender: Option<&AnyObject>) {
                log("menu: Quit");
                std::process::exit(0);
            }
        }

        unsafe impl NSObjectProtocol for MenuTarget {}
    );

    impl MenuTarget {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = mtm.alloc::<Self>().set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    fn make_status_item(mtm: MainThreadMarker, target: &MenuTarget) -> (Retained<NSStatusItem>, Retained<NSMenu>) {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = item.button(mtm) {
            button.setTitle(ns_string!("◐ Focal"));
        }
        let menu = NSMenu::new(mtm);
        let entries = [
            ("Toggle blur", sel!(toggle:)),
            ("Settings… (a: policy switch)", sel!(settingsA:)),
            ("Settings… (b: separate process)", sel!(settingsB:)),
            ("Quit", sel!(quit:)),
        ];
        for (title, action) in entries {
            let mi = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc::<NSMenuItem>(), &NSString::from_str(title), Some(action), ns_string!(""))
            };
            unsafe { mi.setTarget(Some(target)) };
            menu.addItem(&mi);
        }
        item.setMenu(Some(&menu));
        (item, menu)
    }

    // ---------- entry ----------

    pub fn run() {
        START.with(|_| ());
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        let before = front();
        app.finishLaunching();
        make_overlays(mtm);
        start_tracker(mtm);
        let target = MenuTarget::new(mtm);
        let (item, menu) = make_status_item(mtm, &target);
        log(format!("pid {}, overlays {:?}, front at launch: {}", own_pid(), overlay_nums(), before.1));

        match args.first().map(String::as_str) {
            Some("manual") => {
                let secs: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(120.0);
                log(format!("manual mode for {secs:.0} s: click \"◐ Focal\" in the menu bar"));
                pump(mtm, secs);
                if let Some(mut c) = CHILD.with(|c| c.borrow_mut().take()) {
                    let _ = c.kill();
                }
            }
            _ => auto(mtm, &item, &menu, before),
        }
        let _keep = (target, item, menu);
    }

    fn auto(mtm: MainThreadMarker, item: &NSStatusItem, menu: &NSMenu, before: (i32, String)) {
        let app = NSApplication::sharedApplication(mtm);
        pump(mtm, 0.6);
        let mut fails = 0;
        let mut check = |label: &str, pass: bool, detail: String| {
            if !pass {
                fails += 1;
            }
            log(format!("{} {label}: {detail}", if pass { "PASS" } else { "FAIL" }));
        };

        // 1. Status item exists and is on screen; launching took no focus.
        let button = item.button(mtm).unwrap();
        let bw = button.window().unwrap();
        let num = bw.windowNumber() as i64;
        let entry = stack().into_iter().find(|w| w.0 == num);
        let frame = bw.frame();
        // On macOS 27 the item is drawn by the system, outside our process: its
        // button window's number is a placeholder that is not in the window list.
        let on_a_screen = NSScreen::screens(mtm).iter().any(|s| {
            let f = s.frame();
            let (cx, cy) = (frame.origin.x + frame.size.width / 2.0, frame.origin.y + frame.size.height / 2.0);
            cx >= f.origin.x && cx <= f.origin.x + f.size.width && cy >= f.origin.y && cy <= f.origin.y + f.size.height
        });
        check(
            "status item visible under Prohibited",
            item.isVisible() && on_a_screen && frame.size.width > 0.0,
            format!(
                "isVisible={}, centre on a screen={on_a_screen} (x={:.0} y={:.0} w={:.0} h={:.0}); button window {num:#x} in our window list={} (system-hosted when false)",
                item.isVisible(), frame.origin.x, frame.origin.y, frame.size.width, frame.size.height, entry.is_some()
            ),
        );
        let now = front();
        check("no focus taken at launch", now.0 == before.0, format!("front {} -> {}", before.1, now.1));
        snapshot("1-menubar");

        // 2. Open the menu programmatically; close it from a timer that also
        // runs in the menu-tracking run-loop mode.
        let seen: std::rc::Rc<RefCell<(Vec<(i64, i64)>, String)>> = Default::default();
        {
            let seen = seen.clone();
            let menu_ptr: Retained<NSMenu> = menu.retain();
            let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
                let me = own_pid();
                let windows: Vec<(i64, i64)> = stack().into_iter().filter(|w| w.1 == me && w.2 > 25).map(|w| (w.0, w.2)).collect();
                *seen.borrow_mut() = (windows, front().1);
                snapshot("2-menu-open");
                menu_ptr.cancelTracking();
            });
            let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(0.6, false, &block) };
            unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        }
        let t = Instant::now();
        unsafe { button.performClick(None) };
        let tracked = t.elapsed().as_secs_f64();
        let (menu_windows, front_during) = seen.borrow().clone();
        check(
            "menu opens under Prohibited",
            !menu_windows.is_empty(),
            format!("menu windows (num, layer) {menu_windows:?}, tracking lasted {tracked:.2} s, front while open: {front_during}"),
        );
        check("opening the menu takes no focus", front_during == before.1 && front().0 == before.0, format!("front {}", front().1));

        // 3. Menu actions reach our target.
        let count = || { let n = overlay_nums(); stack().iter().filter(|w| n.contains(&w.0)).count() };
        menu.performActionForItemAtIndex(0);
        let gone = pump_until(mtm, 1.5, || count() == 0);
        let left = count();
        menu.performActionForItemAtIndex(0);
        let back = pump_until(mtm, 1.5, overlays_on_screen);
        check(
            "menu action reaches target (toggle off/on)",
            gone.is_some() && back.is_some(),
            format!("off: left the window list after {} ({left} still listed), on: back after {}", ms(gone), ms(back)),
        );

        // 4. Option (a): policy switch, three ways of handing focus back.
        for (i, strategy) in ["natural", "yield", "hide"].into_iter().enumerate() {
            let prev_app = front_app().unwrap();
            let prev = (prev_app.processIdentifier(), prev_app.localizedName().map(|n| n.to_string()).unwrap_or_default());
            log(format!("-- option (a) cycle {} (return: {strategy}), front: {}", i + 1, prev.1));
            let (ok, wait, how) = open_settings_a(mtm);
            check("(a) Settings becomes frontmost", wait.is_some(), format!("policy switch ok={ok}, {} via {how}", ms(wait)));
            let w = settings_window(mtm);
            let wn = w.windowNumber() as i64;
            let key = pump_until(mtm, 1.0, || w.isKeyWindow());
            let sharp = pump_until(mtm, 1.0, || directly_below(wn, &overlay_nums()));
            check(
                "(a) Settings is key and sharp (overlays below it)",
                key.is_some() && sharp.is_some(),
                format!("key after {}, overlays below after {}", ms(key), ms(sharp)),
            );
            if i == 0 {
                snapshot("3-settings-a");
            }

            let t = Instant::now();
            match strategy {
                "yield" => {
                    app.yieldActivationToApplication(&prev_app);
                    w.close();
                    let r = prev_app.activateFromApplication_options(&NSRunningApplication::currentApplication(), NSApplicationActivationOptions::empty());
                    log(format!("   yieldActivationToApplication + activateFromApplication -> {r}"));
                }
                "hide" => {
                    w.close();
                    app.hide(None);
                }
                _ => w.close(),
            }
            let ok = app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
            SETTINGS_OPEN_A.with(|s| s.set(false));
            let mut back = pump_until(mtm, 1.5, || front().0 == prev.0);
            let mut how = strategy.to_string();
            if back.is_none() {
                let r = prev_app.activateWithOptions(NSApplicationActivationOptions::empty());
                back = pump_until(mtm, 1.0, || front().0 == prev.0).map(|m| m + t.elapsed().as_secs_f64() * 1000.0);
                how = format!("{strategy}, then fallback activateWithOptions ({r})");
            } else {
                back = Some(t.elapsed().as_secs_f64() * 1000.0);
            }
            check(
                "(a) focus returns to the previous app",
                back.is_some(),
                format!("policy -> Prohibited ok={ok}; back to {} after {} ({how}); front now {}", prev.1, ms(back), front().1),
            );
            if strategy == "hide" {
                let hidden_overlays = !overlays_on_screen();
                app.unhideWithoutActivation();
                let shown = pump_until(mtm, 1.0, overlays_on_screen);
                pump(mtm, 0.3);
                check(
                    "(a) hide: unhideWithoutActivation restores overlays, keeps focus",
                    shown.is_some() && front().0 == prev.0,
                    format!("hide() also hid the overlays={hidden_overlays}; back after {}; front now {}", ms(shown), front().1),
                );
            }
            let target = focus_target();
            let resettled = target.and_then(|t| pump_until(mtm, 1.0, || directly_below(t, &overlay_nums())));
            check(
                "(a) overlays survive and re-settle below the app",
                overlays_on_screen() && resettled.is_some(),
                format!("on screen={}, below {} after {}{}", overlays_on_screen(), front().1, ms(resettled),
                    if resettled.is_none() { format!("; normal-layer stack (num, pid) {:?}, target {target:?}", stack().into_iter().filter(|w| w.2 == 0).take(6).map(|w| (w.0, w.1)).collect::<Vec<_>>()) } else { String::new() }),
            );
            pump(mtm, 0.4);
        }

        // 5. Option (b): separate Slint process, three launches.
        if !std::path::Path::new(&settings_bin()).exists() {
            log(format!("SKIP option (b): {} not built", settings_bin()));
        }
        for run in 1..=3 {
            if !std::path::Path::new(&settings_bin()).exists() {
                break;
            }
            let prev = front();
            log(format!("-- option (b) launch {run}, front: {}", prev.1));
            let t = Instant::now();
            let Some((child, rx)) = spawn_settings_b(Some(2.5)) else { break };
            let child = RefCell::new(child);
            let cpid = child.borrow().id() as i32;
            let window_ms = pump_until(mtm, 5.0, || stack().iter().any(|w| w.1 == cpid && w.2 == 0));
            let front_ms = pump_until(mtm, 2.0, || front().0 == cpid).map(|_| t.elapsed().as_secs_f64() * 1000.0);
            let ready = rx.try_iter().find_map(|l| l.strip_prefix("ready ").map(str::to_owned));
            check(
                "(b) Settings window appears and takes focus",
                window_ms.is_some() && front_ms.is_some(),
                format!("window on screen after {}, frontmost after {}, Slint ready after {} ms (inside the process)", ms(window_ms), ms(front_ms), ready.as_deref().unwrap_or("?")),
            );
            let cw = stack().into_iter().find(|w| w.1 == cpid && w.2 == 0).map(|w| w.0);
            let sharp = cw.and_then(|n| pump_until(mtm, 1.0, || directly_below(n, &overlay_nums())));
            check("(b) Settings window is sharp (overlays below it)", sharp.is_some(), format!("after {}", ms(sharp)));
            pump(mtm, 0.5);
            log(format!("   memory (RSS) {:.1} MB", rss_mb(child.borrow().id()).unwrap_or(f64::NAN)));
            if run == 1 {
                snapshot("4-settings-b");
            }
            let exited = pump_until(mtm, 5.0, || matches!(child.borrow_mut().try_wait(), Ok(Some(_))));
            let t_exit = Instant::now();
            let back = exited.and_then(|_| pump_until(mtm, 1.5, || front().0 == prev.0));
            let values = rx.try_iter().find(|l| l.starts_with("values")).unwrap_or_default();
            check(
                "(b) focus returns after Settings quits",
                back.is_some(),
                format!("back to {} after {} (front now {}); {values}", prev.1, ms(back), front().1),
            );
            let _ = t_exit;
            pump(mtm, 0.4);
        }

        log(format!("done: {} failed check(s)", fails));
    }
}
