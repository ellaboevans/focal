//! Accessibility helpers for the panel: what VoiceOver hears for Focal's
//! own controls (tiles, chips and segments are drawn by Focal, so AppKit
//! cannot tell they are switches or choices), and the display preferences
//! the panel honours: Reduce Motion and Increase Contrast.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityAnnouncementKey, NSAccessibilityAnnouncementRequestedNotification,
    NSAccessibilityCheckBoxRole, NSAccessibilityPostNotificationWithUserInfo, NSAccessibilityPriorityKey,
    NSAccessibilityRadioButtonRole, NSAccessibilityRadioGroupRole, NSAccessibilitySwitchSubrole, NSApplication, NSControl, NSView,
    NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSDictionary, NSNumber, NSString};

/// Leave `view` out of what VoiceOver reads: an icon or caption whose
/// control already says it. Text fields and image views answer through
/// their cell, so the cell is told too.
pub fn decorative(view: &NSView) {
    view.setAccessibilityElement(false);
    if let Some(cell) = view.downcast_ref::<NSControl>().and_then(|c| c.cell()) {
        cell.setAccessibilityElement(false);
    }
}

/// Leave out every subview of `view` (a tile's icon and captions), so
/// VoiceOver reads the tile once, by its label.
pub fn quiet_children(view: &NSView) {
    for v in view.subviews().iter() {
        decorative(&v);
    }
}

/// Make `view` read as a switch ("Monochrome, switch, on").
pub fn switch(view: &NSView, label: &str) {
    unsafe {
        view.setAccessibilityRole(Some(NSAccessibilityCheckBoxRole));
        view.setAccessibilitySubrole(Some(NSAccessibilitySwitchSubrole));
    }
    view.setAccessibilityLabel(Some(&NSString::from_str(label)));
}

/// Make `view` read as one choice among several ("Grain, radio button").
pub fn radio(view: &NSView, label: &str) {
    unsafe { view.setAccessibilityRole(Some(NSAccessibilityRadioButtonRole)) };
    view.setAccessibilityLabel(Some(&NSString::from_str(label)));
}

/// Make `view` the group its choices belong to, named `label`.
pub fn radio_group(view: &NSView, label: &str) {
    view.setAccessibilityElement(true);
    unsafe { view.setAccessibilityRole(Some(NSAccessibilityRadioGroupRole)) };
    view.setAccessibilityLabel(Some(&NSString::from_str(label)));
}

/// A switch's state, or whether a choice is the chosen one.
pub fn set_on(view: &NSView, on: bool) {
    let n = NSNumber::new_i32(i32::from(on));
    unsafe { view.setAccessibilityValue(Some(as_object(&n))) };
}

/// How VoiceOver speaks a control's value ("62 percent", "0.62 seconds").
pub fn describe_value(view: &NSView, text: &str) {
    view.setAccessibilityValueDescription(Some(&NSString::from_str(text)));
}

fn as_object(n: &NSNumber) -> &AnyObject {
    n.as_ref()
}

/// Have VoiceOver say `text` now, e.g. "Press Reset again to confirm".
pub fn announce(mtm: MainThreadMarker, text: &str) {
    let app = NSApplication::sharedApplication(mtm);
    let message = NSString::from_str(text);
    // High priority: say it over whatever VoiceOver was reading.
    let priority = NSNumber::new_i32(90);
    let info: Retained<NSDictionary<NSString, AnyObject>> = unsafe {
        NSDictionary::from_slices(
            &[NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey],
            &[as_any(&message), as_object(&priority)],
        )
    };
    unsafe { NSAccessibilityPostNotificationWithUserInfo(&app, NSAccessibilityAnnouncementRequestedNotification, Some(&info)) };
}

fn as_any(s: &NSString) -> &AnyObject {
    s.as_ref()
}

/// Whether the user asked for less motion (System Settings › Accessibility
/// › Display › Reduce motion): page switches, opening and the segment
/// thumb then change at once.
pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Whether the user asked for more contrast: edges and secondary text then
/// draw stronger.
pub fn more_contrast() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast()
}

/// A shortcut such as "⌃⌥⌘F" as VoiceOver should say it.
pub fn spoken_shortcut(text: &str) -> String {
    let mut out = Vec::new();
    let mut key = String::new();
    for c in text.chars() {
        match c {
            '⌃' => out.push("Control".to_string()),
            '⌥' => out.push("Option".to_string()),
            '⇧' => out.push("Shift".to_string()),
            '⌘' => out.push("Command".to_string()),
            ',' if key.is_empty() => key.push_str("Comma"),
            _ => key.push(c),
        }
    }
    if !key.is_empty() {
        out.push(key);
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::spoken_shortcut;

    #[test]
    fn shortcuts_are_spoken() {
        assert_eq!(spoken_shortcut("⌃⌥⌘F"), "Control Option Command F");
        assert_eq!(spoken_shortcut("⌃⌥⌘,"), "Control Option Command Comma");
        assert_eq!(spoken_shortcut("⇧⌘F5"), "Shift Command F5");
        assert_eq!(spoken_shortcut(""), "");
    }
}
