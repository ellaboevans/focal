//! Whether Focal's blur shows in screenshots, recordings and screen shares
//! (ADR-027; `focal_core::plan::capture` decides). A window whose sharing
//! type is `.none` is left out of them: on macOS 27.2.1 ScreenCaptureKit
//! (its screenshots and its streams, which OBS, browsers and meeting apps
//! use), `screencapture` and the keyboard screenshots all leave it out;
//! ADR-027 records what was tested.
//!
//! Every window that draws the blur takes the current state when it is
//! made ([`apply`]). [`set`] says when the state changes, and the
//! controller then applies it to the windows already made. It changes
//! rarely (the setting, Presenter Mode, the curtain, a guest lock), never
//! from frame to frame, so nothing here costs anything while drawing.
//!
//! The blur's windows are the overlays (their tint and texture are layers
//! in them), the app strip on the blur, and Guest Lock's click catchers
//! and Dock veils, which only exist during a lock, when captures always
//! show the blur. Not every window of Focal's follows it:
//! - the Mission Control cover (`mc_cover`) is always captured: it only
//!   shows while presenting or under the curtain, to keep a shared screen
//!   private;
//! - hidden-part patches (`hidden`) are always captured: they keep part of
//!   a window private, which a share must keep too;
//! - the panel, menus and the drawing layer are Focal's own controls,
//!   captured as any app's are.

use std::cell::Cell;

use objc2_app_kit::{NSWindow, NSWindowSharingType};

thread_local! {
    /// Read by every new window of the blur, so pairs made later (a new
    /// Space or display), the strip and catchers follow it too.
    static SHOWN: Cell<bool> = const { Cell::new(true) };
}

fn sharing(shown: bool) -> NSWindowSharingType {
    if shown {
        NSWindowSharingType::ReadOnly
    } else {
        NSWindowSharingType::None
    }
}

/// Give `window` the current state: for a window of the blur as it is
/// made, and for each of them when the state changes.
///
/// Always set, never compared with `sharingType()` first: on macOS 27.2.1
/// a window set back from `.none` to `.readOnly` is captured again, but
/// AppKit still reports `.none`. A check would then skip the next `.none`,
/// and after one round of Presenter Mode or the curtain the blur would stay
/// in captures while Focal said it was left out. Setting it costs nothing:
/// this runs a handful of times a session, never per frame.
pub fn apply(window: &NSWindow) {
    window.setSharingType(sharing(SHOWN.with(Cell::get)));
}

/// Captures now show the blur (`true`) or leave it out. Returns whether
/// that changed: the caller then [`apply`]s it to the windows already made.
pub fn set(shown: bool) -> bool {
    SHOWN.with(|s| s.replace(shown)) != shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_change_is_reported() {
        assert!(!set(true), "shown to start with, as before");
        assert!(set(false));
        assert!(!set(false));
        assert!(set(true));
        assert_eq!(sharing(true), NSWindowSharingType::ReadOnly);
        assert_eq!(sharing(false), NSWindowSharingType::None);
    }
}
