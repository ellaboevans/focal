//! The app strip (ADR-035): a small glass bar on the blur that lists the
//! apps behind it, each a button that brings its app forward. It shares
//! the panel's glass, tiles and colours.
//!
//! Its window sits at the normal level directly below the window in use,
//! on top of the overlay, so it is part of the blur and never covers that
//! window. Like the panel it is non-activating, and it cannot become key:
//! a click on it never takes focus from the user's app (ADR-033).

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSFontWeightMedium, NSFontWeightSemibold, NSGlassEffectView, NSImageView,
    NSNormalWindowLevel, NSPanel, NSRunningApplication, NSTextAlignment, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSRect, NSString, ns_string};

use super::{Content, Palette, Target, ax, is_dark, label, paint, rect, tile};
use crate::windowlist::directly_below;

/// An app behind the blur, as the strip shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct StripEntry {
    pub pid: i32,
    pub name: String,
    /// How many of its windows are behind the blur.
    pub windows: usize,
}

/// The glass bar's height; its width follows its apps.
const HEIGHT: CGFloat = 36.0;
/// Clear space round the glass inside the window, for the glass's own
/// soft shadow (as round the panel).
const MARGIN: CGFloat = 16.0;
const PAD: CGFloat = 4.0;
const GAP: CGFloat = 3.0;
const CHIP: CGFloat = HEIGHT - 2.0 * PAD;
const ICON: CGFloat = 18.0;
/// Longer names are cut short with an ellipsis.
const NAME_MAX: CGFloat = 110.0;
const BADGE: CGFloat = 16.0;
/// More apps than this are counted, not listed ("+3").
const MAX_APPS: usize = 6;

define_class!(
    /// A panel that never becomes key: the window in use keeps the keyboard.
    #[unsafe(super(NSPanel, objc2_app_kit::NSWindow, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalStrip"]
    struct StripWindow;

    impl StripWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }

        /// Stay where it is put: AppKit would push a window that starts
        /// in the menu bar's strip (the clear margin does) down below it.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain(&self, frame: NSRect, _screen: Option<&objc2_app_kit::NSScreen>) -> NSRect {
            frame
        }
    }
);

pub struct Strip {
    mtm: MainThreadMarker,
    window: Retained<NSPanel>,
    glass: Retained<NSView>,
    content: Retained<Content>,
    target: Retained<Target>,
    /// The apps last drawn, and the look they were drawn in (dark mode,
    /// more contrast).
    shown: Option<(Vec<StripEntry>, (bool, bool))>,
    /// The glass's size for `shown`.
    size: (CGFloat, CGFloat),
}

impl Strip {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = rect(0.0, 0.0, 200.0 + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN);
        let window: Retained<StripWindow> = unsafe {
            msg_send![
                super(mtm.alloc::<StripWindow>().set_ivars(())),
                initWithContentRect: frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        let window = Retained::into_super(window);
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        // Focal is never the active app: a panel hides itself otherwise.
        window.setHidesOnDeactivate(false);
        window.setBecomesKeyOnlyIfNeeded(true);
        // The overlay's level and Space rules (ADR-003): it is ordered
        // among other apps' windows, and belongs to one Space at a time.
        window.setFloatingPanel(false);
        window.setLevel(NSNormalWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setTitle(ns_string!("Apps behind the blur"));

        let glass_frame = rect(MARGIN, MARGIN, 200.0, HEIGHT);
        let content: Retained<Content> =
            unsafe { msg_send![super(mtm.alloc::<Content>().set_ivars(())), initWithFrame: rect(0.0, 0.0, 200.0, HEIGHT)] };
        let glass: Retained<NSView> = if AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass = NSGlassEffectView::initWithFrame(mtm.alloc(), glass_frame);
            glass.setCornerRadius(HEIGHT / 2.0);
            glass.setContentView(Some(&content));
            Retained::into_super(glass)
        } else {
            let fx = NSVisualEffectView::initWithFrame(mtm.alloc(), glass_frame);
            fx.setMaterial(NSVisualEffectMaterial::Popover);
            fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            fx.setState(NSVisualEffectState::Active);
            fx.setWantsLayer(true);
            if let Some(layer) = fx.layer() {
                layer.setCornerRadius(HEIGHT / 2.0);
                layer.setMasksToBounds(true);
            }
            fx.addSubview(&content);
            Retained::into_super(fx)
        };
        if let Some(root) = window.contentView() {
            root.addSubview(&glass);
        }
        Self { mtm, window, glass, content, target: Target::new(mtm), shown: None, size: (0.0, 0.0) }
    }

    pub fn number(&self) -> u64 {
        self.window.windowNumber() as u64
    }

    /// Whether light or dark mode, or the contrast setting, changed since
    /// the strip was drawn.
    pub fn look_changed(&self) -> bool {
        self.shown.as_ref().is_some_and(|(_, look)| *look != (is_dark(self.mtm), ax::more_contrast()))
    }

    /// Draw `apps` (never empty), and return the glass's size. Cheap when
    /// nothing changed.
    pub fn set(&mut self, apps: &[StripEntry]) -> (CGFloat, CGFloat) {
        let look = (is_dark(self.mtm), ax::more_contrast());
        if self.shown.as_ref().is_some_and(|(shown, l)| shown.as_slice() == apps && *l == look) {
            return self.size;
        }
        let p = Palette::new(look.0, look.1);
        let mtm = self.mtm;
        for v in self.content.subviews().iter() {
            v.removeFromSuperview();
        }
        let mut x = PAD;
        for app in apps.iter().take(MAX_APPS) {
            let name = label(mtm, &app.name, 12.0, unsafe { NSFontWeightMedium });
            name.sizeToFit();
            let name_w = name.frame().size.width.ceil().min(NAME_MAX);
            let badge = (app.windows > 1).then(|| {
                let b = label(mtm, &app.windows.to_string(), 11.0, unsafe { NSFontWeightSemibold });
                b.setAlignment(NSTextAlignment::Center);
                b.setTextColor(Some(&p.sub));
                b
            });
            let w = 6.0 + ICON + 6.0 + name_w + if badge.is_some() { 5.0 + BADGE + 7.0 } else { 12.0 };
            let chip = tile(mtm, rect(x, PAD, w, CHIP), &self.target, sel!(stripPick:), &format!("Switch to {}", app.name));
            chip.setTag(app.pid as isize);
            paint(&chip, &p.tile, &p.tile_edge);
            let icon = NSImageView::initWithFrame(mtm.alloc(), rect(6.0, (CHIP - ICON) / 2.0, ICON, ICON));
            let image = NSRunningApplication::runningApplicationWithProcessIdentifier(app.pid).and_then(|a| a.icon());
            icon.setImage(image.as_deref());
            chip.addSubview(&icon);
            name.setFrame(rect(6.0 + ICON + 6.0, (CHIP - 16.0) / 2.0, name_w, 16.0));
            name.setTextColor(Some(&p.ink));
            chip.addSubview(&name);
            if let Some(b) = &badge {
                // A pill behind the count.
                let pill = NSView::initWithFrame(mtm.alloc(), rect(6.0 + ICON + 6.0 + name_w + 5.0, (CHIP - BADGE) / 2.0, BADGE, BADGE));
                pill.setWantsLayer(true);
                if let Some(layer) = pill.layer() {
                    layer.setCornerRadius(BADGE / 2.0);
                    layer.setBackgroundColor(Some(&p.track));
                }
                b.setFrame(rect(0.0, 1.0, BADGE, 14.0));
                pill.addSubview(b);
                chip.addSubview(&pill);
            }
            let spoken = match app.windows {
                1 => "1 window behind the blur".to_string(),
                n => format!("{n} windows behind the blur"),
            };
            chip.setAccessibilityHelp(Some(&NSString::from_str(&spoken)));
            chip.setToolTip(Some(&NSString::from_str(&format!("{}: {spoken}", app.name))));
            ax::quiet_children(&chip);
            self.content.addSubview(&chip);
            x += w + GAP;
        }
        if apps.len() > MAX_APPS {
            let rest: Vec<&str> = apps[MAX_APPS..].iter().map(|a| a.name.as_str()).collect();
            let more = label(mtm, &format!("+{}", rest.len()), 12.0, unsafe { NSFontWeightMedium });
            more.sizeToFit();
            let w = more.frame().size.width.ceil();
            more.setFrame(rect(x + 4.0, (HEIGHT - 16.0) / 2.0, w, 16.0));
            more.setTextColor(Some(&p.sub));
            more.setAccessibilityLabel(Some(&NSString::from_str(&format!("And {}", rest.join(", ")))));
            more.setToolTip(Some(&NSString::from_str(&rest.join(", "))));
            self.content.addSubview(&more);
            x += 4.0 + w + 8.0 + GAP;
        }
        let width = x - GAP + PAD;
        self.size = (width, HEIGHT);
        // The window is sized here and moved by `move_to`.
        let origin = self.window.frame().origin;
        self.window.setFrame_display(NSRect::new(origin, objc2_foundation::NSSize::new(width + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN)), false);
        self.glass.setFrame(rect(MARGIN, MARGIN, width, HEIGHT));
        self.content.setFrame(rect(0.0, 0.0, width, HEIGHT));
        self.shown = Some((apps.to_vec(), look));
        self.size
    }

    /// Put the glass at `frame` (AppKit screen coordinates, the size `set`
    /// returned).
    pub fn move_to(&self, frame: NSRect) {
        let origin = objc2_foundation::NSPoint::new(frame.origin.x - MARGIN, frame.origin.y - MARGIN);
        let now = self.window.frame().origin;
        if (now.x - origin.x).abs() > 0.5 || (now.y - origin.y).abs() > 0.5 {
            self.window.setFrameOrigin(origin);
        }
    }

    /// Order directly below `below` (the window in use), which puts the
    /// strip on top of the overlays there. `stack` is the last window list
    /// (`None`: it is out of date, so order anyway).
    pub fn place(&self, below: u64, stack: Option<&[u64]>) {
        let placed = self.window.isVisible() && stack.is_some_and(|s| directly_below(s, below, self.number(), &[]));
        if !placed {
            self.window.orderWindow_relativeTo(NSWindowOrderingMode::Below, below as isize);
        }
    }

    pub fn is_visible(&self) -> bool {
        self.window.isVisible()
    }

    pub fn hide(&self) {
        if self.window.isVisible() {
            self.window.orderOut(None);
        }
    }

    pub fn close(&self) {
        self.window.orderOut(None);
        self.window.close();
    }
}
