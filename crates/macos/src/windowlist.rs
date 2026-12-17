//! The on-screen window list (ADR-005). No permission is needed for bounds,
//! owner and order. A read costs 1–13 ms (S2), so it runs on a background
//! queue and only its result goes to the main thread.

use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFArray, CFString};
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListCreateDescriptionFromArray, CGWindowListOption, kCGWindowAlpha, kCGWindowBounds,
    kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, ns_string};

use focal_core::{Rect, Window};

/// Smaller windows are helpers (tooltips, invisible trackers), never "the
/// window in use".
const MIN_SIZE: f64 = 40.0;

/// Desktop-level windows smaller than this (desktop icons, widgets) cannot
/// be a wallpaper.
const DESKTOP_MIN: f64 = 400.0;

#[derive(Debug, Default)]
pub struct Observation {
    /// Other processes' normal-level windows, front to back.
    pub windows: Vec<Window>,
    /// Every normal-level window number front to back, ours included: used
    /// to check where our overlays sit.
    pub stack: Vec<u64>,
    /// Display-sized windows below the normal level (wallpapers): they
    /// show when a Space is sliding (`focal_core::space_sliding`).
    pub desktop: Vec<Rect>,
    /// Mission Control (or App Exposé) is open: see `is_mission_control`.
    pub mission_control: bool,
}

/// The level of Mission Control's shield: the display-sized window it
/// puts over everything but the Dock while it's open (`ExposeShieldWindow`;
/// window names need a permission, but owner, level and bounds don't).
const SHIELD_LEVEL: f64 = 19.0;

/// Whether a window is Mission Control's shield. It belongs to
/// WindowManager (the Dock on older macOS), one level below the Dock's
/// own full-screen window.
fn is_mission_control(owner: Option<&str>, layer: f64, frame: Option<Rect>) -> bool {
    layer == SHIELD_LEVEL
        && matches!(owner, Some("WindowManager" | "Dock"))
        && frame.is_some_and(|f| f.w >= DESKTOP_MIN && f.h >= DESKTOP_MIN)
}

fn key(k: &CFString) -> &NSString {
    unsafe { &*(k as *const CFString as *const NSString) }
}

fn number(d: &NSDictionary<NSString, AnyObject>, k: &NSString) -> Option<f64> {
    d.objectForKey(k)?.downcast_ref::<NSNumber>().map(|n| n.doubleValue())
}

/// Safe to call from any thread.
pub fn observe(own_pid: i32) -> Observation {
    let mut obs = Observation::default();
    let Some(list) = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly,
        0,
    ) else {
        return obs;
    };
    let array: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*((&*list) as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
    let (k_num, k_pid, k_layer, k_alpha, k_bounds) = unsafe {
        (key(kCGWindowNumber), key(kCGWindowOwnerPID), key(kCGWindowLayer), key(kCGWindowAlpha), key(kCGWindowBounds))
    };
    let k_owner = unsafe { key(kCGWindowOwnerName) };
    for d in array.iter() {
        let (Some(num), Some(pid), Some(layer)) = (number(&d, k_num), number(&d, k_pid), number(&d, k_layer)) else {
            continue;
        };
        let bounds = || {
            let b = d.objectForKey(k_bounds).and_then(|b| b.downcast::<NSDictionary>().ok())?;
            let b: &NSDictionary<NSString, AnyObject> =
                unsafe { &*((&*b) as *const NSDictionary as *const NSDictionary<NSString, AnyObject>) };
            let get = |k: &NSString| number(b, k).unwrap_or(0.0);
            Some(Rect::new(get(ns_string!("X")), get(ns_string!("Y")), get(ns_string!("Width")), get(ns_string!("Height"))))
        };
        if layer < 0.0 {
            if let Some(frame) = bounds()
                && frame.w >= DESKTOP_MIN
                && frame.h >= DESKTOP_MIN
            {
                obs.desktop.push(frame);
            }
            continue;
        }
        if layer != 0.0 {
            if layer == SHIELD_LEVEL && !obs.mission_control {
                let owner = d.objectForKey(k_owner).and_then(|o| o.downcast::<NSString>().ok()).map(|o| o.to_string());
                obs.mission_control = is_mission_control(owner.as_deref(), layer, bounds());
            }
            continue;
        }
        obs.stack.push(num as u64);
        let pid = pid as i32;
        if pid == own_pid || number(&d, k_alpha).unwrap_or(1.0) <= 0.01 {
            continue;
        }
        let Some(frame) = bounds() else { continue };
        if frame.w < MIN_SIZE || frame.h < MIN_SIZE {
            continue;
        }
        obs.windows.push(Window { id: num as u64, pid, frame });
    }
    obs
}

/// Where windows `ids` are now, for those on screen: a lookup of only
/// these windows, which costs a fraction of a whole list (`observe`), so
/// hidden parts can follow a moving window every display frame. Safe
/// from any thread.
pub fn frames_of(ids: &[u64]) -> Vec<(u64, Rect)> {
    if ids.is_empty() {
        return Vec::new();
    }
    // The array holds the window numbers themselves, not objects.
    let mut values: Vec<*const std::ffi::c_void> = ids.iter().map(|id| *id as usize as *const std::ffi::c_void).collect();
    let Some(array) = (unsafe { CFArray::new(None, values.as_mut_ptr(), values.len() as isize, std::ptr::null()) }) else {
        return Vec::new();
    };
    let Some(list) = (unsafe { CGWindowListCreateDescriptionFromArray(Some(&array)) }) else {
        return Vec::new();
    };
    let described: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*((&*list) as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
    let (k_num, k_bounds, k_onscreen) = unsafe { (key(kCGWindowNumber), key(kCGWindowBounds), key(kCGWindowIsOnscreen)) };
    let mut found = Vec::with_capacity(ids.len());
    for d in described.iter() {
        if number(&d, k_onscreen).unwrap_or(0.0) == 0.0 {
            continue;
        }
        let Some(num) = number(&d, k_num) else { continue };
        let Some(b) = d.objectForKey(k_bounds).and_then(|b| b.downcast::<NSDictionary>().ok()) else { continue };
        let b: &NSDictionary<NSString, AnyObject> = unsafe { &*((&*b) as *const NSDictionary as *const NSDictionary<NSString, AnyObject>) };
        let get = |k: &NSString| number(b, k).unwrap_or(0.0);
        found.push((num as u64, Rect::new(get(ns_string!("X")), get(ns_string!("Y")), get(ns_string!("Width")), get(ns_string!("Height")))));
    }
    found
}

/// Whether window `id` still exists, on any Space. Safe from any thread.
pub fn window_exists(id: u64) -> bool {
    CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, id as u32).is_some_and(|list| list.count() > 0)
}

/// What a mouse click landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Bare desktop. `owner_front` is the front window of the desktop's
    /// app (Finder) at that moment, if it has one.
    Desktop { owner_front: Option<u64> },
    /// An app's window.
    Window,
    /// The menu bar, the Dock, a menu: above the windows.
    Chrome,
}

/// What is under `point` (CoreGraphics coordinates), ignoring our own
/// windows. `owner` is the desktop's process. Safe to call from any thread.
pub fn hit_test(own_pid: i32, owner: i32, point: (f64, f64)) -> Hit {
    let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0) else {
        return Hit::Window;
    };
    let array: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*((&*list) as *const CFArray as *const NSArray<NSDictionary<NSString, AnyObject>>) };
    let (k_num, k_pid, k_layer, k_alpha, k_bounds) = unsafe {
        (key(kCGWindowNumber), key(kCGWindowOwnerPID), key(kCGWindowLayer), key(kCGWindowAlpha), key(kCGWindowBounds))
    };
    let mut hit = None;
    let mut owner_front = None;
    for d in array.iter() {
        let (Some(num), Some(pid), Some(layer)) = (number(&d, k_num), number(&d, k_pid), number(&d, k_layer)) else {
            continue;
        };
        let pid = pid as i32;
        // Below the normal level: the desktop itself (wallpaper, icons).
        if layer < 0.0 || pid == own_pid || number(&d, k_alpha).unwrap_or(1.0) <= 0.01 {
            continue;
        }
        let Some(b) = d.objectForKey(k_bounds).and_then(|b| b.downcast::<NSDictionary>().ok()) else { continue };
        let b: &NSDictionary<NSString, AnyObject> =
            unsafe { &*((&*b) as *const NSDictionary as *const NSDictionary<NSString, AnyObject>) };
        let get = |k: &NSString| number(b, k).unwrap_or(0.0);
        let frame = Rect::new(get(ns_string!("X")), get(ns_string!("Y")), get(ns_string!("Width")), get(ns_string!("Height")));
        // The same windows `observe` counts, so the IDs match the snapshot.
        if layer == 0.0 && pid == owner && owner_front.is_none() && frame.w >= MIN_SIZE && frame.h >= MIN_SIZE {
            owner_front = Some(num as u64);
        }
        let (x, y) = point;
        if hit.is_none() && x >= frame.x && x < frame.x + frame.w && y >= frame.y && y < frame.y + frame.h {
            hit = Some(if layer == 0.0 { Hit::Window } else { Hit::Chrome });
        }
    }
    hit.unwrap_or(Hit::Desktop { owner_front })
}

/// Whether `me` sits directly below `target`, allowing only our own
/// overlays (`ours`) in between.
pub fn directly_below(stack: &[u64], target: u64, me: u64, ours: &[u64]) -> bool {
    let Some(t) = stack.iter().position(|&n| n == target) else { return false };
    for &n in &stack[t + 1..] {
        if n == me {
            return true;
        }
        if !ours.contains(&n) {
            return false;
        }
    }
    false
}

/// Whether `me` sits directly above `target`, allowing only our own
/// windows (`ours`) in between: a hidden part over its window.
pub fn directly_above(stack: &[u64], target: u64, me: u64, ours: &[u64]) -> bool {
    let Some(t) = stack.iter().position(|&n| n == target) else { return false };
    for &n in stack[..t].iter().rev() {
        if n == me {
            return true;
        }
        if !ours.contains(&n) {
            return false;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{directly_above, directly_below, is_mission_control};
    use focal_core::Rect;

    #[test]
    fn recognises_mission_controls_shield() {
        let screen = Some(Rect::new(0.0, 0.0, 1710.0, 1112.0));
        assert!(is_mission_control(Some("WindowManager"), 19.0, screen));
        assert!(is_mission_control(Some("Dock"), 19.0, screen), "older macOS");
        assert!(!is_mission_control(Some("Dock"), 20.0, screen), "the Dock's own full-screen window");
        assert!(!is_mission_control(Some("WindowManager"), 14.0, Some(Rect::new(0.0, 0.0, 1710.0, 226.0))), "the Spaces bar");
        assert!(!is_mission_control(Some("WindowManager"), 19.0, Some(Rect::new(10.0, 10.0, 200.0, 120.0))), "a small window");
        assert!(!is_mission_control(Some("Some App"), 19.0, screen));
    }

    #[test]
    fn below_check_allows_our_other_overlays_in_between() {
        let stack = [5, 9, 100, 101, 7];
        assert!(directly_below(&stack, 9, 100, &[100, 101]));
        assert!(directly_below(&stack, 9, 101, &[100, 101]));
        assert!(!directly_below(&stack, 5, 100, &[100, 101]), "window 9 is in between");
        assert!(!directly_below(&stack, 7, 100, &[100, 101]), "overlay is above the target");
        assert!(!directly_below(&stack, 42, 100, &[100, 101]), "target not on screen");
    }

    #[test]
    fn above_check_allows_our_other_patches_in_between() {
        // Front to back: a window, two patches over window 9, then 9, 7.
        let stack = [5, 200, 201, 9, 7];
        assert!(directly_above(&stack, 9, 201, &[200, 201]));
        assert!(directly_above(&stack, 9, 200, &[200, 201]));
        assert!(!directly_above(&stack, 7, 200, &[200, 201]), "window 9 is in between");
        assert!(!directly_above(&stack, 5, 200, &[200, 201]), "the patch is below the target");
        assert!(!directly_above(&stack, 42, 200, &[200, 201]), "target not on screen");
        assert!(!directly_above(&[200, 5, 9], 9, 200, &[200]), "another window came between");
    }
}
