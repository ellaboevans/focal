//! Keeping the blur out of screenshots, recordings and shared screens
//! (ADR-027). `focal_core::capture` says whether the focus effect's
//! windows are captured now; here each of them is marked to match, with
//! `NSWindow.sharingType`: `none` leaves a window out of what the window
//! server hands to anything that captures the screen.
//!
//! The windows of the focus effect: the blur's overlays (`overlay`, with
//! the tint and texture layers inside them), the app strip
//! (`panel::strip`), and Guest Lock's click catchers and Dock veil
//! (`barrier`). Each marks itself as it is made ([`mark`]) and again when
//! the answer changes (its `recapture`), so a window made later (for
//! another Space, a new display) is never the odd one out.
//!
//! Left alone, always captured: hidden parts (`hidden`), which are a
//! privacy setting; the cover over Mission Control (`mc_cover`), which is
//! only up while presenting or under the curtain, when everything is
//! captured anyway; and Focal's own panel and drawing layer, which are
//! not the blur.
//!
//! What honours the mark is up to whatever captures: see ADR-027 for what
//! was tested, and on which macOS.

use std::cell::Cell;

use objc2_app_kit::{NSWindow, NSWindowSharingType};

thread_local! {
    /// What `focal_core::capture::shown` last said. Captured, until told
    /// otherwise: as every window is by default.
    static SHOWN: Cell<bool> = const { Cell::new(true) };
}

/// Take the rule's answer. Returns whether it changed: then every window
/// of the focus effect is marked again.
pub fn set(shown: bool) -> bool {
    SHOWN.with(|s| s.replace(shown)) != shown
}

/// Mark `window` as captured or not, as the rule says now.
pub fn mark(window: &NSWindow) {
    let wanted = if SHOWN.with(Cell::get) { NSWindowSharingType::ReadOnly } else { NSWindowSharingType::None };
    // Set only when it differs: each change is a call to the window server.
    if window.sharingType() != wanted {
        window.setSharingType(wanted);
    }
}
