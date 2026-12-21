//! The menu-bar item (ADR-018). It lives in the Prohibited overlay process
//! and never takes focus (S9). Left click toggles (or opens the menu, per
//! settings); right click or Control-click always opens the menu.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSBezierPath, NSCellImagePosition, NSColor, NSCompositingOperation, NSControlStateValueOff,
    NSControlStateValueOn, NSEventModifierFlags, NSEventMask, NSEventType, NSFont, NSFontWeightMedium, NSGraphicsContext, NSImage,
    NSLineCapStyle, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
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

        #[unsafe(method(present:))]
        fn present(&self, _sender: Option<&AnyObject>) {
            app::present_action(focal_core::remote::Switch::Toggle);
        }

        #[unsafe(method(curtain:))]
        fn curtain(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::Curtain(focal_core::remote::Switch::Toggle));
        }

        /// "Onlooker Guard: …", shown only while it is on: turn it off.
        #[unsafe(method(guardOff:))]
        fn guard_off(&self, _sender: Option<&AnyObject>) {
            app::guard_off();
        }

        #[unsafe(method(hidePart:))]
        fn hide_part(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::HidePart);
        }

        #[unsafe(method(lock:))]
        fn lock(&self, _sender: Option<&AnyObject>) {
            app::dispatch(Command::Lock);
        }

        /// An item of "Focus for": its tag is the minutes, 0 for Custom….
        #[unsafe(method(focusFor:))]
        fn focus_for(&self, sender: Option<&NSMenuItem>) {
            match sender.map(|s| s.tag()).unwrap_or(0) {
                0 => app::focus_custom(),
                minutes => app::focus_action(focal_core::focus::Op::Start(minutes as u32)),
            }
        }

        #[unsafe(method(endFocus:))]
        fn end_focus(&self, _sender: Option<&AnyObject>) {
            app::focus_action(focal_core::focus::Op::Stop);
        }

        /// "Look During Sessions": the look's name, "" for the look in use.
        #[unsafe(method(sessionLook:))]
        fn focus_look(&self, sender: Option<&NSMenuItem>) {
            app::focus_look(crate::panel::picked_look(sender).unwrap_or_default());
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

/// How Focal's hotkeys read in the menu ("⌃⌥⌘F"), for those that are set:
/// the blur's toggle, the privacy curtain's, Presenter Mode's and Hide
/// Part of This Window's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hints {
    pub toggle: Option<String>,
    pub curtain: Option<String>,
    pub present: Option<String>,
    pub hide_part: Option<String>,
}

/// A focus session, as the menu-bar icon draws it (ADR-043).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusDraw {
    /// How much of the session is left, 1 to 0: the ring round the icon.
    pub left: f64,
    pub minutes_left: u32,
    /// The minutes next to the icon (`[focus] menu_bar_minutes`).
    pub show_minutes: bool,
}

/// The ring is drawn in this many steps, so the icon is redrawn only when
/// a step's worth of the session has gone.
pub const RING_STEPS: f64 = 120.0;

impl FocusDraw {
    /// What changes the icon: the ring's step and the minutes shown.
    pub fn key(&self) -> (u32, u32, bool) {
        ((self.left * RING_STEPS).ceil() as u32, self.minutes_left, self.show_minutes)
    }
}

pub struct StatusBar {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    state: Retained<NSMenuItem>,
    /// "End Session", under the first line during a focus session.
    end_focus: Retained<NSMenuItem>,
    /// "Focus for", with 15, 25 and 50 minutes and Custom….
    focus_for: Retained<NSMenuItem>,
    toggle: Retained<NSMenuItem>,
    /// "Looks", with its menu of looks.
    looks: Retained<NSMenuItem>,
    ignore: Retained<NSMenuItem>,
    pin: Retained<NSMenuItem>,
    unpin_all: Retained<NSMenuItem>,
    curtain: Retained<NSMenuItem>,
    /// "Hide Part of This Window": draw hidden parts over it.
    hide_part: Retained<NSMenuItem>,
    /// The onlooker guard (ADR-044), with what it is doing: shown only
    /// while it is on, so a lit camera light is never unexplained.
    guard: Retained<NSMenuItem>,
    /// "Presenter Mode", ticked while it is on.
    presenter: Retained<NSMenuItem>,
    lock: Retained<NSMenuItem>,
    login: Retained<NSMenuItem>,
    updates: Retained<NSMenuItem>,
    /// The iris glyph: on, off, paused (`assets/icon/make_icons.py`), plain
    /// and with each mix of its two marks (see [`marked`]): a dot (an
    /// update is waiting, see `updater`) and a screen (Presenter Mode is
    /// on). By `usize::from(dot) + 2 * usize::from(screen)`.
    glyphs: [[Option<Retained<NSImage>>; 3]; 4],
    _target: Retained<Target>,
}

/// `image` with small marks in its corners, each cut clear of the glyph,
/// as a template like it. `dot`: a dot at the top right, an update is
/// waiting. `screen`: a small screen at the bottom right, Presenter Mode
/// is on (a different shape in a different corner, so the two can't be
/// taken for each other, and both can show).
fn marked(image: &NSImage, dot: bool, screen: bool) -> Retained<NSImage> {
    let size = image.size();
    let image = image.retain();
    let draw = block2::RcBlock::new(move |bounds: NSRect| -> Bool {
        image.drawInRect(bounds);
        // Clear a margin round `shape`, then fill it.
        let stamp = |shape: NSRect, radius: f64| {
            let ring = NSRect::new(NSPoint::new(shape.origin.x - 1.5, shape.origin.y - 1.5), NSSize::new(shape.size.width + 3.0, shape.size.height + 3.0));
            if let Some(ctx) = NSGraphicsContext::currentContext() {
                ctx.setCompositingOperation(NSCompositingOperation::Clear);
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(ring, radius + 1.5, radius + 1.5).fill();
                ctx.setCompositingOperation(NSCompositingOperation::SourceOver);
            }
            NSColor::blackColor().setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(shape, radius, radius).fill();
        };
        if dot {
            let d = 7.0;
            stamp(NSRect::new(NSPoint::new(bounds.size.width - d, bounds.size.height - d), NSSize::new(d, d)), d / 2.0);
        }
        if screen {
            // A screen: wider than tall, with squarer corners than the dot.
            let (w, h) = (9.0, 6.5);
            stamp(NSRect::new(NSPoint::new(bounds.size.width - w, 0.0), NSSize::new(w, h)), 1.5);
        }
        Bool::YES
    });
    let marked = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    marked.setTemplate(true);
    marked
}

/// `image` inside a thin ring that empties as a focus session goes: a
/// faint track, and from twelve o'clock, clockwise, the part of the
/// session `left`. A template like the glyph, so it follows the menu bar.
fn ringed(image: &NSImage, left: f64) -> Retained<NSImage> {
    let size = image.size();
    let image = image.retain();
    let draw = block2::RcBlock::new(move |b: NSRect| -> Bool {
        let inset = 2.75;
        image.drawInRect(NSRect::new(NSPoint::new(inset, inset), NSSize::new(b.size.width - 2.0 * inset, b.size.height - 2.0 * inset)));
        let c = NSPoint::new(b.size.width / 2.0, b.size.height / 2.0);
        let r = b.size.width / 2.0 - 0.9;
        let track = NSBezierPath::bezierPathWithOvalInRect(NSRect::new(NSPoint::new(c.x - r, c.y - r), NSSize::new(2.0 * r, 2.0 * r)));
        track.setLineWidth(1.0);
        NSColor::blackColor().colorWithAlphaComponent(0.3).setStroke();
        track.stroke();
        if left > 0.0 {
            let arc = NSBezierPath::bezierPath();
            arc.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle_clockwise(c, r, 90.0, 90.0 - 360.0 * left.min(1.0), true);
            arc.setLineWidth(1.7);
            arc.setLineCapStyle(NSLineCapStyle::Round);
            NSColor::blackColor().setStroke();
            arc.stroke();
        }
        Bool::YES
    });
    let ringed = NSImage::imageWithSize_flipped_drawingHandler(size, false, &draw);
    ringed.setTemplate(true);
    ringed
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
        let end_focus = item(mtm, focal_core::focus::END, Some(sel!(endFocus:)), &target);
        end_focus.setToolTip(Some(ns_string!("Ends the focus session now and puts the blur back to how it was")));
        end_focus.setHidden(true);
        let focus_for = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc::<NSMenuItem>(), &NSString::from_str(focal_core::focus::FOCUS_FOR), None, ns_string!(""))
        };
        focus_for.setToolTip(Some(ns_string!(
            "Turns the blur on for a set time, then back to how it was, with a soft sound and a notification"
        )));
        // Its menu is filled in `update`.
        let toggle = item(mtm, "Turn Blur Off", Some(sel!(toggle:)), &target);
        // Its menu is filled in `update`. (No action: an item with a
        // submenu opens it.)
        let looks = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc::<NSMenuItem>(), ns_string!("Looks"), None, ns_string!("")) };
        let ignore = item(mtm, "Ignore App", Some(sel!(ignore:)), &target);
        let pin = item(mtm, "Pin This Window", Some(sel!(pin:)), &target);
        let unpin_all = item(mtm, "Unpin All Windows", Some(sel!(unpinAll:)), &target);
        let presenter = item(mtm, "Presenter Mode", Some(sel!(present:)), &target);
        presenter.setToolTip(Some(ns_string!(
            "Makes the screen safe to share: a strong blur over every screen, with no peeking. Turning it off goes back to the settings from before."
        )));
        let curtain = item(mtm, "Hide Everything", Some(sel!(curtain:)), &target);
        curtain.setToolTip(Some(ns_string!(
            "Blurs every screen at once, the window in front and pinned windows too. The same shortcut shows everything again; nothing to unlock."
        )));
        let guard = item(mtm, "Onlooker Guard", Some(sel!(guardOff:)), &target);
        guard.setToolTip(Some(ns_string!(
            "Experimental: watches the built-in camera and hides everything while a second face is in view. Choose it to turn it off; More settings › Experimental turns it on."
        )));
        guard.setHidden(true);
        let hide_part = item(mtm, "Hide Part of This Window", Some(sel!(hidePart:)), &target);
        hide_part.setToolTip(Some(ns_string!(
            "Draw boxes over parts of the window in front. They stay blurred whenever this app's windows show, with the blur on or off. More settings lists and removes them."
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
        let items = [
            &state, &end_focus, &toggle, &focus_for, &looks, &presenter, &ignore, &pin, &unpin_all, &curtain, &guard, &hide_part, &lock, &login,
            &settings, &version, &updates, &quit,
        ];
        for (i, mi) in items.into_iter().enumerate() {
            if matches!(i, 2 | 6 | 9 | 13 | 15) {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            menu.addItem(mi);
        }
        let plain = [
            glyph(mtm, include_bytes!("../assets/menubar-on.png")),
            glyph(mtm, include_bytes!("../assets/menubar-off.png")),
            glyph(mtm, include_bytes!("../assets/menubar-paused.png")),
        ];
        let with = |dot: bool, screen: bool| plain.each_ref().map(|g| g.as_deref().map(|g| marked(g, dot, screen)));
        let glyphs = [plain.clone(), with(true, false), with(false, true), with(true, true)];
        Self {
            item: status_item,
            menu,
            state,
            end_focus,
            focus_for,
            toggle,
            looks,
            ignore,
            pin,
            unpin_all,
            curtain,
            hide_part,
            guard,
            presenter,
            lock,
            login,
            updates,
            glyphs,
            _target: target,
        }
    }

    /// Refresh the icon, tooltip and menu titles. `looks`: every look,
    /// with the one in use, for the Looks menu. `focus`: a focus session,
    /// drawn as a ring round the icon (and its minutes, if chosen).
    /// `settings`: Launch at Login's tick and the Focus menu's looks.
    pub fn update(
        &self,
        mtm: MainThreadMarker,
        status: &Status,
        hints: &Hints,
        looks: &[focal_core::looks::Entry],
        focus: Option<FocusDraw>,
        settings: &focal_core::Settings,
    ) {
        let (toggle_hint, curtain_hint, present_hint) = (&hints.toggle, &hints.curtain, &hints.present);
        let text = describe(status);
        // Under the curtain everything is blurred: the icon says so.
        let active = status.curtain || (status.enabled && status.suspended.is_empty() && status.bypass.is_none());
        let waiting = crate::updater::waiting();
        // A dot: an update is waiting. A small screen: Presenter Mode is on.
        let glyphs = &self.glyphs[usize::from(waiting.is_some()) + 2 * usize::from(status.presenting)];
        let glyph = match (status.enabled || status.curtain, active) {
            (false, _) => &glyphs[1],
            (true, true) => &glyphs[0],
            (true, false) => &glyphs[2],
        };
        if let Some(button) = self.item.button(mtm) {
            match glyph {
                Some(image) => {
                    // During a focus session the icon sits in a ring that
                    // empties as the time goes.
                    let image = match focus {
                        Some(f) => ringed(image, f.left),
                        None => image.clone(),
                    };
                    image.setAccessibilityDescription(Some(&NSString::from_str(&text)));
                    button.setImage(Some(&image));
                    // The minutes beside it, if chosen: "18m".
                    match focus.filter(|f| f.show_minutes) {
                        Some(f) => {
                            button.setTitle(&NSString::from_str(&format!(" {}", focal_core::focus::short_label(f.minutes_left))));
                            button.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(12.0, unsafe { NSFontWeightMedium })));
                            button.setImagePosition(NSCellImagePosition::ImageLeft);
                        }
                        None => {
                            button.setTitle(ns_string!(""));
                            button.setImagePosition(NSCellImagePosition::ImageOnly);
                        }
                    }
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
        // A focus session: "Focusing · 18 min left" is the first line, with
        // End Session under it; otherwise "Focus for".
        self.end_focus.setHidden(m.focusing.is_none());
        self.end_focus.setEnabled(!status.locked);
        self.focus_for.setHidden(m.focusing.is_some());
        self.focus_for.setEnabled(m.focus_enabled);
        let lengths = crate::panel::focus_lengths_menu(mtm, &self._target, sel!(focusFor:), sel!(endFocus:), sel!(sessionLook:), false, settings);
        self.focus_for.setSubmenu(Some(&lengths));
        let toggle = match &toggle_hint {
            Some(hk) => format!("{}    {hk}", m.toggle),
            None => m.toggle,
        };
        self.toggle.setTitle(&NSString::from_str(&toggle));
        // Greyed while presenting: the blur stays on until Presenter Mode is off.
        self.toggle.setEnabled(m.toggle_enabled);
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
        // Ticked while it is on. Not during a guest lock, which holds the
        // settings.
        let presenter = match &present_hint {
            Some(hk) => format!("{}    {hk}", m.presenter),
            None => m.presenter,
        };
        self.presenter.setTitle(&NSString::from_str(&presenter));
        self.presenter.setState(if m.presenter_on { NSControlStateValueOn } else { NSControlStateValueOff });
        self.presenter.setEnabled(m.presenter_enabled);
        let curtain = match &curtain_hint {
            Some(hk) => format!("{}    {hk}", m.curtain),
            None => m.curtain,
        };
        self.curtain.setTitle(&NSString::from_str(&curtain));
        self.curtain.setEnabled(m.curtain_enabled);
        let hide_part = match &hints.hide_part {
            Some(hk) => format!("Hide Part of This Window    {hk}"),
            None => "Hide Part of This Window".to_string(),
        };
        self.hide_part.setTitle(&NSString::from_str(&hide_part));
        self.hide_part.setEnabled(m.hide_part_enabled);
        // The onlooker guard, while it is on: what it is doing, ticked.
        use focal_core::onlooker::State;
        let guard_on = !matches!(status.onlooker, State::Off | State::Unavailable);
        self.guard.setHidden(!guard_on);
        if guard_on {
            self.guard.setTitle(&NSString::from_str(&format!("Onlooker Guard: {}", status.onlooker.describe())));
            self.guard.setState(NSControlStateValueOn);
        }
        self.lock.setTitle(&NSString::from_str(&format!("Lock to This Window    {}", crate::app::lock_hint())));
        // Not under the curtain: a lock would show the window in front.
        self.lock.setEnabled(m.pin_enabled && !status.locked && !status.curtain);
        self.login.setState(if settings.general.launch_at_login { NSControlStateValueOn } else { NSControlStateValueOff });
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
