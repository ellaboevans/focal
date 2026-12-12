//! Shared by the modes: the window list, the app in front, and a watcher
//! that reports what changes on screen while a mode runs.

use std::collections::BTreeSet;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_core_foundation::{CFArray, CFString};
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerName,
    kCGWindowOwnerPID,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString, ns_string};

pub struct Win {
    pub num: i64,
    pub pid: i32,
    /// The window level: 0 normal, 20 Dock, 24 menu bar, 25 status items…
    pub layer: i64,
    /// Cocoa global coordinates (origin bottom-left of the primary display).
    pub frame: NSRect,
    /// The owning app's name. Needs no permission (window titles would).
    pub owner: String,
}

fn cf_key(key: &CFString) -> &NSString {
    // CFString and NSString are toll-free bridged.
    unsafe { &*(key as *const CFString as *const NSString) }
}

fn number(dict: &NSDictionary<NSString, AnyObject>, key: &NSString) -> Option<f64> {
    dict.objectForKey(key)?.downcast_ref::<NSNumber>().map(|n| n.doubleValue())
}

pub fn primary_height(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm).firstObject().map(|s| s.frame().size.height).unwrap_or(0.0)
}

/// Every on-screen window, front to back, all levels.
pub fn windows(primary_height: f64) -> Vec<Win> {
    let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0) else {
        return Vec::new();
    };
    // CFArray of CFDictionary is toll-free bridged to NSArray of NSDictionary.
    let array: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*((&*list) as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
    let (k_num, k_pid, k_layer, k_bounds, k_owner) = unsafe {
        (cf_key(kCGWindowNumber), cf_key(kCGWindowOwnerPID), cf_key(kCGWindowLayer), cf_key(kCGWindowBounds), cf_key(kCGWindowOwnerName))
    };
    let mut out = Vec::new();
    for dict in array.iter() {
        let (Some(num), Some(pid), Some(layer)) = (number(&dict, k_num), number(&dict, k_pid), number(&dict, k_layer)) else {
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
        let owner = dict
            .objectForKey(k_owner)
            .and_then(|o| o.downcast_ref::<NSString>().map(|s| s.to_string()))
            .unwrap_or_else(|| "?".into());
        // CG: origin top-left of the primary display, y down. Cocoa: bottom-left, y up.
        let frame = NSRect::new(NSPoint::new(x, primary_height - (y + h)), NSSize::new(w, h));
        out.push(Win { num: num as i64, pid: pid as i32, layer: layer as i64, frame, owner });
    }
    out
}

pub fn contains(r: &NSRect, p: NSPoint) -> bool {
    p.x >= r.origin.x && p.x < r.origin.x + r.size.width && p.y >= r.origin.y && p.y < r.origin.y + r.size.height
}

/// The app in front: its process and name.
pub fn front() -> Option<(i32, String)> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some((app.processIdentifier(), app.localizedName().map(|n| n.to_string()).unwrap_or_else(|| "?".into())))
}

pub fn own_pid() -> i32 {
    std::process::id() as i32
}

/// `guest-lock layers`: which levels the system's surfaces sit at, to
/// choose the barrier's level. Open Notification Center, Control Center or
/// Spotlight first to see theirs.
pub fn print_layers() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let mut rows: Vec<(i64, String, usize)> = Vec::new();
    for w in windows(primary_height(mtm)) {
        match rows.iter_mut().find(|(l, o, _)| *l == w.layer && *o == w.owner) {
            Some(row) => row.2 += 1,
            None => rows.push((w.layer, w.owner, 1)),
        }
    }
    rows.sort();
    println!("{:>12}  {:<32} windows", "level", "owner");
    for (layer, owner, n) in rows {
        println!("{layer:>12}  {owner:<32} {n}");
    }
}

/// Reports, while a mode runs, each change of the app in front and each
/// new kind of window above the normal level: the signs of an escape.
pub struct Watch {
    seen: BTreeSet<(String, i64)>,
    front: Option<i32>,
    pub front_changes: Vec<String>,
    pub appeared: Vec<(String, i64)>,
}

impl Watch {
    pub fn new(primary_height: f64) -> Self {
        let seen = windows(primary_height).into_iter().filter(|w| w.layer != 0).map(|w| (w.owner, w.layer)).collect();
        let front = front();
        println!("in front at the start: {}", front.as_ref().map_or("nothing", |f| f.1.as_str()));
        Self { seen, front: front.map(|f| f.0), front_changes: Vec::new(), appeared: Vec::new() }
    }

    /// `level`: the barrier's, to say which side of it a new window is on.
    pub fn poll(&mut self, t: f64, primary_height: f64, level: i64) {
        for w in windows(primary_height) {
            if w.layer != 0 && w.pid != own_pid() && self.seen.insert((w.owner.clone(), w.layer)) {
                let side = if w.layer > level { "ABOVE the barrier" } else { "at or below the barrier" };
                println!("[{t:6.1}s] new window: {} at level {} ({side})", w.owner, w.layer);
                self.appeared.push((w.owner, w.layer));
            }
        }
        let now = front();
        if now.as_ref().map(|f| f.0) != self.front {
            let name = now.as_ref().map_or("nothing".to_string(), |f| f.1.clone());
            println!("[{t:6.1}s] in front now: {name}");
            self.front = now.map(|f| f.0);
            self.front_changes.push(name);
        }
    }
}

/// A backstop: end the process after `seconds` even if the main thread is
/// stuck, so no mode can leave a barrier or a tap behind.
pub fn backstop(seconds: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        println!("backstop: time is up");
        std::process::exit(0);
    });
}
