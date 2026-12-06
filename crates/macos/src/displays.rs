//! Displays as `NSScreen`s (Cocoa frames, for the overlay windows) matched to
//! CoreGraphics display IDs and bounds (top-left origin, like the window list).

use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::NSScreen;
use objc2_core_graphics::CGDisplayBounds;
use objc2_foundation::{NSNumber, NSRect, NSString, ns_string};

use focal_core::{Display, Rect};

#[derive(Clone, Debug)]
pub struct Screen {
    pub id: u32,
    /// Cocoa coordinates (bottom-left origin): where the overlay window goes.
    pub frame: NSRect,
    /// CoreGraphics coordinates: what the planner works in.
    pub cg_frame: Rect,
}

pub fn screens(mtm: MainThreadMarker) -> Vec<Screen> {
    NSScreen::screens(mtm)
        .iter()
        .filter_map(|s| {
            let desc = s.deviceDescription();
            let id = desc.objectForKey(ns_string!("NSScreenNumber"))?.downcast::<NSNumber>().ok()?.unsignedIntValue();
            let b = CGDisplayBounds(id);
            Some(Screen {
                id,
                frame: s.frame(),
                cg_frame: Rect::new(b.origin.x, b.origin.y, b.size.width, b.size.height),
            })
        })
        .collect()
}

pub fn as_displays(screens: &[Screen]) -> Vec<Display> {
    screens.iter().map(|s| Display { id: s.id, frame: s.cg_frame }).collect()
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
