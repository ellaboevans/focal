//! The note on the privacy curtain when the onlooker guard put it up
//! (ADR-044): "Someone else is looking", so a hidden screen is never a
//! mystery. A small glass card at the top of each screen, above the
//! curtain, in the panel's style. It never takes a click or the keyboard
//! (ADR-033): the curtain under it catches nothing either way.

use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSFontWeightRegular, NSFontWeightSemibold, NSGlassEffectView, NSLineBreakMode, NSPanel,
    NSScreen, NSStatusWindowLevel, NSTextAlignment, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSPoint, NSString};

use focal_core::onlooker::{NOTE, NOTE_DETAIL};

use super::{Palette, is_dark, label, rect, symbol};

const WIDTH: CGFloat = 380.0;
const HEIGHT: CGFloat = 76.0;
const RADIUS: CGFloat = 24.0;
/// Below the menu bar, clear of the notch.
const FROM_TOP: CGFloat = 18.0;

/// The notes up now, one per screen.
#[derive(Default)]
pub struct CurtainNote {
    windows: Vec<Retained<NSPanel>>,
}

impl CurtainNote {
    pub fn is_shown(&self) -> bool {
        !self.windows.is_empty()
    }

    /// Put a note on every screen (again, if the screens changed).
    pub fn show(&mut self, mtm: MainThreadMarker) {
        self.hide();
        let p = Palette::new(is_dark(mtm), false);
        for screen in NSScreen::screens(mtm).iter() {
            let visible = screen.visibleFrame();
            let window = NSPanel::initWithContentRect_styleMask_backing_defer(
                NSPanel::alloc(mtm),
                rect(0.0, 0.0, WIDTH, HEIGHT),
                NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                NSBackingStoreType::Buffered,
                false,
            );
            unsafe { window.setReleasedWhenClosed(false) };
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            window.setHasShadow(true);
            window.setIgnoresMouseEvents(true);
            window.setHidesOnDeactivate(false);
            window.setLevel(NSStatusWindowLevel);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            window.setAnimationBehavior(NSWindowAnimationBehavior::None);
            let frame = rect(0.0, 0.0, WIDTH, HEIGHT);
            let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
            let glass: Retained<NSView> = if AnyClass::get(c"NSGlassEffectView").is_some() {
                let g = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), frame);
                g.setCornerRadius(RADIUS);
                g.setContentView(Some(&content));
                Retained::into_super(g)
            } else {
                let fx = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
                fx.setMaterial(NSVisualEffectMaterial::HUDWindow);
                fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                fx.setState(NSVisualEffectState::Active);
                fx.setWantsLayer(true);
                if let Some(layer) = fx.layer() {
                    layer.setCornerRadius(RADIUS);
                    layer.setMasksToBounds(true);
                }
                fx.addSubview(&content);
                Retained::into_super(fx)
            };
            let icon = symbol(mtm, "eye.trianglebadge.exclamationmark.fill", 22.0);
            icon.setContentTintColor(Some(&p.ink));
            icon.setFrame(rect(18.0, (HEIGHT - 28.0) / 2.0, 30.0, 28.0));
            let title = label(mtm, NOTE, 15.0, unsafe { NSFontWeightSemibold });
            title.setTextColor(Some(&p.ink));
            title.setFrame(rect(60.0, HEIGHT - 32.0, WIDTH - 76.0, 20.0));
            let detail = label(mtm, NOTE_DETAIL, 11.5, unsafe { NSFontWeightRegular });
            detail.setTextColor(Some(&p.sub));
            detail.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
            detail.setMaximumNumberOfLines(2);
            detail.setAlignment(NSTextAlignment::Left);
            detail.setFrame(rect(60.0, 10.0, WIDTH - 76.0, 32.0));
            for v in [&*icon as &NSView, &title, &detail] {
                content.addSubview(v);
            }
            content.setAccessibilityElement(true);
            content.setAccessibilityLabel(Some(&NSString::from_str(&format!("{NOTE}. {NOTE_DETAIL}"))));
            window.setContentView(Some(&glass));
            let x = visible.origin.x + (visible.size.width - WIDTH) / 2.0;
            let y = visible.origin.y + visible.size.height - HEIGHT - FROM_TOP;
            window.setFrameOrigin(NSPoint::new(x, y));
            window.orderFrontRegardless();
            self.windows.push(window);
        }
    }

    pub fn hide(&mut self) {
        for w in self.windows.drain(..) {
            w.orderOut(None);
        }
    }
}
