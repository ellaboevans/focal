//! The macOS pieces Slint does not provide: the accent colour, running
//! apps, an app picker, and recording a shortcut from raw key codes (key
//! text is unreliable with ⌥ held).

use std::cell::RefCell;
use std::ptr::{self, NonNull};
use std::rc::Rc;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSColor, NSColorSpace, NSEvent, NSEventMask,
    NSEventModifierFlags, NSModalResponseOK, NSOpenPanel, NSWorkspace,
};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo};
use objc2_foundation::{NSArray, NSBundle, NSPoint, NSRect, NSSize, NSString, NSURL, ns_string};

use focal_core::color::Rgb;
use focal_core::hotkey::{Hotkey, Key, parse_hotkey};
use focal_macos::keycodes::key_for_code;

pub fn accent() -> Rgb {
    let c = NSColor::controlAccentColor();
    match c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) {
        Some(c) => Rgb { r: c.redComponent(), g: c.greenComponent(), b: c.blueComponent() },
        None => Rgb::hex(0x0A84FF),
    }
}

fn bundle_name(bundle: &NSBundle) -> Option<String> {
    for key in [ns_string!("CFBundleDisplayName"), ns_string!("CFBundleName")] {
        if let Some(v) = bundle.objectForInfoDictionaryKey(key).and_then(|v| v.downcast::<NSString>().ok()) {
            return Some(v.to_string());
        }
    }
    None
}

/// The display name of an installed app, from its bundle ID.
pub fn app_name(id: &str) -> Option<String> {
    let url = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
    let bundle = NSBundle::bundleWithURL(&url)?;
    bundle_name(&bundle).or_else(|| url.URLByDeletingPathExtension()?.lastPathComponent().map(|s| s.to_string()))
}

/// Regular apps running now, as (bundle ID, name), sorted by name.
pub fn running_apps() -> Vec<(String, String)> {
    let own = std::process::id() as i32;
    let mut apps: Vec<(String, String)> = NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular && a.processIdentifier() != own)
        .filter_map(|a| {
            let id = a.bundleIdentifier()?.to_string();
            let name = a.localizedName().map(|n| n.to_string()).unwrap_or_else(|| id.clone());
            Some((id, name))
        })
        .collect();
    apps.sort_by_key(|(_, name)| name.to_lowercase());
    apps.dedup_by(|a, b| a.0 == b.0);
    apps
}

/// Ask for an app in /Applications; returns its bundle ID.
pub fn choose_app() -> Option<String> {
    let mtm = MainThreadMarker::new()?;
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setPrompt(Some(ns_string!("Ignore")));
    panel.setMessage(Some(ns_string!("Choose an app. The blur turns off while it is in front.")));
    #[allow(deprecated)]
    panel.setAllowedFileTypes(Some(&NSArray::from_slice(&[ns_string!("app")])));
    panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(ns_string!("/Applications"))));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let url = panel.URLs().firstObject()?;
    let id = NSBundle::bundleWithURL(&url)?.bundleIdentifier()?;
    Some(id.to_string())
}

const ESCAPE: u32 = 0x35;

/// Capture the next key press with its modifiers and hand back the hotkey,
/// or `None` if the user pressed Esc. Presses that cannot be a global
/// hotkey (no ⌃/⌥/⌘, unknown key) are ignored and recording continues.
pub fn record_hotkey(done: impl Fn(Option<Hotkey>) + 'static) {
    let monitor: Rc<RefCell<Option<Retained<AnyObject>>>> = Rc::new(RefCell::new(None));
    let finish = {
        let monitor = monitor.clone();
        Rc::new(move |result: Option<Hotkey>| {
            if let Some(m) = monitor.borrow_mut().take() {
                unsafe { NSEvent::removeMonitor(&m) };
            }
            done(result);
        })
    };
    let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        let e = unsafe { event.as_ref() };
        let code = e.keyCode() as u32;
        let flags = e.modifierFlags();
        let ctrl = flags.contains(NSEventModifierFlags::Control);
        let alt = flags.contains(NSEventModifierFlags::Option);
        let shift = flags.contains(NSEventModifierFlags::Shift);
        let cmd = flags.contains(NSEventModifierFlags::Command);
        if code == ESCAPE && !(ctrl || alt || cmd) {
            let f = finish.clone();
            // Remove the monitor outside its own handler.
            slint::Timer::single_shot(std::time::Duration::ZERO, move || f(None));
            return ptr::null_mut();
        }
        let Some(key) = key_for_code(code) else { return ptr::null_mut() };
        let hk = Hotkey { ctrl, alt, shift, cmd, key };
        // Same rules as the settings file (a real modifier, or an F-key).
        if parse_hotkey(&hk.spec()).ok().flatten().is_none() || matches!(key, Key::Escape) {
            NSApplication::sharedApplication(MainThreadMarker::new().unwrap()).beep_compat();
            return ptr::null_mut();
        }
        let f = finish.clone();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || f(Some(hk)));
        ptr::null_mut()
    });
    let m = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) };
    *monitor.borrow_mut() = m;
}

trait Beep {
    fn beep_compat(&self);
}

impl Beep for NSApplication {
    fn beep_compat(&self) {
        unsafe extern "C" {
            fn NSBeep();
        }
        unsafe { NSBeep() };
    }
}

/// Opened from the menu-bar item, the window should come forward.
pub fn bring_to_front() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).activate();
    }
}

/// Our window's number, for `screencapture -l`.
pub fn own_window_number() -> Option<isize> {
    let mtm = MainThreadMarker::new()?;
    NSApplication::sharedApplication(mtm).windows().iter().find(|w| w.isVisible()).map(|w| w.windowNumber())
}

/// An installed app's icon, rendered at 64×64 pixels for a 32 pt slot.
pub fn app_icon(id: &str) -> Option<slint::Image> {
    const SIZE: usize = 64;
    let ws = NSWorkspace::sharedWorkspace();
    let url = ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
    let path = url.path()?;
    let image = ws.iconForFile(&path);
    let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIZE as f64, SIZE as f64));
    let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
    let mut pixels = vec![0u8; SIZE * SIZE * 4];
    let space = CGColorSpace::new_device_rgb()?;
    let ctx = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            SIZE,
            SIZE,
            8,
            SIZE * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    let bounds = objc2_core_foundation::CGRect::new(
        objc2_core_foundation::CGPoint::new(0.0, 0.0),
        objc2_core_foundation::CGSize::new(SIZE as f64, SIZE as f64),
    );
    CGContext::draw_image(Some(&ctx), bounds, Some(&cg));
    drop(ctx);
    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&pixels, SIZE as u32, SIZE as u32);
    Some(slint::Image::from_rgba8_premultiplied(buffer))
}
