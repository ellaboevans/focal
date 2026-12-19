//! The focus session's small glass card under the menu-bar icon (ADR-043),
//! in the panel's own style and as non-activating as it is (ADR-033):
//!
//! - **Ask**: "End your focus session?", with Keep Focusing and End
//!   Session, when the blur is turned off by hand during a session. It
//!   never becomes key, so the app in use keeps the keyboard, and goes by
//!   itself after `focus::ASK_FOR` as Keep Focusing.
//! - **Custom**: "Focus for" with a field for the minutes, from Custom… in
//!   the menu or the panel. It is key (the person clicked to type), still
//!   without activating Focal.
//! - **Done**: "Focus session done", when a session's time is up. Focal is
//!   background-only (ADR-033), and macOS doesn't let background-only apps
//!   post to Notification Center, so this card is the notification. It
//!   never becomes key, a click puts it away, and it goes by itself after
//!   [`DONE_FOR`].

use std::cell::Cell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSFontWeightRegular, NSFontWeightSemibold, NSGlassEffectView, NSPanel, NSScreen,
    NSStatusWindowLevel, NSTextAlignment, NSTextField, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSString, NSTimer};

use focal_core::focus;

use super::{Content, Palette, Tile, ax, is_dark, label, paint_tile, rect};
use crate::app;

const WIDTH: CGFloat = 300.0;
const PAD: CGFloat = 16.0;
const BUTTON: CGFloat = 40.0;
const RADIUS: CGFloat = 26.0;
/// Clear space round the glass, as the panel's, for its shadow.
const MARGIN: CGFloat = 20.0;
/// How long "Focus session done" stays up (s).
pub const DONE_FOR: f64 = 8.0;

define_class!(
    /// Key only for Custom (to type the minutes); Escape cancels.
    #[unsafe(super(NSPanel, objc2_app_kit::NSWindow, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalFocusCard"]
    #[ivars = Cell<bool>]
    struct CardPanel;

    impl CardPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            self.ivars().get()
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel(&self, _sender: Option<&AnyObject>) {
            app::focus_card(Pressed::Cancel);
        }
    }
);

/// What was pressed on the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// Keep Focusing, Escape, or the time to answer ran out.
    Keep,
    End,
    /// Start (or Return) with the field's text.
    Start(String),
    Cancel,
    /// "Focus session done" was clicked, or its time ran out.
    Dismiss,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalFocusCardTarget"]
    struct CardTarget;

    impl CardTarget {
        #[unsafe(method(dismiss:))]
        fn dismiss(&self, _s: Option<&AnyObject>) {
            app::focus_card(Pressed::Dismiss);
        }
        #[unsafe(method(keep:))]
        fn keep(&self, _s: Option<&AnyObject>) {
            app::focus_card(Pressed::Keep);
        }
        #[unsafe(method(end:))]
        fn end(&self, _s: Option<&AnyObject>) {
            app::focus_card(Pressed::End);
        }
        #[unsafe(method(cancel:))]
        fn cancel(&self, _s: Option<&AnyObject>) {
            app::focus_card(Pressed::Cancel);
        }
        #[unsafe(method(start:))]
        fn start(&self, _s: Option<&AnyObject>) {
            app::focus_card(Pressed::Start(String::new()));
        }
    }

    unsafe impl NSObjectProtocol for CardTarget {}
);

/// Which card is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ask,
    Custom,
    Done,
}

pub struct FocusCard {
    window: Option<Retained<CardPanel>>,
    kind: Option<Kind>,
    field: Option<Retained<NSTextField>>,
    note: Option<Retained<NSTextField>>,
    timer: Option<Retained<NSTimer>>,
    target: Retained<CardTarget>,
}

/// A button of the card: a glass tile with a centred title. `primary` is
/// lit, as a selected tile is.
fn button(mtm: MainThreadMarker, frame: NSRect, title: &str, target: &CardTarget, action: objc2::runtime::Sel, primary: bool, p: &Palette) -> Retained<Tile> {
    let this = mtm.alloc::<Tile>().set_ivars(());
    let t: Retained<Tile> = unsafe { msg_send![super(this), initWithFrame: frame] };
    t.setBordered(false);
    t.setTitle(&NSString::new());
    t.setWantsLayer(true);
    unsafe {
        t.setTarget(Some(target));
        t.setAction(Some(action));
    }
    if let Some(layer) = t.layer() {
        layer.setCornerRadius(frame.size.height / 2.0);
        layer.setBorderWidth(1.0);
    }
    let (ink, _) = paint_tile(&t, primary, p);
    let l = label(mtm, title, 13.0, unsafe { NSFontWeightSemibold });
    l.setAlignment(NSTextAlignment::Center);
    l.setTextColor(Some(ink));
    l.setFrame(rect(6.0, (frame.size.height - 18.0) / 2.0, frame.size.width - 12.0, 18.0));
    t.addSubview(&l);
    ax::quiet_children(&t);
    t.setAccessibilityLabel(Some(&NSString::from_str(title)));
    t
}

impl FocusCard {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let target: Retained<CardTarget> = unsafe { msg_send![super(mtm.alloc::<CardTarget>().set_ivars(())), init] };
        Self { window: None, kind: None, field: None, note: None, timer: None, target }
    }

    pub fn kind(&self) -> Option<Kind> {
        self.kind
    }

    /// "End your focus session?", `left` minutes into the rest of it.
    pub fn ask(&mut self, mtm: MainThreadMarker, anchor: Option<NSRect>, minutes_left: u32) {
        self.close();
        let p = Palette::new(is_dark(mtm), false);
        let height = PAD + 20.0 + 4.0 + 34.0 + 14.0 + BUTTON + PAD;
        let (window, content) = self.window(mtm, anchor, height, false);
        let title = label(mtm, focus::ASK_TITLE, 15.0, unsafe { NSFontWeightSemibold });
        title.setTextColor(Some(&p.ink));
        title.setFrame(rect(PAD, PAD, WIDTH - 2.0 * PAD, 20.0));
        let left = if minutes_left == 1 { "1 minute".to_string() } else { format!("{minutes_left} minutes") };
        let sub = label(mtm, &format!("{left} left. Ending it now turns the blur off."), 12.0, unsafe { NSFontWeightRegular });
        sub.setTextColor(Some(&p.sub));
        sub.setFrame(rect(PAD, PAD + 24.0, WIDTH - 2.0 * PAD, 34.0));
        sub.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
        sub.setMaximumNumberOfLines(2);
        let y = PAD + 24.0 + 34.0 + 14.0;
        let half = (WIDTH - 2.0 * PAD - 10.0) / 2.0;
        let keep = button(mtm, rect(PAD, y, half, BUTTON), focus::KEEP, &self.target, sel!(keep:), true, &p);
        let end = button(mtm, rect(PAD + half + 10.0, y, half, BUTTON), focus::END, &self.target, sel!(end:), false, &p);
        for v in [&*title as &NSView, &sub, &keep, &end] {
            content.addSubview(v);
        }
        // Shown without becoming key: the app in use keeps the keyboard.
        window.orderFrontRegardless();
        crate::panel::announce(mtm, &format!("{} {left} left. {} or {}.", focus::ASK_TITLE, focus::KEEP, focus::END));
        let timeout = RcBlock::new(|_t: NonNull<NSTimer>| app::focus_card(Pressed::Keep));
        self.timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(focus::ASK_FOR, false, &timeout) });
        self.window = Some(window);
        self.kind = Some(Kind::Ask);
    }

    /// "Focus session done": the session's time is up.
    pub fn done(&mut self, mtm: MainThreadMarker, anchor: Option<NSRect>) {
        self.close();
        let p = Palette::new(is_dark(mtm), false);
        let height = PAD + 20.0 + 4.0 + 34.0 + PAD;
        let (window, content) = self.window(mtm, anchor, height, false);
        // The whole card is one button: a click anywhere puts it away.
        let this = mtm.alloc::<Tile>().set_ivars(());
        let whole: Retained<Tile> = unsafe { msg_send![super(this), initWithFrame: rect(0.0, 0.0, WIDTH, height)] };
        whole.setBordered(false);
        whole.setTitle(&NSString::new());
        unsafe {
            whole.setTarget(Some(&self.target));
            whole.setAction(Some(sel!(dismiss:)));
        }
        let icon = super::symbol(mtm, "checkmark.circle.fill", 22.0);
        icon.setContentTintColor(Some(&NSColor::systemGreenColor()));
        icon.setFrame(rect(PAD, PAD, 24.0, 24.0));
        let title = label(mtm, focus::DONE_TITLE, 15.0, unsafe { NSFontWeightSemibold });
        title.setTextColor(Some(&p.ink));
        title.setFrame(rect(PAD + 32.0, PAD + 2.0, WIDTH - 2.0 * PAD - 32.0, 20.0));
        let sub = label(mtm, focus::DONE_BODY, 12.0, unsafe { NSFontWeightRegular });
        sub.setTextColor(Some(&p.sub));
        sub.setFrame(rect(PAD + 32.0, PAD + 24.0, WIDTH - 2.0 * PAD - 32.0, 34.0));
        sub.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
        sub.setMaximumNumberOfLines(2);
        for v in [&*icon as &NSView, &title, &sub] {
            whole.addSubview(v);
        }
        ax::quiet_children(&whole);
        whole.setAccessibilityLabel(Some(&NSString::from_str(focus::DONE_TITLE)));
        content.addSubview(&whole);
        window.orderFrontRegardless();
        crate::panel::announce(mtm, &format!("{}. {}", focus::DONE_TITLE, focus::DONE_BODY));
        let timeout = RcBlock::new(|_t: NonNull<NSTimer>| app::focus_card(Pressed::Dismiss));
        self.timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(DONE_FOR, false, &timeout) });
        self.window = Some(window);
        self.kind = Some(Kind::Done);
    }

    /// "Focus for", with a field for the minutes.
    pub fn custom(&mut self, mtm: MainThreadMarker, anchor: Option<NSRect>) {
        self.close();
        let p = Palette::new(is_dark(mtm), false);
        let height = PAD + 20.0 + 10.0 + 28.0 + 4.0 + 16.0 + 10.0 + BUTTON + PAD;
        let (window, content) = self.window(mtm, anchor, height, true);
        let title = label(mtm, focus::FOCUS_FOR, 15.0, unsafe { NSFontWeightSemibold });
        title.setTextColor(Some(&p.ink));
        title.setFrame(rect(PAD, PAD, WIDTH - 2.0 * PAD, 20.0));
        let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(PAD, PAD + 30.0, WIDTH - 2.0 * PAD, 28.0));
        field.setPlaceholderString(Some(&NSString::from_str("Minutes, e.g. 40 or 1h30")));
        field.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(14.0)));
        field.setBezelStyle(objc2_app_kit::NSTextFieldBezelStyle::RoundedBezel);
        unsafe {
            field.setTarget(Some(&self.target));
            field.setAction(Some(sel!(start:)));
        }
        field.setAccessibilityLabel(Some(&NSString::from_str("Minutes")));
        let note = label(mtm, &format!("1 to {} minutes", focus::MAX_MINUTES), 11.0, unsafe { NSFontWeightRegular });
        note.setTextColor(Some(&p.sub));
        note.setFrame(rect(PAD + 4.0, PAD + 62.0, WIDTH - 2.0 * PAD - 8.0, 16.0));
        let y = PAD + 62.0 + 16.0 + 10.0;
        let half = (WIDTH - 2.0 * PAD - 10.0) / 2.0;
        let cancel = button(mtm, rect(PAD, y, half, BUTTON), "Cancel", &self.target, sel!(cancel:), false, &p);
        let start = button(mtm, rect(PAD + half + 10.0, y, half, BUTTON), "Start", &self.target, sel!(start:), true, &p);
        for v in [&*title as &NSView, &field, &note, &cancel, &start] {
            content.addSubview(v);
        }
        window.makeKeyAndOrderFront(None);
        window.makeFirstResponder(Some(&field));
        self.window = Some(window);
        self.field = Some(field);
        self.note = Some(note);
        self.kind = Some(Kind::Custom);
    }

    /// The minutes typed in Custom.
    pub fn text(&self) -> String {
        self.field.as_ref().map(|f| f.stringValue().to_string()).unwrap_or_default()
    }

    /// Say what's wrong with what was typed, under the field.
    pub fn problem(&self, mtm: MainThreadMarker, why: &str) {
        if let Some(note) = &self.note {
            note.setStringValue(&NSString::from_str(why));
            note.setTextColor(Some(&NSColor::systemRedColor()));
        }
        objc2_app_kit::NSBeep();
        crate::panel::announce(mtm, why);
    }

    pub fn close(&mut self) {
        if let Some(t) = self.timer.take() {
            t.invalidate();
        }
        if let Some(w) = self.window.take() {
            w.orderOut(None);
        }
        self.field = None;
        self.note = None;
        self.kind = None;
    }

    /// A borderless, non-activating glass window of `height` under the
    /// menu-bar icon (`anchor`), or at the top right of the main screen.
    fn window(&self, mtm: MainThreadMarker, anchor: Option<NSRect>, height: CGFloat, key: bool) -> (Retained<CardPanel>, Retained<Content>) {
        let frame = rect(0.0, 0.0, WIDTH + 2.0 * MARGIN, height + 2.0 * MARGIN);
        let window: Retained<CardPanel> = unsafe {
            msg_send![
                super(mtm.alloc::<CardPanel>().set_ivars(Cell::new(key))),
                initWithContentRect: frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        window.setHidesOnDeactivate(false);
        window.setFloatingPanel(true);
        window.setLevel(NSStatusWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.setAnimationBehavior(NSWindowAnimationBehavior::UtilityWindow);

        let holder = NSView::initWithFrame(NSView::alloc(mtm), frame);
        window.setContentView(Some(&holder));
        let glass_frame = rect(MARGIN, MARGIN, WIDTH, height);
        let content: Retained<Content> = unsafe { msg_send![super(mtm.alloc::<Content>().set_ivars(())), initWithFrame: rect(0.0, 0.0, WIDTH, height)] };
        if AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), glass_frame);
            glass.setCornerRadius(RADIUS);
            glass.setContentView(Some(&content));
            holder.addSubview(&glass);
        } else {
            let fx = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), glass_frame);
            fx.setMaterial(NSVisualEffectMaterial::Popover);
            fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            fx.setState(NSVisualEffectState::Active);
            fx.setWantsLayer(true);
            if let Some(layer) = fx.layer() {
                layer.setCornerRadius(RADIUS);
                layer.setMasksToBounds(true);
            }
            fx.addSubview(&content);
            holder.addSubview(&fx);
        }
        // Under the icon, centred on it and kept on its screen; with no
        // icon, at the top right of the main screen.
        let screen = NSScreen::mainScreen(mtm).map(|s| s.visibleFrame());
        let origin = match (anchor, screen) {
            (Some(a), _) => {
                let visible = NSScreen::screens(mtm)
                    .iter()
                    .map(|s| s.visibleFrame())
                    .find(|f| a.origin.x + a.size.width / 2.0 >= f.origin.x && a.origin.x + a.size.width / 2.0 <= f.origin.x + f.size.width);
                let mut x = a.origin.x + a.size.width / 2.0 - frame.size.width / 2.0;
                if let Some(f) = visible {
                    x = x.clamp(f.origin.x - MARGIN + 8.0, f.origin.x + f.size.width - frame.size.width + MARGIN - 8.0);
                }
                NSPoint::new(x, a.origin.y - frame.size.height + MARGIN - 6.0)
            }
            (None, Some(f)) => NSPoint::new(f.origin.x + f.size.width - frame.size.width, f.origin.y + f.size.height - frame.size.height),
            (None, None) => NSPoint::new(0.0, 0.0),
        };
        window.setFrameOrigin(origin);
        (window, content)
    }
}

/// The lengths to start a session with, for the menu-bar menu's "Focus
/// for" and the panel's Focus tile: 15, 25 and 50 minutes and Custom…
/// (`pick`, the item's tag the minutes, 0 for Custom…). During a session
/// (`focusing`), End Session (`end`) comes first and the lengths start it
/// again. With saved looks, "Look During Sessions" (`pick_look`, the
/// item's represented object the look's name, "" for the look in use).
pub fn lengths_menu(
    mtm: MainThreadMarker,
    target: &AnyObject,
    pick: objc2::runtime::Sel,
    end: objc2::runtime::Sel,
    pick_look: objc2::runtime::Sel,
    focusing: bool,
    settings: &focal_core::Settings,
) -> Retained<objc2_app_kit::NSMenu> {
    use objc2_app_kit::{NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem};
    let item = |title: &str, action: Option<objc2::runtime::Sel>, tag: isize| {
        let mi = NSMenuItem::new(mtm);
        mi.setTitle(&NSString::from_str(title));
        mi.setTag(tag);
        match action {
            Some(action) => unsafe {
                mi.setTarget(Some(target));
                mi.setAction(Some(action));
            },
            None => mi.setEnabled(false),
        }
        mi
    };
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    if focusing {
        menu.addItem(&item(focus::END, Some(end), 0));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&item("Start Again For", None, 0));
    }
    for minutes in focus::PRESETS {
        menu.addItem(&item(&focus::preset_label(minutes), Some(pick), minutes as isize));
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(focus::CUSTOM, Some(pick), 0));
    // Only with saved looks to choose from (built-in ones don't count).
    if !settings.looks.is_empty() {
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let chosen = focus::session_look(settings).map(|l| l.name);
        let looks = NSMenu::new(mtm);
        looks.setAutoenablesItems(false);
        let names = std::iter::once((String::new(), "The Look in Use".to_string())).chain(settings.looks.iter().map(|l| (l.name.clone(), l.name.clone())));
        for (i, (name, title)) in names.enumerate() {
            let mi = item(&title, Some(pick_look), 0);
            let on = match &chosen {
                Some(c) => *c == name,
                None => name.is_empty(),
            };
            mi.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            unsafe { mi.setRepresentedObject(Some(&NSString::from_str(&name))) };
            looks.addItem(&mi);
            if i == 0 {
                looks.addItem(&NSMenuItem::separatorItem(mtm));
            }
        }
        // An item with a submenu opens it, so it has no action.
        let parent = item("Look During Sessions", None, 0);
        parent.setEnabled(true);
        parent.setSubmenu(Some(&looks));
        menu.addItem(&parent);
    }
    menu
}
