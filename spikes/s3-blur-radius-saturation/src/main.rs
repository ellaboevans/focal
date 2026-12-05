//! Spike S3 (docs/09-roadmap.md), step 1: put a behind-window material
//! overlay on the main display and print its layer tree after it renders,
//! including every layer's filters, to find where the blur radius and
//! saturation live.
//!
//! Usage:
//!   s3-blur-radius-saturation dump [material]
//!   s3-blur-radius-saturation set <radius> <saturation> [material]
//!     writes filters.gaussianBlur.inputRadius and filters.colorSaturate.inputAmount
//!     on the "backdrop" layer, reads them back, flips the view's appearance
//!     (dark/light) and reads again. S3_SNAPSHOT_DIR=<dir> captures the screens.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("S3 is a macOS spike");
}

#[cfg(target_os = "macos")]
fn main() {
    mac::run();
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, Message, msg_send};
    use objc2_app_kit::NSAppearanceCustomization;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor,
        NSFloatingWindowLevel, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
        NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowCollectionBehavior,
        NSWindowStyleMask,
    };
    use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSString, NSTimer, ns_string};
    use objc2_quartz_core::CALayer;

    pub fn describe(obj: &AnyObject) -> String {
        let desc: Retained<NSString> = unsafe { msg_send![obj, description] };
        desc.to_string()
    }

    fn class_name(obj: &AnyObject) -> String {
        obj.class().name().to_string_lossy().into_owned()
    }

    fn dump_filters(label: &str, list: Option<Retained<objc2_foundation::NSArray>>, indent: &str) {
        let Some(list) = list else { return };
        for f in list.iter() {
            println!("{indent}  {label}: [{}] {}", class_name(&f), describe(&f).replace('\n', " "));
            println!("{indent}     inputs: {}", filter_inputs(&f));
        }
    }

    /// "key=value" for every input key the filter reports.
    pub fn filter_inputs(f: &AnyObject) -> String {
        let responds: bool = unsafe { msg_send![f, respondsToSelector: objc2::sel!(inputKeys)] };
        if !responds {
            return "(no inputKeys)".into();
        }
        let keys: Option<Retained<NSArray<NSString>>> = unsafe { msg_send![f, inputKeys] };
        let Some(keys) = keys else { return "(none)".into() };
        keys.iter()
            .map(|k| {
                let v: Option<Retained<AnyObject>> = unsafe { msg_send![f, valueForKey: &*k] };
                format!("{k}={}", v.map(|v| describe(&v).replace('\n', " ")).unwrap_or_else(|| "nil".into()))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn find_named(layer: &CALayer, name: &str) -> Option<Retained<CALayer>> {
        if layer.name().is_some_and(|n| n.to_string() == name) {
            return Some(layer.retain());
        }
        unsafe { layer.sublayers() }?.iter().find_map(|s| find_named(&s, name))
    }

    pub fn dump(layer: &CALayer, depth: usize) {
        let indent = "  ".repeat(depth);
        let frame = layer.frame();
        let name = layer.name().map(|n| n.to_string()).unwrap_or_default();
        println!(
            "{indent}- {} name={name:?} frame=({:.0},{:.0} {:.0}x{:.0}) opacity={:.2} hidden={}",
            class_name(layer),
            frame.origin.x, frame.origin.y, frame.size.width, frame.size.height,
            layer.opacity(),
            layer.isHidden()
        );
        if let Some(bg) = layer.backgroundColor() {
            let c = objc2_app_kit::NSColor::colorWithCGColor(&bg);
            println!("{indent}  backgroundColor: {}", c.map(|c| describe(&c)).unwrap_or_default());
        }
        dump_filters("filter", layer.filters(), &indent);
        dump_filters("backgroundFilter", layer.backgroundFilters(), &indent);
        if let Some(c) = layer.compositingFilter() {
            println!("{indent}  compositingFilter: [{}] {}", class_name(&c), describe(&c));
        }
        if let Some(subs) = unsafe { layer.sublayers() } {
            for s in subs.iter() {
                dump(&s, depth + 1);
            }
        }
    }

    pub fn run() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mode = args.first().cloned().unwrap_or_else(|| "dump".into());
        let radius: f64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(30.0);
        let saturation: f64 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let material_arg = if mode == "set" { args.get(3) } else { args.get(1) };
        let material = match material_arg.map(String::as_str) {
            Some("hud") => NSVisualEffectMaterial::HUDWindow,
            Some("under") => NSVisualEffectMaterial::UnderWindowBackground,
            Some("menu") => NSVisualEffectMaterial::Menu,
            _ => NSVisualEffectMaterial::FullScreenUI,
        };
        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        // ADR-033: never take focus.
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);

        let screen = NSScreen::mainScreen(mtm).expect("a screen");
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
        let view = NSVisualEffectView::initWithFrame(
            mtm.alloc::<NSVisualEffectView>(),
            NSRect::new(NSPoint::new(0.0, 0.0), frame.size),
        );
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setMaterial(material);
        view.setState(NSVisualEffectState::Active);
        window.setContentView(Some(&view));
        window.orderFrontRegardless();

        let v = view.clone();
        let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
            println!("--- layer tree of the visual-effect view ---");
            if let Some(layer) = v.layer() {
                dump(&layer, 0);
            } else {
                println!("(view has no layer)");
            }
            std::process::exit(0);
        });
        if mode == "set" {
            schedule_set(&view, radius, saturation);
        } else {
            let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.6, false, &block) };
        }
        let _keep = window;
        app.run();
    }

    fn read_back(view: &NSVisualEffectView) -> String {
        let Some(root) = view.layer() else { return "no layer".into() };
        let Some(backdrop) = find_named(&root, "backdrop") else { return "no backdrop layer".into() };
        let r: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*backdrop, valueForKeyPath: ns_string!("filters.gaussianBlur.inputRadius")] };
        let s: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*backdrop, valueForKeyPath: ns_string!("filters.colorSaturate.inputAmount")] };
        format!(
            "radius={} saturation={} (backdrop {:p})",
            r.map(|v| describe(&v)).unwrap_or_else(|| "nil".into()),
            s.map(|v| describe(&v)).unwrap_or_else(|| "nil".into()),
            Retained::as_ptr(&backdrop)
        )
    }

    fn current_backdrop(view: &NSVisualEffectView) -> Option<usize> {
        let root = view.layer()?;
        find_named(&root, "backdrop").map(|b| Retained::as_ptr(&b) as usize)
    }

    fn apply(view: &NSVisualEffectView, radius: f64, saturation: f64) {
        let Some(root) = view.layer() else { return };
        let Some(backdrop) = find_named(&root, "backdrop") else {
            println!("apply: no backdrop layer");
            return;
        };
        if let Some(fill) = std::env::var("S3_FILL").ok().and_then(|v| v.parse::<f32>().ok()) {
            for name in ["fill", "tone"] {
                if let Some(l) = find_named(&root, name) {
                    l.setOpacity(fill);
                }
            }
        }
        let r = NSNumber::new_f64(radius);
        let s = NSNumber::new_f64(saturation);
        unsafe {
            let _: () = msg_send![&*backdrop, setValue: &*r, forKeyPath: ns_string!("filters.gaussianBlur.inputRadius")];
            let _: () = msg_send![&*backdrop, setValue: &*s, forKeyPath: ns_string!("filters.colorSaturate.inputAmount")];
        }
    }

    fn snapshot(tag: &str) {
        if let Ok(dir) = std::env::var("S3_SNAPSHOT_DIR") {
            let files = [format!("{dir}/{tag}-0.png"), format!("{dir}/{tag}-1.png")];
            let status = std::process::Command::new("screencapture").arg("-x").args(&files).status();
            println!("snapshot {tag}: {}", if status.is_ok_and(|s| s.success()) { "ok" } else { "failed" });
        }
    }

    fn after(seconds: f64, f: impl Fn() + 'static) {
        let block = RcBlock::new(move |_t: NonNull<NSTimer>| f());
        let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) };
    }

    fn schedule_set(view: &Retained<NSVisualEffectView>, radius: f64, saturation: f64) {
        let watch = std::env::var("S3_WATCH").is_ok();
        let tag = format!("r{radius}-s{saturation}{}{}",
            if watch { "-watch" } else { "" },
            std::env::var("S3_FILL").map(|f| format!("-fill{f}")).unwrap_or_default());
        if watch {
            let v = view.clone();
            let last = std::cell::Cell::new(0usize);
            let count = std::cell::Cell::new(0u32);
            let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
                let Some(ptr) = current_backdrop(&v) else { return };
                if last.get() != 0 && ptr != last.get() {
                    let t = std::time::Instant::now();
                    apply(&v, radius, saturation);
                    count.set(count.get() + 1);
                    println!("watchdog: backdrop replaced, re-applied in {:?} (#{})", t.elapsed(), count.get());
                }
                last.set(ptr);
            });
            let _t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.25, true, &block) };
        }
        let v = view.clone();
        after(0.5, move || {
            println!("default:            {}", read_back(&v));
            apply(&v, radius, saturation);
            println!("after set:          {}", read_back(&v));
        });
        let v = view.clone();
        let t = tag.clone();
        after(1.3, move || {
            println!("0.8s later:         {}", read_back(&v));
            snapshot(&format!("{t}-set"));
        });
        let v = view.clone();
        after(1.8, move || {
            // Simulate a system appearance change on this view only.
            let dark = v.effectiveAppearance().name().to_string().contains("Dark");
            let name = if dark {
                unsafe { objc2_app_kit::NSAppearanceNameAqua }
            } else {
                unsafe { objc2_app_kit::NSAppearanceNameDarkAqua }
            };
            v.setAppearance(objc2_app_kit::NSAppearance::appearanceNamed(name).as_deref());
            println!("flipped appearance to {}", name);
        });
        let v = view.clone();
        let t = tag.clone();
        after(2.6, move || {
            println!("after appearance:   {}", read_back(&v));
            snapshot(&format!("{t}-flipped"));
        });
        let v = view.clone();
        after(3.0, move || {
            v.setMaterial(NSVisualEffectMaterial::HUDWindow);
            v.setMaterial(NSVisualEffectMaterial::FullScreenUI);
        });
        let v = view.clone();
        after(3.5, move || {
            println!("after material set: {}", read_back(&v));
            std::process::exit(0);
        });
    }
}
