//! The menu-bar item (ADR-018). It lives in the Prohibited overlay process
//! and never takes focus (S9). Left click toggles (or opens the menu, per
//! settings); right click or Control-click always opens the menu.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSEventMask,
    NSEventType, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSData, NSObjectProtocol, NSRect, NSSize, NSString, ns_string};

use focal_core::settings::ClickAction;
use focal_core::{Bypass, Command, Status, Suspension};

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
            app::open_link(&crate::panel::updates_url());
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
    ignore: Retained<NSMenuItem>,
    pin: Retained<NSMenuItem>,
    unpin_all: Retained<NSMenuItem>,
    login: Retained<NSMenuItem>,
    /// The iris glyph: on, off, paused (`assets/icon/make_icons.py`).
    glyphs: [Option<Retained<NSImage>>; 3],
    _target: Retained<Target>,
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

/// Status text for the first menu line and the tooltip.
pub fn describe(status: &Status) -> String {
    if !status.enabled {
        return "Blur is off".into();
    }
    if let Some(s) = status.suspended.first() {
        return match s {
            Suspension::DisplayRebuild => "Paused: displays are changing",
            Suspension::Sleep => "Paused: asleep",
            Suspension::SessionInactive => "Paused: session inactive",
            Suspension::Peek => "Peeking: release Shift to blur again",
            Suspension::FileDrag => "Paused: dragging a file",
            Suspension::CornerPeek => "Peeking: move out of the corner to blur again",
        }
        .into();
    }
    match &status.bypass {
        None if status.blur_unavailable => "Tint is on: Reduce Transparency stops the blur".into(),
        None => "Blur is on".into(),
        Some(Bypass::IgnoredApp(_)) => format!("Paused: {} is ignored", app_name(status)),
        Some(Bypass::NoFocusedWindow) => format!("Paused: {} has no window", app_name(status)),
        Some(Bypass::NoFrontmostApp) => "Paused: no app in front".into(),
        Some(Bypass::Desktop) => "Paused: showing the desktop".into(),
    }
}

fn app_name(status: &Status) -> String {
    status
        .frontmost
        .as_ref()
        .and_then(|a| a.name.clone().or_else(|| a.id.clone()))
        .unwrap_or_else(|| "this app".into())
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
        let ignore = item(mtm, "Ignore App", Some(sel!(ignore:)), &target);
        let pin = item(mtm, "Pin This Window", Some(sel!(pin:)), &target);
        let unpin_all = item(mtm, "Unpin All Windows", Some(sel!(unpinAll:)), &target);
        let login = item(mtm, "Launch at Login", Some(sel!(loginItem:)), &target);
        let settings = item(mtm, "Settings…", Some(sel!(settings:)), &target);
        let version = item(mtm, &format!("Focal {}", env!("CARGO_PKG_VERSION")), None, &target);
        let updates = item(mtm, "Check for Updates…", Some(sel!(checkUpdates:)), &target);
        updates.setToolTip(Some(ns_string!("Opens the changelog in your browser, which shows whether a newer version is out")));
        let quit = item(mtm, "Quit Focal", Some(sel!(quit:)), &target);
        for (i, mi) in [&state, &toggle, &ignore, &pin, &unpin_all, &login, &settings, &version, &updates, &quit].into_iter().enumerate() {
            if matches!(i, 1 | 2 | 5 | 7) {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            menu.addItem(mi);
        }
        let glyphs = [
            glyph(mtm, include_bytes!("../assets/menubar-on.png")),
            glyph(mtm, include_bytes!("../assets/menubar-off.png")),
            glyph(mtm, include_bytes!("../assets/menubar-paused.png")),
        ];
        Self { item: status_item, menu, state, toggle, ignore, pin, unpin_all, login, glyphs, _target: target }
    }

    /// Refresh the icon, tooltip and menu titles.
    pub fn update(&self, mtm: MainThreadMarker, status: &Status, launch_at_login: bool, toggle_hint: Option<String>) {
        let text = describe(status);
        let active = status.enabled && status.suspended.is_empty() && status.bypass.is_none();
        let glyph = match (status.enabled, active) {
            (false, _) => &self.glyphs[1],
            (true, true) => &self.glyphs[0],
            (true, false) => &self.glyphs[2],
        };
        if let Some(button) = self.item.button(mtm) {
            match glyph {
                Some(image) => {
                    image.setAccessibilityDescription(Some(&NSString::from_str(&text)));
                    button.setImage(Some(image));
                }
                None => button.setTitle(ns_string!("◐")),
            }
            let tip = match &toggle_hint {
                Some(hk) => format!("Focal: {text} ({hk} to toggle)"),
                None => format!("Focal: {text}"),
            };
            button.setToolTip(Some(&NSString::from_str(&tip)));
            // VoiceOver: "Focal, blur is on, button", whichever glyph shows.
            button.setAccessibilityLabel(Some(ns_string!("Focal")));
            button.setAccessibilityValueDescription(Some(&NSString::from_str(&text)));
            let help = match &toggle_hint {
                Some(hk) => format!("Opens Focal's controls. {} turns the blur on or off.", crate::panel::spoken_shortcut(hk)),
                None => "Opens Focal's controls.".to_string(),
            };
            button.setAccessibilityHelp(Some(&NSString::from_str(&help)));
        }
        self.state.setTitle(&NSString::from_str(&text));
        let toggle = if status.enabled { "Turn Blur Off" } else { "Turn Blur On" };
        let toggle = match &toggle_hint {
            Some(hk) => format!("{toggle}    {hk}"),
            None => toggle.to_string(),
        };
        self.toggle.setTitle(&NSString::from_str(&toggle));
        let front = status.frontmost.as_ref();
        let ignored = matches!(status.bypass, Some(Bypass::IgnoredApp(_)));
        let ignore = match front.and_then(|a| a.name.clone().or_else(|| a.id.clone())) {
            Some(name) if ignored => format!("Stop Ignoring “{name}”"),
            Some(name) => format!("Ignore “{name}”"),
            None => "Ignore App".into(),
        };
        self.ignore.setTitle(&NSString::from_str(&ignore));
        self.ignore.setEnabled(front.is_some_and(|a| a.id.is_some()));
        // Pinned windows stay sharp whichever app is in front.
        let pin = match front.and_then(|a| a.name.clone()) {
            Some(name) if status.focused_pinned => format!("Unpin This “{name}” Window"),
            Some(name) => format!("Pin This “{name}” Window"),
            None if status.focused_pinned => "Unpin This Window".into(),
            None => "Pin This Window".into(),
        };
        self.pin.setTitle(&NSString::from_str(&pin));
        self.pin.setEnabled(front.is_some() && status.bypass.is_none());
        let unpin_all = match status.pins {
            0 | 1 => "Unpin All Windows".to_string(),
            n => format!("Unpin All {n} Windows"),
        };
        self.unpin_all.setTitle(&NSString::from_str(&unpin_all));
        self.unpin_all.setEnabled(status.pins > 0);
        self.login.setState(if launch_at_login { NSControlStateValueOn } else { NSControlStateValueOff });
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
