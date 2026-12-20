//! The quick panel: glass tiles that drop from the menu-bar icon (design A
//! on the design canvas). It is a non-activating panel, so clicking and
//! dragging in it never takes focus from the user's app (ADR-033). On
//! macOS 26 and later it is Liquid Glass (`NSGlassEffectView`); before
//! that, the frosted popover material.
//!
//! The panel only shows state and reports what the user did
//! (`app::panel_action`); the controller changes the settings.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSBackingStoreType, NSButton, NSColor, NSEvent,
    NSEventMask, NSFont, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold, NSGlassEffectView, NSImage,
    NSImageScaling, NSImageView, NSLineBreakMode, NSPanel, NSRunningApplication, NSScreen, NSSlider, NSStatusWindowLevel,
    NSTextAlignment, NSTextField, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSAutoresizingMaskOptions, NSVisualEffectView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CFRetained, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath};
use objc2_foundation::{NSArray, NSObjectProtocol, ns_string, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer};
use objc2_quartz_core::{CAGradientLayer, CALayer, CAShapeLayer, CATransaction, kCAGradientLayerConic};

use focal_core::hotkey::{Hotkey, Key, parse_hotkey};
use focal_core::settings::{Edge, Settings, Texture};

use crate::{app, keycodes};

mod ax;
mod focus;
mod note;
mod more;
mod strip;
pub use ax::{announce, spoken_shortcut};
pub use focus::{FocusCard, Kind as FocusCardKind, Pressed as FocusPressed, lengths_menu as focus_lengths_menu};
pub use note::CurtainNote;
pub use strip::{Strip as AppStrip, StripEntry};
pub use more::{Field, app_name, apply as apply_field, reset as reset_card, running_apps, set_shortcut, swatch_name};

/// How many shortcuts Focal has of its own. A look's shortcut is recorded
/// as the row after them: this plus the look's place in the list.
pub const SHORTCUTS: usize = more::SHORTCUTS.len();

/// What the user did in the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelAction {
    Back,
    Edit(Field, i64),
    TintPreset(usize),
    TintHex(String),
    Unignore(usize),
    /// A screen's switch (its place left to right), on or off.
    ChooseScreen(usize, bool),
    /// An item of "Add a running app" (1 is the first app).
    AddIgnored(usize),
    /// An item of "New group with…" (1 is the first app).
    NewGroup(usize),
    /// Group, and an item of its "Add an app…" (1 is the first app).
    AddToGroup(usize, usize),
    /// Group, and the app's place in it.
    RemoveFromGroup(usize, usize),
    DeleteGroup(usize),
    /// Show or hide a group's apps and buttons.
    ToggleGroup(usize),
    /// A group's name was typed.
    RenameGroup(usize, String),
    Record(usize),
    /// A shortcut was typed (`Some("")` clears it), or recording was
    /// cancelled (`None`).
    Recorded(usize, Option<String>),
    EditFile,
    ShowLog,
    /// Open the creator's LinkedIn profile.
    FollowCreator,
    /// Open the changelog, which says whether a newer Focal is out.
    CheckUpdates,
    /// "Reset" on a card of the More page (see `more::reset`): the first
    /// press asks, a second within a few seconds resets.
    Reset(usize),
    Power,
    IgnoreFront,
    Shake,
    /// The footer's pin and groups buttons: open More settings at that card.
    ShowPins,
    ShowGroups,
    /// Unpin the window at this place in the pinned list.
    UnpinWindow(usize),
    /// "Pin a window…": show the menu of windows.
    PinPicker,
    /// An item of that menu (0 is the first window).
    PickWindow(usize),
    UnpinAll,
    Blur(i64),
    Tint(i64),
    TextureStrength(i64),
    Texture(Texture),
    Mono,
    Gradient,
    More,
    /// The phone remote's switch (ADR-037).
    PhoneRemote(bool),
    /// Show a pairing code.
    PhonePair,
    /// Allow or deny the phone asking to pair.
    PhoneAllow,
    PhoneDeny,
    /// Stop showing the pairing code.
    PhoneCancel,
    /// Show the pairing code for this Mac's IP address (true) or its
    /// `.local` name (false): some browsers can't look up `.local` names.
    PhoneUseAddress(bool),
    /// Forget the paired phone at this place in the list.
    PhoneRemove(usize),
    /// The quick page's Hide Everything tile: the privacy curtain, up or
    /// down.
    Curtain,
    /// The quick page's Presenter Mode tile: on or off.
    Presenter,
    /// A shortcut's name was typed in the Presenter Mode card: the one to
    /// run when presenting starts (`true`) or ends.
    PresenterShortcut(bool, String),
    /// The quick page's Looks tile: show the menu of looks.
    LooksMenu,
    /// The quick page's Focus tile: show the lengths, or End Session.
    FocusMenu,
    /// An item of that menu: switch to the look of this name.
    PickLook(String),
    /// "Save Current Look…": ask for the new look's name.
    NewLook,
    /// The name was typed (`Some`, on Return), or Save was pressed
    /// (`None`: the name is in the field).
    SaveLook(Option<String>),
    CancelNewLook,
    /// The saved-looks card, by the look's place in the list: switch to
    /// it; show or hide its shortcut and buttons; save the settings in
    /// use into it; put the cursor in its name; its name was typed;
    /// delete it.
    ApplyLook(usize),
    ToggleLook(usize),
    UpdateLook(usize),
    FocusLookName(usize),
    RenameLook(usize, String),
    DeleteLook(usize),
    /// The quick page's Guest Lock tile: open More settings at its card.
    ShowLock,
    /// The Guest Lock card's "Add a window…": show the menu of windows.
    LockPicker,
    /// An item of that menu (0 is the first window).
    PickLockWindow(usize),
    /// Take the window at this place out of the card.
    RemoveLockWindow(usize),
    /// Basic (`false`) or Strict (`true`).
    LockStrict(bool),
    /// The time limit, in minutes (0: none).
    LockTimeLimit(i64),
    /// "Open Privacy Settings": Strict needs Accessibility.
    OpenAccessibility,
    /// Open a Guest window of the browser this process is.
    OpenGuestWindow(i32),
    /// "Lock Now", to the windows in the card.
    LockNow,
    /// The quick page's Hide Part of This Window tile: draw hidden parts
    /// over the window in front (`focal_core::hidden`).
    HidePart,
    /// The Hidden Parts card: remove the parts of the app at this place in
    /// the list; remove them all; outline every one on screen, or stop.
    RemoveHidden(usize),
    RemoveAllHidden,
    HiddenOutlines(bool),
}

/// What the panel shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelState {
    pub enabled: bool,
    /// The app in front: name and process, if it can be ignored.
    pub front: Option<(String, i32)>,
    pub front_ignored: bool,
    pub shake: bool,
    pub peek: bool,
    /// The pinned windows, in the order pinned.
    pub pinned: Vec<Pinned>,
    pub blur: i64,
    pub tint: i64,
    pub texture: Texture,
    pub texture_strength: i64,
    pub mono: bool,
    pub gradient: Option<Edge>,
    pub toggle_hint: Option<String>,
    /// The privacy curtain is up, and its hotkey as the menu writes it.
    pub curtain: bool,
    pub curtain_hint: Option<String>,
    /// Presenter Mode is on.
    pub presenting: bool,
    /// macOS draws no blur now (Reduce Transparency is on): the overlay is
    /// a tint, so the blur controls are locked.
    pub blur_unavailable: bool,
    /// Whether screenshots, recordings and screen shares show the blur now.
    pub capture: focal_core::plan::Capture,
    pub settings: Settings,
    /// The connected screens, left to right.
    pub screens: Vec<ScreenRow>,
    pub phone: PhonePanel,
    pub lock: LockPanel,
    /// Every look, built-in ones first, with the one in use.
    pub looks: Vec<focal_core::looks::Entry>,
    /// The apps with hidden parts, each with how many it has.
    pub hidden: Vec<(String, usize)>,
    /// "Show outlines" is on: every hidden part on screen is outlined.
    pub hidden_outlines: bool,
    /// Hide Part of This Window's hotkey as the menu writes it, if set.
    pub hide_part_hint: Option<String>,
    /// A focus session's minutes left (ADR-043), or `None`.
    pub focus: Option<u32>,
    /// A session can start: not during a lock or while presenting.
    pub focus_enabled: bool,
    /// The onlooker guard (ADR-044): what it is doing, or why not.
    pub onlooker: focal_core::onlooker::State,
}

/// A connected screen, as the Screens card lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenRow {
    pub name: String,
    /// Empty when Focal can't tell it apart from the others.
    pub key: String,
    /// The window in use is on it.
    pub in_use: bool,
}

/// The Guest Lock card (ADR-038).
#[derive(Clone, Debug, PartialEq)]
pub struct LockPanel {
    /// The windows chosen, in the order chosen.
    pub windows: Vec<Pinned>,
    /// A word for each browser among them.
    pub browsers: Vec<BrowserNote>,
    pub strict: bool,
    /// Strict is off, or Focal has Accessibility.
    pub strict_allowed: bool,
    /// Who macOS lists under Accessibility for Focal: "Focal", or, when
    /// Focal was started from a terminal, that terminal.
    pub accessibility_holder: String,
    /// Minutes, 0 for none.
    pub time_limit: i64,
    /// The lock hotkey as the menu writes it ("⌃⌥⌘L").
    pub hotkey: String,
    /// A browser's Guest window was asked for and hasn't shown yet.
    pub waiting_for_guest: bool,
}

/// A browser among the windows to lock: a guest can reach the owner's
/// accounts through a normal window of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserNote {
    pub pid: i32,
    pub name: String,
    /// Focal can open a Guest window of it.
    pub guest: bool,
}

/// The phone remote, as More settings shows it (ADR-037).
#[derive(Clone, Debug, PartialEq)]
pub struct PhonePanel {
    /// The setting.
    pub on: bool,
    /// Focal is listening.
    pub listening: bool,
    /// Why it couldn't start listening.
    pub error: Option<String>,
    /// Where a phone finds this Mac: its `.local` name and its address.
    pub host: Option<String>,
    pub address: Option<String>,
    /// The code shown opens the address, not the name.
    pub by_address: bool,
    pub view: focal_core::phone::View,
}

/// A pinned window, as the panel lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pinned {
    pub id: u64,
    /// The owning app's bundle ID, for its icon.
    pub app: Option<String>,
    pub name: String,
}

/// A card of More settings the panel can open at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Groups,
    Pins,
    Lock,
    Looks,
}

/// The menu of looks, for the menu-bar menu and the panel's Looks tile:
/// each look, ticked if the settings match it, with its shortcut; then
/// "Save Current Look…". An item carries its look's name; `pick` reads it
/// with [`picked_look`].
pub fn looks_menu(
    mtm: MainThreadMarker,
    looks: &[focal_core::looks::Entry],
    target: &AnyObject,
    pick: objc2::runtime::Sel,
    save: objc2::runtime::Sel,
) -> Retained<objc2_app_kit::NSMenu> {
    use objc2_app_kit::{NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem};
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for (i, look) in looks.iter().enumerate() {
        // Focal's own looks first, then a line, then the saved ones.
        if i > 0 && looks[i - 1].built_in && !look.built_in {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        let item = NSMenuItem::new(mtm);
        let hint = look.shortcut.as_deref().and_then(|s| parse_hotkey(s).ok().flatten()).map(|h| h.to_string());
        let title = match &hint {
            Some(hk) => format!("{}    {hk}", look.name),
            None => look.name.clone(),
        };
        item.setTitle(&NSString::from_str(&title));
        item.setState(if look.active { NSControlStateValueOn } else { NSControlStateValueOff });
        unsafe {
            item.setRepresentedObject(Some(&NSString::from_str(&look.name)));
            item.setTarget(Some(target));
            item.setAction(Some(pick));
        }
        menu.addItem(&item);
    }
    if looks.iter().all(|l| l.built_in) {
        if !looks.is_empty() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        let none = NSMenuItem::new(mtm);
        none.setTitle(ns_string!("No Saved Looks"));
        none.setEnabled(false);
        menu.addItem(&none);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let item = NSMenuItem::new(mtm);
    item.setTitle(ns_string!("Save Current Look…"));
    unsafe {
        item.setTarget(Some(target));
        item.setAction(Some(save));
    }
    menu.addItem(&item);
    menu
}

/// The name of the look an item of [`looks_menu`] stands for.
pub fn picked_look(item: Option<&objc2_app_kit::NSMenuItem>) -> Option<String> {
    let name = item?.representedObject()?.downcast::<NSString>().ok()?;
    Some(name.to_string())
}

/// Show `menu` under `view`. Must be called without holding the app's
/// state: picking an item runs while the menu tracks.
pub fn pop_window_menu(menu: &objc2_app_kit::NSMenu, view: &NSView) {
    let below = NSPoint::new(0.0, view.frame().size.height + 4.0);
    menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(view));
}

/// The creator's LinkedIn profile, linked from the About card.
pub const CREATOR_URL: &str = "https://www.linkedin.com/in/evanselabo";

/// The two half-width switches of the quick page (Hide Everything,
/// Presenter Mode): their titles, and where each title sits in its tile.
/// A test checks that both fit.
const HALF_TITLES: [&str; 2] = ["Hide Everything", "Presenter Mode"];
const HALF_TITLE_SIZE: CGFloat = 13.0;
const HALF_TITLE_X: CGFloat = 38.0;
const HALF_TITLE_PAD: CGFloat = 6.0;

/// The quick page's Hide Part of This Window tile: its title, where the
/// title starts, and the room kept at the right for the count of hidden
/// parts (or the shortcut). A test checks that the title fits.
const HIDE_TITLE: &str = "Hide Part of This Window";
const HIDE_TITLE_X: CGFloat = 42.0;
const HIDE_COUNT_WIDTH: CGFloat = 80.0;

const WIDTH: CGFloat = 344.0;
const PAD: CGFloat = 14.0;
const GAP: CGFloat = 10.0;
const INNER: CGFloat = WIDTH - 2.0 * PAD;
/// The panel's own corner radius; tiles are rounded to match.
const RADIUS: CGFloat = 30.0;
/// Clear space round the glass inside the window, so the glass's own soft
/// shadow fades out instead of being cut off by the window's edges.
const MARGIN: CGFloat = 40.0;
/// The glass's height on the "More settings" page.
const MORE_HEIGHT: CGFloat = 620.0;
const TEXTURES: [(Texture, &str, &str); 4] = [
    (Texture::None, "None", "circle.slash"),
    (Texture::Grain, "Grain", "circle.dotted"),
    (Texture::Frost, "Frost", "snowflake"),
    (Texture::Mist, "Mist", "drop"),
];

define_class!(
    /// Lays out top to bottom.
    #[unsafe(super(NSView, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalPanelContent"]
    struct Content;

    impl Content {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

define_class!(
    /// A panel that can be key without activating Focal, so Escape closes
    /// it and its controls draw active (tinted), not greyed out.
    #[unsafe(super(NSPanel, objc2_app_kit::NSWindow, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalPanel"]
    struct KeyPanel;

    impl KeyPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel(&self, _sender: Option<&AnyObject>) {
            app::close_panel();
        }
    }
);

define_class!(
    /// The clear space round the glass: a click on its faint shadow closes
    /// the panel, like a click anywhere else.
    #[unsafe(super(NSView, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalPanelMargin"]
    struct Margin;

    impl Margin {
        /// Measured from the top, so the glass keeps its top edge when the
        /// window grows or shrinks for the other page.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            app::close_panel();
        }
    }
);

define_class!(
    /// A rounded glass tile that acts as one button: its labels and icons
    /// never take the click. Clicks work without focus.
    #[unsafe(super(NSButton, objc2_app_kit::NSControl, NSView, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalTile"]
    struct Tile;

    impl Tile {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// Dim while pressed, so every click shows at once.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.set_pressed(true);
            // Tracks the mouse until it is released.
            let _: () = unsafe { msg_send![super(self), mouseDown: event] };
            self.set_pressed(false);
        }

        /// The keyboard focus ring follows the tile's rounded corners.
        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            let r = self.layer().map_or(8.0, |l| l.cornerRadius());
            objc2_app_kit::NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(self.bounds(), r, r).fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.bounds()
        }

        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            let f = self.frame();
            let inside = point.x >= f.origin.x
                && point.x < f.origin.x + f.size.width
                && point.y >= f.origin.y
                && point.y < f.origin.y + f.size.height;
            if inside && !self.isHidden() { self as *const Self as *mut NSView } else { std::ptr::null_mut() }
        }
    }
);

impl Tile {
    fn set_pressed(&self, pressed: bool) {
        if let Some(layer) = self.layer() {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            layer.setOpacity(if pressed { 0.6 } else { 1.0 });
            CATransaction::commit();
        }
    }
}

define_class!(
    /// Sliders take the first click too.
    #[unsafe(super(NSSlider, objc2_app_kit::NSControl, NSView, objc2_app_kit::NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalSlider"]
    struct Slider;

    impl Slider {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }
    }
);

#[derive(Default)]
struct TargetIvars {
    /// Set while the panel itself changes control values.
    updating: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocalPanelTarget"]
    #[ivars = TargetIvars]
    struct Target;

    impl Target {
        #[unsafe(method(power:))]
        fn power(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::Power);
        }
        #[unsafe(method(ignore:))]
        fn ignore(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::IgnoreFront);
        }
        #[unsafe(method(shake:))]
        fn shake(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::Shake);
        }
        #[unsafe(method(showPins:))]
        fn show_pins(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::ShowPins);
        }
        #[unsafe(method(showGroups:))]
        fn show_groups(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::ShowGroups);
        }
        #[unsafe(method(unpinWindow:))]
        fn unpin_window(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::UnpinWindow(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(pinPicker:))]
        fn pin_picker(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::PinPicker);
        }
        #[unsafe(method(pickWindow:))]
        fn pick_window(&self, sender: Option<&objc2_app_kit::NSMenuItem>) {
            app::panel_action(PanelAction::PickWindow(sender.map_or(0, |m| m.tag()) as usize));
        }
        /// A chip of the app strip, tagged with its app's process.
        #[unsafe(method(stripPick:))]
        fn strip_pick(&self, sender: Option<&NSButton>) {
            if let Some(b) = sender {
                app::strip_clicked(b.tag() as i32);
            }
        }
        #[unsafe(method(phoneRemote:))]
        fn phone_remote(&self, sender: Option<&objc2_app_kit::NSSwitch>) {
            let on = sender.is_some_and(|s| s.state() == objc2_app_kit::NSControlStateValueOn);
            app::panel_action(PanelAction::PhoneRemote(on));
        }
        #[unsafe(method(phonePair:))]
        fn phone_pair(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::PhonePair);
        }
        #[unsafe(method(phoneAllow:))]
        fn phone_allow(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::PhoneAllow);
        }
        #[unsafe(method(phoneDeny:))]
        fn phone_deny(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::PhoneDeny);
        }
        #[unsafe(method(phoneCancel:))]
        fn phone_cancel(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::PhoneCancel);
        }
        /// Tagged 1 for the address, 0 for the name.
        #[unsafe(method(phoneUseAddress:))]
        fn phone_use_address(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::PhoneUseAddress(sender.is_some_and(|b| b.tag() == 1)));
        }
        #[unsafe(method(phoneRemove:))]
        fn phone_remove(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::PhoneRemove(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(unpinAll:))]
        fn unpin_all(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::UnpinAll);
        }
        #[unsafe(method(presenter:))]
        fn presenter(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::Presenter);
        }
        /// Tagged 0 for "when presenting starts", 1 for "ends".
        #[unsafe(method(presenterShortcut:))]
        fn presenter_shortcut(&self, sender: Option<&NSTextField>) {
            if let Some(f) = sender {
                app::panel_action(PanelAction::PresenterShortcut(f.tag() == 0, f.stringValue().to_string()));
            }
        }
        #[unsafe(method(curtain:))]
        fn curtain(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::Curtain);
        }
        #[unsafe(method(looksMenu:))]
        fn looks_menu(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::LooksMenu);
        }
        #[unsafe(method(focusMenu:))]
        fn focus_menu(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::FocusMenu);
        }
        /// An item of the Focus tile's menu: its tag is the minutes, 0
        /// for Custom….
        #[unsafe(method(focusFor:))]
        fn focus_for(&self, sender: Option<&objc2_app_kit::NSMenuItem>) {
            match sender.map(|s| s.tag()).unwrap_or(0) {
                0 => app::focus_custom(),
                minutes => app::focus_action(focal_core::focus::Op::Start(minutes as u32)),
            }
        }
        #[unsafe(method(endFocus:))]
        fn end_focus(&self, _s: Option<&AnyObject>) {
            app::focus_action(focal_core::focus::Op::Stop);
        }
        /// "Look During Sessions": the look's name, "" for the look in use.
        #[unsafe(method(sessionLook:))]
        fn session_look(&self, sender: Option<&objc2_app_kit::NSMenuItem>) {
            app::focus_look(picked_look(sender).unwrap_or_default());
        }
        #[unsafe(method(pickLook:))]
        fn pick_look(&self, sender: Option<&objc2_app_kit::NSMenuItem>) {
            if let Some(name) = picked_look(sender) {
                app::panel_action(PanelAction::PickLook(name));
            }
        }
        #[unsafe(method(newLook:))]
        fn new_look(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::NewLook);
        }
        #[unsafe(method(saveLook:))]
        fn save_look(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::SaveLook(None));
        }
        #[unsafe(method(saveLookNamed:))]
        fn save_look_named(&self, sender: Option<&NSTextField>) {
            if let Some(f) = sender {
                app::panel_action(PanelAction::SaveLook(Some(f.stringValue().to_string())));
            }
        }
        #[unsafe(method(cancelLook:))]
        fn cancel_look(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::CancelNewLook);
        }
        #[unsafe(method(applyLook:))]
        fn apply_look(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::ApplyLook(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(toggleLook:))]
        fn toggle_look(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::ToggleLook(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(updateLook:))]
        fn update_look(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::UpdateLook(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(focusLook:))]
        fn focus_look(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::FocusLookName(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(renameLook:))]
        fn rename_look(&self, sender: Option<&NSTextField>) {
            if let Some(f) = sender {
                app::panel_action(PanelAction::RenameLook(f.tag() as usize, f.stringValue().to_string()));
            }
        }
        #[unsafe(method(deleteLook:))]
        fn delete_look(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::DeleteLook(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(showLock:))]
        fn show_lock(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::ShowLock);
        }
        #[unsafe(method(lockPicker:))]
        fn lock_picker(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::LockPicker);
        }
        #[unsafe(method(pickLockWindow:))]
        fn pick_lock_window(&self, sender: Option<&objc2_app_kit::NSMenuItem>) {
            app::panel_action(PanelAction::PickLockWindow(sender.map_or(0, |m| m.tag()) as usize));
        }
        #[unsafe(method(removeLockWindow:))]
        fn remove_lock_window(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::RemoveLockWindow(sender.map_or(0, |b| b.tag()) as usize));
        }
        /// Tagged with the choice: 0 Basic, 1 Strict.
        #[unsafe(method(lockStrict:))]
        fn lock_strict(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::LockStrict(sender.is_some_and(|b| b.tag() == 1)));
        }
        /// Tagged with the choice's place in `more::TIME_LIMITS`.
        #[unsafe(method(lockTime:))]
        fn lock_time(&self, sender: Option<&NSButton>) {
            let i = sender.map_or(0, |b| b.tag()) as usize;
            if let Some(minutes) = more::TIME_LIMITS.get(i) {
                app::panel_action(PanelAction::LockTimeLimit(*minutes));
            }
        }
        #[unsafe(method(openAccessibility:))]
        fn open_accessibility(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::OpenAccessibility);
        }
        /// Tagged with the browser's process.
        #[unsafe(method(openGuestWindow:))]
        fn open_guest_window(&self, sender: Option<&NSButton>) {
            if let Some(b) = sender {
                app::panel_action(PanelAction::OpenGuestWindow(b.tag() as i32));
            }
        }
        #[unsafe(method(lockNow:))]
        fn lock_now(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::LockNow);
        }
        #[unsafe(method(hidePart:))]
        fn hide_part(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::HidePart);
        }
        /// Tagged with the app's place in the list.
        #[unsafe(method(removeHidden:))]
        fn remove_hidden(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::RemoveHidden(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(removeAllHidden:))]
        fn remove_all_hidden(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::RemoveAllHidden);
        }
        #[unsafe(method(hiddenOutlines:))]
        fn hidden_outlines(&self, sender: Option<&objc2_app_kit::NSSwitch>) {
            let on = sender.is_some_and(|s| s.state() == objc2_app_kit::NSControlStateValueOn);
            app::panel_action(PanelAction::HiddenOutlines(on));
        }
        #[unsafe(method(mono:))]
        fn mono(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::Mono);
        }
        #[unsafe(method(gradient:))]
        fn gradient(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::Gradient);
        }
        #[unsafe(method(more:))]
        fn more(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::More);
        }
        #[unsafe(method(texture:))]
        fn texture(&self, sender: Option<&NSButton>) {
            let i = sender.map_or(0, |b| b.tag()) as usize;
            if let Some((t, _, _)) = TEXTURES.get(i) {
                app::panel_action(PanelAction::Texture(*t));
            }
        }
        #[unsafe(method(back:))]
        fn back(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::Back);
        }
        #[unsafe(method(edit:))]
        fn edit(&self, sender: Option<&objc2_app_kit::NSControl>) {
            let Some(c) = sender else { return };
            let Some(field) = more::field(c.tag()) else { return };
            let v = if let Some(sw) = c.downcast_ref::<objc2_app_kit::NSSwitch>() {
                i64::from(sw.state() == objc2_app_kit::NSControlStateValueOn)
            } else {
                c.doubleValue().round() as i64
            };
            app::panel_action(PanelAction::Edit(field, v));
        }
        #[unsafe(method(segment:))]
        fn segment(&self, sender: Option<&NSButton>) {
            let Some(b) = sender else { return };
            // Tagged row * 100 + choice.
            let Some(field) = more::field(b.tag() / 100) else { return };
            app::panel_action(PanelAction::Edit(field, (b.tag() % 100) as i64));
        }
        #[unsafe(method(tint:))]
        fn tint(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::TintPreset(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(hex:))]
        fn hex(&self, sender: Option<&NSTextField>) {
            if let Some(f) = sender {
                app::panel_action(PanelAction::TintHex(f.stringValue().to_string()));
            }
        }
        #[unsafe(method(chooseScreen:))]
        fn choose_screen(&self, sender: Option<&objc2_app_kit::NSSwitch>) {
            let Some(sw) = sender else { return };
            app::panel_action(PanelAction::ChooseScreen(sw.tag() as usize, sw.state() == objc2_app_kit::NSControlStateValueOn));
        }
        #[unsafe(method(unignore:))]
        fn unignore(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::Unignore(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(addIgnored:))]
        fn add_ignored(&self, sender: Option<&objc2_app_kit::NSPopUpButton>) {
            let i = sender.map_or(0, |p| p.indexOfSelectedItem());
            if i > 0 {
                app::panel_action(PanelAction::AddIgnored(i as usize));
            }
        }
        #[unsafe(method(newGroup:))]
        fn new_group(&self, sender: Option<&objc2_app_kit::NSPopUpButton>) {
            let i = sender.map_or(0, |p| p.indexOfSelectedItem());
            if i > 0 {
                app::panel_action(PanelAction::NewGroup(i as usize));
            }
        }
        #[unsafe(method(addToGroup:))]
        fn add_to_group(&self, sender: Option<&objc2_app_kit::NSPopUpButton>) {
            let Some(p) = sender else { return };
            let i = p.indexOfSelectedItem();
            if i > 0 {
                app::panel_action(PanelAction::AddToGroup(p.tag() as usize, i as usize));
            }
        }
        #[unsafe(method(removeFromGroup:))]
        fn remove_from_group(&self, sender: Option<&NSButton>) {
            let tag = sender.map_or(0, |b| b.tag()) as usize;
            app::panel_action(PanelAction::RemoveFromGroup(tag / 1000, tag % 1000));
        }
        #[unsafe(method(toggleGroup:))]
        fn toggle_group(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::ToggleGroup(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(renameGroup:))]
        fn rename_group(&self, sender: Option<&NSTextField>) {
            if let Some(f) = sender {
                app::panel_action(PanelAction::RenameGroup(f.tag() as usize, f.stringValue().to_string()));
            }
        }
        #[unsafe(method(deleteGroup:))]
        fn delete_group(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::DeleteGroup(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(record:))]
        fn record(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::Record(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(reset:))]
        fn reset(&self, sender: Option<&NSButton>) {
            app::panel_action(PanelAction::Reset(sender.map_or(0, |b| b.tag()) as usize));
        }
        #[unsafe(method(editFile:))]
        fn edit_file(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::EditFile);
        }
        #[unsafe(method(followCreator:))]
        fn follow_creator(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::FollowCreator);
        }
        #[unsafe(method(checkUpdates:))]
        fn check_updates(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::CheckUpdates);
        }
        #[unsafe(method(showLog:))]
        fn show_log(&self, _s: Option<&AnyObject>) {
            app::panel_action(PanelAction::ShowLog);
        }
        #[unsafe(method(slider:))]
        fn slider(&self, sender: Option<&NSSlider>) {
            let Some(s) = sender else { return };
            if self.ivars().updating.get() {
                return;
            }
            let v = s.doubleValue().round() as i64;
            app::panel_action(match s.tag() {
                0 => PanelAction::Blur(v),
                1 => PanelAction::Tint(v),
                _ => PanelAction::TextureStrength(v),
            });
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(TargetIvars::default());
        unsafe { msg_send![super(this), init] }
    }
}

/// Colours for light or dark glass.
struct Palette {
    ink: Retained<NSColor>,
    sub: Retained<NSColor>,
    tile: CFRetained<CGColor>,
    tile_edge: CFRetained<CGColor>,
    selected: CFRetained<CGColor>,
    selected_ink: Retained<NSColor>,
    /// The glyph on a selected tile: the ink in dark mode, amber in light.
    selected_glyph: Retained<NSColor>,
    /// A selected tile's edge and lift: light mode raises it on a shadow.
    selected_edge: CFRetained<CGColor>,
    selected_shadow: f32,
    /// The ring round the chosen tint swatch.
    swatch_ring: CFRetained<CGColor>,
    /// The well a segmented control's thumb slides in.
    track: CFRetained<CGColor>,
    /// The part of the iris ring past the blur level.
    ring_rest: CFRetained<CGColor>,
}

fn rgba(r: f64, g: f64, b: f64, a: f64) -> CFRetained<CGColor> {
    CGColor::new_srgb(r, g, b, a)
}

fn ns(r: f64, g: f64, b: f64, a: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a)
}

impl Palette {
    /// The colours for dark or light mode, with stronger edges and
    /// secondary text when the user asked for more contrast.
    fn new(dark: bool, contrast: bool) -> Self {
        let mut p = Self::base(dark);
        if contrast {
            let edge = if dark { rgba(1.0, 1.0, 1.0, 0.5) } else { rgba(0.0, 0.0, 0.0, 0.45) };
            p.tile_edge = edge.clone();
            p.selected_edge = edge;
            p.sub = p.ink.clone();
            p.track = if dark { rgba(0.0, 0.0, 0.0, 0.45) } else { rgba(0.0, 0.0, 0.0, 0.16) };
        }
        p
    }

    fn base(dark: bool) -> Self {
        if dark {
            Self {
                ink: ns(1.0, 1.0, 1.0, 1.0),
                sub: ns(1.0, 1.0, 1.0, 0.7),
                tile: rgba(1.0, 1.0, 1.0, 0.10),
                tile_edge: rgba(1.0, 1.0, 1.0, 0.12),
                selected: rgba(1.0, 1.0, 1.0, 0.88),
                selected_ink: ns(0.086, 0.078, 0.11, 1.0),
                selected_glyph: ns(0.086, 0.078, 0.11, 1.0),
                selected_edge: rgba(1.0, 1.0, 1.0, 0.12),
                selected_shadow: 0.0,
                swatch_ring: rgba(1.0, 1.0, 1.0, 0.88),
                track: rgba(0.0, 0.0, 0.0, 0.22),
                ring_rest: rgba(1.0, 1.0, 1.0, 0.14),
            }
        } else {
            // Light: frosted tiles; a selected one is a raised white platter
            // with an amber glyph, as Control Center shows an active toggle,
            // rather than dark mode's inversion, which made black blocks.
            Self {
                ink: ns(0.086, 0.078, 0.11, 1.0),
                sub: ns(0.29, 0.275, 0.34, 1.0),
                // A faint dark tint, not white: the glass takes the colour
                // of what is behind it, and over a white window white tiles
                // matched the selected ones.
                tile: rgba(0.0, 0.0, 0.0, 0.045),
                tile_edge: rgba(0.0, 0.0, 0.0, 0.05),
                selected: rgba(1.0, 1.0, 1.0, 1.0),
                selected_ink: ns(0.086, 0.078, 0.11, 1.0),
                selected_glyph: ns(0.84, 0.5, 0.0, 1.0),
                selected_edge: rgba(0.0, 0.0, 0.0, 0.04),
                selected_shadow: 0.16,
                swatch_ring: rgba(0.086, 0.078, 0.11, 0.85),
                track: rgba(0.0, 0.0, 0.0, 0.07),
                ring_rest: rgba(0.0, 0.0, 0.0, 0.10),
            }
        }
    }
}

fn is_dark(mtm: MainThreadMarker) -> bool {
    let appearance = NSApplication::sharedApplication(mtm).effectiveAppearance();
    let names = NSArray::from_slice(&[unsafe { NSAppearanceNameAqua }, unsafe { NSAppearanceNameDarkAqua }]);
    appearance.bestMatchFromAppearancesWithNames(&names).is_some_and(|n| &*n == unsafe { NSAppearanceNameDarkAqua })
}

/// A slider's fill: the system accent colour, like the native switches,
/// and it follows a change of accent in System Settings.
fn accent() -> Retained<NSColor> {
    NSColor::controlAccentColor()
}

fn rect(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn label(mtm: MainThreadMarker, text: &str, size: CGFloat, weight: CGFloat) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    l
}

fn symbol(mtm: MainThreadMarker, name: &str, size: CGFloat) -> Retained<NSImageView> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None);
    let view = NSImageView::new(mtm);
    if let Some(image) = image {
        view.setImage(Some(&image));
    }
    view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    let _: () = unsafe { msg_send![&*view, setSymbolConfiguration: &*symbol_config(size)] };
    // Icons sit beside a label or inside a labelled control.
    ax::decorative(&view);
    view
}

fn symbol_config(size: CGFloat) -> Retained<AnyObject> {
    let cls = AnyClass::get(c"NSImageSymbolConfiguration").expect("NSImageSymbolConfiguration");
    unsafe { msg_send![cls, configurationWithPointSize: size, weight: NSFontWeightMedium] }
}

fn tile(mtm: MainThreadMarker, frame: NSRect, target: &Target, action: Sel, name: &str) -> Retained<Tile> {
    let this = mtm.alloc::<Tile>().set_ivars(());
    let t: Retained<Tile> = unsafe { msg_send![super(this), initWithFrame: frame] };
    t.setBordered(false);
    t.setTitle(&NSString::new());
    t.setWantsLayer(true);
    unsafe {
        t.setTarget(Some(target));
        t.setAction(Some(action));
    }
    t.setAccessibilityLabel(Some(&NSString::from_str(name)));
    if let Some(layer) = t.layer() {
        layer.setCornerRadius(frame.size.height.min(52.0) / 2.0);
        layer.setBorderWidth(1.0);
    }
    t
}

/// Paint a toggle tile on or off, returning the colours for its text and
/// glyph.
fn paint_tile<'p>(t: &NSView, on: bool, p: &'p Palette) -> (&'p NSColor, &'p NSColor) {
    if on {
        paint(t, &p.selected, &p.selected_edge);
    } else {
        paint(t, &p.tile, &p.tile_edge);
    }
    if let Some(layer) = t.layer() {
        layer.setShadowOpacity(if on { p.selected_shadow } else { 0.0 });
        layer.setShadowRadius(6.0);
        layer.setShadowOffset(CGSize::new(0.0, -2.0));
    }
    if on { (&p.selected_ink, &p.selected_glyph) } else { (&p.ink, &p.ink) }
}

fn paint(t: &NSView, fill: &CGColor, edge: &CGColor) {
    if let Some(layer) = t.layer() {
        layer.setBackgroundColor(Some(fill));
        layer.setBorderColor(Some(edge));
    }
}

/// A row in the sliders card.
struct SliderRow {
    slider: Retained<Slider>,
    value: Retained<NSTextField>,
    labels: Vec<Retained<NSTextField>>,
}

/// The iris power button: the ring fills with the blur level.
struct Iris {
    button: Retained<Tile>,
    colours: Retained<CAGradientLayer>,
    mask: Retained<CAShapeLayer>,
    rest: Retained<CAShapeLayer>,
    pupil: Retained<CALayer>,
    glyph: Retained<NSImageView>,
}

/// How long a page switch takes, in seconds.
const SLIDE_TIME: f64 = 0.34;
/// How far, as a share of the width, the pages travel while they fade.
const SLIDE_SHIFT: CGFloat = 0.22;

/// One page switch: `to` glides in from the side (`dir` 1: from the right),
/// `from` drifts the other way, both fading, while the window's height eases
/// from `from_height` to `to_height` (glass heights) about its top edge.
struct Slide {
    window: Retained<NSPanel>,
    from: Retained<NSView>,
    to: Retained<NSView>,
    dir: CGFloat,
    from_height: CGFloat,
    to_height: CGFloat,
    done: Cell<bool>,
}

/// The motion curve: cubic-bezier(0.4, 0, 0.2, 1), a gentle start that
/// glides and settles softly.
fn ease(t: f64) -> f64 {
    let (x1, y1, x2, y2) = (0.4, 0.0, 0.2, 1.0);
    let bez = |a: f64, b: f64, u: f64| 3.0 * a * u * (1.0 - u).powi(2) + 3.0 * b * u * u * (1.0 - u) + u.powi(3);
    // x(u) rises with u, so halve the interval until it finds t.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

/// 0 to 1 along a smooth S, for `x` clamped to 0..1.
fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Step an animation at display rate for `duration` seconds: `step` gets
/// 0 to 1 and returns true once it is over. The clock starts on the first
/// tick, so work done right after starting doesn't eat the opening frames.
pub(super) fn ticker(duration: f64, step: impl Fn(f64) -> bool + 'static) -> Retained<NSTimer> {
    let start: Cell<Option<Instant>> = Cell::new(None);
    let block = RcBlock::new(move |timer: NonNull<NSTimer>| {
        let t0 = start.get().unwrap_or_else(Instant::now);
        start.set(Some(t0));
        if step(t0.elapsed().as_secs_f64() / duration) {
            unsafe { timer.as_ref() }.invalidate();
        }
    });
    // Faster than any display; each step reads the clock, so a late tick
    // costs nothing but smoothness.
    let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(1.0 / 120.0, true, &block) };
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    timer
}

/// How long the panel takes to appear and to go, in seconds.
const OPEN_TIME: f64 = 0.3;
const CLOSE_TIME: f64 = 0.18;
/// The glass's height as it first shows, unfolding from the menu bar.
const FOLDED: CGFloat = 28.0;

/// The panel appearing (`opening`) or going. Glass can't fade: below full
/// opacity it loses its blur and pops back to it at the end. So the glass
/// unfolds down from its top edge (or folds back up) while the controls
/// fade. `from` is how far open it was when this began, 0 to 1.
struct Fade {
    window: Retained<NSPanel>,
    glass: Retained<NSView>,
    pages: Retained<NSView>,
    opening: bool,
    from: CGFloat,
    done: Cell<bool>,
}

impl Fade {
    fn step(&self, t: f64) -> bool {
        if self.done.get() {
            return true;
        }
        let t = t.clamp(0.0, 1.0);
        let target = if self.opening { 1.0 } else { 0.0 };
        // Opening glides and settles; going gathers speed as it leaves.
        let e = if self.opening { ease(t) } else { t * t };
        let open = self.from + (target - self.from) * e;
        let full = self.window.frame().size.height - 2.0 * MARGIN;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.glass.setFrame(rect(MARGIN, MARGIN, WIDTH, FOLDED + (full - FOLDED) * open));
        // The controls show once there is room for them, and go first.
        self.pages.setAlphaValue(if self.opening { smooth((open - 0.25) / 0.6) } else { smooth((open - 0.45) / 0.55) });
        if t >= 1.0 {
            if !self.opening {
                self.window.orderOut(None);
                self.glass.setFrame(rect(MARGIN, MARGIN, WIDTH, full));
            }
            self.pages.setAlphaValue(1.0);
            self.done.set(true);
        }
        CATransaction::commit();
        t >= 1.0
    }

    /// How far open the panel is now, 0 to 1.
    fn openness(&self) -> CGFloat {
        let full = self.window.frame().size.height - 2.0 * MARGIN;
        ((self.glass.frame().size.height - FOLDED) / (full - FOLDED)).clamp(0.0, 1.0)
    }
}

impl Slide {
    /// Draw the switch at `t` (0 to 1, clamped); true once it is over.
    fn step(&self, t: f64) -> bool {
        if self.done.get() {
            return true;
        }
        let t = t.clamp(0.0, 1.0);
        let e = ease(t);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let height = self.from_height + (self.to_height - self.from_height) * e;
        let old = self.window.frame();
        let top = old.origin.y + old.size.height;
        let size = NSSize::new(old.size.width, height + 2.0 * MARGIN);
        self.window.setFrame_display(NSRect::new(NSPoint::new(old.origin.x, top - size.height), size), true);
        let shift = WIDTH * SLIDE_SHIFT * self.dir;
        self.to.setHidden(false);
        self.to.setFrameOrigin(NSPoint::new(shift * (1.0 - e), 0.0));
        // Little overlap: the old page is nearly gone as the new one shows.
        self.to.setAlphaValue(smooth((t - 0.14) / 0.5));
        self.from.setFrameOrigin(NSPoint::new(-shift * e, 0.0));
        self.from.setAlphaValue(1.0 - smooth(t / 0.3));
        if t >= 1.0 {
            self.from.setHidden(true);
            self.from.setFrameOrigin(NSPoint::new(0.0, 0.0));
            self.from.setAlphaValue(1.0);
            self.to.setAlphaValue(1.0);
            self.done.set(true);
        }
        CATransaction::commit();
        t >= 1.0
    }

    fn finish(&self) {
        self.step(1.0);
    }
}

pub struct Panel {
    mtm: MainThreadMarker,
    window: Retained<NSPanel>,
    _content: Retained<Content>,
    target: Retained<Target>,
    iris: Iris,
    ignore: Retained<Tile>,
    ignore_icon: Retained<NSImageView>,
    ignore_title: Retained<NSTextField>,
    ignore_app: Retained<NSTextField>,
    shake: Retained<Tile>,
    shake_labels: Vec<Retained<NSTextField>>,
    shake_icons: Vec<Retained<NSImageView>>,
    shake_dot: Retained<NSView>,
    /// Pinned windows and app groups: icon, title and count.
    pins_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>, Retained<NSTextField>),
    groups_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>, Retained<NSTextField>),
    /// Looks: icon, title and the look in use. The menu of looks drops
    /// from it.
    looks_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>, Retained<NSTextField>),
    /// Focus sessions (ADR-043): icon, title and the lengths, or the time
    /// left. Lit during a session. Its menu drops from it.
    focus_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>, Retained<NSTextField>),
    /// Hide Everything (the privacy curtain) and Presenter Mode, side by
    /// side: each a switch, with its icon and title.
    curtain_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>),
    presenter_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>),
    lock_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>, Retained<NSTextField>),
    /// Hide Part of This Window: icon, title and how many parts are
    /// hidden. It puts the drawing layer up over the window in front.
    hide_button: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>, Retained<NSTextField>),
    card: Retained<NSView>,
    sliders: Vec<SliderRow>,
    textures: Vec<(Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>)>,
    mono: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>),
    gradient: (Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>, Retained<NSTextField>),
    more_button: Retained<NSButton>,
    hint: Retained<NSTextField>,
    monitor: Option<Retained<AnyObject>>,
    key_monitor: Option<Retained<AnyObject>>,
    anchor: NSRect,
    /// The glass, holding both pages.
    glass: Retained<NSView>,
    /// Holds both pages inside the glass.
    pages: Retained<NSView>,
    quick: Retained<NSView>,
    more: more::More,
    on_more: bool,
    /// A page switch in progress, and the timer stepping it.
    slide: Option<(Retained<NSTimer>, Rc<Slide>)>,
    /// The panel appearing or going, and the timer stepping it.
    fade: Option<(Retained<NSTimer>, Rc<Fade>)>,
    shown: Option<PanelState>,
    /// The look last drawn: dark mode, more contrast.
    look: Option<(bool, bool)>,
}

impl Panel {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let target = Target::new(mtm);
        let height = PAD + 64.0 + GAP + 62.0 + GAP + 122.0 + GAP + 58.0 + GAP + 64.0 + GAP + 46.0 + GAP + 46.0 + GAP + 46.0 + GAP + 46.0 + GAP + 46.0 + GAP + 46.0 + GAP + 22.0 + PAD;
        let frame = rect(0.0, 0.0, WIDTH, height);
        let window_frame = rect(0.0, 0.0, WIDTH + 2.0 * MARGIN, height + 2.0 * MARGIN);
        let window: Retained<KeyPanel> = unsafe {
            msg_send![
                super(mtm.alloc::<KeyPanel>().set_ivars(())),
                initWithContentRect: window_frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        let window = Retained::into_super(window);
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        // No window shadow: as a key window it would be drawn round the
        // window's own frame, a dark outline outside the glass's corners.
        window.setHasShadow(false);
        window.setHidesOnDeactivate(false);
        window.setFloatingPanel(true);
        // After setFloatingPanel, which sets the floating level.
        window.setLevel(NSStatusWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        // Appear and disappear at once: AppKit's own fade showed the
        // last page's frame for a moment before the new one.
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);

        let margin: Retained<Margin> =
            unsafe { msg_send![super(mtm.alloc::<Margin>().set_ivars(())), initWithFrame: window_frame] };
        window.setContentView(Some(&margin));
        let glass_frame = rect(MARGIN, MARGIN, WIDTH, height);
        let content: Retained<Content> = unsafe { msg_send![super(mtm.alloc::<Content>().set_ivars(())), initWithFrame: frame] };
        let more = more::More::new(mtm, MORE_HEIGHT, &target);
        // Both pages live in one container for good: switching hides one
        // rather than taking it out of the glass, which played its own
        // fade of the old page's layers in odd places.
        let pages: Retained<Content> = unsafe { msg_send![super(mtm.alloc::<Content>().set_ivars(())), initWithFrame: frame] };
        pages.setClipsToBounds(true);
        pages.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        pages.addSubview(&content);
        more.view.setHidden(true);
        pages.addSubview(&more.view);
        let glass: Retained<NSView> = if AnyClass::get(c"NSGlassEffectView").is_some() {
            let glass = NSGlassEffectView::initWithFrame(mtm.alloc(), glass_frame);
            glass.setCornerRadius(RADIUS);
            glass.setContentView(Some(&pages));
            margin.addSubview(&glass);
            Retained::into_super(glass)
        } else {
            let fx = NSVisualEffectView::initWithFrame(mtm.alloc(), glass_frame);
            fx.setMaterial(NSVisualEffectMaterial::Popover);
            fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            fx.setState(NSVisualEffectState::Active);
            fx.setWantsLayer(true);
            if let Some(layer) = fx.layer() {
                layer.setCornerRadius(RADIUS);
                layer.setMasksToBounds(true);
            }
            pages.setFrame(frame);
            fx.addSubview(&pages);
            margin.addSubview(&fx);
            Retained::into_super(fx)
        };
        // The margin view is flipped: keep the top and bottom margins, so
        // the glass follows the window's height with its top edge fixed.
        glass.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);

        // Row 1: ignore the app in front, and the iris power button.
        let mut y = PAD;
        let ignore = tile(mtm, rect(PAD, y, INNER - 64.0 - GAP, 64.0), &target, sel!(ignore:), "Ignore the app in front");
        let ignore_icon = NSImageView::initWithFrame(mtm.alloc(), rect(12.0, 14.0, 36.0, 36.0));
        let ignore_title = label(mtm, "Ignore", 14.0, unsafe { NSFontWeightSemibold });
        ignore_title.setFrame(rect(58.0, 13.0, 150.0, 19.0));
        let ignore_app = label(mtm, "", 12.0, unsafe { NSFontWeightRegular });
        ignore_app.setFrame(rect(58.0, 32.0, 150.0, 17.0));
        let plus = symbol(mtm, "plus", 14.0);
        plus.setFrame(rect(INNER - 64.0 - GAP - 34.0, 22.0, 20.0, 20.0));
        for v in [&*ignore_icon as &NSView, &ignore_title, &ignore_app, &plus] {
            ignore.addSubview(v);
        }
        content.addSubview(&ignore);
        let iris = Iris::new(mtm, rect(PAD + INNER - 64.0, y, 64.0, 64.0), &target);
        content.addSubview(&iris.button);

        // Row 2: shake.
        y += 64.0 + GAP;
        let shake = tile(mtm, rect(PAD, y, INNER, 62.0), &target, sel!(shake:), "Shake to toggle");
        let shake_dot = NSView::initWithFrame(mtm.alloc(), rect(10.0, 11.0, 40.0, 40.0));
        shake_dot.setWantsLayer(true);
        if let Some(layer) = shake_dot.layer() {
            layer.setCornerRadius(20.0);
        }
        shake.addSubview(&shake_dot);
        let dot = symbol(mtm, "waveform.path", 17.0);
        dot.setFrame(rect(18.0, 19.0, 24.0, 24.0));
        let shake_title = label(mtm, "Shake to toggle", 15.0, unsafe { NSFontWeightSemibold });
        shake_title.setFrame(rect(62.0, 12.0, 220.0, 20.0));
        let shake_sub = label(mtm, "or hold ⇧ and shake to peek", 12.0, unsafe { NSFontWeightRegular });
        shake_sub.setFrame(rect(62.0, 32.0, 220.0, 17.0));
        for v in [&*dot as &NSView, &shake_title, &shake_sub] {
            shake.addSubview(v);
        }
        content.addSubview(&shake);

        // Row 3: the sliders card.
        y += 62.0 + GAP;
        let card = NSView::initWithFrame(mtm.alloc(), rect(PAD, y, INNER, 122.0));
        card.setWantsLayer(true);
        if let Some(layer) = card.layer() {
            layer.setCornerRadius(24.0);
            layer.setBorderWidth(1.0);
        }
        let sliders: Vec<SliderRow> = [("drop.fill", "Blur"), ("paintpalette.fill", "Tint"), ("circle.dotted", "Texture")]
            .iter()
            .enumerate()
            .map(|(i, (icon, name))| {
                let row_y = 122.0 - 12.0 - 28.0 * (i as CGFloat + 1.0) - 6.0 * i as CGFloat;
                let glyph = symbol(mtm, icon, 14.0);
                glyph.setFrame(rect(14.0, row_y + 4.0, 20.0, 20.0));
                let l = label(mtm, name, 14.0, unsafe { NSFontWeightMedium });
                l.setFrame(rect(42.0, row_y + 5.0, 64.0, 19.0));
                let slider: Retained<Slider> =
                    unsafe { msg_send![super(mtm.alloc::<Slider>().set_ivars(())), initWithFrame: rect(108.0, row_y, 156.0, 28.0)] };
                slider.setMinValue(0.0);
                slider.setMaxValue(100.0);
                slider.setContinuous(true);
                slider.setTag(i as isize);
                slider.setTrackFillColor(Some(&accent()));
                slider.setTintProminence(objc2_app_kit::NSTintProminence::Primary);
                slider.setAccessibilityLabel(Some(&NSString::from_str(name)));
                unsafe {
                    slider.setTarget(Some(&target));
                    slider.setAction(Some(sel!(slider:)));
                }
                let value = label(mtm, "0", 12.0, unsafe { NSFontWeightRegular });
                value.setAlignment(NSTextAlignment::Right);
                value.setFrame(rect(INNER - 14.0 - 36.0, row_y + 6.0, 36.0, 17.0));
                for v in [&*glyph as &NSView, &l, &slider, &value] {
                    card.addSubview(v);
                }
                // The card is not flipped: rows were placed from the top.
                let _ = glyph;
                SliderRow { slider, value, labels: vec![l] }
            })
            .collect();
        content.addSubview(&card);

        // Row 4: textures.
        y += 122.0 + GAP;
        let w = (INNER - 3.0 * 6.0) / 4.0;
        let textures: Vec<(Retained<Tile>, Retained<NSImageView>, Retained<NSTextField>)> = TEXTURES
            .iter()
            .enumerate()
            .map(|(i, (_, name, icon))| {
                let t = tile(mtm, rect(PAD + i as CGFloat * (w + 6.0), y, w, 58.0), &target, sel!(texture:), name);
                t.setTag(i as isize);
                if let Some(layer) = t.layer() {
                    layer.setCornerRadius(18.0);
                }
                let g = symbol(mtm, icon, 15.0);
                g.setFrame(rect((w - 22.0) / 2.0, 9.0, 22.0, 22.0));
                let l = label(mtm, name, 12.0, unsafe { NSFontWeightSemibold });
                l.setAlignment(NSTextAlignment::Center);
                l.setFrame(rect(0.0, 34.0, w, 16.0));
                t.addSubview(&g);
                t.addSubview(&l);
                content.addSubview(&t);
                (t, g, l)
            })
            .collect();

        // Row 5: mono and gradient.
        y += 58.0 + GAP;
        let mono_tile = tile(mtm, rect(PAD, y, 64.0, 64.0), &target, sel!(mono:), "Monochrome");
        let mono_icon = symbol(mtm, "circle.lefthalf.filled", 17.0);
        mono_icon.setFrame(rect(20.0, 12.0, 24.0, 24.0));
        let mono_label = label(mtm, "Mono", 11.0, unsafe { NSFontWeightSemibold });
        mono_label.setAlignment(NSTextAlignment::Center);
        mono_label.setFrame(rect(0.0, 38.0, 64.0, 15.0));
        mono_tile.addSubview(&mono_icon);
        mono_tile.addSubview(&mono_label);
        content.addSubview(&mono_tile);
        let grad_tile = tile(mtm, rect(PAD + 64.0 + GAP, y, INNER - 64.0 - GAP, 64.0), &target, sel!(gradient:), "Gradient");
        let grad_icon = symbol(mtm, "square.bottomhalf.filled", 17.0);
        grad_icon.setFrame(rect(18.0, 20.0, 24.0, 24.0));
        let grad_title = label(mtm, "Gradient", 14.0, unsafe { NSFontWeightSemibold });
        grad_title.setFrame(rect(56.0, 13.0, 160.0, 19.0));
        let grad_sub = label(mtm, "", 12.0, unsafe { NSFontWeightRegular });
        grad_sub.setFrame(rect(56.0, 32.0, 170.0, 17.0));
        for v in [&*grad_icon as &NSView, &grad_title, &grad_sub] {
            grad_tile.addSubview(v);
        }
        content.addSubview(&grad_tile);

        // Row 6: saved looks. The tile says which look is in use, and
        // drops a menu to switch to another or save this one.
        y += 64.0 + GAP;
        let looks_button = {
            let t = tile(mtm, rect(PAD, y, INNER, 46.0), &target, sel!(looksMenu:), "Looks");
            if let Some(layer) = t.layer() {
                layer.setCornerRadius(23.0);
            }
            let g = symbol(mtm, "swatchpalette.fill", 15.0);
            g.setFrame(rect(14.0, 12.0, 22.0, 22.0));
            let title = label(mtm, "Looks", 13.0, unsafe { NSFontWeightSemibold });
            title.setFrame(rect(42.0, 14.0, 80.0, 18.0));
            let current = label(mtm, "", 13.0, unsafe { NSFontWeightRegular });
            current.setAlignment(NSTextAlignment::Right);
            current.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
            current.setFrame(rect(INNER - 14.0 - 190.0, 14.0, 190.0, 18.0));
            for v in [&*g as &NSView, &title, &current] {
                t.addSubview(v);
            }
            content.addSubview(&t);
            ax::quiet_children(&t);
            t.setAccessibilityHelp(Some(ns_string!("Shows a menu of saved looks to switch to, and Save Current Look")));
            (t, g, title, current)
        };

        // Row 6b: focus sessions. The tile drops a menu of lengths, or
        // End Session during one, when it is lit and says the time left.
        y += 46.0 + GAP;
        let focus_button = {
            let t = tile(mtm, rect(PAD, y, INNER, 46.0), &target, sel!(focusMenu:), "Focus");
            if let Some(layer) = t.layer() {
                layer.setCornerRadius(23.0);
            }
            let g = symbol(mtm, "timer", 15.0);
            g.setFrame(rect(14.0, 12.0, 22.0, 22.0));
            let title = label(mtm, "Focus", 13.0, unsafe { NSFontWeightSemibold });
            title.setFrame(rect(42.0, 14.0, 80.0, 18.0));
            let current = label(mtm, "", 13.0, unsafe { NSFontWeightRegular });
            current.setAlignment(NSTextAlignment::Right);
            current.setFrame(rect(INNER - 14.0 - 190.0, 14.0, 190.0, 18.0));
            for v in [&*g as &NSView, &title, &current] {
                t.addSubview(v);
            }
            content.addSubview(&t);
            ax::quiet_children(&t);
            t.setAccessibilityHelp(Some(ns_string!("Turns the blur on for a set time, then back to how it was. Shows the lengths, or End Session during one")));
            (t, g, title, current)
        };

        // Row 7: pinned windows and app groups; each opens its card in More
        // settings. Pinned is lit while any window is.
        y += 46.0 + GAP;
        let half = (INNER - GAP) / 2.0;
        let shortcut_tile = |x: CGFloat, action: Sel, name: &str, icon: &str| {
            let t = tile(mtm, rect(x, y, half, 46.0), &target, action, name);
            if let Some(layer) = t.layer() {
                layer.setCornerRadius(23.0);
            }
            let g = symbol(mtm, icon, 15.0);
            g.setFrame(rect(14.0, 12.0, 22.0, 22.0));
            let title = label(mtm, name, 13.0, unsafe { NSFontWeightSemibold });
            title.setFrame(rect(42.0, 14.0, half - 42.0 - 34.0, 18.0));
            let count = label(mtm, "", 13.0, unsafe { NSFontWeightRegular });
            count.setAlignment(NSTextAlignment::Right);
            count.setFrame(rect(half - 14.0 - 24.0, 14.0, 24.0, 18.0));
            for v in [&*g as &NSView, &title, &count] {
                t.addSubview(v);
            }
            content.addSubview(&t);
            ax::quiet_children(&t);
            (t, g, title, count)
        };
        let pins_button = shortcut_tile(PAD, sel!(showPins:), "Pinned", "pin.fill");
        let groups_button = shortcut_tile(PAD + half + GAP, sel!(showGroups:), "Groups", "rectangle.3.group");
        pins_button.0.setAccessibilityHelp(Some(ns_string!("Opens the pinned windows in More settings")));
        groups_button.0.setAccessibilityHelp(Some(ns_string!("Opens the app groups in More settings")));

        // Row 8: the two switches for when someone else can see the screen.
        // Hide Everything puts the privacy curtain up at once (it closes the
        // panel); Presenter Mode makes the screen safe to share, until it is
        // turned off. Their shortcuts are in their tooltips.
        y += 46.0 + GAP;
        let half_switch = |x: CGFloat, action: Sel, name: &str, icon: &str| {
            let t = tile(mtm, rect(x, y, half, 46.0), &target, action, name);
            if let Some(layer) = t.layer() {
                layer.setCornerRadius(23.0);
            }
            let g = symbol(mtm, icon, 15.0);
            g.setFrame(rect(12.0, 12.0, 22.0, 22.0));
            let title = label(mtm, name, HALF_TITLE_SIZE, unsafe { NSFontWeightSemibold });
            title.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
            title.setFrame(rect(HALF_TITLE_X, 14.0, half - HALF_TITLE_X - HALF_TITLE_PAD, 18.0));
            t.addSubview(&g);
            t.addSubview(&title);
            content.addSubview(&t);
            ax::quiet_children(&t);
            ax::switch(&t, name);
            (t, g, title)
        };
        let curtain_button = half_switch(PAD, sel!(curtain:), HALF_TITLES[0], "eye.slash.fill");
        let presenter_button = half_switch(PAD + half + GAP, sel!(presenter:), HALF_TITLES[1], "rectangle.inset.filled.and.person.filled");
        // Row 9: Guest Lock (ADR-038), which opens its card in More
        // settings, where the windows to lock are chosen.
        y += 46.0 + GAP;
        let lock_button = {
            let t = tile(mtm, rect(PAD, y, INNER, 46.0), &target, sel!(showLock:), "Guest Lock");
            if let Some(layer) = t.layer() {
                layer.setCornerRadius(23.0);
            }
            let g = symbol(mtm, "lock.fill", 15.0);
            g.setFrame(rect(14.0, 12.0, 22.0, 22.0));
            let title = label(mtm, "Guest Lock", 13.0, unsafe { NSFontWeightSemibold });
            title.setFrame(rect(42.0, 14.0, 120.0, 18.0));
            let count = label(mtm, "", 13.0, unsafe { NSFontWeightRegular });
            count.setAlignment(NSTextAlignment::Right);
            count.setFrame(rect(INNER - 14.0 - 150.0, 14.0, 150.0, 18.0));
            for v in [&*g as &NSView, &title, &count] {
                t.addSubview(v);
            }
            content.addSubview(&t);
            ax::quiet_children(&t);
            t.setAccessibilityHelp(Some(ns_string!("Choose windows a guest may use, and lock the rest of the Mac until you unlock with Touch ID or your password")));
            (t, g, title, count)
        };

        // Row 10: hidden parts (`focal_core::hidden`). The tile puts the
        // drawing layer up over the window in front; More settings lists
        // and removes what was drawn.
        y += 46.0 + GAP;
        let hide_button = {
            let t = tile(mtm, rect(PAD, y, INNER, 46.0), &target, sel!(hidePart:), HIDE_TITLE);
            if let Some(layer) = t.layer() {
                layer.setCornerRadius(23.0);
            }
            let g = symbol(mtm, "rectangle.dashed", 15.0);
            g.setFrame(rect(14.0, 12.0, 22.0, 22.0));
            let title = label(mtm, HIDE_TITLE, 13.0, unsafe { NSFontWeightSemibold });
            title.setFrame(rect(HIDE_TITLE_X, 14.0, INNER - HIDE_TITLE_X - 14.0 - HIDE_COUNT_WIDTH - 4.0, 18.0));
            let count = label(mtm, "", 13.0, unsafe { NSFontWeightRegular });
            count.setAlignment(NSTextAlignment::Right);
            count.setFrame(rect(INNER - 14.0 - HIDE_COUNT_WIDTH, 14.0, HIDE_COUNT_WIDTH, 18.0));
            for v in [&*g as &NSView, &title, &count] {
                t.addSubview(v);
            }
            content.addSubview(&t);
            ax::quiet_children(&t);
            (t, g, title, count)
        };

        // Footer.
        y += 46.0 + GAP;
        let more_btn = unsafe {
            NSButton::buttonWithTitle_target_action(&NSString::from_str("More settings…"), Some(&target), Some(sel!(more:)), mtm)
        };
        more_btn.setBordered(false);
        more_btn.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightSemibold })));
        more_btn.setFrame(rect(PAD + 4.0, y, 130.0, 22.0));
        more_btn.setAlignment(NSTextAlignment::Left);
        content.addSubview(&more_btn);
        let hint = label(mtm, "", 13.0, unsafe { NSFontWeightRegular });
        hint.setAlignment(NSTextAlignment::Right);
        hint.setFrame(rect(WIDTH - PAD - 4.0 - 140.0, y + 2.0, 140.0, 18.0));
        content.addSubview(&hint);

        // VoiceOver: each tile reads once, as the switch or choice it is.
        ax::switch(&iris.button, "Blur");
        ax::switch(&shake, "Shake to toggle");
        ax::switch(&mono_tile, "Monochrome");
        ax::switch(&grad_tile, "Gradient");
        for (t, _, _) in &textures {
            let name = TEXTURES.get(t.tag() as usize).map_or("", |(_, n, _)| *n);
            ax::radio(t, &if name == "None" { "No texture".to_string() } else { format!("{name} texture") });
        }
        for v in [&*ignore as &NSView, &iris.button, &shake, &mono_tile, &grad_tile]
            .into_iter()
            .chain(textures.iter().map(|(t, _, _)| &**t as &NSView))
        {
            ax::quiet_children(v);
        }
        for row in &sliders {
            // The slider says its own name and value.
            ax::decorative(&row.value);
            for l in &row.labels {
                ax::decorative(l);
            }
        }
        window.setTitle(ns_string!("Focal"));
        window.setAutorecalculatesKeyViewLoop(true);

        Self {
            mtm,
            window,
            _content: content.clone(),
            target,
            iris,
            ignore,
            ignore_icon,
            ignore_title,
            ignore_app,
            shake,
            shake_labels: vec![shake_title, shake_sub],
            shake_icons: vec![dot],
            shake_dot,
            pins_button,
            groups_button,
            looks_button,
            focus_button,
            curtain_button,
            presenter_button,
            lock_button,
            hide_button,
            card,
            sliders,
            textures,
            mono: (mono_tile, mono_icon, mono_label),
            gradient: (grad_tile, grad_icon, grad_title, grad_sub),
            more_button: more_btn,
            hint,
            monitor: None,
            key_monitor: None,
            anchor: NSRect::ZERO,
            glass,
            pages: Retained::into_super(pages.clone()),
            quick: Retained::into_super(content.clone()),
            more,
            on_more: false,
            slide: None,
            fade: None,
            shown: None,
            look: None,
        }
    }

    /// Open, and not on its way out.
    pub fn is_open(&self) -> bool {
        self.window.isVisible() && !self.closing()
    }

    fn closing(&self) -> bool {
        self.fade.as_ref().is_some_and(|(_, f)| !f.opening && !f.done.get())
    }

    /// Fade in or out from the window's current alpha.
    fn start_fade(&mut self, opening: bool) {
        let from = match self.fade.take() {
            Some((timer, f)) if !f.done.get() => {
                timer.invalidate();
                f.openness()
            }
            _ if opening => 0.0,
            _ => 1.0,
        };
        let fade = Rc::new(Fade {
            window: self.window.clone(),
            glass: self.glass.clone(),
            pages: self.pages.clone(),
            opening,
            from,
            done: Cell::new(false),
        });
        fade.step(0.0);
        let f = fade.clone();
        self.fade = Some((ticker(if opening { OPEN_TIME } else { CLOSE_TIME }, move |t| f.step(t)), fade));
    }

    /// Show the panel under the menu-bar item at `anchor` (screen
    /// coordinates), or hide it if it is open.
    pub fn toggle(&mut self, anchor: NSRect, state: &PanelState) {
        if self.is_open() {
            self.close();
            return;
        }
        self.open(anchor, state, false);
    }

    /// Open on the "More settings" page (or switch to it).
    pub fn open_more(&mut self, anchor: NSRect, state: &PanelState) {
        if self.is_open() {
            self.show_more(state);
        } else {
            self.open(anchor, state, true);
        }
    }

    fn open(&mut self, anchor: NSRect, state: &PanelState, more: bool) {
        log::debug!("panel: open at {anchor:?} (more settings: {more})");
        // Clicked again while going: turn round from where it is.
        let returning = self.closing();
        let still = ax::reduce_motion();
        self.set_page(more, false);
        if !returning && !still {
            // Folded and blank, before the window shows.
            self.pages.setAlphaValue(0.0);
            self.glass.setFrameSize(NSSize::new(WIDTH, FOLDED));
        }
        self.update(state);
        self.anchor = anchor;
        let size = self.window.frame().size;
        let size = NSSize::new(size.width - 2.0 * MARGIN, size.height - 2.0 * MARGIN);
        let screen = NSScreen::screens(self.mtm)
            .iter()
            .find(|s| {
                let f = s.frame();
                anchor.origin.x >= f.origin.x && anchor.origin.x < f.origin.x + f.size.width
            })
            .map(|s| s.visibleFrame());
        let mut x = anchor.origin.x + anchor.size.width / 2.0 - size.width / 2.0;
        if let Some(v) = screen {
            x = x.clamp(v.origin.x + 8.0, v.origin.x + v.size.width - size.width - 8.0);
        }
        let y = anchor.origin.y - 6.0 - size.height;
        self.window.setFrameOrigin(NSPoint::new(x - MARGIN, y - MARGIN));
        // Draw the new page before the window server shows the window, so
        // no stale frame from last time flashes up first.
        self.window.displayIfNeeded();
        CATransaction::flush();
        self.window.makeKeyAndOrderFront(None);
        // Nothing focused until Tab is pressed, as in Control Center: no
        // focus ring on the first tile for every mouse click.
        self.window.makeFirstResponder(None);
        if still {
            // Reduce Motion: appear whole, at once.
            if let Some((timer, f)) = self.fade.take() {
                timer.invalidate();
                f.step(1.0);
            }
            let full = self.window.frame().size.height - 2.0 * MARGIN;
            self.glass.setFrame(rect(MARGIN, MARGIN, WIDTH, full));
            self.pages.setAlphaValue(1.0);
        } else {
            self.start_fade(true);
        }
        // A click anywhere else closes it. Global monitors see other apps'
        // mouse events without any permission.
        let block = RcBlock::new(|_e: NonNull<NSEvent>| app::panel_outside_click());
        self.monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
            NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown,
            &block,
        );
    }

    /// Whether `point` (screen coordinates) is on the menu-bar icon.
    pub fn on_anchor(&self, point: NSPoint) -> bool {
        let a = self.anchor;
        point.x >= a.origin.x && point.x <= a.origin.x + a.size.width && point.y >= a.origin.y && point.y <= a.origin.y + a.size.height
    }

    pub fn show_more(&mut self, state: &PanelState) {
        self.set_page(true, true);
        self.window.makeFirstResponder(None);
        self.shown = None;
        self.update(state);
        self.more.scroll_to_top();
    }

    /// The menu of windows to pin (or, `for_lock`, to lock), one item per
    /// `(label, app bundle ID)`, and the button to show it under. Shown
    /// with [`pop_window_menu`], outside the app's state: it tracks the
    /// mouse.
    pub fn window_menu(&self, items: &[(String, Option<String>)], for_lock: bool) -> Option<(Retained<objc2_app_kit::NSMenu>, Retained<NSView>)> {
        let (button, verb, action) = if for_lock {
            (self.more.lock_picker.clone()?, "locked to", sel!(pickLockWindow:))
        } else {
            (self.more.picker.clone()?, "pinned", sel!(pickWindow:))
        };
        let menu = objc2_app_kit::NSMenu::new(self.mtm);
        menu.setAutoenablesItems(false);
        if items.is_empty() {
            let none = objc2_app_kit::NSMenuItem::new(self.mtm);
            none.setTitle(&NSString::from_str(if for_lock { "No more windows to lock to" } else { "No windows to pin" }));
            none.setEnabled(false);
            menu.addItem(&none);
        }
        // With at most the window in front to offer, say why: the others
        // are on other Spaces (full-screen apps), minimised or hidden.
        if items.len() <= 1 {
            let only = format!("Only windows on this screen can be {verb}.");
            for line in [only.as_str(), "Full-screen apps each have their own Space."] {
                let note = objc2_app_kit::NSMenuItem::new(self.mtm);
                note.setTitle(&NSString::from_str(line));
                note.setEnabled(false);
                menu.addItem(&note);
            }
            if !items.is_empty() {
                menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(self.mtm));
            }
        }
        for (i, (text, app)) in items.iter().enumerate() {
            let item = objc2_app_kit::NSMenuItem::new(self.mtm);
            item.setTitle(&NSString::from_str(text));
            item.setTag(i as isize);
            unsafe {
                item.setTarget(Some(&self.target));
                item.setAction(Some(action));
            }
            if let Some(icon) = app.as_deref().and_then(more::app_icon) {
                icon.setSize(NSSize::new(16.0, 16.0));
                item.setImage(Some(&icon));
            }
            menu.addItem(&item);
        }
        Some((menu, Retained::into_super(Retained::into_super(Retained::into_super(button)))))
    }

    /// Open More settings at `section`'s card.
    pub fn show_section(&mut self, state: &PanelState, section: Section) {
        self.show_more(state);
        self.more.scroll_to(section);
    }

    /// Scroll More settings to `section`'s card.
    pub fn scroll_to(&self, section: Section) {
        self.more.scroll_to(section);
    }

    /// Redraw everything, e.g. after recording a shortcut stops.
    pub fn refresh(&mut self, state: &PanelState) {
        self.shown = None;
        self.update(state);
    }

    pub fn show_quick(&mut self, state: &PanelState) {
        self.stop_recording();
        self.more.disarm();
        self.set_page(false, true);
        self.window.makeFirstResponder(None);
        self.shown = None;
        self.update(state);
    }

    /// Show the quick page or "More settings", keeping the glass's top
    /// edge. With `animate` (and the panel open) the new page glides in
    /// from the side it lives on while the glass grows or shrinks to it.
    fn set_page(&mut self, more: bool, animate: bool) {
        self.end_slide();
        if more == self.on_more && self.more.view.isHidden() != more {
            return;
        }
        self.on_more = more;
        let (from, to): (&NSView, &NSView) = if more { (&self.quick, &self.more.view) } else { (&self.more.view, &self.quick) };
        let slide = Rc::new(Slide {
            window: self.window.clone(),
            from: from.retain(),
            to: to.retain(),
            dir: if more { 1.0 } else { -1.0 },
            from_height: self.window.frame().size.height - 2.0 * MARGIN,
            to_height: if more { MORE_HEIGHT } else { self.quick.frame().size.height },
            done: Cell::new(false),
        });
        if !(animate && self.is_open()) || ax::reduce_motion() {
            slide.finish();
            return;
        }
        slide.step(0.0);
        let s = slide.clone();
        self.slide = Some((ticker(SLIDE_TIME, move |t| s.step(t)), slide));
    }

    /// Jump a page switch in progress to its end.
    fn end_slide(&mut self) {
        if let Some((timer, slide)) = self.slide.take() {
            timer.invalidate();
            slide.finish();
        }
    }

    /// Wait for a shortcut for row `i`: the next key press with modifiers
    /// (or an F-key). Escape cancels; Delete clears.
    pub fn start_recording(&mut self, i: usize, state: &PanelState) {
        self.stop_recording();
        self.more.set_recording(Some(i));
        let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let e = unsafe { event.as_ref() };
            let code = e.keyCode() as u32;
            let flags = e.modifierFlags();
            let ctrl = flags.contains(objc2_app_kit::NSEventModifierFlags::Control);
            let alt = flags.contains(objc2_app_kit::NSEventModifierFlags::Option);
            let shift = flags.contains(objc2_app_kit::NSEventModifierFlags::Shift);
            let cmd = flags.contains(objc2_app_kit::NSEventModifierFlags::Command);
            let plain = !(ctrl || alt || cmd);
            let result = match keycodes::key_for_code(code) {
                Some(Key::Escape) if plain => Some(None),
                Some(Key::Delete) if plain => Some(Some(String::new())),
                Some(key) => {
                    let hk = Hotkey { ctrl, alt, shift, cmd, key };
                    // The settings file's rules: a real modifier, or an F-key.
                    parse_hotkey(&hk.spec()).ok().flatten().map(|_| Some(hk.spec()))
                }
                None => None,
            };
            match result {
                // Handled after this handler returns: it removes the monitor.
                Some(spec) => {
                    dispatch2::DispatchQueue::main().exec_async(move || app::panel_action(PanelAction::Recorded(i, spec)))
                }
                None => objc2_app_kit::NSBeep(),
            }
            std::ptr::null_mut()
        });
        self.key_monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) };
        self.shown = None;
        self.update(state);
    }

    pub fn stop_recording(&mut self) {
        self.more.set_recording(None);
        if let Some(m) = self.key_monitor.take() {
            unsafe { NSEvent::removeMonitor(&m) };
        }
    }

    /// The menu of looks and the tile to show it under. Shown with
    /// [`pop_window_menu`], outside the app's state: it tracks the mouse.
    pub fn looks_menu(&self, looks: &[focal_core::looks::Entry]) -> (Retained<objc2_app_kit::NSMenu>, Retained<NSView>) {
        let menu = looks_menu(self.mtm, looks, &self.target, sel!(pickLook:), sel!(newLook:));
        (menu, Retained::into_super(Retained::into_super(Retained::into_super(self.looks_button.0.clone()))))
    }

    /// The Focus tile's menu (`focus::lengths_menu`) and the tile to show
    /// it under. Shown with [`pop_window_menu`].
    pub fn focus_menu(&self, focusing: bool, settings: &Settings) -> (Retained<objc2_app_kit::NSMenu>, Retained<NSView>) {
        let menu = focus::lengths_menu(self.mtm, &self.target, sel!(focusFor:), sel!(endFocus:), sel!(sessionLook:), focusing, settings);
        (menu, Retained::into_super(Retained::into_super(Retained::into_super(self.focus_button.0.clone()))))
    }

    /// The name of look `i` of the saved-looks card.
    pub fn look_name(&self, i: usize) -> Option<String> {
        self.more.look_names.get(i).cloned()
    }

    /// Open look `i` in the saved-looks card, closing any other; or close
    /// it if it is open.
    pub fn toggle_look(&mut self, i: usize) {
        self.more.open_look = if self.more.open_look == Some(i) { None } else { Some(i) };
    }

    pub fn open_look(&mut self, i: Option<usize>) {
        self.more.open_look = i;
    }

    /// Ask for a new look's name in the saved-looks card (`true`), or stop
    /// asking. `error`: why the name just typed can't be used. The card
    /// is drawn again at the next `update`, so typing in it ends here.
    pub fn name_look(&mut self, asking: bool, error: Option<String>) {
        self.more.naming_look = asking;
        self.more.look_error = error;
        let _ = self.window.makeFirstResponder(None);
        self.more.redraw_looks();
    }

    /// The name typed for the new look.
    pub fn new_look_name(&self) -> Option<String> {
        self.more.new_look_field().map(|f| f.stringValue().to_string())
    }

    /// Put `text` back in the new look's name field (the card was drawn
    /// again to say why the name can't be used).
    pub fn set_new_look_name(&self, text: &str) {
        if let Some(f) = self.more.new_look_field() {
            f.setStringValue(&NSString::from_str(text));
        }
    }

    /// Put the cursor in the new look's name, or in look `i`'s (`Some`),
    /// with the name selected, ready to type over.
    pub fn focus_look_name(&self, i: Option<usize>) {
        let field = match i {
            Some(i) => self.more.look_field(i),
            None => self.more.new_look_field(),
        };
        if let Some(f) = field {
            self.window.makeFirstResponder(Some(&f));
            unsafe { f.selectText(None) };
        }
    }

    /// A rename was refused, or changed nothing: show the names as they are.
    pub fn redraw_looks(&mut self) {
        let _ = self.window.makeFirstResponder(None);
        self.more.redraw_looks();
    }

    /// The bundle ID behind item `i` of "Add a running app".
    pub fn running_app(&self, i: usize) -> Option<String> {
        self.more.running.get(i.checked_sub(1)?).cloned()
    }

    /// Open group `g` in the app-groups card, closing any other; or close it
    /// if it is open.
    pub fn toggle_group(&mut self, g: usize) {
        self.more.open_group = if self.more.open_group == Some(g) { None } else { Some(g) };
    }

    pub fn open_group(&mut self, g: Option<usize>) {
        self.more.open_group = g;
    }

    /// The bundle ID behind item `i` of "New group with…".
    pub fn new_group_app(&self, i: usize) -> Option<String> {
        self.more.new_group_choices.get(i.checked_sub(1)?).cloned()
    }

    /// The bundle ID behind item `i` of group `g`'s "Add an app…".
    pub fn group_app(&self, g: usize, i: usize) -> Option<String> {
        self.more.group_choices.get(g)?.get(i.checked_sub(1)?).cloned()
    }

    /// Fade out. The page is reset to the quick one as it next opens,
    /// while it is still transparent.
    /// A press of card `i`'s Reset: true when it was already asking, so
    /// the card should be reset now.
    pub fn confirm_reset(&self, i: usize) -> bool {
        self.more.press_reset(i)
    }

    pub fn close(&mut self) {
        if self.is_open() {
            log::debug!("panel: close");
        }
        self.stop_recording();
        self.more.disarm();
        // A name being asked for is forgotten.
        self.more.naming_look = false;
        self.more.look_error = None;
        if let Some(m) = self.monitor.take() {
            unsafe { NSEvent::removeMonitor(&m) };
        }
        if !self.is_open() {
            return;
        }
        self.end_slide();
        if ax::reduce_motion() {
            if let Some((timer, _)) = self.fade.take() {
                timer.invalidate();
            }
            self.window.orderOut(None);
            let full = self.window.frame().size.height - 2.0 * MARGIN;
            self.glass.setFrame(rect(MARGIN, MARGIN, WIDTH, full));
            self.pages.setAlphaValue(1.0);
            return;
        }
        self.start_fade(false);
    }

    /// Show `state`. Cheap when nothing changed.
    pub fn update(&mut self, state: &PanelState) {
        let look = (is_dark(self.mtm), ax::more_contrast());
        if self.shown.as_ref() == Some(state) && self.look == Some(look) {
            return;
        }
        let p = Palette::new(look.0, look.1);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if self.on_more {
            self.more.update(
                &state.settings,
                state.blur_unavailable,
                &state.pinned,
                &state.screens,
                &state.phone,
                &state.lock,
                &state.looks,
                (&state.hidden, state.hidden_outlines),
                state.capture,
                state.onlooker,
                look,
                &p,
            );
        }

        self.iris.show(state.enabled, state.blur, &p);
        // While presenting the blur stays on: the power button says so,
        // and pressing it only beeps and says why.
        let power_help = if state.presenting {
            "Presenter Mode is on, so the blur stays on. Turn Presenter Mode off first."
        } else {
            "Turns the blur on or off."
        };
        self.iris.button.setToolTip(state.presenting.then(|| NSString::from_str(power_help)).as_deref());
        self.iris.button.setAccessibilityHelp(Some(&NSString::from_str(power_help)));

        paint(&self.ignore, &p.tile, &p.tile_edge);
        let (title, app_name) = match &state.front {
            Some((name, _)) if state.front_ignored => ("Stop ignoring", name.as_str()),
            Some((name, _)) => ("Ignore", name.as_str()),
            None => ("Ignore", "No app in front"),
        };
        self.ignore_title.setStringValue(&NSString::from_str(title));
        let spoken = match &state.front {
            Some(_) => format!("{title} {app_name}"),
            None => "Ignore the app in front: no app in front".into(),
        };
        self.ignore.setAccessibilityLabel(Some(&NSString::from_str(&spoken)));
        self.ignore_title.setTextColor(Some(&p.ink));
        self.ignore_app.setStringValue(&NSString::from_str(app_name));
        self.ignore_app.setTextColor(Some(&p.sub));
        self.ignore.setEnabled(state.front.is_some());
        let icon = state
            .front
            .as_ref()
            .and_then(|(_, pid)| NSRunningApplication::runningApplicationWithProcessIdentifier(*pid))
            .and_then(|a| a.icon());
        self.ignore_icon.setImage(icon.as_deref());
        for v in self.ignore.subviews().iter() {
            if let Ok(iv) = v.downcast::<NSImageView>()
                && !std::ptr::eq(&*iv, &*self.ignore_icon)
            {
                iv.setContentTintColor(Some(&p.ink));
            }
        }

        let (ink, _) = paint_tile(&self.shake, state.shake, &p);
        ax::set_on(&self.shake, state.shake);
        for l in &self.shake_labels {
            l.setTextColor(Some(ink));
        }
        let shake_help = if state.peek { "or hold ⇧ and shake to peek" } else { "Shake the pointer to turn the blur on or off" };
        self.shake_labels[1].setStringValue(&NSString::from_str(shake_help));
        let spoken = if state.peek { "Shake the pointer to turn the blur on or off, or hold Shift and shake to peek" } else { shake_help };
        self.shake.setAccessibilityHelp(Some(&NSString::from_str(spoken)));
        let dark_ink = amber_dark();
        for i in &self.shake_icons {
            i.setContentTintColor(Some(if state.shake { &dark_ink } else { ink }));
        }
        let dot = if state.shake { rgba(1.0, 0.773, 0.239, 1.0) } else { p.ring_rest.clone() };
        if let Some(layer) = self.shake_dot.layer() {
            layer.setBackgroundColor(Some(&dot));
        }

        // Pinned windows, lit while any are, and app groups, with counts.
        let groups = state.settings.rules.groups.len();
        for ((t, g, title, count), n, lit, (one, many)) in [
            (&self.pins_button, state.pinned.len(), !state.pinned.is_empty(), ("pinned window", "pinned windows")),
            (&self.groups_button, groups, false, ("app group", "app groups")),
        ] {
            let (ink, glyph) = paint_tile(t, lit, &p);
            g.setContentTintColor(Some(glyph));
            title.setTextColor(Some(ink));
            count.setTextColor(Some(ink));
            count.setAlphaValue(0.7);
            count.setStringValue(&NSString::from_str(&if n > 0 { n.to_string() } else { String::new() }));
            let spoken = match n {
                0 => format!("No {many}"),
                1 => format!("1 {one}"),
                n => format!("{n} {many}"),
            };
            t.setToolTip(Some(&NSString::from_str(&spoken)));
            t.setAccessibilityValueDescription(Some(&NSString::from_str(&spoken)));
        }
        // Looks: the one in use, or how many there are to pick from.
        {
            let (t, g, title, current) = &self.looks_button;
            let in_use = state.looks.iter().find(|l| l.active);
            let (ink, glyph) = paint_tile(t, false, &p);
            g.setContentTintColor(Some(glyph));
            title.setTextColor(Some(ink));
            current.setTextColor(Some(ink));
            current.setAlphaValue(0.7);
            let saved = state.looks.iter().filter(|l| !l.built_in).count();
            let (shown, spoken) = match (in_use, saved) {
                (Some(l), _) => (l.name.clone(), format!("The look in use is {}", l.name)),
                (None, 0) => ("None saved".to_string(), "No saved looks".to_string()),
                (None, 1) => ("1 saved".to_string(), "1 saved look; the settings match none".to_string()),
                (None, n) => (format!("{n} saved"), format!("{n} saved looks; the settings match none")),
            };
            current.setStringValue(&NSString::from_str(&shown));
            t.setToolTip(Some(&NSString::from_str(&spoken)));
            t.setAccessibilityValueDescription(Some(&NSString::from_str(&spoken)));
        }
        // Focus: lit during a session, with the time left; otherwise the
        // lengths. Off while presenting or locked.
        {
            let (t, g, title, current) = &self.focus_button;
            let (ink, glyph) = paint_tile(t, state.focus.is_some(), &p);
            g.setContentTintColor(Some(glyph));
            title.setTextColor(Some(ink));
            current.setTextColor(Some(ink));
            current.setAlphaValue(0.7);
            let (shown, spoken) = match state.focus {
                Some(left) => {
                    let shown = format!("{} min left", left.max(1));
                    (shown.clone(), format!("Focusing, {shown}"))
                }
                None if !state.focus_enabled => ("Off while presenting".to_string(), "Focus sessions are off while Presenter Mode is on".to_string()),
                None => {
                    let lengths = focal_core::focus::PRESETS.map(|m| m.to_string()).join(" · ");
                    (format!("{lengths} min"), "Not focusing".to_string())
                }
            };
            current.setStringValue(&NSString::from_str(&shown));
            t.setEnabled(state.focus_enabled || state.focus.is_some());
            t.setToolTip(Some(&NSString::from_str(&spoken)));
            t.setAccessibilityValueDescription(Some(&NSString::from_str(&spoken)));
        }
        // Presenter Mode: lit while it is on.
        {
            let (t, g, title) = &self.presenter_button;
            let (ink, glyph) = paint_tile(t, state.presenting, &p);
            g.setContentTintColor(Some(glyph));
            title.setTextColor(Some(ink));
            ax::set_on(t, state.presenting);
            let mut help = "Makes the screen safe to share: a strong blur over every screen, with no peeking. Turning it off goes back to the settings from before.".to_string();
            if let Some(hk) = parse_hotkey(&state.settings.hotkeys.present).ok().flatten() {
                help.push_str(&format!(" {} turns it on or off.", spoken_shortcut(&hk.to_string())));
            }
            t.setToolTip(Some(&NSString::from_str(&help)));
            t.setAccessibilityHelp(Some(&NSString::from_str(&help)));
        }
        // Hide Everything: lit while the curtain is up.
        {
            let (t, g, title) = &self.curtain_button;
            let (ink, glyph) = paint_tile(t, state.curtain, &p);
            g.setContentTintColor(Some(glyph));
            title.setTextColor(Some(ink));
            ax::set_on(t, state.curtain);
            let mut help = "Blurs every screen at once, the window in front and pinned windows too. Nothing to unlock".to_string();
            match &state.curtain_hint {
                Some(hk) => help.push_str(&format!(": {} shows everything again.", spoken_shortcut(hk))),
                None => help.push_str(": press it again to show everything."),
            }
            t.setToolTip(Some(&NSString::from_str(&help)));
            t.setAccessibilityHelp(Some(&NSString::from_str(&help)));
        }
        // Guest Lock: how many windows are chosen, or the hotkey.
        {
            let (t, g, title, count) = &self.lock_button;
            let (ink, glyph) = paint_tile(t, false, &p);
            g.setContentTintColor(Some(glyph));
            title.setTextColor(Some(ink));
            count.setTextColor(Some(ink));
            count.setAlphaValue(0.7);
            let n = state.lock.windows.len();
            let strength = if !state.lock.strict { "Basic" } else if state.lock.strict_allowed { "Strict" } else { "Basic (Strict needs Accessibility)" };
            let (shown, spoken) = match n {
                0 => (state.lock.hotkey.clone(), format!("No windows chosen. {} locks to the window in front. {strength}", spoken_shortcut(&state.lock.hotkey))),
                1 => ("1 window".to_string(), format!("1 window chosen. {strength}")),
                n => (format!("{n} windows"), format!("{n} windows chosen. {strength}")),
            };
            count.setStringValue(&NSString::from_str(&shown));
            t.setToolTip(Some(&NSString::from_str(&spoken)));
            t.setAccessibilityValueDescription(Some(&NSString::from_str(&spoken)));
        }
        // Hide Part of This Window: how many parts are hidden, or the
        // hotkey. Off with no app in front to draw over.
        {
            let (t, g, title, count) = &self.hide_button;
            let (ink, glyph) = paint_tile(t, false, &p);
            g.setContentTintColor(Some(glyph));
            title.setTextColor(Some(ink));
            count.setTextColor(Some(ink));
            count.setAlphaValue(0.7);
            t.setEnabled(state.front.is_some() && !state.curtain);
            let parts: usize = state.hidden.iter().map(|(_, n)| n).sum();
            let apps = state.hidden.len();
            let shown = match (parts, &state.hide_part_hint) {
                (0, Some(hk)) => hk.clone(),
                (0, None) => String::new(),
                (n, _) => format!("{n} hidden"),
            };
            count.setStringValue(&NSString::from_str(&shown));
            let saved = match (parts, apps) {
                (0, _) => "Nothing is hidden yet.".to_string(),
                (1, _) => "1 part is hidden.".to_string(),
                (n, 1) => format!("{n} parts are hidden, in 1 app."),
                (n, a) => format!("{n} parts are hidden, in {a} apps."),
            };
            let mut help = "Draw boxes over parts of the window in front. They stay blurred whenever this app's windows show, with the blur on or off.".to_string();
            if let Some(hk) = &state.hide_part_hint {
                help.push_str(&format!(" {} does the same.", spoken_shortcut(hk)));
            }
            t.setToolTip(Some(&NSString::from_str(&format!("{help} {saved}"))));
            t.setAccessibilityHelp(Some(&NSString::from_str(&help)));
            t.setAccessibilityValueDescription(Some(&NSString::from_str(&saved)));
        }

        paint(&self.card, &p.tile, &p.tile_edge);
        self.target.ivars().updating.set(true);
        for (i, (row, value)) in self.sliders.iter().zip([state.blur, state.tint, state.texture_strength]).enumerate() {
            row.slider.setDoubleValue(value as f64);
            if i == 0 {
                // Reduce Transparency: there is no blur to set.
                row.slider.setEnabled(!state.blur_unavailable);
            }
            row.value.setStringValue(&NSString::from_str(&value.to_string()));
            row.value.setTextColor(Some(&p.sub));
            for l in &row.labels {
                l.setTextColor(Some(&p.ink));
            }
        }
        self.target.ivars().updating.set(false);
        for v in self.card.subviews().iter() {
            if let Ok(iv) = v.downcast::<NSImageView>() {
                iv.setContentTintColor(Some(&p.ink));
            }
        }

        for ((t, g, l), (texture, _, _)) in self.textures.iter().zip(TEXTURES) {
            let on = state.texture == texture;
            let (ink, glyph) = paint_tile(t, on, &p);
            ax::set_on(t, on);
            g.setContentTintColor(Some(glyph));
            l.setTextColor(Some(ink));
        }

        let (t, g, l) = &self.mono;
        let (ink, glyph) = paint_tile(t, state.mono, &p);
        ax::set_on(t, state.mono);
        g.setContentTintColor(Some(glyph));
        l.setTextColor(Some(ink));

        let (t, g, title, sub) = &self.gradient;
        let (ink, glyph) = paint_tile(t, state.gradient.is_some(), &p);
        ax::set_on(t, state.gradient.is_some());
        g.setContentTintColor(Some(glyph));
        title.setTextColor(Some(ink));
        sub.setTextColor(Some(ink));
        sub.setAlphaValue(0.75);
        let where_ = match state.gradient {
            None | Some(Edge::None) => "Off · blur the whole screen",
            Some(Edge::Bottom) => "Deepest at the bottom",
            Some(Edge::Top) => "Deepest at the top",
            Some(Edge::Left) => "Deepest at the left",
            Some(Edge::Right) => "Deepest at the right",
        };
        sub.setStringValue(&NSString::from_str(where_));
        t.setAccessibilityHelp(Some(&NSString::from_str(where_)));

        self.more_button.setContentTintColor(Some(&p.ink));
        self.hint.setStringValue(&NSString::from_str(state.toggle_hint.as_deref().unwrap_or("")));
        // The hint's symbols read badly; the Blur switch says the shortcut.
        ax::decorative(&self.hint);
        let mut help = format!("Blur level {} percent.", state.blur);
        if let Some(hint) = &state.toggle_hint {
            help.push_str(&format!(" {} turns it on or off.", ax::spoken_shortcut(hint)));
        }
        self.iris.button.setAccessibilityHelp(Some(&NSString::from_str(&help)));
        self.hint.setTextColor(Some(&p.sub));

        CATransaction::commit();
        self.shown = Some(state.clone());
        self.look = Some(look);
    }
}

fn amber_dark() -> Retained<NSColor> {
    ns(0.1, 0.08, 0.03, 1.0)
}

impl Iris {
    fn new(mtm: MainThreadMarker, frame: NSRect, target: &Target) -> Self {
        let button = tile(mtm, frame, target, sel!(power:), "Blur");
        let size = frame.size.width;
        let root = button.layer().expect("layer-backed");
        root.setBorderWidth(0.0);
        let bounds = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(size, size));
        let ring = 5.0;
        // A circle that starts at the top and runs clockwise on screen
        // (layers in this flipped view have y growing downwards).
        let circle = |inset: CGFloat| {
            let path = CGMutablePath::new();
            let c = size / 2.0;
            let half = std::f64::consts::FRAC_PI_2;
            unsafe { CGMutablePath::add_arc(Some(&path), std::ptr::null(), c, c, c - inset, -half, 3.0 * half, false) };
            path
        };

        let rest = CAShapeLayer::new();
        rest.setFrame(bounds);
        rest.setPath(Some(&circle(ring / 2.0)));
        rest.setLineWidth(ring);
        rest.setFillColor(None);

        // The iris colours, round the ring.
        let colours = CAGradientLayer::new();
        colours.setFrame(bounds);
        colours.setType(unsafe { kCAGradientLayerConic });
        colours.setStartPoint(CGPoint::new(0.5, 0.5));
        colours.setEndPoint(CGPoint::new(0.5, 0.0));
        let stops: Vec<CFRetained<CGColor>> = [0xffe27a, 0xffb22b, 0xff5a1f, 0xe5262a, 0x16b97a, 0x0fa3c9, 0x2457d6, 0xffe27a]
            .iter()
            .map(|h| rgba(((h >> 16) & 255) as f64 / 255.0, ((h >> 8) & 255) as f64 / 255.0, (h & 255) as f64 / 255.0, 1.0))
            .collect();
        let objects: Vec<&AnyObject> = stops.iter().map(|c| unsafe { &*(CFRetained::as_ptr(c).as_ptr() as *const AnyObject) }).collect();
        unsafe { colours.setColors(Some(&NSArray::from_slice(&objects))) };
        // The mask draws the ring from the top, clockwise, as far as the
        // blur level.
        let mask = CAShapeLayer::new();
        mask.setFrame(bounds);
        mask.setPath(Some(&circle(ring / 2.0)));
        mask.setLineWidth(ring);
        mask.setFillColor(None);
        mask.setStrokeColor(Some(&rgba(0.0, 0.0, 0.0, 1.0)));
        mask.setStrokeStart(0.0);
        unsafe { colours.setMask(Some(&mask)) };

        let pupil = CALayer::new();
        let inset = ring + 3.0;
        pupil.setFrame(CGRect::new(CGPoint::new(inset, inset), CGSize::new(size - 2.0 * inset, size - 2.0 * inset)));
        pupil.setCornerRadius((size - 2.0 * inset) / 2.0);

        root.addSublayer(&rest);
        root.addSublayer(&colours);
        root.addSublayer(&pupil);

        let glyph = symbol(mtm, "power", 18.0);
        glyph.setFrame(rect((size - 24.0) / 2.0, (size - 24.0) / 2.0, 24.0, 24.0));
        button.addSubview(&glyph);
        Self { button, colours, mask, rest, pupil, glyph }
    }

    fn show(&self, on: bool, blur: i64, p: &Palette) {
        let root = self.button.layer().expect("layer-backed");
        root.setBackgroundColor(None);
        self.rest.setStrokeColor(Some(&p.ring_rest));
        self.colours.setHidden(!on);
        self.mask.setStrokeEnd((blur.clamp(0, 100) as f64 / 100.0).max(0.02));
        if on {
            self.pupil.setBackgroundColor(Some(&rgba(0.027, 0.024, 0.047, 1.0)));
            self.glyph.setContentTintColor(Some(&ns(1.0, 1.0, 1.0, 1.0)));
            root.setShadowColor(Some(&rgba(1.0, 0.55, 0.16, 1.0)));
            root.setShadowOpacity(0.45);
            root.setShadowRadius(11.0);
            root.setShadowOffset(CGSize::new(0.0, 0.0));
        } else {
            self.pupil.setBackgroundColor(Some(&p.tile));
            self.glyph.setContentTintColor(Some(&p.ink));
            root.setShadowOpacity(0.0);
        }
        ax::set_on(&self.button, on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The titles of the two half-width switches fit their tiles, so
    /// neither is cut short with an ellipsis.
    #[test]
    fn the_half_width_switches_titles_fit() {
        let font = NSFont::systemFontOfSize_weight(HALF_TITLE_SIZE, unsafe { NSFontWeightSemibold });
        // `NSFontAttributeName` is the string "NSFont".
        let attributes: Retained<NSObject> = unsafe { msg_send![objc2::class!(NSDictionary), dictionaryWithObject: &*font, forKey: ns_string!("NSFont")] };
        let half = (INNER - GAP) / 2.0;
        // A label keeps 2 points clear of its text at each end.
        let room = half - HALF_TITLE_X - HALF_TITLE_PAD - 4.0;
        for title in HALF_TITLES {
            let size: NSSize = unsafe { msg_send![&*NSString::from_str(title), sizeWithAttributes: &*attributes] };
            println!("{title}: {:.1} of {room:.1}", size.width);
            assert!(size.width <= room, "\"{title}\" is {:.1} points wide; the tile has room for {room:.1}", size.width);
        }
    }

    /// So does the Hide Part of This Window tile's, beside its count; and
    /// the count's room holds the longest shortcut and a three-figure count.
    #[test]
    fn the_hide_part_tiles_title_fits() {
        let width = |text: &str, weight: CGFloat| -> CGFloat {
            let font = NSFont::systemFontOfSize_weight(13.0, weight);
            let attributes: Retained<NSObject> = unsafe { msg_send![objc2::class!(NSDictionary), dictionaryWithObject: &*font, forKey: ns_string!("NSFont")] };
            let size: NSSize = unsafe { msg_send![&*NSString::from_str(text), sizeWithAttributes: &*attributes] };
            size.width
        };
        // A label keeps 2 points clear of its text at each end.
        let room = INNER - HIDE_TITLE_X - 14.0 - HIDE_COUNT_WIDTH - 4.0 - 4.0;
        let title = width(HIDE_TITLE, unsafe { NSFontWeightSemibold });
        println!("{HIDE_TITLE}: {title:.1} of {room:.1}");
        assert!(title <= room, "the title is {title:.1} points wide; the tile has room for {room:.1}");
        for count in ["⌃⌥⇧⌘F12", "120 hidden"] {
            let w = width(count, unsafe { NSFontWeightRegular });
            println!("{count}: {w:.1} of {:.1}", HIDE_COUNT_WIDTH - 4.0);
            assert!(w <= HIDE_COUNT_WIDTH - 4.0, "\"{count}\" is {w:.1} points wide");
        }
    }
}
