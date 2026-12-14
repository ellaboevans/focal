//! Displays as `NSScreen`s (Cocoa frames, for the overlay windows) matched to
//! CoreGraphics display IDs and bounds (top-left origin, like the window list).

use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::NSScreen;
use objc2_core_graphics::{CGDisplayBounds, CGDisplayIsBuiltin, CGDisplayModelNumber, CGDisplaySerialNumber, CGDisplayVendorNumber};
use objc2_foundation::{NSNumber, NSRect, NSString, ns_string};

use focal_core::{Display, Rect};

#[derive(Clone, Debug)]
pub struct Screen {
    pub id: u32,
    /// Cocoa coordinates (bottom-left origin): where the overlay window goes.
    pub frame: NSRect,
    /// CoreGraphics coordinates: what the planner works in.
    pub cg_frame: Rect,
    /// Stays the same for this screen across reconnects (see `key`).
    pub key: String,
    /// What macOS calls it, e.g. "Built-in Retina Display".
    pub name: String,
}

/// A key that stays the same for a screen while display IDs come and go:
/// "builtin" for the Mac's own, else its maker, model and serial number.
/// Two identical screens without serial numbers get "#2" on the second,
/// in reading order.
fn key(id: u32) -> String {
    if CGDisplayIsBuiltin(id) {
        return "builtin".into();
    }
    format!("{:x}-{:x}-{:x}", CGDisplayVendorNumber(id), CGDisplayModelNumber(id), CGDisplaySerialNumber(id))
}

/// A screen's CoreGraphics display ID.
fn display_id(s: &NSScreen) -> Option<u32> {
    Some(s.deviceDescription().objectForKey(ns_string!("NSScreenNumber"))?.downcast::<NSNumber>().ok()?.unsignedIntValue())
}

pub fn screens(mtm: MainThreadMarker) -> Vec<Screen> {
    let mut found: Vec<Screen> = NSScreen::screens(mtm)
        .iter()
        .filter_map(|s| {
            let id = display_id(&s)?;
            let b = CGDisplayBounds(id);
            Some(Screen {
                id,
                frame: s.frame(),
                cg_frame: Rect::new(b.origin.x, b.origin.y, b.size.width, b.size.height),
                key: key(id),
                name: s.localizedName().to_string(),
            })
        })
        .collect();
    // Tell identical screens apart, left to right.
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|&a, &b| found[a].cg_frame.x.total_cmp(&found[b].cg_frame.x).then(found[a].cg_frame.y.total_cmp(&found[b].cg_frame.y)));
    let mut seen: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for i in order {
        let n = seen.entry(found[i].key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            found[i].key = format!("{}#{n}", found[i].key);
        }
    }
    found
}

pub fn as_displays(screens: &[Screen]) -> Vec<Display> {
    screens.iter().map(|s| Display { id: s.id, frame: s.cg_frame, key: s.key.clone(), name: s.name.clone() }).collect()
}

/// A point in AppKit screen coordinates (origin bottom-left of the main
/// display) as CoreGraphics coordinates (origin top-left), or `None` if it
/// is on no display.
pub fn to_cg(screens: &[Screen], x: f64, y: f64) -> Option<(f64, f64)> {
    screens.iter().find_map(|s| {
        let f = s.frame;
        let inside = x >= f.origin.x && x <= f.origin.x + f.size.width && y >= f.origin.y && y <= f.origin.y + f.size.height;
        inside.then_some((s.cg_frame.x + (x - f.origin.x), s.cg_frame.y + (f.origin.y + f.size.height - y)))
    })
}

/// The part of `screen` clear of the menu bar and the Dock, in CoreGraphics
/// coordinates. Read when asked: the Dock can move or hide at any time.
pub fn usable(mtm: MainThreadMarker, screen: &Screen) -> Option<Rect> {
    let v = NSScreen::screens(mtm).iter().find(|s| display_id(s) == Some(screen.id))?.visibleFrame();
    let f = screen.frame;
    Some(Rect::new(
        screen.cg_frame.x + (v.origin.x - f.origin.x),
        screen.cg_frame.y + (f.origin.y + f.size.height - v.origin.y - v.size.height),
        v.size.width,
        v.size.height,
    ))
}

/// A rectangle on `screen` in CoreGraphics coordinates, as AppKit's.
pub fn to_cocoa(screen: &Screen, r: Rect) -> NSRect {
    let f = screen.frame;
    NSRect::new(
        objc2_foundation::NSPoint::new(f.origin.x + (r.x - screen.cg_frame.x), f.origin.y + f.size.height - (r.y - screen.cg_frame.y) - r.h),
        objc2_foundation::NSSize::new(r.w, r.h),
    )
}

/// Whether macOS has a Hot Corner on `corner` that a plain push sets off
/// (System Settings › Desktop & Dock › Hot Corners, without a modifier).
pub fn hot_corner_taken(corner: focal_core::settings::ScreenCorner) -> bool {
    use focal_core::settings::ScreenCorner;
    let key = match corner {
        ScreenCorner::Off => return false,
        ScreenCorner::TopLeft => "tl",
        ScreenCorner::TopRight => "tr",
        ScreenCorner::BottomLeft => "bl",
        ScreenCorner::BottomRight => "br",
    };
    let Some(dock) = objc2_foundation::NSUserDefaults::initWithSuiteName(
        objc2_foundation::NSUserDefaults::alloc(),
        Some(ns_string!("com.apple.dock")),
    ) else {
        return false;
    };
    let action = dock.integerForKey(&NSString::from_str(&format!("wvous-{key}-corner")));
    let modifier = dock.integerForKey(&NSString::from_str(&format!("wvous-{key}-modifier")));
    // 0 and 1 both mean no action.
    action > 1 && modifier == 0
}
