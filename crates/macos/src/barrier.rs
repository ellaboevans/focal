//! Guest Lock's click catchers (ADR-038): windows you can't see, above the
//! Dock, that take every click outside the locked windows; a click on one
//! asks for the owner (`app::lock_click`). What is seen is Focal's own
//! blur, at the ordinary window level (`overlay`); this only stops the
//! mouse. The Dock is under the catchers, so it is locked, and a dim veil
//! over it says so (a blur up there would go black whenever a desktop
//! slides, S11). The menu bar and its items are above, and stay usable.
//!
//! The holes are gaps between windows, not transparent pixels (spike S11):
//! with one window and a transparent hole, clicks in the hole did not reach
//! the window behind. `focal_core::lock` says where the windows go.

use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use focal_core::Rect;
use focal_core::lock::Cover;

use crate::displays::{self, Screen};

/// Above the Dock (20), below the menu bar (24) and its items (25).
const LEVEL: isize = 22;
/// The Dock's veil: above the Dock, under the catchers.
const VEIL_LEVEL: isize = 21;
/// How dark the veil is: the Dock still reads, clearly out of use.
const VEIL_ALPHA: f64 = 0.45;

/// Enough to be sure the window takes clicks everywhere in it, too little
/// to see over the blur.
const ALPHA: f64 = 0.01;

/// The part of `r` below `top` (CoreGraphics coordinates): the bottom of
/// the menu bar. macOS moves a window that reaches under the menu bar down
/// by the menu bar's height, so a catcher along the top of a screen would
/// land on the top of the windows below it (a browser's tabs, say): sharp,
/// yet asking for the owner when clicked. The menu bar is above the
/// catchers anyway, and stays usable.
fn below(r: Rect, top: f64) -> Option<Rect> {
    let y = r.y.max(top);
    let h = r.y + r.h - y;
    (h >= 0.5).then(|| Rect::new(r.x, y, r.w, h))
}

pub struct Barrier {
    /// A pool: as many as the cover needs are on screen.
    tiles: Vec<Retained<NSWindow>>,
    /// Where the tiles on screen are (Cocoa coordinates).
    shown: Vec<NSRect>,
    /// The Dock's veils, and where those on screen are.
    veils: Vec<Retained<NSWindow>>,
    veiled: Vec<NSRect>,
}

/// A window that dims what is under it. Clicks pass through it; the
/// catcher above it takes them anyway.
fn veil(mtm: MainThreadMarker) -> Retained<NSWindow> {
    let window = tile(mtm);
    window.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, VEIL_ALPHA)));
    window.setIgnoresMouseEvents(true);
    window.setLevel(VEIL_LEVEL);
    window
}

fn tile(mtm: MainThreadMarker) -> Retained<NSWindow> {
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc::<NSWindow>(),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0)),
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, ALPHA)));
    window.setHasShadow(false);
    // Appear in place, like the blur (no open animation).
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    // Unlike the blur, these take clicks: that is what they are for.
    window.setIgnoresMouseEvents(false);
    // Hiding Focal (from anywhere) must not take them away.
    window.setCanHide(false);
    window.setLevel(LEVEL);
    // On every Space and over full-screen apps: there is no Space to swipe
    // to where they aren't. Mission Control hides them with the blur, so a
    // window can be picked there (and the watchdog sends its app away).
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Transient
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    // Nothing to read: VoiceOver goes to the locked windows and the menu bar.
    window.setAccessibilityElement(false);
    // In captures or not, as every window of the focus effect (ADR-027).
    // A lock is always captured (`focal_core::capture`), so while these
    // are up they are; the mark keeps them in step all the same.
    crate::capture::mark(&window);
    window
}

impl Barrier {
    pub fn new() -> Self {
        Self { tiles: Vec::new(), shown: Vec::new(), veils: Vec::new(), veiled: Vec::new() }
    }

    pub fn is_up(&self) -> bool {
        !self.shown.is_empty()
    }

    /// Whether window `number` is one of the click catchers on screen.
    pub fn owns(&self, number: isize) -> bool {
        self.tiles.iter().take(self.shown.len()).any(|t| t.windowNumber() == number)
    }

    /// Dim the Dock where `docks` says it is (CoreGraphics coordinates).
    fn veil_docks(&mut self, mtm: MainThreadMarker, screens: &[Screen], docks: &[Rect]) {
        let placed: Vec<NSRect> = docks
            .iter()
            .filter_map(|d| screens.iter().find(|s| s.cg_frame.intersection_area(d) > 0.0).map(|s| displays::to_cocoa(s, *d)))
            .collect();
        let showing = self.veils.iter().take(placed.len()).all(|v| v.isVisible());
        if placed == self.veiled && showing {
            return;
        }
        while self.veils.len() < placed.len() {
            self.veils.push(veil(mtm));
        }
        for (v, r) in self.veils.iter().zip(&placed) {
            v.setFrame_display(*r, false);
            v.orderFrontRegardless();
        }
        for v in &self.veils[placed.len()..] {
            v.orderOut(None);
        }
        self.veiled = placed;
    }

    /// Catch clicks where `covers` says, on `screens`, and dim the Dock at
    /// `docks`. Nothing to cover: everything comes down.
    pub fn cover(&mut self, mtm: MainThreadMarker, screens: &[Screen], covers: &[Cover], docks: &[Rect]) {
        let placed: Vec<NSRect> = covers
            .iter()
            .filter_map(|c| screens.iter().find(|s| s.id == c.display).map(|s| (s, c)))
            .flat_map(|(s, c)| {
                let top = displays::usable(mtm, s).map_or(s.cg_frame.y, |u| u.y);
                c.rects.iter().filter_map(move |r| below(*r, top)).map(move |r| displays::to_cocoa(s, r))
            })
            .collect();
        if placed.is_empty() {
            self.take_down();
            return;
        }
        self.veil_docks(mtm, screens, docks);
        // Nothing changed, and it is all still on screen.
        let showing = self.tiles.iter().take(placed.len()).all(|t| t.isVisible());
        if placed == self.shown && showing {
            return;
        }
        while self.tiles.len() < placed.len() {
            self.tiles.push(tile(mtm));
        }
        for (t, r) in self.tiles.iter().zip(&placed) {
            t.setFrame_display(*r, false);
            t.orderFrontRegardless();
        }
        for t in &self.tiles[placed.len()..] {
            t.orderOut(None);
        }
        if !self.is_up() {
            log::debug!("click catchers up: {} windows", placed.len());
        }
        self.shown = placed;
    }

    /// Mark the catchers and the Dock's veils as captured or not, after
    /// the answer changed (`capture`).
    pub fn recapture(&self) {
        for w in self.tiles.iter().chain(&self.veils) {
            crate::capture::mark(w);
        }
    }

    pub fn take_down(&mut self) {
        if self.is_up() {
            log::debug!("click catchers down");
        }
        for t in self.tiles.iter().chain(&self.veils) {
            t.orderOut(None);
        }
        self.shown.clear();
        self.veiled.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catchers_stop_at_the_menu_bar() {
        // The strip over the windows, from the screen's top (-61) to a
        // window's top (10), under a 30-point menu bar.
        assert_eq!(below(Rect::new(1710.0, -61.0, 1920.0, 71.0), -31.0), Some(Rect::new(1710.0, -31.0, 1920.0, 41.0)));
        // Wholly under the menu bar: nothing.
        assert_eq!(below(Rect::new(0.0, 0.0, 100.0, 30.0), 38.0), None);
        // Wholly below it: as it was.
        let r = Rect::new(0.0, 137.0, 189.0, 911.0);
        assert_eq!(below(r, 38.0), Some(r));
    }
}
