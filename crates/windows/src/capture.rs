//! Whether Focal's blur shows in screenshots, recordings and screen shares
//! on Windows (ADR-027; `focal_core::plan::capture` decides). A window
//! whose display affinity is "exclude from capture" is left out of them
//! while the screen still shows it; ADR-027 records what was tested.
//!
//! Every window that draws the blur takes the current state when it is
//! made ([`apply`]), so overlays made again (a display added, the effect
//! rebuilt) follow it too. [`set`] says when the state changes, and the
//! controller then applies it to the windows already made. It changes a
//! handful of times a session (the setting, Presenter Mode, the curtain, a
//! guest lock), never from frame to frame.
//!
//! The blur's windows are the overlays (the tint and texture are layers in
//! them), the app strip, and Guest Lock's catchers, which only exist during
//! a lock, when captures always show the blur. Not every window of Focal's
//! follows it: hidden-part patches (`hidden`) are always captured, as they
//! keep part of a window private, which a share must keep too; Settings,
//! the tray menu and the drawing layer are Focal's own controls, captured
//! as any app's are.

use std::cell::Cell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINDOW_DISPLAY_AFFINITY};

thread_local! {
    /// Read by every new window of the blur.
    static SHOWN: Cell<bool> = const { Cell::new(true) };
}

fn affinity(shown: bool) -> WINDOW_DISPLAY_AFFINITY {
    if shown { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE }
}

/// Give `hwnd` the current state: for a window of the blur as it is made,
/// and for each of them when the state changes. If Windows refuses, the
/// window still works and is captured, as before.
pub fn apply(hwnd: HWND) {
    let shown = SHOWN.with(Cell::get);
    if let Err(e) = unsafe { SetWindowDisplayAffinity(hwnd, affinity(shown)) } {
        log::warn!("captures can't be told to {} a window of the blur ({e})", if shown { "show" } else { "leave out" });
    }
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
        assert_eq!(affinity(true), WDA_NONE);
        assert_eq!(affinity(false), WDA_EXCLUDEFROMCAPTURE);
    }
}
