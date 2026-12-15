//! The menu-bar item (ADR-018). It lives in the Prohibited overlay process
//! and never takes focus (S9). Left click toggles (or opens the menu, per
//! settings); right click or Control-click always opens the menu.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSBezierPath, NSColor, NSCompositingOperation, NSControlStateValueOff, NSControlStateValueOn,
    NSEventModifierFlags, NSEventMask, NSEventType, NSGraphicsContext, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{NSData, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};

use focal_core::settings::ClickAction;
use focal_core::status::describe;
use focal_core::{Command, Status};

use crate::app;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalMenuTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(clicked:))]
        fn clicked(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            let event = NSApplication::sharedApplication(mtm).currentEvent();
            let secondary = event.is_some_and(|e| {
                e.r#type() == NSEventType::RightMouseUp || e.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            app::status_item_clicked(secondary);
        }

        #[unsafe(method(toggle:))]
        fn toggle(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::Toggle);
        }

        #[unsafe(method(ignore:))]
        fn ignore(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::ToggleIgnoreFrontmost);
        }

        #[unsafe(method(pin:))]
        fn pin(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::TogglePinFocused);
        }

        #[unsafe(method(unpinAll:))]
        fn unpin_all(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::UnpinAll);
        }

        /// An item of the Looks menu: switch to that look.
        #[unsafe(method(look:))]
        fn look(&self, sender: Option<&NSMenuItem>) {
            if let Some(name) = crate::panel::picked_look(sender) {
                app::look_action(focal_core::looks::Op::Apply(name));
            }
        }

        /// "Save Current Look…": the panel asks for a name.
        #[unsafe(method(saveLook:))]
        fn save_look(&self, _sender: Option<&AnyObject>) {
            app::new_look();
        }

        #[unsafe(method(curtain:))]
        fn curtain(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::Curtain(focal_core::remote::Switch::Toggle));
        }

        #[unsafe(method(lock:))]
        fn lock(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::Lock);
        }

        #[unsafe(method(loginItem:))]
        fn login_item(&self, _sender: Option<&AnyObject>) {
            app::toggle_launch_at_login();
        }

        #[unsafe(method(settings:))]
        fn settings(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::OpenSettings);
        }

        #[unsafe(method(checkUpdates:))]
        fn check_updates(&self, _sender: Option<&AnyObject>) {
            crate::updater::check_now(self.mtm());
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::Quit);
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

pub struct StatusBar {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    state: Retained<NSMenuItem>,
    toggle: Retained<NSMenuItem>,
    /// "Looks", with its menu of looks.
    looks: Retained<NSMenuItem>,
    ignore: Retained<NSMenuItem>,
    pin: Retained<NSMenuItem>,
    unpin_all: Retained<NSMenuItem>,
    curtain: Retained<NSMenuItem>,
    lock: Retained<NSMenuItem>,
    login: Retained<NSMenuItem>,
    updates: Retained<NSMenuItem>,
    /// The iris glyph: on, off, paused (`assets/icon/make_icons.py`).
    glyphs: [Option<Retained<NSImage>>; 3],
    /// The same with a dot: an update is waiting (see `updater`).
    badged: [Option<Retained<NSImage>>; 3],
    _target: Retained<Target>,
}

/// `image` with a dot at its top right, cut clear of the glyph, as a
/// template like it: an update is waiting.
fn with_dot(image: &NSImage) -> Retained<NSImage> {
    let size = image.size();
    let image = image.retain();
    let draw = block2::RcBlock::new(move |bounds: NSRect| -> Bool {
        image.drawInRect(bounds);
        let d = 7.0;
        let dot = NSRect::new(NSPoint::new(bounds.size.width - d, bounds.size.height - d), NSSize::new(d, d));
        let ring = NSRect::new(NSPoint::new(dot.origin.x - 1.5, dot.origin.y - 1.5), NSSize::new(d + 3.0, d + 3.0));
        if let Some(ctx) = NSGraphicsContext::currentContext() {
            ctx.setCompositingOperation(NSCompositingOperation::Clear);
            NSBezierPath::bezierPathWithOvalInRect(ring).fill();
            ctx.setCompositingOperation(NSCompositingOperation::SourceOver);
        }
        NSColor::blackColor().setFill();
        NSBezierPath::bezierPathWithOvalInRect(dot).fill();
        Bool::YES
    });
    let badged = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    badged.setTemplate(true);
    badged
}

/// An 18 pt template image from a 36 px PNG drawn for @2x.
fn glyph(mtm: MainThreadMarker, png: &'static [u8]) -> Option<Retained<NSImage>> {
    let data = NSData::with_bytes(png);
    let image = NSImage::initWithData(mtm.alloc::<NSImage>(), &data)?;
    image.setSize(NSSize::new(18.0, 18.0));
    image.setTemplate(true);
    Some(image)
}

fn item(mtm: MainThreadMarker, title: &str, action: Option<Sel>, target: &Target) -> Retained<NSMenuItem> {
    let mi = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc::<NSMenuItem>(), &NSString::from_str(title), action, ns_string!(""))
    };
    if action.is_some() {
        unsafe { mi.setTarget(Some(target)) };
    } else {
        mi.setEnabled(false);
    }
    mi
}

impl StatusBar {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let target = Target::new(mtm);
        let status_item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = status_item.button(mtm) {
            unsafe {
                button.setTarget(Some(&target));
                button.setAction(Some(sel!(clicked:)));
            }
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        }
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let state = item(mtm, "Blur is on", None, &target);
        let toggle = item(mtm, "Turn Blur Off", Some(sel!(toggle:)), &target);
        // Its menu is filled in `update`. (No action: an item with a
        // submenu opens it.)
        let looks = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc::<NSMenuItem>(), ns_string!("Looks"), None, ns_string!("")) };
        let ignore = item(mtm, "Ignore App", Some(sel!(ignore:)), &target);
        let pin = item(mtm, "Pin This Window", Some(sel!(pin:)), &target);
        let unpin_all = item(mtm, "Unpin All Windows", Some(sel!(unpinAll:)), &target);
        let curtain = item(mtm, "Hide Everything", Some(sel!(curtain:)), &target);
        curtain.setToolTip(Some(ns_string!(
            "Blurs every screen at once, the window in front and pinned windows too. The same shortcut shows everything again; nothing to unlock."
        )));
        let lock = item(mtm, "Lock to This Window", Some(sel!(lock:)), &target);
        lock.setToolTip(Some(ns_string!(
            "Covers everything but the window in front and the pinned windows until you unlock with Touch ID or your password. A privacy lock for guests you trust, not a security boundary."
        )));
        let login = item(mtm, "Launch at Login", Some(sel!(loginItem:)), &target);
        let settings = item(mtm, "Settings…", Some(sel!(settings:)), &target);
        let version = item(mtm, &format!("Focal {}", env!("CARGO_PKG_VERSION")), None, &target);
        let updates = item(mtm, "Check for Updates…", Some(sel!(checkUpdates:)), &target);
        updates.setToolTip(Some(ns_string!("Looks for a newer version of Focal")));
        let quit = item(mtm, "Quit Focal", Some(sel!(quit:)), &target);
        for (i, mi) in [&state, &toggle, &looks, &ignore, &pin, &unpin_all, &curtain, &lock, &login, &settings, &version, &updates, &quit].into_iter().enumerate() {
            if matches!(i, 1 | 3 | 6 | 8 | 10) {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            menu.addItem(mi);
        }
        let glyphs = [
            glyph(mtm, include_bytes!("../assets/menubar-on.png")),
            glyph(mtm, include_bytes!("../assets/menubar-off.png")),
            glyph(mtm, include_bytes!("../assets/menubar-paused.png")),
        ];
        let badged = glyphs.each_ref().map(|g| g.as_deref().map(with_dot));
        Self { item: status_item, menu, state, toggle, looks, ignore, pin, unpin_all, curtain, lock, login, updates, glyphs, badged, _target: target }
    }

    /// Refresh the icon, tooltip and menu titles. The hints: how the
    /// toggle and curtain hotkeys read ("⌃⌥⌘F"), if set. `looks`: every
    /// look, with the one in use, for the Looks menu.
    pub fn update(
        &self,
        mtm: MainThreadMarker,
        status: &Status,
        launch_at_login: bool,
        toggle_hint: Option<String>,
        curtain_hint: Option<String>,
        looks: &[focal_core::looks::Entry],
    ) {
        let text = describe(status);
        // Under the curtain everything is blurred: the icon says so.
        let active = status.curtain || (status.enabled && status.suspended.is_empty() && status.bypass.is_none());
        let waiting = crate::updater::waiting();
        let glyphs = if waiting.is_some() { &self.badged } else { &self.glyphs };
        let glyph = match (status.enabled || status.curtain, active) {
            (false, _) => &glyphs[1],
            (true, true) => &glyphs[0],
            (true, false) => &glyphs[2],
        };
        if let Some(button) = self.item.button(mtm) {
            match glyph {
                Some(image) => {
                    image.setAccessibilityDescription(Some(&NSString::from_str(&text)));
                    button.setImage(Some(image));
                }
                None => button.setTitle(ns_string!("◐")),
            }
            let mut tip = focal_core::status::tooltip(status, toggle_hint.as_deref());
            if let Some(v) = &waiting {
                tip.push_str(&format!("\nFocal {v} is available: it's in the menu"));
            }
            button.setToolTip(Some(&NSString::from_str(&tip)));
            // VoiceOver: "Focal, blur is on, button", whichever glyph shows.
            button.setAccessibilityLabel(Some(ns_string!("Focal")));
            let value = match &waiting {
                Some(v) => format!("{text}. Focal {v} is available"),
                None => text.clone(),
            };
            button.setAccessibilityValueDescription(Some(&NSString::from_str(&value)));
            let help = match &toggle_hint {
                // During a guest lock a click only asks to unlock.
                _ if status.locked => "Asks for Touch ID or your password to unlock.".to_string(),
                Some(hk) => format!("Opens Focal's controls. {} turns the blur on or off.", crate::panel::spoken_shortcut(hk)),
                None => "Opens Focal's controls.".to_string(),
            };
            button.setAccessibilityHelp(Some(&NSString::from_str(&help)));
        }
        self.state.setTitle(&NSString::from_str(&text));
        let m = focal_core::status::menu_text(status);
        let toggle = match &toggle_hint {
            Some(hk) => format!("{}    {hk}", m.toggle),
            None => m.toggle,
        };
        self.toggle.setTitle(&NSString::from_str(&toggle));
        // Looks: each one, ticked if the settings match it, then "Save
        // Current Look…". Not during a guest lock, which holds the settings.
        let menu = crate::panel::looks_menu(mtm, looks, &self._target, sel!(look:), sel!(saveLook:));
        self.looks.setSubmenu(Some(&menu));
        self.looks.setEnabled(!status.locked);
        self.ignore.setTitle(&NSString::from_str(&m.ignore));
        self.ignore.setEnabled(m.ignore_enabled);
        self.pin.setTitle(&NSString::from_str(&m.pin));
        self.pin.setEnabled(m.pin_enabled);
        self.unpin_all.setTitle(&NSString::from_str(&m.unpin_all));
        self.unpin_all.setEnabled(m.unpin_all_enabled);
        let curtain = match &curtain_hint {
            Some(hk) => format!("{}    {hk}", m.curtain),
            None => m.curtain,
        };
        self.curtain.setTitle(&NSString::from_str(&curtain));
        self.curtain.setEnabled(m.curtain_enabled);
        self.lock.setTitle(&NSString::from_str(&format!("Lock to This Window    {}", crate::app::lock_hint())));
        // Not under the curtain: a lock would show the window in front.
        self.lock.setEnabled(m.pin_enabled && !status.locked && !status.curtain);
        self.login.setState(if launch_at_login { NSControlStateValueOn } else { NSControlStateValueOff });
        let updates = match &waiting {
            Some(v) => format!("Update to Focal {v}…"),
            None => "Check for Updates…".to_string(),
        };
        self.updates.setTitle(&NSString::from_str(&updates));
    }

    /// The item's frame on screen, to hang the panel from.
    pub fn anchor(&self, mtm: MainThreadMarker) -> Option<NSRect> {
        Some(self.item.button(mtm)?.window()?.frame())
    }

    /// Show the menu under the item. Must be called without holding the
    /// app's state: menu actions run while the menu is tracking.
    pub fn handles(&self) -> (Retained<NSStatusItem>, Retained<NSMenu>) {
        (self.item.clone(), self.menu.clone())
    }
}

pub fn pop_menu(mtm: MainThreadMarker, item: &NSStatusItem, menu: &NSMenu) {
    item.setMenu(Some(menu));
    if let Some(button) = item.button(mtm) {
        unsafe { button.performClick(None) };
    }
    item.setMenu(None);
}

pub fn wants_menu(click: ClickAction, secondary: bool) -> bool {
    secondary || click == ClickAction::Menu
}
