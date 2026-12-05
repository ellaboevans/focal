//! Spike S10: a true graduated blur. Can the behind-window material's
//! backdrop layer take Core Animation's `variableBlur` filter, whose radius
//! follows a mask image, so the blur deepens towards one edge instead of
//! cross-fading blurred into sharp (what an alpha mask does)?
//!
//! Usage: s10-variable-blur <mode> [radius] [out.png]
//!   baseline  no overlay (reference)
//!   uniform   gaussianBlur at `radius` everywhere (today's full-screen look)
//!   alpha     uniform blur under an alpha gradient mask (today's gradient)
//!   variable  variableBlur: `radius` at the bottom, 0 at the top
//!   list      print the backdrop layer's filters and exit
//! The window covers the main display at a floating level for 1.5 s, then
//! the display is captured to `out.png`.

use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, Message, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSScreen, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowStyleMask,
};
use objc2_core_foundation::{CFRetained, CGPoint, Type};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColor, CGColorSpace, CGImage, CGImageAlphaInfo,
};
use objc2_foundation::{NSArray, NSDate, NSNumber, NSPoint, NSRect, NSRunLoop, NSString, ns_string};
use objc2_quartz_core::{CAGradientLayer, CALayer};

fn pump(secs: f64) {
    let until = NSDate::dateWithTimeIntervalSinceNow(secs);
    NSRunLoop::currentRunLoop().runUntilDate(&until);
}

fn find_named(layer: &CALayer, name: &str) -> Option<Retained<CALayer>> {
    if layer.name().is_some_and(|n| n.to_string() == name) {
        return Some(layer.retain());
    }
    unsafe { layer.sublayers() }?.iter().find_map(|s| find_named(&s, name))
}

fn as_object<T: Type>(cf: &CFRetained<T>) -> &AnyObject {
    unsafe { &*(CFRetained::as_ptr(cf).as_ptr() as *const AnyObject) }
}

fn describe(o: &AnyObject) -> String {
    let d: Retained<NSString> = unsafe { msg_send![o, description] };
    d.to_string()
}

/// Alpha mask, rows top to bottom: transparent at the top, opaque at the
/// bottom, eased. Alpha is what variableBlur reads as "how much radius".
fn mask_image(height: usize) -> Option<CFRetained<CGImage>> {
    let width = 8;
    let mut px = vec![0u8; width * height * 4];
    for y in 0..height {
        let t = y as f64 / (height - 1) as f64; // 0 top, 1 bottom
        // S10_POWER shapes the curve: radius = max × smoothstep(t)^power.
        let power: f64 = std::env::var("S10_POWER").ok().and_then(|p| p.parse().ok()).unwrap_or(1.0);
        let a = ((t * t * (3.0 - 2.0 * t)).powf(power) * 255.0).round() as u8;
        for x in 0..width {
            let i = (y * width + x) * 4;
            px[i..i + 4].copy_from_slice(&[0, 0, 0, a]);
        }
    }
    let space = CGColorSpace::new_device_rgb()?;
    let ctx = unsafe {
        CGBitmapContextCreate(px.as_mut_ptr().cast(), width, height, 8, width * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0)
    }?;
    CGBitmapContextCreateImage(Some(&ctx))
}

fn set(o: &AnyObject, key: &NSString, v: &AnyObject) {
    let _: () = unsafe { msg_send![o, setValue: v, forKey: key] };
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "list".into());
    let radius: f64 = args.next().and_then(|r| r.parse().ok()).unwrap_or(30.0);
    let out = args.next().unwrap_or_else(|| "/tmp/s10.png".into());

    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    // The primary display (menu bar), which `screencapture -D1` captures.
    // `mainScreen` is the one with keyboard focus, which may be another.
    let screen = NSScreen::screens(mtm).firstObject().expect("a screen");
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
    window.setIgnoresMouseEvents(true);
    window.setLevel(3); // floating: above every app window, for a clean test
    let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);
    let effect = NSVisualEffectView::initWithFrame(mtm.alloc::<NSVisualEffectView>(), bounds);
    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    effect.setMaterial(NSVisualEffectMaterial::FullScreenUI);
    effect.setState(NSVisualEffectState::Active);
    window.setContentView(Some(&effect));
    if mode != "baseline" {
        window.orderFrontRegardless();
    }
    pump(1.0);

    let root = effect.layer().expect("layer-backed");
    // No grey veil, as in the app (S3).
    for name in ["fill", "tone"] {
        if let Some(l) = find_named(&root, name) {
            l.setOpacity(0.0);
        }
    }
    let backdrop = find_named(&root, "backdrop");
    if mode != "baseline" {
        let backdrop = backdrop.as_ref().expect("backdrop layer");
        let filters: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![&**backdrop, filters] };
        let filters = filters.map(|f| f.to_vec()).unwrap_or_default();
        println!("backdrop {:?} filters:", backdrop.name().map(|n| n.to_string()));
        let scale: Option<Retained<AnyObject>> = unsafe { msg_send![&**backdrop, valueForKey: ns_string!("scale")] };
        println!("backdrop scale: {}", scale.as_deref().map(describe).unwrap_or_else(|| "-".into()));
        if let Some(v) = std::env::var("S10_SCALE").ok().and_then(|v| v.parse::<f64>().ok()) {
            set(backdrop, ns_string!("scale"), &NSNumber::new_f64(v));
            let after: Option<Retained<AnyObject>> = unsafe { msg_send![&**backdrop, valueForKey: ns_string!("scale")] };
            println!("backdrop scale set to {v}: now {}", after.as_deref().map(describe).unwrap_or_default());
        }
        for f in &filters {
            println!("  {}", describe(f).replace('\n', " "));
        }
        let cls = AnyClass::get(c"CAFilter");
        println!("CAFilter class: {}", cls.is_some());
        if let Some(cls) = cls {
            let types: Option<Retained<NSArray<NSString>>> = unsafe { msg_send![cls, filterTypes] };
            if let Some(t) = types {
                let t: Vec<String> = t.iter().map(|s| s.to_string()).collect();
                println!("filter types ({}): variableBlur listed: {}", t.len(), t.iter().any(|s| s == "variableBlur"));
            }
        }
        match mode.as_str() {
            "uniform" | "alpha" => {
                let r = NSNumber::new_f64(radius);
                let _: () = unsafe {
                    msg_send![&**backdrop, setValue: &*r, forKeyPath: ns_string!("filters.gaussianBlur.inputRadius")]
                };
                if mode == "alpha" {
                    let g = CAGradientLayer::new();
                    g.setFrame(root.bounds());
                    let colors = [CGColor::new_generic_gray(0.0, 1.0), CGColor::new_generic_gray(0.0, 0.0)];
                    let objs: Vec<&AnyObject> = colors.iter().map(as_object).collect();
                    unsafe { g.setColors(Some(&NSArray::from_slice(&objs))) };
                    g.setStartPoint(CGPoint::new(0.5, 0.0));
                    g.setEndPoint(CGPoint::new(0.5, 1.0));
                    unsafe { root.setMask(Some(&g)) };
                }
            }
            "variable" => {
                let cls = AnyClass::get(c"CAFilter").expect("CAFilter");
                let vb: Option<Retained<AnyObject>> =
                    unsafe { msg_send![cls, filterWithType: ns_string!("variableBlur")] };
                let vb = vb.expect("variableBlur filter");
                let _: () = unsafe { msg_send![&*vb, setName: ns_string!("variableBlur")] };
                set(&vb, ns_string!("inputRadius"), &NSNumber::new_f64(radius));
                let mask = mask_image(256).expect("mask");
                set(&vb, ns_string!("inputMaskImage"), as_object(&mask));
                set(&vb, ns_string!("inputNormalizeEdges"), &NSNumber::new_bool(true));
                // Keep every other filter (saturation etc.); swap the blur.
                let mut new: Vec<&AnyObject> = vec![&vb];
                for f in &filters {
                    let name: Option<Retained<NSString>> = unsafe { msg_send![&**f, name] };
                    if name.is_some_and(|n| n.to_string() == "gaussianBlur") {
                        continue;
                    }
                    new.push(f);
                }
                let arr = NSArray::from_slice(&new);
                let _: () = unsafe { msg_send![&**backdrop, setFilters: &*arr] };
                let after: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![&**backdrop, filters] };
                println!("after swap: {} filters", after.map(|a| a.count()).unwrap_or(0));
            }
            _ => return,
        }
    }
    pump(std::env::var("S10_HOLD").ok().and_then(|h| h.parse().ok()).unwrap_or(1.5));
    // Did the material put its own filters back?
    if let Some(b) = &backdrop {
        let filters: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![&**b, filters] };
        let names: Vec<String> = filters
            .map(|f| {
                f.iter()
                    .map(|x| {
                        let n: Option<Retained<NSString>> = unsafe { msg_send![&*x, name] };
                        n.map(|n| n.to_string()).unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        println!("filters 1.5 s later: {names:?}");
    }
    let status = std::process::Command::new("/usr/sbin/screencapture").args(["-x", "-D1", &out]).status();
    println!("captured {out}: {status:?}");
    std::thread::sleep(Duration::from_millis(100));
}
