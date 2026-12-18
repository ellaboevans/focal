//! The cover over Mission Control while presenting or under the privacy
//! curtain (`Plan::cover_mission_control`). Mission Control draws every
//! window, sharp, above Focal's blur (ordinary-level windows stay under
//! it, S11 finding 10), so a shared screen would show them all. One
//! opaque window per display goes above Mission Control while it is open
//! and comes down when it closes.
//!
//! It is plain, not blurred: a blur above the ordinary window level goes
//! dead when the system animates (S11 finding 13). Clicks and keys pass
//! through it to Mission Control, so Esc or a click still closes it.

use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSFont, NSFontWeightMedium, NSFontWeightRegular, NSTextAlignment,
    NSTextField, NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::displays::Screen;

/// The screen saver's level: above Mission Control and everything it shows.
const LEVEL: isize = 1000;

/// What the cover says, and why.
pub enum Why {
    Presenting,
    Curtain,
}

impl Why {
    fn title(&self) -> &'static str {
        match self {
            Why::Presenting => "Mission Control is covered while you present",
            Why::Curtain => "Mission Control is covered while everything is hidden",
        }
    }
}

pub struct McCover {
    windows: Vec<Retained<NSWindow>>,
    /// How many windows are on screen.
    shown: usize,
}

fn text(mtm: MainThreadMarker, s: &str, size: f64, weight: f64, alpha: f64) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&NSString::from_str(s), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    l.setTextColor(Some(&NSColor::colorWithWhite_alpha(1.0, alpha)));
    l.setAlignment(NSTextAlignment::Center);
    l
}

fn window(mtm: MainThreadMarker, frame: NSRect, why: &Why) -> Retained<NSWindow> {
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc::<NSWindow>(),
            frame,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setOpaque(true);
    window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.07, 0.07, 0.08, 1.0)));
    window.setHasShadow(false);
    // Appear in place, like the blur (no open animation).
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    // Mission Control keeps working under it.
    window.setIgnoresMouseEvents(true);
    window.setCanHide(false);
    window.setLevel(LEVEL);
    // Always in screenshots, recordings and shares, whatever the setting
    // says (`capture`): it keeps a shared screen private.
    // Stationary: Mission Control neither moves nor hides it.
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    window.setAccessibilityElement(false);
    lay_out(mtm, &window, frame.size, why);
    window
}

/// Two centred lines: what is covered, and how to go back.
fn lay_out(mtm: MainThreadMarker, window: &NSWindow, size: NSSize, why: &Why) {
    let view = NSView::initWithFrame(mtm.alloc(), NSRect::new(NSPoint::new(0.0, 0.0), size));
    let title = text(mtm, why.title(), 22.0, unsafe { NSFontWeightMedium }, 0.92);
    let hint = text(mtm, "Press Esc to close Mission Control.", 15.0, unsafe { NSFontWeightRegular }, 0.62);
    let mid = size.height / 2.0;
    title.setFrame(NSRect::new(NSPoint::new(0.0, mid + 4.0), NSSize::new(size.width, 30.0)));
    hint.setFrame(NSRect::new(NSPoint::new(0.0, mid - 26.0), NSSize::new(size.width, 22.0)));
    view.addSubview(&title);
    view.addSubview(&hint);
    window.setContentView(Some(&view));
}

impl McCover {
    pub fn new() -> Self {
        Self { windows: Vec::new(), shown: 0 }
    }

    /// Cover every screen in `screens`.
    pub fn show(&mut self, mtm: MainThreadMarker, screens: &[Screen], why: &Why) {
        // New each time: the screens and the reason may have changed, and
        // it is open for seconds at most.
        self.hide();
        self.windows = screens.iter().map(|s| window(mtm, s.frame, why)).collect();
        for w in &self.windows {
            w.orderFrontRegardless();
        }
        self.shown = self.windows.len();
        log::debug!("Mission Control covered on {} display(s)", self.shown);
    }

    pub fn hide(&mut self) {
        if self.shown == 0 {
            return;
        }
        for w in &self.windows {
            w.orderOut(None);
        }
        self.windows.clear();
        self.shown = 0;
        log::debug!("Mission Control cover down");
    }

    pub fn is_up(&self) -> bool {
        self.shown > 0
    }
}
