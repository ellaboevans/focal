//! "More settings": every option, in the panel's glass, scrolling under a
//! header with a back arrow. Controls are built once and updated in place,
//! so a redraw never interrupts a drag. Only the ignored-apps, app-groups
//! and pinned-windows cards are rebuilt, when their lists change.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, Message, msg_send, sel};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSFontWeightRegular, NSFontWeightSemibold, NSImageView, NSPopUpButton,
    NSAccessibility, NSFont, NSFontWeightMedium, NSScrollView, NSScrollerStyle, NSSwitch, NSTextAlignment, NSTextField, NSView, NSWorkspace,
};
use objc2_core_foundation::{CGFloat, CGSize};
use objc2_foundation::{NSBundle, NSRect, NSString, NSTimer, ns_string};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use focal_core::color::{PRESETS, parse_tint};
use focal_core::hotkey::parse_hotkey;
use focal_core::looks::Entry;
use focal_core::settings::{BlurOn, ClickAction, DisplayMode, Edge, Group, Reveal, ScreenCorner, Settings, Texture};
use focal_core::plan::{Capture, Privacy};

use super::{BrowserNote, Content, LockPanel, Palette, PhonePanel, Pinned, ScreenRow, Section, Slider, Target, Tile, accent, ax, ease, label, rect, rgba, symbol, ticker, tile};

/// A setting with a switch, slider or segmented control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    BlurFree,
    DarkLook,
    TintOpacity,
    Mono,
    Opacity,
    Fade,
    Edge,
    Reach,
    Softness,
    Texture,
    TextureStrength,
    BlurOn,
    FocusedOnly,
    AppWide,
    AppStrip,
    ShowInCaptures,
    CheckForUpdates,
    Shake,
    Peek,
    Sensitivity,
    CornerPeek,
    RevealDesktop,
    FileDrag,
    Reveal,
    StartEnabled,
    LaunchAtLogin,
    ClickMenu,
    /// Focus sessions (ADR-043): the sound at the end, and the minutes by
    /// the menu-bar icon.
    FocusSound,
    FocusMinutes,
    /// The onlooker guard (ADR-044, experimental): on or off, faces
    /// looking only, only on battery, frames before hiding, and seconds
    /// before showing again.
    OnlookerGuard,
    GuardLooking,
    GuardBattery,
    GuardFrames,
    GuardClear,
}

enum Kind {
    Switch,
    /// Range and how the value reads.
    Slider(i64, i64, fn(i64) -> String),
    Segments(&'static [&'static str]),
}

struct Row {
    field: Field,
    title: &'static str,
    detail: Option<&'static str>,
    kind: Kind,
}

const BLUR_ON: [BlurOn; 3] = [BlurOn::All, BlurOn::Active, BlurOn::Chosen];
const EDGES: [Edge; 5] = [Edge::None, Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];
const TEXTURES: [Texture; 4] = [Texture::None, Texture::Grain, Texture::Frost, Texture::Mist];
const CORNERS: [ScreenCorner; 5] =
    [ScreenCorner::Off, ScreenCorner::TopLeft, ScreenCorner::TopRight, ScreenCorner::BottomLeft, ScreenCorner::BottomRight];

/// The capture switch's caption (ADR-027): what screenshots, recordings
/// and screen shares get, and what keeps the blur in them against the
/// setting. A test checks each fits its row.
/// The row's title is short, to fit; VoiceOver says the setting in full.
const CAPTURE_TITLE: &str = "Show in recordings and shares";
const CAPTURE_SPOKEN: &str = "Show the blur in recordings and shares";
const CAPTURE_SHOWN: &str = "Screenshots and shares see it too";
const CAPTURE_HIDDEN: &str = "They see the screen without it";
const CAPTURE_KEPT_PRESENTING: &str = "Presenter Mode keeps it in them";
const CAPTURE_KEPT_CURTAIN: &str = "Hide Everything keeps it in them";
const CAPTURE_KEPT_LOCK: &str = "Guest Lock keeps it in them";

/// The capture switch's caption for `capture`.
fn capture_caption(capture: Capture) -> &'static str {
    match capture {
        Capture::Shown => CAPTURE_SHOWN,
        Capture::Hidden => CAPTURE_HIDDEN,
        Capture::Kept(Privacy::Presenting) => CAPTURE_KEPT_PRESENTING,
        Capture::Kept(Privacy::Curtain) => CAPTURE_KEPT_CURTAIN,
        Capture::Kept(Privacy::GuestLock) => CAPTURE_KEPT_LOCK,
    }
}

/// The dark-look switch's caption: which look the panel is editing.
const DARK_LOOK_SHARED: &str = "Light and dark mode share this look";
const DARK_LOOK_DARK: &str = "Editing the dark mode look";
const DARK_LOOK_LIGHT: &str = "Editing the light mode look";

/// Corner Peek's caption, and its warning when macOS has a Hot Corner there.
const CORNER_HINT: &str = "Push the pointer into the corner to peek";
const CORNER_TAKEN: &str = "A macOS Hot Corner is set here too";

/// What VoiceOver says for a choice drawn as an arrow.
fn spoken_choice(text: &str) -> &str {
    match text {
        "↖" => "Top left",
        "↗" => "Top right",
        "↙" => "Bottom left",
        "↘" => "Bottom right",
        _ => text,
    }
}

fn percent(v: i64) -> String {
    format!("{v}%")
}
fn plain(v: i64) -> String {
    v.to_string()
}
fn seconds(v: i64) -> String {
    format!("{:.2} s", v as f64 / 1000.0)
}

/// Every row, by tag: a control's tag is its index here.
const ROWS: [Row; 34] = [
    Row { field: Field::BlurFree, title: "Blur-free", detail: Some("Tint and monochrome only, no blur"), kind: Kind::Switch },
    Row { field: Field::TintOpacity, title: "Tint", detail: None, kind: Kind::Slider(0, 100, percent) },
    Row { field: Field::Mono, title: "Monochrome", detail: None, kind: Kind::Slider(0, 100, percent) },
    Row { field: Field::Opacity, title: "Opacity", detail: None, kind: Kind::Slider(0, 100, percent) },
    Row { field: Field::Fade, title: "Fade", detail: None, kind: Kind::Slider(0, 1000, seconds) },
    Row { field: Field::DarkLook, title: "A look for dark mode", detail: Some(DARK_LOOK_SHARED), kind: Kind::Switch },
    Row { field: Field::Edge, title: "Deepest at", detail: None, kind: Kind::Segments(&["Off", "Top", "Bottom", "Left", "Right"]) },
    Row { field: Field::Reach, title: "Reach", detail: None, kind: Kind::Slider(0, 100, percent) },
    Row { field: Field::Softness, title: "Softness", detail: None, kind: Kind::Slider(0, 100, percent) },
    Row { field: Field::Texture, title: "Surface", detail: None, kind: Kind::Segments(&["None", "Grain", "Frost", "Mist"]) },
    Row { field: Field::TextureStrength, title: "Strength", detail: None, kind: Kind::Slider(0, 100, percent) },
    Row {
        field: Field::BlurOn,
        title: "Blur on",
        detail: None,
        kind: Kind::Segments(&["All screens", "Screen in use", "I choose"]),
    },
    Row {
        field: Field::FocusedOnly,
        title: "What stays sharp",
        detail: None,
        kind: Kind::Segments(&["One per display", "Focused only"]),
    },
    Row {
        field: Field::AppWide,
        title: "Every window of the app in use",
        detail: Some("Not just its front window"),
        kind: Kind::Switch,
    },
    Row {
        field: Field::AppStrip,
        title: "List the apps behind the blur",
        detail: Some("Click one on the blur to switch to it"),
        kind: Kind::Switch,
    },
    Row { field: Field::ShowInCaptures, title: CAPTURE_TITLE, detail: Some(CAPTURE_SHOWN), kind: Kind::Switch },
    Row { field: Field::Shake, title: "Shake to toggle", detail: Some("Shake the pointer to turn it on or off"), kind: Kind::Switch },
    Row { field: Field::Peek, title: "Hold ⇧ and shake to peek", detail: Some("See behind the blur while Shift is down"), kind: Kind::Switch },
    Row { field: Field::Sensitivity, title: "Sensitivity", detail: None, kind: Kind::Slider(1, 10, plain) },
    Row {
        field: Field::CornerPeek,
        title: "Corner Peek",
        detail: Some(CORNER_HINT),
        kind: Kind::Segments(&["Off", "↖", "↗", "↙", "↘"]),
    },
    Row {
        field: Field::RevealDesktop,
        title: "Click the desktop to see it",
        detail: Some("Clears the blur until you pick a window"),
        kind: Kind::Switch,
    },
    Row {
        field: Field::FileDrag,
        title: "Hide while dragging a file",
        detail: Some("So you can see where to drop it"),
        kind: Kind::Switch,
    },
    Row {
        field: Field::Reveal,
        title: "Turning on and off",
        detail: None,
        kind: Kind::Segments(&["Fade", "From the pointer"]),
    },
    Row { field: Field::StartEnabled, title: "Blur when Focal starts", detail: None, kind: Kind::Switch },
    Row { field: Field::LaunchAtLogin, title: "Launch at login", detail: None, kind: Kind::Switch },
    Row { field: Field::ClickMenu, title: "Clicking the menu-bar icon", detail: None, kind: Kind::Segments(&["Opens this panel", "Opens the menu"]) },
    Row {
        field: Field::CheckForUpdates,
        title: "Check for updates automatically",
        detail: Some("Once a day. Nothing installs until you click"),
        kind: Kind::Switch,
    },
    Row {
        field: Field::FocusSound,
        title: "A soft sound when the time is up",
        detail: Some("And a notification: Focus session done"),
        kind: Kind::Switch,
    },
    Row {
        field: Field::FocusMinutes,
        title: "Minutes left by the menu-bar icon",
        detail: Some("The ring round the icon shows it anyway"),
        kind: Kind::Switch,
    },
    // The guard's caption is its state, set in `update`.
    Row { field: Field::OnlookerGuard, title: "Onlooker guard", detail: Some("Off"), kind: Kind::Switch },
    Row { field: Field::GuardLooking, title: "Only faces looking at the screen", detail: Some("Not people walking past in profile"), kind: Kind::Switch },
    Row { field: Field::GuardBattery, title: "Only on battery power", detail: Some("Out and about, not at your desk"), kind: Kind::Switch },
    Row { field: Field::GuardFrames, title: "Frames in a row", detail: None, kind: Kind::Slider(1, 10, guard_frames) },
    Row { field: Field::GuardClear, title: "Shows again after", detail: None, kind: Kind::Slider(1, 60, whole_seconds) },
];

/// The Experimental card's explanation, above its switches.
const EXPERIMENTAL_NOTE: &str = "Still being tried out. The onlooker guard watches your Mac's built-in camera and hides everything, as Hide Everything does, while a second face is in view. It shows the screen again a few seconds after they've gone, or when you press Hide Everything's shortcut (then it rests a minute).\n\nIt asks for camera access when you turn it on, and the camera light stays on while it watches. Frames are looked at on this Mac, in memory, and never stored, sent or logged. It uses about a tenth of one core and some battery. It can't see anyone outside the camera's view, and can't tell who is who: the closest face counts as yours.";

/// The guard's "frames in a row", with how long that is.
fn guard_frames(v: i64) -> String {
    format!("{v} · {:.1} s", v as f64 / focal_core::onlooker::FPS)
}
fn whole_seconds(v: i64) -> String {
    format!("{v} s")
}

/// Sections of `ROWS`, by index range; `None` titles continue a card.
const SECTIONS: [(&str, std::ops::Range<usize>); 8] = [
    ("LOOK", 0..6),
    ("GRADIENT", 6..9),
    ("TEXTURE", 9..11),
    ("DISPLAYS", 11..16),
    ("GESTURES", 16..22),
    ("GENERAL", 22..27),
    ("FOCUS SESSIONS", 27..29),
    ("EXPERIMENTAL", 29..34),
];

pub fn field(tag: isize) -> Option<Field> {
    ROWS.get(usize::try_from(tag).ok()?).map(|r| r.field)
}

/// The value a control shows for `f`.
pub fn value(s: &Settings, f: Field) -> i64 {
    let b = |v: bool| i64::from(v);
    match f {
        Field::BlurFree => b(s.effect.blur_free),
        Field::DarkLook => b(s.general.dark_look),
        Field::TintOpacity => s.effect.tint_opacity,
        Field::Mono => s.effect.monochrome,
        Field::Opacity => s.effect.opacity,
        Field::Fade => s.effect.fade_ms,
        Field::Edge => EDGES.iter().position(|e| *e == s.gradient.edge).unwrap_or(0) as i64,
        Field::Reach => s.gradient.reach,
        Field::Softness => s.gradient.softness,
        Field::Texture => TEXTURES.iter().position(|t| *t == s.effect.texture).unwrap_or(0) as i64,
        Field::TextureStrength => s.effect.texture_strength,
        Field::BlurOn => BLUR_ON.iter().position(|o| *o == s.displays.blur_on).unwrap_or(0) as i64,
        Field::FocusedOnly => b(s.displays.mode == DisplayMode::Global),
        Field::AppWide => b(s.rules.app_wide),
        Field::AppStrip => b(s.general.app_strip),
        Field::ShowInCaptures => b(s.displays.show_in_captures),
        Field::CheckForUpdates => b(s.general.check_for_updates),
        Field::Shake => b(s.gestures.shake_toggle),
        Field::Peek => b(s.gestures.shake_peek),
        Field::Sensitivity => s.gestures.sensitivity,
        Field::CornerPeek => CORNERS.iter().position(|c| *c == s.gestures.corner_peek).unwrap_or(0) as i64,
        Field::RevealDesktop => b(s.gestures.reveal_desktop),
        Field::FileDrag => b(s.gestures.hide_on_file_drag),
        Field::Reveal => b(s.general.reveal == Reveal::Cursor),
        Field::StartEnabled => b(s.general.start_enabled),
        Field::LaunchAtLogin => b(s.general.launch_at_login),
        Field::ClickMenu => b(s.general.menu_bar_click == ClickAction::Menu),
        Field::FocusSound => b(s.focus.sound),
        Field::FocusMinutes => b(s.focus.menu_bar_minutes),
        Field::OnlookerGuard => b(s.experimental.onlooker_guard),
        Field::GuardLooking => b(s.onlooker_guard.only_looking),
        Field::GuardBattery => b(s.onlooker_guard.battery_only),
        Field::GuardFrames => s.onlooker_guard.frames,
        Field::GuardClear => s.onlooker_guard.clear_after,
    }
}

/// Set `f` to `v` (as `value` gives it).
pub fn apply(s: &mut Settings, f: Field, v: i64) {
    let on = v != 0;
    let pick = |n: usize| usize::try_from(v).unwrap_or(0).min(n - 1);
    match f {
        Field::BlurFree => s.effect.blur_free = on,
        Field::DarkLook => s.set_dark_look(on),
        Field::TintOpacity => s.effect.tint_opacity = v,
        Field::Mono => s.effect.monochrome = v,
        Field::Opacity => s.effect.opacity = v,
        Field::Fade => s.effect.fade_ms = v,
        Field::Edge => s.gradient.edge = EDGES[pick(EDGES.len())],
        Field::Reach => s.gradient.reach = v,
        Field::Softness => s.gradient.softness = v,
        Field::Texture => s.effect.texture = TEXTURES[pick(TEXTURES.len())],
        Field::TextureStrength => s.effect.texture_strength = v,
        Field::BlurOn => s.displays.blur_on = BLUR_ON[pick(BLUR_ON.len())],
        Field::FocusedOnly => s.displays.mode = if on { DisplayMode::Global } else { DisplayMode::PerScreen },
        Field::AppWide => s.rules.app_wide = on,
        Field::AppStrip => s.general.app_strip = on,
        Field::ShowInCaptures => s.displays.show_in_captures = on,
        Field::CheckForUpdates => s.general.check_for_updates = on,
        Field::Shake => s.gestures.shake_toggle = on,
        Field::Peek => s.gestures.shake_peek = on,
        Field::Sensitivity => s.gestures.sensitivity = v,
        Field::CornerPeek => s.gestures.corner_peek = CORNERS[pick(CORNERS.len())],
        Field::RevealDesktop => s.gestures.reveal_desktop = on,
        Field::FileDrag => s.gestures.hide_on_file_drag = on,
        Field::Reveal => s.general.reveal = if on { Reveal::Cursor } else { Reveal::Fade },
        Field::StartEnabled => s.general.start_enabled = on,
        Field::LaunchAtLogin => s.general.launch_at_login = on,
        Field::ClickMenu => s.general.menu_bar_click = if on { ClickAction::Menu } else { ClickAction::Toggle },
        Field::FocusSound => s.focus.sound = on,
        Field::FocusMinutes => s.focus.menu_bar_minutes = on,
        Field::OnlookerGuard => s.experimental.onlooker_guard = on,
        Field::GuardLooking => s.onlooker_guard.only_looking = on,
        Field::GuardBattery => s.onlooker_guard.battery_only = on,
        Field::GuardFrames => s.onlooker_guard.frames = v,
        Field::GuardClear => s.onlooker_guard.clear_after = v,
    }
}

/// Whether the About card shows "Edit as Text" and "Show Log" (in place
/// of "Follow on LinkedIn").
const SHOW_FILE_BUTTONS: bool = false;

/// The cards with a Reset chip, by index: LOOK, GRADIENT and TEXTURE.
const RESETTABLE: usize = 3;
/// How long a Reset chip waits for its second press, in seconds.
const RESET_WAIT: f64 = 3.0;

/// Put card `card`'s settings back to the defaults, and only that card's:
/// the blur level (on the quick panel) and the texture stay put for LOOK.
pub fn reset(s: &mut Settings, card: usize) {
    s.reset_card(card);
}

/// "graphite" as "Graphite".
fn capitalise(word: &str) -> String {
    let mut c = word.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A slider's shown value as VoiceOver should say it: "62%" as
/// "62 percent", "0.62 s" as "0.62 seconds".
fn spoken_value(text: &str) -> String {
    if let Some(n) = text.strip_suffix('%') {
        format!("{n} percent")
    } else if let Some(n) = text.strip_suffix(" s") {
        format!("{n} seconds")
    } else {
        text.to_string()
    }
}

/// Tint swatches: the accent, then the presets.
pub fn swatch_name(i: usize) -> Option<String> {
    if i == 0 {
        return Some("accent".into());
    }
    PRESETS.get(i - 1).map(|(name, _)| (*name).to_string())
}

pub const SHORTCUTS: [&str; 7] = [
    "Turn the blur on or off",
    "Ignore the app in front",
    "Open settings",
    "Pin the window in front",
    "Hide everything",
    "Presenter Mode on or off",
    "Hide part of a window",
];

pub fn shortcut_spec(s: &Settings, i: usize) -> &str {
    let h = &s.hotkeys;
    [&h.toggle, &h.ignore_app, &h.settings, &h.pin, &h.curtain, &h.present, &h.hide_part][i]
}

pub fn set_shortcut(s: &mut Settings, i: usize, spec: String) {
    let h = &mut s.hotkeys;
    *[&mut h.toggle, &mut h.ignore_app, &mut h.settings, &mut h.pin, &mut h.curtain, &mut h.present, &mut h.hide_part][i] = spec;
}

/// A group's title: its name, or its apps' names joined.
fn group_title(g: &Group) -> String {
    if !g.name.trim().is_empty() {
        return g.name.trim().to_string();
    }
    g.apps.iter().map(|id| app_name(id)).collect::<Vec<_>>().join(" + ")
}

/// Running regular apps other than Focal, as (bundle ID, name), by name.
pub fn running_apps() -> Vec<(String, String)> {
    let own = std::process::id() as i32;
    let mut apps: Vec<(String, String)> = NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|a| a.activationPolicy() == objc2_app_kit::NSApplicationActivationPolicy::Regular && a.processIdentifier() != own)
        .filter_map(|a| {
            let id = a.bundleIdentifier()?.to_string();
            let name = a.localizedName().map(|n| n.to_string()).unwrap_or_else(|| id.clone());
            Some((id, name))
        })
        .collect();
    apps.sort_by_key(|(_, name)| name.to_lowercase());
    apps.dedup_by(|a, b| a.0 == b.0);
    apps
}

/// Fill a pull-down with `title` (shown on the button) and `apps`.
fn fill_pull_down(popup: &NSPopUpButton, title: &str, apps: &[(String, String)]) {
    popup.removeAllItems();
    popup.addItemWithTitle(&NSString::from_str(title));
    for (_, name) in apps {
        popup.addItemWithTitle(&NSString::from_str(name));
    }
}

/// The tag of app `j`'s Remove button in group `g`.
pub fn group_app_tag(g: usize, j: usize) -> isize {
    (g * 1000 + j) as isize
}

fn shortcut_text(spec: &str) -> String {
    match parse_hotkey(spec) {
        Ok(Some(hk)) => hk.to_string(),
        Ok(None) => "None".into(),
        Err(_) => "Invalid".into(),
    }
}

/// The display name of an installed app, from its bundle ID.
pub fn app_name(id: &str) -> String {
    let named = || {
        let url = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
        let bundle = NSBundle::bundleWithURL(&url)?;
        for key in [ns_string!("CFBundleDisplayName"), ns_string!("CFBundleName")] {
            if let Some(v) = bundle.objectForInfoDictionaryKey(key).and_then(|v| v.downcast::<NSString>().ok()) {
                return Some(v.to_string());
            }
        }
        url.URLByDeletingPathExtension()?.lastPathComponent().map(|s| s.to_string())
    };
    named().unwrap_or_else(|| id.rsplit('.').next().unwrap_or(id).to_string())
}

pub fn app_icon(id: &str) -> Option<Retained<objc2_app_kit::NSImage>> {
    let ws = NSWorkspace::sharedWorkspace();
    let url = ws.URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
    let path = url.path()?;
    Some(ws.iconForFile(&path))
}

/// What the Guest Lock card says about a browser among the windows to
/// lock, and whether it offers a Guest window.
fn browser_note(b: &BrowserNote, waiting: bool) -> (String, bool) {
    let risk = format!("In your own {} window, a guest can open a new tab and reach every site you're signed in to.", b.name);
    match (b.guest, waiting) {
        (true, true) => (format!("{risk} Waiting for the Guest window to open…"), false),
        (true, false) => (format!("{risk} A Guest window has none of your accounts and is deleted when closed."), true),
        (false, _) if b.name == "Safari" => (format!("{risk} Lock a window of a Safari profile with no saved logins instead."), false),
        (false, _) => (format!("{risk} Lock a window of a profile with no saved logins instead."), false),
    }
}

/// The time-limit choice for `minutes`, if it is one of them.
fn time_limit_choice(minutes: i64) -> Option<usize> {
    TIME_LIMITS.iter().position(|m| *m == minutes)
}

/// The choice nearest `minutes`, for a limit set by hand.
fn nearest_time_limit(minutes: i64) -> usize {
    (0..TIME_LIMITS.len()).min_by_key(|&i| (TIME_LIMITS[i] - minutes).abs()).unwrap_or(0)
}

const W: CGFloat = super::WIDTH;
const PAD: CGFloat = super::PAD;
/// Inside a card.
const CARD_PAD: CGFloat = 14.0;
const CARD_W: CGFloat = W - 2.0 * PAD;
const ROW_W: CGFloat = CARD_W - 2.0 * CARD_PAD;
pub const HEADER: CGFloat = 54.0;

/// The Guest Lock card's time limits, in minutes (0: none).
pub const TIME_LIMITS: [i64; 4] = [0, 30, 60, 120];
const TIME_LIMIT_NAMES: [&str; 4] = ["Off", "30 min", "1 hour", "2 hours"];

enum Control {
    Switch(Retained<NSSwitch>),
    Slider(Retained<Slider>, Retained<NSTextField>, fn(i64) -> String),
    Segments(Segments),
}

/// A choice of a few: a soft well with a raised thumb that glides to the
/// chosen label, like the quick panel's texture tiles.
struct Segments {
    track: Retained<NSView>,
    thumb: Retained<NSView>,
    labels: Vec<Retained<NSTextField>>,
    chosen: Cell<Option<usize>>,
    glide: RefCell<Option<Retained<NSTimer>>>,
}

/// The gap between the well's edge and the thumb.
const INSET: CGFloat = 3.0;

impl Segments {
    /// For row `row`, `width` by `height`; choices act through `segment:`.
    fn new(mtm: MainThreadMarker, title: &str, choices: &[&str], row: usize, target: &Target, width: CGFloat, height: CGFloat) -> Self {
        Self::with_action(mtm, title, choices, target, width, height, sel!(segment:), row * 100)
    }

    /// The same, acting through `action`, each choice tagged `base` + its place.
    #[allow(clippy::too_many_arguments)] // one constructor, two callers; a struct would only rename these
    fn with_action(
        mtm: MainThreadMarker,
        title: &str,
        choices: &[&str],
        target: &Target,
        width: CGFloat,
        height: CGFloat,
        action: objc2::runtime::Sel,
        base: usize,
    ) -> Self {
        let track = NSView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, width, height));
        track.setWantsLayer(true);
        if let Some(layer) = track.layer() {
            layer.setCornerRadius(height / 2.0);
        }
        let thumb = NSView::initWithFrame(mtm.alloc(), rect(INSET, INSET, 10.0, height - 2.0 * INSET));
        thumb.setWantsLayer(true);
        if let Some(layer) = thumb.layer() {
            layer.setCornerRadius((height - 2.0 * INSET) / 2.0);
            layer.setShadowOpacity(0.18);
            layer.setShadowRadius(3.0);
            layer.setShadowOffset(CGSize::new(0.0, -1.0));
        }
        track.addSubview(&thumb);
        let n = choices.len();
        let w = (width - 2.0 * INSET) / n as CGFloat;
        let mut labels = Vec::new();
        for (j, text) in choices.iter().enumerate() {
            let l = label(mtm, text, 12.0, unsafe { NSFontWeightMedium });
            l.setAlignment(NSTextAlignment::Center);
            ax::decorative(&l);
            l.setFrame(rect(INSET + j as CGFloat * w + 1.0, (height - 16.0) / 2.0, w - 2.0, 16.0));
            track.addSubview(&l);
            labels.push(l);
        }
        // Clear buttons over the labels take the clicks (and speak the
        // choice to VoiceOver).
        for (j, text) in choices.iter().enumerate() {
            let b = tile(mtm, rect(INSET + j as CGFloat * w, 0.0, w, height), target, action, text);
            b.setTag((base + j) as isize);
            ax::radio(&b, spoken_choice(text));
            if let Some(layer) = b.layer() {
                layer.setBorderWidth(0.0);
            }
            track.addSubview(&b);
        }
        ax::decorative(&thumb);
        // VoiceOver: "Deepest at, radio group", then each choice.
        ax::radio_group(&track, title);
        Self { track, thumb, labels, chosen: Cell::new(None), glide: RefCell::new(None) }
    }

    /// The clear buttons over the choices, tagged with their choice.
    fn buttons(&self) -> Vec<Retained<NSView>> {
        self.track.subviews().iter().filter(|v| v.downcast_ref::<Tile>().is_some()).collect()
    }

    fn slot(&self, j: usize) -> NSRect {
        let f = self.track.frame();
        let w = (f.size.width - 2.0 * INSET) / self.labels.len() as CGFloat;
        rect(INSET + j as CGFloat * w, INSET, w, f.size.height - 2.0 * INSET)
    }

    fn paint(&self, p: &Palette) {
        if let Some(layer) = self.track.layer() {
            layer.setBackgroundColor(Some(&p.track));
        }
        if let Some(layer) = self.thumb.layer() {
            layer.setBackgroundColor(Some(&p.selected));
        }
    }

    /// Show choice `j`, gliding the thumb there if another was showing.
    /// Each label takes the chosen colour as the thumb passes under it.
    fn choose(&self, j: usize, p: &Palette) {
        let j = j.min(self.labels.len().saturating_sub(1));
        for b in self.buttons() {
            ax::set_on(&b, b.tag() % 100 == j as isize);
        }
        let before = self.chosen.replace(Some(j));
        // Already gliding there: a redraw mid-way leaves it be.
        let gliding = self.glide.borrow().as_ref().is_some_and(|t| t.isValid());
        if before == Some(j) && gliding {
            return;
        }
        if let Some(t) = self.glide.borrow_mut().take() {
            t.invalidate();
        }
        let to = self.slot(j);
        let slots: Vec<NSRect> = (0..self.labels.len()).map(|k| self.slot(k)).collect();
        let labels = self.labels.clone();
        let (sub, ink) = (p.sub.clone(), p.selected_ink.clone());
        let shade = move |thumb: NSRect| {
            for (l, slot) in labels.iter().zip(&slots) {
                let left = thumb.origin.x.max(slot.origin.x);
                let right = (thumb.origin.x + thumb.size.width).min(slot.origin.x + slot.size.width);
                let under = ((right - left) / slot.size.width).clamp(0.0, 1.0);
                let colour = sub.blendedColorWithFraction_ofColor(under, &ink).unwrap_or_else(|| sub.clone());
                l.setTextColor(Some(&colour));
                let weight = unsafe { if under > 0.5 { NSFontWeightSemibold } else { NSFontWeightMedium } };
                l.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, weight)));
            }
        };
        let showing = before.is_some_and(|b| b != j) && self.track.window().is_some_and(|w| w.isVisible()) && !ax::reduce_motion();
        if !showing {
            self.thumb.setFrame(to);
            shade(to);
            return;
        }
        let from = self.thumb.frame();
        let thumb = self.thumb.clone();
        let timer = ticker(0.26, move |t| {
            let e = ease(t.clamp(0.0, 1.0));
            let x = from.origin.x + (to.origin.x - from.origin.x) * e;
            let w = from.size.width + (to.size.width - from.size.width) * e;
            let f = rect(x, to.origin.y, w, to.size.height);
            thumb.setFrame(f);
            shade(f);
            t >= 1.0
        });
        *self.glide.borrow_mut() = Some(timer);
    }
}

/// A card: its view and how tall it is.
struct Card {
    view: Retained<NSView>,
    title: Retained<NSTextField>,
}

pub struct More {
    mtm: MainThreadMarker,
    pub view: Retained<NSView>,
    scroll: Retained<NSScrollView>,
    doc: Retained<Content>,
    header_title: Retained<NSTextField>,
    header_sub: Retained<NSTextField>,
    back: Retained<Tile>,
    back_icon: Retained<NSImageView>,
    controls: Vec<Control>,
    cards: Vec<Card>,
    inks: Vec<Retained<NSTextField>>,
    subs: Vec<Retained<NSTextField>>,
    icons: Vec<Retained<NSImageView>>,
    chips: Vec<Retained<Tile>>,
    swatches: Vec<Retained<Tile>>,
    hex: Retained<NSTextField>,
    keys: Vec<(Retained<Tile>, Retained<NSTextField>)>,
    edit_file: (Retained<Tile>, Retained<NSTextField>),
    show_log: (Retained<Tile>, Retained<NSTextField>),
    /// The Reset chips beside the first cards' titles.
    resets: Vec<(Retained<Tile>, Retained<NSTextField>)>,
    /// The card whose Reset is asking to be pressed again, and the timer
    /// that stops it asking.
    armed: Rc<Cell<Option<usize>>>,
    disarm_timer: RefCell<Option<Retained<NSTimer>>>,
    /// The chips' resting text colour, for the palette in use.
    reset_ink: Rc<RefCell<Option<Retained<objc2_app_kit::NSColor>>>>,
    /// The saved-looks card is rebuilt when the looks change.
    looks_card: Card,
    looks_shown: Option<LooksShown>,
    look_rows: Vec<Retained<NSView>>,
    /// Each look's name field, by the look's place in the list (none for
    /// a built-in look: its name can't be changed).
    look_fields: Vec<Option<Retained<NSTextField>>>,
    /// The looks' names, as listed.
    pub look_names: Vec<String>,
    /// The look showing its shortcut and buttons, if any.
    pub open_look: Option<usize>,
    /// "Save Current Look…" was pressed: a name is being asked for.
    pub naming_look: bool,
    new_look_field: Option<Retained<NSTextField>>,
    /// Why the last name couldn't be used, shown under the field.
    pub look_error: Option<String>,
    /// The ignored-apps card is rebuilt when the list changes.
    ignored_card: Card,
    ignored_shown: Option<Vec<String>>,
    ignored_rows: Vec<Retained<NSView>>,
    /// "I choose": the connected screens, each with a switch, in a list
    /// that opens inside Displays right under "Blur on".
    screens_well: Retained<NSView>,
    screens_shape: Retained<objc2_quartz_core::CAShapeLayer>,
    screens_shown: Option<(Vec<ScreenRow>, Vec<String>, bool)>,
    screen_rows: Vec<Retained<NSView>>,
    /// Displays as built: its height, where the list opens (down from the
    /// card's top), and the frames of what sits above that.
    displays_h: CGFloat,
    screens_slot: CGFloat,
    displays_above: Vec<(Retained<NSView>, NSRect)>,
    add_app: Retained<NSPopUpButton>,
    /// Bundle IDs behind the "Add a running app" items, after the title.
    pub running: Vec<String>,
    /// The app-groups card is rebuilt when the groups or running apps change.
    groups_card: Card,
    groups_shown: Option<(Vec<Group>, Vec<String>, Option<usize>)>,
    group_rows: Vec<Retained<NSView>>,
    /// Each group's name field, in order.
    name_fields: Vec<Retained<NSTextField>>,
    /// The group showing its apps and buttons, if any.
    pub open_group: Option<usize>,
    /// The pinned-windows card is rebuilt when the pins change.
    pins_card: Card,
    pins_shown: Option<(Vec<Pinned>, String)>,
    pin_rows: Vec<Retained<NSView>>,
    /// The hidden-parts card (`focal_core::hidden`) is rebuilt when the
    /// parts or "Show outlines" change.
    hidden_card: Card,
    hidden_shown: Option<(Vec<(String, usize)>, bool)>,
    hidden_rows: Vec<Retained<NSView>>,
    /// The Guest Lock card (ADR-038) is rebuilt when its state changes;
    /// its two choices are kept, so their thumbs can glide.
    lock_card: Card,
    lock_shown: Option<LockPanel>,
    lock_rows: Vec<Retained<NSView>>,
    lock_strength: Segments,
    lock_time: Segments,
    /// "Add a window…": the window menu drops from it.
    pub lock_picker: Option<Retained<Tile>>,
    /// The Presenter Mode card: a shortcut to run as presenting starts,
    /// and one for when it ends. Built once; the fields show the settings.
    presenter_card: Card,
    presenter_fields: [Retained<NSTextField>; 2],
    /// The phone card (ADR-037) is rebuilt when the phone remote changes.
    phone_card: Card,
    phone_shown: Option<PhonePanel>,
    phone_rows: Vec<Retained<NSView>>,
    /// "Pin a window…": the window menu drops from it.
    pub picker: Option<Retained<Tile>>,
    /// Bundle IDs behind each group's "Add an app" items, after the title.
    pub group_choices: Vec<Vec<String>>,
    /// Bundle IDs behind the "New group with" items, after the title.
    pub new_group_choices: Vec<String>,
    recording: Option<usize>,
    target: Retained<Target>,
    /// The look last painted: dark mode, more contrast.
    palette_look: Option<(bool, bool)>,
    /// The Blur-free row's caption, which says why the switch is locked on
    /// while Reduce Transparency is on.
    blur_free_detail: Option<Retained<NSTextField>>,
    /// The capture switch's caption, and the state it last said.
    capture_detail: Option<Retained<NSTextField>>,
    capture_shown: Option<Capture>,
    /// The onlooker guard switch's caption, and the state it last said.
    guard_detail: Option<Retained<NSTextField>>,
    guard_shown: Option<String>,
    /// Whether the blur could be drawn when the Blur-free row was last shown.
    blur_unavailable: Option<bool>,
    /// Corner Peek's caption, which warns of a clashing macOS Hot Corner.
    corner_detail: Option<Retained<NSTextField>>,
    /// The corner and whether it clashed, when the caption was last set.
    corner_shown: Option<(ScreenCorner, bool)>,
    /// The dark-look switch's caption, and the text it shows.
    dark_look_detail: Option<Retained<NSTextField>>,
    dark_look_shown: Option<&'static str>,
}

/// What the saved-looks card last showed: the looks, the open one, whether
/// a name is being asked for and why the last was refused, and the
/// shortcut being recorded.
type LooksShown = (Vec<Entry>, Option<usize>, bool, Option<String>, Option<usize>);

/// The Blur-free caption while macOS draws no blur (ADR-032).
const BLUR_FREE_FORCED: &str = "On while Reduce Transparency is on";

/// Views and their frames within a row.
type Placed = Vec<(Retained<NSView>, objc2_foundation::NSRect)>;

fn as_view(v: &impl AsRef<NSView>) -> Retained<NSView> {
    v.as_ref().retain()
}

fn add(parent: &NSView, views: &[&NSView]) {
    for v in views {
        parent.addSubview(v);
    }
}

fn small_button(mtm: MainThreadMarker, frame: objc2_foundation::NSRect, text: &str, target: &Target, action: objc2::runtime::Sel) -> (Retained<Tile>, Retained<NSTextField>) {
    let t = tile(mtm, frame, target, action, text);
    let l = label(mtm, text, 12.0, unsafe { NSFontWeightSemibold });
    l.setAlignment(NSTextAlignment::Center);
    l.setFrame(rect(0.0, (frame.size.height - 16.0) / 2.0, frame.size.width, 16.0));
    ax::decorative(&l);
    t.addSubview(&l);
    (t, l)
}

impl More {
    pub fn new(mtm: MainThreadMarker, height: CGFloat, target: &Target) -> Self {
        let view = NSView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, W, height));
        let flipped: Retained<Content> =
            unsafe { msg_send![super(mtm.alloc::<Content>().set_ivars(())), initWithFrame: rect(0.0, 0.0, W, HEADER)] };

        // Header: back arrow and title, fixed above the scrolling cards.
        let back = tile(mtm, rect(PAD, 12.0, 32.0, 32.0), target, sel!(back:), "Back to the quick panel");
        let back_icon = symbol(mtm, "chevron.left", 13.0);
        back_icon.setFrame(rect(8.0, 8.0, 16.0, 16.0));
        back.addSubview(&back_icon);
        let header_title = label(mtm, "Settings", 17.0, unsafe { NSFontWeightSemibold });
        header_title.setFrame(rect(PAD + 44.0, 18.0, 120.0, 22.0));
        let header_sub = label(mtm, "Changes apply at once", 12.0, unsafe { NSFontWeightRegular });
        header_sub.setAlignment(NSTextAlignment::Right);
        header_sub.setFrame(rect(W - PAD - 160.0, 21.0, 156.0, 17.0));
        add(&flipped, &[&back, &header_title, &header_sub]);

        // `view` is not flipped: the header sits at its top.
        flipped.setFrame(rect(0.0, height - HEADER, W, HEADER));
        view.addSubview(&flipped);

        let scroll = NSScrollView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, W, height - HEADER));
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setScrollerStyle(NSScrollerStyle::Overlay);
        let doc: Retained<Content> =
            unsafe { msg_send![super(mtm.alloc::<Content>().set_ivars(())), initWithFrame: rect(0.0, 0.0, W, 100.0)] };
        scroll.setDocumentView(Some(&doc));
        view.addSubview(&scroll);

        let mut inks = vec![header_title.clone()];
        let mut subs = vec![header_sub.clone()];
        let mut blur_free_detail = None;
        let mut capture_detail = None;
        let mut guard_detail = None;
        let mut corner_detail = None;
        let mut dark_look_detail = None;
        let mut icons = vec![];
        let mut chips = vec![back.clone()];
        let mut controls = Vec::new();
        let mut cards = Vec::new();

        let new_card = |title: &str| {
            let v = NSView::initWithFrame(mtm.alloc(), rect(PAD, 0.0, CARD_W, 10.0));
            v.setWantsLayer(true);
            if let Some(layer) = v.layer() {
                layer.setCornerRadius(22.0);
                layer.setBorderWidth(1.0);
            }
            let t = label(mtm, title, 11.0, unsafe { NSFontWeightSemibold });
            Card { view: v, title: t }
        };

        let mut swatches = Vec::new();
        let hex = NSTextField::initWithFrame(mtm.alloc(), rect(0.0, 0.0, 96.0, 24.0));
        hex.setAccessibilityLabel(Some(ns_string!("Custom tint colour, as a hex code")));
        let mut resets = Vec::new();
        // The "I choose" list: filled in `show_screens`, placed in Displays.
        let screens_well = NSView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, ROW_W, 10.0));
        screens_well.setWantsLayer(true);
        let screens_shape = objc2_quartz_core::CAShapeLayer::new();
        if let Some(layer) = screens_well.layer() {
            layer.addSublayer(&screens_shape);
        }
        screens_well.setHidden(true);
        screens_well.setAccessibilityElement(true);
        unsafe { screens_well.setAccessibilityRole(Some(objc2_app_kit::NSAccessibilityGroupRole)) };
        screens_well.setAccessibilityLabel(Some(ns_string!("Screens to blur")));
        let (mut displays_h, mut screens_slot, mut displays_above) = (0.0, 0.0, Vec::new());
        for (ci, (title, range)) in SECTIONS.into_iter().enumerate() {
            let card = new_card(title);
            if ci < RESETTABLE {
                let (t, l) = small_button(mtm, rect(0.0, 0.0, 64.0, 22.0), "Reset", target, sel!(reset:));
                t.setTag(ci as isize);
                t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Reset {}", title.to_lowercase()))));
                l.setFont(Some(&NSFont::systemFontOfSize_weight(11.0, unsafe { NSFontWeightSemibold })));
                resets.push((t, l));
            }
            // Rows are placed top-down; the card is not flipped, so they
            // are placed once its height is known.
            let mut placed: Vec<(CGFloat, Placed)> = Vec::new();
            let mut y = CARD_PAD;
            let mut put = |h: CGFloat, items: Placed, y: &mut CGFloat| {
                placed.push((*y, items));
                *y += h + 10.0;
            };
            if title == "LOOK" {
                // Tint colour: swatches and a custom value.
                let l = label(mtm, "Tint colour", 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                inks.push(l.clone());
                let mut items: Placed = vec![(as_view(&l), rect(0.0, 0.0, ROW_W, 19.0))];
                let n = PRESETS.len() + 1;
                let size = 22.0;
                let gap = (ROW_W - size * n as CGFloat) / (n as CGFloat - 1.0);
                for i in 0..n {
                    let name = swatch_name(i).unwrap_or_default();
                    let t = tile(mtm, rect(0.0, 0.0, size, size), target, sel!(tint:), &name);
                    t.setTag(i as isize);
                    let spoken = match PRESETS.get(i.wrapping_sub(1)) {
                        Some((preset, _)) => format!("{} tint", capitalise(preset)),
                        None => "Accent colour tint".to_string(),
                    };
                    ax::radio(&t, &spoken);
                    if let Some(layer) = t.layer() {
                        layer.setCornerRadius(size / 2.0);
                        let fill = PRESETS.get(i.wrapping_sub(1)).map(|(_, hex)| *hex);
                        let c = match fill {
                            Some(h) => rgba(((h >> 16) & 255) as f64 / 255.0, ((h >> 8) & 255) as f64 / 255.0, (h & 255) as f64 / 255.0, 1.0),
                            None => objc2_app_kit::NSColor::controlAccentColor().CGColor().into(),
                        };
                        layer.setBackgroundColor(Some(&c));
                    }
                    items.push((as_view(&t.clone()), rect(i as CGFloat * (size + gap), 28.0, size, size)));
                    swatches.push(t);
                }
                put(50.0, items, &mut y);
                let l = label(mtm, "Custom colour", 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                inks.push(l.clone());
                hex.setPlaceholderString(Some(ns_string!("#rrggbb")));
                hex.setBezeled(true);
                hex.setFont(Some(&objc2_app_kit::NSFont::monospacedSystemFontOfSize_weight(12.0, unsafe { NSFontWeightRegular })));
                unsafe {
                    hex.setTarget(Some(target));
                    hex.setAction(Some(sel!(hex:)));
                }
                put(
                    24.0,
                    vec![
                        (as_view(&l), rect(0.0, 3.0, 150.0, 19.0)),
                        (as_view(&hex.clone()), rect(ROW_W - 96.0, 0.0, 96.0, 24.0)),
                    ],
                    &mut y,
                );
            }
            if title == "EXPERIMENTAL" {
                // What the guard does and costs, before its switch.
                let l = NSTextField::wrappingLabelWithString(&NSString::from_str(EXPERIMENTAL_NOTE), mtm);
                l.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, unsafe { NSFontWeightRegular })));
                l.setPreferredMaxLayoutWidth(ROW_W);
                l.setSelectable(false);
                let h = l.fittingSize().height.ceil().max(16.0);
                subs.push(l.clone());
                put(h, vec![(as_view(&l), rect(0.0, 0.0, ROW_W, h))], &mut y);
            }
            for i in range.clone() {
                let row = &ROWS[i];
                let l = label(mtm, row.title, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                inks.push(l.clone());
                let l: Retained<NSView> = as_view(&l);
                match row.kind {
                    Kind::Switch => {
                        let sw = NSSwitch::initWithFrame(mtm.alloc(), rect(0.0, 0.0, 40.0, 24.0));
                        // The native switch's own size, so it ends at the card's padding.
                        let fit = sw.fittingSize();
                        let (sw_w, sw_h) = (fit.width.max(30.0), fit.height.max(18.0));
                        sw.setTag(i as isize);
                        unsafe {
                            sw.setTarget(Some(target));
                            sw.setAction(Some(sel!(edit:)));
                        }
                        let spoken = if row.field == Field::ShowInCaptures { CAPTURE_SPOKEN.to_string() } else { row.title.replace('⇧', "Shift") };
                        sw.setAccessibilityLabel(Some(&NSString::from_str(&spoken)));
                        if let Some(d) = row.detail {
                            sw.setAccessibilityHelp(Some(&NSString::from_str(d)));
                        }
                        ax::decorative(&l);
                        let h = if row.detail.is_some() { 38.0 } else { 24.0 };
                        let mut items = vec![(l, rect(0.0, if row.detail.is_some() { 0.0 } else { 3.0 }, ROW_W - 52.0, 19.0))];
                        if let Some(d) = row.detail {
                            let dl = label(mtm, d, 12.0, unsafe { NSFontWeightRegular });
                            ax::decorative(&dl);
                            subs.push(dl.clone());
                            if row.field == Field::BlurFree {
                                blur_free_detail = Some(dl.clone());
                            }
                            if row.field == Field::ShowInCaptures {
                                capture_detail = Some(dl.clone());
                            }
                            if row.field == Field::OnlookerGuard {
                                guard_detail = Some(dl.clone());
                            }
                            if row.field == Field::DarkLook {
                                dark_look_detail = Some(dl.clone());
                            }
                            items.push((as_view(&dl), rect(0.0, 20.0, ROW_W - 52.0, 17.0)));
                        }
                        items.push((as_view(&sw), rect(ROW_W - sw_w, (h - sw_h) / 2.0, sw_w, sw_h)));
                        put(h, items, &mut y);
                        controls.push(Control::Switch(sw));
                    }
                    Kind::Slider(min, max, fmt) => {
                        let s: Retained<Slider> =
                            unsafe { msg_send![super(mtm.alloc::<Slider>().set_ivars(())), initWithFrame: rect(0.0, 0.0, 150.0, 24.0)] };
                        s.setMinValue(min as f64);
                        s.setMaxValue(max as f64);
                        s.setContinuous(true);
                        s.setTag(i as isize);
                        s.setTrackFillColor(Some(&accent()));
                        s.setTintProminence(objc2_app_kit::NSTintProminence::Primary);
                        unsafe {
                            s.setTarget(Some(target));
                            s.setAction(Some(sel!(edit:)));
                        }
                        s.setAccessibilityLabel(Some(&NSString::from_str(row.title)));
                        ax::decorative(&l);
                        let v = label(mtm, "", 12.0, unsafe { NSFontWeightRegular });
                        v.setAlignment(NSTextAlignment::Right);
                        // The slider speaks this value itself (see `update`).
                        ax::decorative(&v);
                        subs.push(v.clone());
                        put(
                            24.0,
                            vec![
                                (l, rect(0.0, 3.0, 100.0, 19.0)),
                                (as_view(&s.clone()), rect(100.0, 0.0, ROW_W - 100.0 - 50.0, 24.0)),
                                (as_view(&v.clone()), rect(ROW_W - 46.0, 4.0, 46.0, 17.0)),
                            ],
                            &mut y,
                        );
                        controls.push(Control::Slider(s, v, fmt));
                    }
                    Kind::Segments(labels) => {
                        let seg = Segments::new(mtm, row.title, labels, i, target, ROW_W, 30.0);
                        ax::decorative(&l);
                        let mut items = vec![(l, rect(0.0, 0.0, ROW_W, 19.0)), (seg.track.clone(), rect(0.0, 26.0, ROW_W, 30.0))];
                        if let Some(d) = row.detail {
                            let dl = label(mtm, d, 12.0, unsafe { NSFontWeightRegular });
                            ax::decorative(&dl);
                            seg.track.setAccessibilityHelp(Some(&NSString::from_str(d)));
                            subs.push(dl.clone());
                            if row.field == Field::CornerPeek {
                                corner_detail = Some(dl.clone());
                            }
                            items.push((as_view(&dl), rect(0.0, 62.0, ROW_W, 17.0)));
                        }
                        put(if row.detail.is_some() { 80.0 } else { 56.0 }, items, &mut y);
                        controls.push(Control::Segments(seg));
                    }
                }
                if row.field == Field::BlurOn {
                    screens_slot = y;
                }
            }
            let height = y - 10.0 + CARD_PAD;
            card.view.setFrameSize(objc2_foundation::NSSize::new(CARD_W, height));
            let displays = title == "DISPLAYS";
            let mut well_added = false;
            for (top, items) in placed {
                // The list goes between "Blur on" and the rows below it,
                // which is also where VoiceOver reads it.
                if displays && !well_added && top >= screens_slot {
                    card.view.addSubview(&screens_well);
                    well_added = true;
                }
                for (v, f) in items {
                    let frame = rect(CARD_PAD + f.origin.x, height - top - f.origin.y - f.size.height, f.size.width, f.size.height);
                    v.setFrame(frame);
                    card.view.addSubview(&v);
                    if displays && top < screens_slot {
                        displays_above.push((v.clone(), frame));
                    }
                }
            }
            if displays {
                displays_h = height;
            }
            subs.push(card.title.clone());
            cards.push(card);
        }

        // Shortcuts: click to record.
        let card = new_card("SHORTCUTS");
        let mut keys = Vec::new();
        let n = SHORTCUTS.len() as CGFloat;
        let h = CARD_PAD * 2.0 + n * 28.0 + (n - 1.0) * 10.0;
        card.view.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        for (i, name) in SHORTCUTS.iter().enumerate() {
            let top = CARD_PAD + i as CGFloat * 38.0;
            let l = label(mtm, name, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
            l.setFrame(rect(CARD_PAD, h - top - 23.0, ROW_W - 120.0, 19.0));
            inks.push(l.clone());
            let (t, kl) = small_button(mtm, rect(CARD_PAD + ROW_W - 112.0, h - top - 28.0, 112.0, 28.0), "", target, sel!(record:));
            t.setTag(i as isize);
            t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Shortcut to {}", name.to_lowercase()))));
            t.setAccessibilityHelp(Some(ns_string!("Press to type a new shortcut. Escape cancels; Delete clears it.")));
            ax::decorative(&l);
            chips.push(t.clone());
            card.view.addSubview(&l);
            card.view.addSubview(&t);
            keys.push((t, kl));
        }
        subs.push(card.title.clone());
        cards.push(card);

        // About: the version, who made it, a way to check for updates and a
        // link to follow them, and buttons for the settings file and the log
        // (hidden for now; set SHOW_FILE_BUTTONS to show them again, in
        // place of the links).
        let card = new_card("ABOUT");
        let h = CARD_PAD * 2.0 + 64.0;
        card.view.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        let name = label(mtm, &format!("Focal {}", env!("CARGO_PKG_VERSION")), 14.0, unsafe { NSFontWeightSemibold });
        name.setFrame(rect(CARD_PAD, (h - 38.0) / 2.0 + 19.0, 110.0, 19.0));
        inks.push(name.clone());
        let maker = label(mtm, "Made by Evans Elabo", 12.0, unsafe { NSFontWeightRegular });
        maker.setFrame(rect(CARD_PAD, (h - 38.0) / 2.0 + 1.0, 150.0, 16.0));
        subs.push(maker.clone());
        let updates = small_button(mtm, rect(CARD_W - CARD_PAD - 140.0, CARD_PAD + 36.0, 140.0, 28.0), "Check for Updates…", target, sel!(checkUpdates:));
        updates.0.setAccessibilityHelp(Some(ns_string!("Looks for a newer version of Focal")));
        updates.0.setHidden(SHOW_FILE_BUTTONS);
        chips.push(updates.0.clone());
        let follow = small_button(mtm, rect(CARD_W - CARD_PAD - 140.0, CARD_PAD, 140.0, 28.0), "Follow on LinkedIn", target, sel!(followCreator:));
        follow.0.setAccessibilityHelp(Some(ns_string!("Opens the creator's LinkedIn profile, for news about Focal")));
        follow.0.setHidden(SHOW_FILE_BUTTONS);
        chips.push(follow.0.clone());
        let edit_file = small_button(mtm, rect(CARD_W - CARD_PAD - 200.0, (h - 28.0) / 2.0, 104.0, 28.0), "Edit as Text", target, sel!(editFile:));
        let show_log = small_button(mtm, rect(CARD_W - CARD_PAD - 88.0, (h - 28.0) / 2.0, 88.0, 28.0), "Show Log", target, sel!(showLog:));
        edit_file.0.setHidden(!SHOW_FILE_BUTTONS);
        show_log.0.setHidden(!SHOW_FILE_BUTTONS);
        chips.push(edit_file.0.clone());
        chips.push(show_log.0.clone());
        add(&card.view, &[&name, &maker, &updates.0, &follow.0, &edit_file.0, &show_log.0]);
        subs.push(card.title.clone());
        cards.push(card);

        // Saved looks: rows built in `show_looks`.
        let looks_card = new_card("SAVED LOOKS");
        subs.push(looks_card.title.clone());
        // Ignored apps: rows built in `show_ignored`, then a pop-up to add one.
        let ignored_card = new_card("IGNORED APPS");
        subs.push(ignored_card.title.clone());
        let add_app = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), rect(0.0, 0.0, 180.0, 26.0), true);
        add_app.setAccessibilityLabel(Some(ns_string!("Ignore a running app")));
        unsafe {
            add_app.setTarget(Some(target));
            add_app.setAction(Some(sel!(addIgnored:)));
        }

        // App groups: rows built in `show_groups`.
        let groups_card = new_card("APP GROUPS");
        subs.push(groups_card.title.clone());
        // Pinned windows: rows built in `show_pins`.
        let pins_card = new_card("PINNED WINDOWS");
        subs.push(pins_card.title.clone());
        // Hidden parts: rows built in `show_hidden`.
        let hidden_card = new_card("HIDDEN PARTS");
        subs.push(hidden_card.title.clone());
        // Guest Lock: rows built in `show_lock`, around two kept choices.
        let lock_card = new_card("GUEST LOCK");
        subs.push(lock_card.title.clone());
        let lock_strength = Segments::with_action(mtm, "Keyboard", &["Basic", "Strict"], target, ROW_W, 30.0, sel!(lockStrict:), 0);
        let lock_time = Segments::with_action(mtm, "Time limit", &TIME_LIMIT_NAMES, target, ROW_W, 30.0, sel!(lockTime:), 0);
        lock_card.view.addSubview(&lock_strength.track);
        lock_card.view.addSubview(&lock_time.track);
        // Presenter Mode: what it does, and a shortcut from the Shortcuts
        // app to run when presenting starts and when it ends.
        let presenter_card = new_card("PRESENTER MODE");
        subs.push(presenter_card.title.clone());
        let presenter_fields = {
            const NOTE: CGFloat = 50.0;
            const ROW: CGFloat = 34.0;
            const CAPTION: CGFloat = 34.0;
            let h = CARD_PAD * 2.0 + NOTE + 2.0 * ROW + CAPTION;
            presenter_card.view.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
            let mut wrapped = |text: &str, top: CGFloat, height: CGFloat| {
                let l = label(mtm, text, 12.0, unsafe { NSFontWeightRegular });
                l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
                l.setMaximumNumberOfLines(3);
                l.setFrame(rect(CARD_PAD, h - top - height, ROW_W, height));
                presenter_card.view.addSubview(&l);
                subs.push(l.clone());
                l
            };
            wrapped(
                "Makes the screen safe to share: a strong blur over every screen, with no peeking. Turning it off goes back to the settings from before.",
                CARD_PAD,
                NOTE - 6.0,
            );
            let mut field = |i: usize, name: &str| {
                let top = CARD_PAD + NOTE + i as CGFloat * ROW;
                let l = label(mtm, name, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                l.setFrame(rect(CARD_PAD, h - top - 23.0, 150.0, 19.0));
                inks.push(l.clone());
                ax::decorative(&l);
                let f = NSTextField::initWithFrame(mtm.alloc(), rect(CARD_PAD + ROW_W - 150.0, h - top - 26.0, 150.0, 26.0));
                f.setPlaceholderString(Some(ns_string!("Shortcut name")));
                f.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightRegular })));
                f.setBezeled(true);
                f.setBezelStyle(objc2_app_kit::NSTextFieldBezelStyle::RoundedBezel);
                f.setTag(i as isize);
                f.setAccessibilityLabel(Some(&NSString::from_str(&format!("Shortcut to run {}", name.to_lowercase()))));
                f.setAccessibilityHelp(Some(ns_string!("The name of a shortcut in the Shortcuts app. Leave it empty to run nothing.")));
                // Return or clicking away saves it.
                if let Some(c) = f.cell() {
                    c.setSendsActionOnEndEditing(true);
                }
                unsafe {
                    f.setTarget(Some(target));
                    f.setAction(Some(sel!(presenterShortcut:)));
                }
                presenter_card.view.addSubview(&l);
                presenter_card.view.addSubview(&f);
                f
            };
            let fields = [field(0, "When presenting starts"), field(1, "When presenting ends")];
            wrapped(
                "Type the name of a shortcut from the Shortcuts app, to run each time. If it can't be run, Focal says so in its log and carries on.",
                CARD_PAD + NOTE + 2.0 * ROW + 2.0,
                CAPTION - 2.0,
            );
            fields
        };
        // The phone remote: rows built in `show_phone`.
        let phone_card = new_card("PHONE");
        subs.push(phone_card.title.clone());

        // In the order they show (see `layout`), which is the order
        // VoiceOver reads them: each heading, its Reset, then its card.
        doc.addSubview(&looks_card.title);
        doc.addSubview(&looks_card.view);
        for (i, c) in cards.iter().enumerate() {
            if i == 6 {
                doc.addSubview(&ignored_card.title);
                doc.addSubview(&ignored_card.view);
                doc.addSubview(&groups_card.title);
                doc.addSubview(&groups_card.view);
                doc.addSubview(&pins_card.title);
                doc.addSubview(&pins_card.view);
                doc.addSubview(&hidden_card.title);
                doc.addSubview(&hidden_card.view);
                doc.addSubview(&lock_card.title);
                doc.addSubview(&lock_card.view);
                doc.addSubview(&presenter_card.title);
                doc.addSubview(&presenter_card.view);
                doc.addSubview(&phone_card.title);
                doc.addSubview(&phone_card.view);
            }
            doc.addSubview(&c.title);
            if let Some((t, _)) = resets.get(i) {
                doc.addSubview(t);
            }
            doc.addSubview(&c.view);
        }
        let _ = &icons;
        icons.push(back_icon.clone());

        let more = Self {
            mtm,
            view,
            scroll,
            doc,
            header_title,
            header_sub,
            back,
            back_icon,
            controls,
            cards,
            inks,
            subs,
            blur_free_detail,
            blur_unavailable: None,
            capture_detail,
            guard_detail,
            guard_shown: None,
            capture_shown: None,
            corner_detail,
            corner_shown: None,
            dark_look_detail,
            dark_look_shown: None,
            icons,
            chips,
            swatches,
            hex,
            keys,
            edit_file,
            resets,
            armed: Rc::new(Cell::new(None)),
            disarm_timer: RefCell::new(None),
            reset_ink: Rc::new(RefCell::new(None)),
            show_log,
            looks_card,
            looks_shown: None,
            look_rows: Vec::new(),
            look_fields: Vec::new(),
            look_names: Vec::new(),
            open_look: None,
            naming_look: false,
            new_look_field: None,
            look_error: None,
            ignored_card,
            ignored_shown: None,
            ignored_rows: Vec::new(),
            screens_well,
            screens_shape,
            screens_shown: None,
            screen_rows: Vec::new(),
            displays_h,
            screens_slot,
            displays_above,
            add_app,
            running: Vec::new(),
            groups_card,
            groups_shown: None,
            group_rows: Vec::new(),
            name_fields: Vec::new(),
            open_group: None,
            pins_card,
            pins_shown: None,
            pin_rows: Vec::new(),
            hidden_card,
            hidden_shown: None,
            hidden_rows: Vec::new(),
            lock_card,
            lock_shown: None,
            lock_rows: Vec::new(),
            lock_strength,
            lock_time,
            lock_picker: None,
            presenter_card,
            presenter_fields,
            phone_card,
            phone_shown: None,
            phone_rows: Vec::new(),
            picker: None,
            group_choices: Vec::new(),
            new_group_choices: Vec::new(),
            recording: None,
            target: target.retain(),
            palette_look: None,
        };
        more.layout();
        more
    }

    /// Stack the cards top to bottom: the saved looks, the settings cards,
    /// then ignored apps, app groups, pinned windows, hidden parts, Guest
    /// Lock, Presenter Mode and the phone, then shortcuts and about.
    fn layout(&self) {
        // Room above the first heading for its Reset chip, which stands a
        // little taller than the heading.
        let mut y = 10.0;
        let lists = [&self.ignored_card, &self.groups_card, &self.pins_card, &self.hidden_card, &self.lock_card, &self.presenter_card, &self.phone_card];
        let order = std::iter::once(&self.looks_card).chain(self.cards.iter().take(6)).chain(lists).chain(self.cards.iter().skip(6));
        for c in order {
            c.title.setFrame(rect(PAD + 14.0, y, CARD_W - 28.0, 15.0));
            if let Some((t, _)) = self.cards.iter().position(|k| std::ptr::eq(k, c)).and_then(|i| self.resets.get(i)) {
                t.setFrame(rect(PAD + CARD_W - 6.0 - 64.0, y - 5.0, 64.0, 22.0));
            }
            y += 21.0;
            let h = c.view.frame().size.height;
            c.view.setFrameOrigin(objc2_foundation::NSPoint::new(PAD, y));
            y += h + 18.0;
        }
        self.doc.setFrameSize(objc2_foundation::NSSize::new(W, y));
    }

    /// A press of card `i`'s Reset. The first asks ("Reset?") for a few
    /// seconds; true when this press is the second, so reset now.
    pub fn press_reset(&self, i: usize) -> bool {
        if self.armed.get() == Some(i) {
            self.disarm();
            ax::announce(self.mtm, "Reset to defaults");
            return true;
        }
        self.disarm();
        let Some((_, l)) = self.resets.get(i) else { return false };
        l.setStringValue(ns_string!("Reset?"));
        ax::announce(self.mtm, "Press Reset again within 3 seconds to restore the defaults");
        l.setTextColor(Some(&super::ns(0.95, 0.45, 0.2, 1.0)));
        self.armed.set(Some(i));
        let (armed, label, ink) = (self.armed.clone(), l.clone(), self.reset_ink.clone());
        let block = block2::RcBlock::new(move |_t: std::ptr::NonNull<NSTimer>| {
            if armed.get() == Some(i) {
                armed.set(None);
                label.setStringValue(ns_string!("Reset"));
                label.setTextColor(ink.borrow().as_deref());
            }
        });
        *self.disarm_timer.borrow_mut() = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(RESET_WAIT, false, &block) });
        false
    }

    /// Stop any Reset asking for its second press.
    pub fn disarm(&self) {
        if let Some(t) = self.disarm_timer.borrow_mut().take() {
            t.invalidate();
        }
        if let Some(i) = self.armed.take()
            && let Some((_, l)) = self.resets.get(i)
        {
            l.setStringValue(ns_string!("Reset"));
            l.setTextColor(self.reset_ink.borrow().as_deref());
        }
    }

    pub fn scroll_to_top(&self) {
        self.doc.scrollPoint(objc2_foundation::NSPoint::new(0.0, 0.0));
    }

    /// Scroll so `section`'s card heading is at the top.
    pub fn scroll_to(&self, section: Section) {
        let card = match section {
            Section::Groups => &self.groups_card,
            Section::Pins => &self.pins_card,
            Section::Lock => &self.lock_card,
            Section::Looks => &self.looks_card,
        };
        let y = (card.title.frame().origin.y - 10.0).max(0.0);
        self.doc.scrollPoint(objc2_foundation::NSPoint::new(0.0, y));
    }

    /// Rebuild the phone card (ADR-037): the switch; then, while Focal
    /// listens, the pairing code or the phone asking to pair, the paired
    /// phones, and "Pair a phone…".
    fn show_phone(&mut self, phone: &PhonePanel, p: &Palette) {
        use focal_core::phone::PairingView;
        for v in self.phone_rows.drain(..) {
            v.removeFromSuperview();
        }
        let mtm = self.mtm;
        let target = self.target.clone();
        let card = self.phone_card.view.clone();
        const QR: CGFloat = 176.0;
        const BUTTON: CGFloat = 28.0;
        let wrapped = |text: &str, colour: &objc2_app_kit::NSColor| {
            let l = label(mtm, text, 12.0, unsafe { NSFontWeightRegular });
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
            l.setMaximumNumberOfLines(4);
            l.setTextColor(Some(colour));
            l.setPreferredMaxLayoutWidth(ROW_W);
            let h = l.sizeThatFits(objc2_foundation::NSSize::new(ROW_W, 200.0)).height.ceil().max(16.0);
            (l, h)
        };
        let button = |text: &str, x: CGFloat, w: CGFloat, action: objc2::runtime::Sel| {
            let (t, tl) = small_button(mtm, rect(x, 0.0, w, BUTTON), text, &target, action);
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            t
        };
        // Rows top-down: each a height and views with frames inside it
        // (y measured up from the row's bottom, as the card isn't flipped).
        let mut rows: Vec<(CGFloat, Placed)> = Vec::new();

        let title = label(mtm, "Control from your phone", 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
        title.setTextColor(Some(&p.ink));
        ax::decorative(&title);
        let detail = label(mtm, "Over this network only, never the internet", 12.0, unsafe { NSFontWeightRegular });
        detail.setTextColor(Some(&p.sub));
        ax::decorative(&detail);
        let sw = NSSwitch::initWithFrame(mtm.alloc(), rect(0.0, 0.0, 40.0, 24.0));
        let fit = sw.fittingSize();
        let (sw_w, sw_h) = (fit.width.max(30.0), fit.height.max(18.0));
        sw.setState(if phone.on { NSControlStateValueOn } else { NSControlStateValueOff });
        unsafe {
            sw.setTarget(Some(&target));
            sw.setAction(Some(sel!(phoneRemote:)));
        }
        sw.setAccessibilityLabel(Some(ns_string!("Control from your phone")));
        sw.setAccessibilityHelp(Some(ns_string!("A phone you pair can change the blur over this network")));
        rows.push((38.0, vec![
            (as_view(&title), rect(0.0, 19.0, ROW_W - 52.0, 19.0)),
            (as_view(&detail), rect(0.0, 0.0, ROW_W - 52.0, 17.0)),
            (as_view(&sw), rect(ROW_W - sw_w, (38.0 - sw_h) / 2.0, sw_w, sw_h)),
        ]));

        let orange = super::ns(0.95, 0.45, 0.2, 1.0);
        if let Some(e) = phone.error.as_deref().filter(|_| phone.on) {
            let (l, h) = wrapped(e, &orange);
            rows.push((h, vec![(as_view(&l), rect(0.0, 0.0, ROW_W, h))]));
        }
        if phone.listening {
            // The `.local` name survives a new address, so it comes first.
            // Some browsers (Chrome with its own DNS, Android) can't look
            // it up: then the code can open the address instead.
            let by_address = (phone.by_address && phone.address.is_some()) || phone.host.is_none();
            let host = if by_address { phone.address.clone() } else { phone.host.clone() };
            let other = if by_address { phone.host.clone().filter(|_| phone.address.is_some()) } else { phone.address.clone() };
            match &phone.view.pairing {
                None => {
                    let (l, h) = wrapped(
                        "Pair a phone, then use the page it opens to turn the blur on and off and change the look. The phone needs to be on the same Wi-Fi as this Mac.",
                        &p.sub,
                    );
                    rows.push((h, vec![(as_view(&l), rect(0.0, 0.0, ROW_W, h))]));
                }
                Some(PairingView::Code(secret)) => match host {
                    Some(host) => {
                        let url = focal_core::phone::pairing_url(&host, secret);
                        let qr = NSView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, QR, QR));
                        qr.setWantsLayer(true);
                        if let (Some(layer), Some(image)) = (qr.layer(), crate::phone::qr_image(&url)) {
                            unsafe {
                                layer.setContents(Some(&*(objc2_core_foundation::CFRetained::as_ptr(&image).as_ptr() as *const objc2::runtime::AnyObject)));
                                layer.setMagnificationFilter(objc2_quartz_core::kCAFilterNearest);
                            }
                            layer.setCornerRadius(12.0);
                            layer.setMasksToBounds(true);
                        }
                        qr.setAccessibilityElement(true);
                        qr.setAccessibilityRole(Some(unsafe { objc2_app_kit::NSAccessibilityImageRole }));
                        qr.setAccessibilityLabel(Some(ns_string!("Pairing code. Scan it with your phone's camera")));
                        rows.push((QR, vec![(qr, rect((ROW_W - QR) / 2.0, 0.0, QR, QR))]));
                        let port = focal_core::phone::port();
                        let text = match (&other, by_address) {
                            (Some(_), false) => format!("Scan this with your phone's camera. It works once, for 5 minutes, and opens {host}:{port}. If the page doesn't open, choose Use Address."),
                            (_, true) => format!("Scan this with your phone's camera. It works once, for 5 minutes, and opens {host}:{port}. If this Mac's address changes, the phone has to pair again."),
                            (None, false) => format!("Scan this with your phone's camera. It works once, for 5 minutes, and opens {host}:{port}."),
                        };
                        let (l, h) = wrapped(&text, &p.sub);
                        rows.push((h, vec![(as_view(&l), rect(0.0, 0.0, ROW_W, h))]));
                    }
                    None => {
                        let (l, h) = wrapped("This Mac doesn't seem to be on a network. Connect it to Wi-Fi, then try again.", &orange);
                        rows.push((h, vec![(as_view(&l), rect(0.0, 0.0, ROW_W, h))]));
                    }
                },
                Some(PairingView::Asking { name, code }) => {
                    let ask = label(mtm, &format!("“{name}” wants to control Focal"), 14.0, unsafe { NSFontWeightSemibold });
                    ask.setTextColor(Some(&p.ink));
                    rows.push((19.0, vec![(as_view(&ask), rect(0.0, 0.0, ROW_W, 19.0))]));
                    let digits = label(mtm, &code.chars().map(String::from).collect::<Vec<_>>().join(" "), 34.0, unsafe { NSFontWeightSemibold });
                    digits.setAlignment(NSTextAlignment::Center);
                    digits.setTextColor(Some(&p.ink));
                    digits.setAccessibilityLabel(Some(&NSString::from_str(&format!("Code {}", code.chars().map(String::from).collect::<Vec<_>>().join(" ")))));
                    rows.push((42.0, vec![(as_view(&digits), rect(0.0, 0.0, ROW_W, 42.0))]));
                    let (l, h) = wrapped("Allow it only if your phone shows the same code.", &p.sub);
                    rows.push((h, vec![(as_view(&l), rect(0.0, 0.0, ROW_W, h))]));
                }
            }
            for (i, (name, used)) in phone.view.devices.iter().enumerate() {
                let icon = symbol(mtm, "iphone", 18.0);
                icon.setContentTintColor(Some(&p.ink));
                ax::decorative(&icon);
                let n = label(mtm, name, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                n.setTextColor(Some(&p.ink));
                let u = label(mtm, used, 12.0, unsafe { NSFontWeightRegular });
                u.setTextColor(Some(&p.sub));
                ax::decorative(&u);
                n.setAccessibilityHelp(Some(&NSString::from_str(used)));
                let t = button("Remove", ROW_W - 80.0, 80.0, sel!(phoneRemove:));
                t.setTag(i as isize);
                t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Remove {name}"))));
                rows.push((36.0, vec![
                    (as_view(&icon), rect(4.0, 8.0, 22.0, 22.0)),
                    (as_view(&n), rect(36.0, 18.0, ROW_W - 36.0 - 90.0, 19.0)),
                    (as_view(&u), rect(36.0, 1.0, ROW_W - 36.0 - 90.0, 16.0)),
                    (as_view(&t), rect(ROW_W - 80.0, 5.0, 80.0, 26.0)),
                ]));
            }
            let buttons: Vec<(Retained<Tile>, CGFloat)> = match &phone.view.pairing {
                None => {
                    let pair = button("Pair a phone…", 0.0, 140.0, sel!(phonePair:));
                    pair.setAccessibilityHelp(Some(ns_string!("Shows a code to scan with your phone")));
                    vec![(pair, 0.0)]
                }
                Some(PairingView::Code(_)) => {
                    let mut v = vec![(button("Cancel", 0.0, 90.0, sel!(phoneCancel:)), 0.0)];
                    if let Some(other) = &other {
                        let (text, tag) = if by_address { ("Use Name", 0) } else { ("Use Address", 1) };
                        let b = button(text, 0.0, 120.0, sel!(phoneUseAddress:));
                        b.setTag(tag);
                        b.setAccessibilityHelp(Some(&NSString::from_str(&format!("Shows a code that opens {other} instead"))));
                        v.push((b, ROW_W - 120.0));
                    }
                    v
                }
                Some(PairingView::Asking { .. }) => {
                    let deny = button("Deny", 0.0, 90.0, sel!(phoneDeny:));
                    let allow = button("Allow", 0.0, 90.0, sel!(phoneAllow:));
                    // Allow stands out: it is the answer that is asked for.
                    if let Some(layer) = allow.layer() {
                        layer.setBorderColor(Some(&p.swatch_ring));
                        layer.setBorderWidth(1.5);
                    }
                    vec![(deny, ROW_W - 190.0), (allow, ROW_W - 90.0)]
                }
            };
            rows.push((BUTTON, buttons.into_iter().map(|(b, x)| {
                let w = b.frame().size.width;
                (as_view(&b), rect(x, 0.0, w, BUTTON))
            }).collect()));
        }

        let h = CARD_PAD * 2.0 + rows.iter().map(|(h, _)| h).sum::<CGFloat>() + 12.0 * rows.len().saturating_sub(1) as CGFloat;
        card.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        let mut top = CARD_PAD;
        for (rh, items) in rows {
            let bottom = h - top - rh;
            for (v, f) in items {
                v.setFrame(rect(CARD_PAD + f.origin.x, bottom + f.origin.y, f.size.width, f.size.height));
                card.addSubview(&v);
                self.phone_rows.push(v);
            }
            top += rh + 12.0;
        }
        self.layout();
    }

    /// Rebuild the pinned-windows card: each window with Unpin, then "Pin a
    /// window…" (a menu of the windows on screen) and, with more than one,
    /// "Unpin all".
    fn show_pins(&mut self, pinned: &[Pinned], shortcut: &str, p: &Palette) {
        for v in self.pin_rows.drain(..) {
            v.removeFromSuperview();
        }
        let mtm = self.mtm;
        let target = self.target.clone();
        let card = self.pins_card.view.clone();
        const ROW: CGFloat = 36.0;
        const HINT: CGFloat = 52.0;
        let list = if pinned.is_empty() { HINT } else { pinned.len() as CGFloat * ROW + 6.0 };
        let h = CARD_PAD * 2.0 + list + 28.0;
        card.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        let at = |top: CGFloat, height: CGFloat| h - top - height;
        let mut top = CARD_PAD;
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        let wrapped = |text: &str, frame: NSRect| {
            let l = label(mtm, text, 12.0, unsafe { NSFontWeightRegular });
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
            l.setMaximumNumberOfLines(3);
            l.setFrame(frame);
            l.setTextColor(Some(&p.sub));
            l
        };
        if pinned.is_empty() {
            let text = format!("A pinned window stays sharp whatever app you use. Pick one below, or pin the one in front with {shortcut}.");
            let l = wrapped(&text, rect(CARD_PAD, at(top, 44.0), ROW_W, 44.0));
            card.addSubview(&l);
            rows.push(as_view(&l));
            top += HINT;
        }
        for (i, pin) in pinned.iter().enumerate() {
            let icon = NSImageView::initWithFrame(mtm.alloc(), rect(CARD_PAD, at(top, 26.0), 26.0, 26.0));
            icon.setImage(pin.app.as_deref().and_then(app_icon).as_deref());
            ax::decorative(&icon);
            let l = label(mtm, &pin.name, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
            l.setFrame(rect(CARD_PAD + 36.0, at(top, 19.0) - 3.0, ROW_W - 36.0 - 90.0, 19.0));
            l.setTextColor(Some(&p.ink));
            l.setToolTip(Some(&NSString::from_str(&pin.name)));
            let (t, tl) = small_button(mtm, rect(CARD_PAD + ROW_W - 80.0, at(top, 26.0), 80.0, 26.0), "Unpin", &target, sel!(unpinWindow:));
            t.setTag(i as isize);
            t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Unpin {}", pin.name))));
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            add(&card, &[&icon, &l, &t]);
            rows.extend([as_view(&icon), as_view(&l), as_view(&t)]);
            top += ROW;
        }
        if !pinned.is_empty() {
            top += 6.0;
        }
        let (t, tl) = small_button(mtm, rect(CARD_PAD, at(top, 26.0), 150.0, 26.0), "Pin a window…", &target, sel!(pinPicker:));
        t.setAccessibilityHelp(Some(ns_string!("Shows a menu of windows to pin")));
        super::paint(&t, &p.tile, &p.tile_edge);
        tl.setTextColor(Some(&p.ink));
        card.addSubview(&t);
        rows.push(as_view(&t));
        self.picker = Some(t);
        if pinned.len() > 1 {
            let (t, tl) = small_button(mtm, rect(CARD_PAD + ROW_W - 80.0, at(top, 26.0), 80.0, 26.0), "Unpin all", &target, sel!(unpinAll:));
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            card.addSubview(&t);
            rows.push(as_view(&t));
        }
        self.pin_rows = rows;
        self.layout();
    }

    /// Rebuild the hidden-parts card (`focal_core::hidden`): what hidden
    /// parts are, each app that has some (with Remove), then "Show
    /// outlines" and "Remove all". Only apps and counts: that, and where
    /// each box is, is all Focal keeps.
    fn show_hidden(&mut self, hidden: &[(String, usize)], outlines: bool, p: &Palette) {
        for v in self.hidden_rows.drain(..) {
            v.removeFromSuperview();
        }
        let mtm = self.mtm;
        let target = self.target.clone();
        let card = self.hidden_card.view.clone();
        // Room for the longer of the two notes, on four lines.
        const NOTE: CGFloat = 70.0;
        const ROW: CGFloat = 40.0;
        const SWITCH: CGFloat = 38.0;
        let tail = if hidden.is_empty() { 0.0 } else { 6.0 + SWITCH + 10.0 + 26.0 };
        let h = CARD_PAD * 2.0 + NOTE + hidden.len() as CGFloat * ROW + tail;
        card.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        let at = |top: CGFloat, height: CGFloat| h - top - height;
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        let text = if hidden.is_empty() {
            "Draw a box over part of a window and it stays blurred whenever that app's windows show, with the blur on or off. Choose Hide Part of This Window in Focal's menu."
        } else {
            "These stay blurred whenever the app's windows show, with the blur on or off. Focal keeps only the app and where each box is."
        };
        let note = label(mtm, text, 12.0, unsafe { NSFontWeightRegular });
        note.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
        note.setMaximumNumberOfLines(4);
        note.setFrame(rect(CARD_PAD, at(CARD_PAD, NOTE - 6.0), ROW_W, NOTE - 6.0));
        note.setTextColor(Some(&p.sub));
        card.addSubview(&note);
        rows.push(as_view(&note));
        let mut top = CARD_PAD + NOTE;
        for (i, (id, parts)) in hidden.iter().enumerate() {
            let name = app_name(id);
            // In a row 40 high: the icon and the button centred, the name
            // over the count.
            let icon = NSImageView::initWithFrame(mtm.alloc(), rect(CARD_PAD, at(top + 4.0, 28.0), 28.0, 28.0));
            icon.setImage(app_icon(id).as_deref());
            ax::decorative(&icon);
            let l = label(mtm, &name, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
            l.setFrame(rect(CARD_PAD + 38.0, at(top, 19.0), ROW_W - 38.0 - 90.0, 19.0));
            l.setTextColor(Some(&p.ink));
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
            // The app's ID, for an app whose name says little.
            l.setToolTip(Some(&NSString::from_str(id)));
            let count = if *parts == 1 { "1 part".to_string() } else { format!("{parts} parts") };
            let sub = label(mtm, &count, 12.0, unsafe { NSFontWeightRegular });
            sub.setFrame(rect(CARD_PAD + 38.0, at(top + 19.0, 16.0), ROW_W - 38.0 - 90.0, 16.0));
            sub.setTextColor(Some(&p.sub));
            let (t, tl) = small_button(mtm, rect(CARD_PAD + ROW_W - 80.0, at(top + 5.0, 26.0), 80.0, 26.0), "Remove", &target, sel!(removeHidden:));
            t.setTag(i as isize);
            t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Remove the {count} hidden in {name}"))));
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            add(&card, &[&icon, &l, &sub, &t]);
            rows.extend([as_view(&icon), as_view(&l), as_view(&sub), as_view(&t)]);
            top += ROW;
        }
        if !hidden.is_empty() {
            top += 6.0;
            let title = "Show outlines";
            let detail = "Outline every hidden part on screen";
            let l = label(mtm, title, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
            l.setFrame(rect(CARD_PAD, at(top, 19.0), ROW_W - 52.0, 19.0));
            l.setTextColor(Some(&p.ink));
            ax::decorative(&l);
            let dl = label(mtm, detail, 12.0, unsafe { NSFontWeightRegular });
            dl.setFrame(rect(CARD_PAD, at(top + 20.0, 17.0), ROW_W - 52.0, 17.0));
            dl.setTextColor(Some(&p.sub));
            ax::decorative(&dl);
            let sw = NSSwitch::initWithFrame(mtm.alloc(), rect(0.0, 0.0, 40.0, 24.0));
            let fit = sw.fittingSize();
            let (sw_w, sw_h) = (fit.width.max(30.0), fit.height.max(18.0));
            sw.setFrame(rect(CARD_PAD + ROW_W - sw_w, at(top + (SWITCH - sw_h) / 2.0, sw_h), sw_w, sw_h));
            sw.setState(if outlines { NSControlStateValueOn } else { NSControlStateValueOff });
            unsafe {
                sw.setTarget(Some(&*target));
                sw.setAction(Some(sel!(hiddenOutlines:)));
            }
            sw.setAccessibilityLabel(Some(&NSString::from_str(title)));
            sw.setAccessibilityHelp(Some(&NSString::from_str(detail)));
            add(&card, &[&l, &dl, &sw]);
            rows.extend([as_view(&l), as_view(&dl), as_view(&sw)]);
            top += SWITCH + 10.0;
            let (t, tl) = small_button(mtm, rect(CARD_PAD + ROW_W - 100.0, at(top, 26.0), 100.0, 26.0), "Remove all", &target, sel!(removeAllHidden:));
            t.setAccessibilityLabel(Some(ns_string!("Remove every hidden part")));
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            card.addSubview(&t);
            rows.push(as_view(&t));
        }
        self.hidden_rows = rows;
        self.layout();
    }

    /// Rebuild the Guest Lock card (ADR-038): what it is, the windows
    /// chosen (each with Remove), "Add a window…" and "Lock Now", a word
    /// on any browser among them, then Basic or Strict and the time limit.
    fn show_lock(&mut self, lock: &LockPanel, p: &Palette) {
        for v in self.lock_rows.drain(..) {
            v.removeFromSuperview();
        }
        let mtm = self.mtm;
        let target = self.target.clone();
        let card = self.lock_card.view.clone();
        const ROW: CGFloat = 36.0;
        // Laid out from the top: (view, x, top, width, height), placed
        // once the card's height is known.
        let mut placed: Vec<(Retained<NSView>, CGFloat, CGFloat, CGFloat, CGFloat)> = Vec::new();
        let mut top = CARD_PAD;
        let wrapped = |text: &str, lines: isize| {
            let l = label(mtm, text, 12.0, unsafe { NSFontWeightRegular });
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
            l.setMaximumNumberOfLines(lines);
            l.setTextColor(Some(&p.sub));
            l
        };
        let button = |text: &str, action: objc2::runtime::Sel, w: CGFloat| {
            let (t, tl) = small_button(mtm, rect(0.0, 0.0, w, 26.0), text, &target, action);
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            t
        };

        let intro = wrapped(
            "Everything but the windows below is blurred and can't be clicked, until you unlock with Touch ID or your password. The menu bar, Dock and Control Center still work; apps opened from them are sent away. A privacy lock for guests you trust, not a security boundary.",
            5,
        );
        placed.push((as_view(&intro), CARD_PAD, top, ROW_W, 78.0));
        top += 86.0;

        if lock.windows.is_empty() {
            let text = format!("Add the windows a guest may use. {} locks to the window in front and your pinned windows.", lock.hotkey);
            let l = wrapped(&text, 2);
            placed.push((as_view(&l), CARD_PAD, top, ROW_W, 32.0));
            top += 40.0;
        }
        for (i, w) in lock.windows.iter().enumerate() {
            let icon = NSImageView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, 26.0, 26.0));
            icon.setImage(w.app.as_deref().and_then(app_icon).as_deref());
            ax::decorative(&icon);
            let l = label(mtm, &w.name, 14.0, unsafe { NSFontWeightMedium });
            l.setTextColor(Some(&p.ink));
            l.setToolTip(Some(&NSString::from_str(&w.name)));
            let t = button("Remove", sel!(removeLockWindow:), 80.0);
            t.setTag(i as isize);
            t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Remove {} from Guest Lock", w.name))));
            placed.push((as_view(&icon), CARD_PAD, top, 26.0, 26.0));
            placed.push((as_view(&l), CARD_PAD + 36.0, top + 4.0, ROW_W - 36.0 - 90.0, 19.0));
            placed.push((as_view(&t), CARD_PAD + ROW_W - 80.0, top, 80.0, 26.0));
            top += ROW;
        }
        if !lock.windows.is_empty() {
            top += 4.0;
        }

        let add = button("Add a window…", sel!(lockPicker:), 140.0);
        add.setAccessibilityHelp(Some(ns_string!("Shows a menu of windows a guest may use")));
        self.lock_picker = Some(add.clone());
        placed.push((as_view(&add), CARD_PAD, top, 140.0, 26.0));
        // The main action: the accent colour, and off until there is
        // something to lock to.
        let (now, now_label) = small_button(mtm, rect(0.0, 0.0, 110.0, 26.0), "Lock Now", &target, sel!(lockNow:));
        let ready = !lock.windows.is_empty();
        let fill = accent().CGColor();
        super::paint(&now, &fill, &fill);
        now_label.setTextColor(Some(&objc2_app_kit::NSColor::whiteColor()));
        now.setEnabled(ready);
        now.setAlphaValue(if ready { 1.0 } else { 0.45 });
        let what = if ready { "Covers everything but these windows until you unlock with Touch ID or your password" } else { "Add a window first" };
        now.setAccessibilityHelp(Some(&NSString::from_str(what)));
        placed.push((as_view(&now), CARD_PAD + ROW_W - 110.0, top, 110.0, 26.0));
        top += 26.0 + 16.0;

        for b in &lock.browsers {
            let (text, guest) = browser_note(b, lock.waiting_for_guest);
            let l = wrapped(&text, 3);
            l.setTextColor(Some(&p.ink));
            placed.push((as_view(&l), CARD_PAD, top, ROW_W, 46.0));
            top += 50.0;
            if guest {
                let t = button("Open a Guest Window", sel!(openGuestWindow:), 170.0);
                t.setTag(b.pid as isize);
                t.setAccessibilityHelp(Some(&NSString::from_str(&format!("Opens a {} Guest window, which takes the place of {}'s other windows here", b.name, b.name))));
                placed.push((as_view(&t), CARD_PAD, top, 170.0, 26.0));
                top += 26.0 + 10.0;
            }
            top += 4.0;
        }

        let heading = |text: &str| {
            let l = label(mtm, text, 13.0, unsafe { NSFontWeightSemibold });
            l.setTextColor(Some(&p.ink));
            ax::decorative(&l);
            l
        };
        let keyboard = heading("Keyboard");
        placed.push((as_view(&keyboard), CARD_PAD, top, ROW_W, 18.0));
        top += 24.0;
        self.lock_strength.track.setFrameSize(objc2_foundation::NSSize::new(ROW_W, 30.0));
        placed.push((self.lock_strength.track.clone(), CARD_PAD, top, ROW_W, 30.0));
        top += 36.0;
        let detail = if lock.strict {
            "Strict also blocks app switching, Mission Control, Spotlight and the app's own shortcuts. A focused password field turns it off."
        } else {
            "Basic blurs the screen and takes every click. Keyboard shortcuts still work; apps they bring forward are sent away."
        };
        self.lock_strength.track.setAccessibilityHelp(Some(&NSString::from_str(detail)));
        let d = wrapped(detail, 3);
        placed.push((as_view(&d), CARD_PAD, top, ROW_W, 46.0));
        top += 50.0;
        if lock.strict && lock.strict_allowed {
            let ready = wrapped(&format!("Strict is ready: {} has Accessibility.", lock.accessibility_holder), 1);
            ready.setTextColor(Some(&p.ink));
            placed.push((as_view(&ready), CARD_PAD, top, ROW_W, 16.0));
            top += 22.0;
        }
        if !lock.strict_allowed {
            let text = format!(
                "Strict needs Accessibility, so locks are Basic for now. In System Settings › Privacy & Security › Accessibility, turn on {}, then lock again.",
                lock.accessibility_holder
            );
            let warn = wrapped(&text, 3);
            // In the ink colour, not a warning orange: orange text on the
            // light glass falls below 4.5:1.
            warn.setTextColor(Some(&p.ink));
            placed.push((as_view(&warn), CARD_PAD, top, ROW_W, 46.0));
            top += 50.0;
            let t = button("Open Privacy Settings", sel!(openAccessibility:), 180.0);
            t.setAccessibilityHelp(Some(ns_string!("Opens System Settings at Accessibility, to allow Focal")));
            placed.push((as_view(&t), CARD_PAD, top, 180.0, 26.0));
            top += 26.0 + 12.0;
        }

        let time = heading("Time limit");
        placed.push((as_view(&time), CARD_PAD, top, ROW_W, 18.0));
        top += 24.0;
        self.lock_time.track.setFrameSize(objc2_foundation::NSSize::new(ROW_W, 30.0));
        placed.push((self.lock_time.track.clone(), CARD_PAD, top, ROW_W, 30.0));
        top += 36.0;
        let choice = time_limit_choice(lock.time_limit);
        let detail = match choice {
            Some(_) if lock.time_limit == 0 => "The lock lasts until you unlock it.".to_string(),
            Some(_) => "When the time is up the chosen windows are blurred too, until you unlock.".to_string(),
            None => format!("{} minutes, from the settings file. When the time is up the chosen windows are blurred too.", lock.time_limit),
        };
        self.lock_time.track.setAccessibilityHelp(Some(&NSString::from_str(&detail)));
        let d = wrapped(&detail, 2);
        placed.push((as_view(&d), CARD_PAD, top, ROW_W, 32.0));
        top += 32.0;

        let h = top + CARD_PAD;
        card.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        let kept = [as_view(&self.lock_strength.track), as_view(&self.lock_time.track)];
        for (v, x, t, w, height) in placed {
            v.setFrame(rect(x, h - t - height, w, height));
            if !kept.iter().any(|k| Retained::as_ptr(k) == Retained::as_ptr(&v)) {
                card.addSubview(&v);
                self.lock_rows.push(v);
            }
        }
        self.lock_strength.choose(usize::from(lock.strict), p);
        // A time limit set by hand shows under the nearest choice.
        self.lock_time.choose(choice.unwrap_or_else(|| nearest_time_limit(lock.time_limit)), p);
        self.layout();
    }

    /// Open or close the "I choose" list under "Blur on": the connected
    /// screens, each with a switch, in a well that points up at the
    /// choice. Displays grows to make room, and the rows below move down.
    fn show_screens(&mut self, screens: &[ScreenRow], chosen: &[String], visible: bool, p: &Palette) {
        use objc2_core_graphics::CGMutablePath;
        const ROW: CGFloat = 46.0;
        const NOTCH: CGFloat = 7.0;
        const IN: CGFloat = 12.0;
        const ICON: CGFloat = 22.0;
        for v in self.screen_rows.drain(..) {
            v.removeFromSuperview();
        }
        let mtm = self.mtm;
        let well = self.screens_well.clone();
        well.setHidden(!visible);
        let mut extra = 0.0;
        if visible {
            let usable: Vec<(usize, &ScreenRow)> = screens.iter().enumerate().filter(|(_, r)| !r.key.is_empty()).collect();
            let note = if usable.is_empty() {
                Some("Focal can't tell these screens apart, so it blurs them all.")
            } else if !usable.iter().any(|(_, r)| chosen.contains(&r.key)) {
                Some("No screen is chosen, so nothing is blurred.")
            } else {
                None
            };
            let note = note.map(|text| {
                let l = label(mtm, text, 12.0, unsafe { NSFontWeightRegular });
                l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
                l.setMaximumNumberOfLines(3);
                l.setTextColor(Some(&p.sub));
                let w = ROW_W - 2.0 * IN;
                l.setPreferredMaxLayoutWidth(w);
                let h = l.sizeThatFits(objc2_foundation::NSSize::new(w, 200.0)).height.ceil().max(16.0);
                (l, h)
            });
            let note_h = note.as_ref().map_or(0.0, |(_, h)| h + 22.0);
            let body = usable.len() as CGFloat * ROW + note_h;
            let h = body + NOTCH;
            well.setFrameSize(objc2_foundation::NSSize::new(ROW_W, h));

            // The well, with a notch under "I choose", the third choice.
            let path = CGMutablePath::new();
            let cx = ROW_W * 5.0 / 6.0;
            unsafe {
                let none = std::ptr::null();
                CGMutablePath::add_rounded_rect(Some(&path), none, rect(0.0, 0.0, ROW_W, body), 12.0, 12.0);
                CGMutablePath::move_to_point(Some(&path), none, cx - 8.0, body - 0.5);
                CGMutablePath::add_line_to_point(Some(&path), none, cx, body + NOTCH);
                CGMutablePath::add_line_to_point(Some(&path), none, cx + 8.0, body - 0.5);
            }
            CGMutablePath::close_subpath(Some(&path));
            self.screens_shape.setFrame(rect(0.0, 0.0, ROW_W, h));
            self.screens_shape.setPath(Some(&path));
            self.screens_shape.setFillColor(Some(&p.track));

            let hairline = |y: CGFloat, x: CGFloat| {
                let v = NSView::initWithFrame(mtm.alloc(), rect(x, y, ROW_W - x - IN, 1.0));
                v.setWantsLayer(true);
                if let Some(layer) = v.layer() {
                    layer.setBackgroundColor(Some(&p.tile_edge));
                }
                v
            };
            for (row, (i, r)) in usable.iter().enumerate() {
                // Bottom of this row: the well is not flipped.
                let rb = body - (row as CGFloat + 1.0) * ROW;
                let icon = symbol(mtm, if r.key == "builtin" { "laptopcomputer" } else { "display" }, 15.0);
                icon.setFrame(rect(IN, rb + (ROW - ICON) / 2.0, ICON, ICON));
                icon.setContentTintColor(Some(&p.ink));
                let sw = NSSwitch::initWithFrame(mtm.alloc(), rect(0.0, 0.0, 40.0, 24.0));
                sw.setControlSize(objc2_app_kit::NSControlSize::Small);
                let fit = sw.fittingSize();
                let (sw_w, sw_h) = (fit.width.max(26.0), fit.height.max(16.0));
                sw.setFrame(rect(ROW_W - IN - sw_w, rb + ((ROW - sw_h) / 2.0).round(), sw_w, sw_h));
                sw.setTag(*i as isize);
                sw.setState(if chosen.contains(&r.key) { NSControlStateValueOn } else { NSControlStateValueOff });
                unsafe {
                    sw.setTarget(Some(&self.target));
                    sw.setAction(Some(sel!(chooseScreen:)));
                }
                let detail = if r.in_use { "In use now".to_string() } else { format!("Screen {}", i + 1) };
                sw.setAccessibilityLabel(Some(&NSString::from_str(&format!("Blur {}", r.name))));
                sw.setAccessibilityHelp(Some(&NSString::from_str(&detail)));
                let text_x = IN + ICON + 10.0;
                let text_w = ROW_W - text_x - IN - sw_w - 8.0;
                let l = label(mtm, &r.name, 13.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                l.setFrame(rect(text_x, rb + 23.0, text_w, 17.0));
                l.setTextColor(Some(&p.ink));
                ax::decorative(&l);
                let d = label(mtm, &detail, 11.0, unsafe { NSFontWeightRegular });
                d.setFrame(rect(text_x, rb + 7.0, text_w, 15.0));
                d.setTextColor(Some(&p.sub));
                ax::decorative(&d);
                add(&well, &[&icon, &l, &d, &sw]);
                self.screen_rows.extend([as_view(&icon), as_view(&l), as_view(&d), as_view(&sw)]);
                if row > 0 {
                    let line = hairline(rb + ROW - 0.5, text_x);
                    well.addSubview(&line);
                    self.screen_rows.push(line);
                }
            }
            if let Some((l, lh)) = note {
                if !usable.is_empty() {
                    let line = hairline(note_h - 0.5, IN);
                    well.addSubview(&line);
                    self.screen_rows.push(line);
                }
                l.setFrame(rect(IN, 11.0, ROW_W - 2.0 * IN, lh));
                well.addSubview(&l);
                self.screen_rows.push(as_view(&l));
            }
            // 4 above the notch's tip, 12 below the well.
            extra = h + 6.0;
        }
        let card_h = self.displays_h + extra;
        if let Some(card) = self.cards.get(3) {
            card.view.setFrameSize(objc2_foundation::NSSize::new(CARD_W, card_h));
        }
        for (v, f) in &self.displays_above {
            v.setFrame(rect(f.origin.x, f.origin.y + extra, f.size.width, f.size.height));
        }
        if visible {
            let top = self.screens_slot - 6.0;
            let h = well.frame().size.height;
            well.setFrameOrigin(objc2_foundation::NSPoint::new(CARD_PAD, card_h - top - h));
        }
        self.layout();
    }

    fn show_ignored(&mut self, ids: &[String], p: &Palette) {
        for v in self.ignored_rows.drain(..) {
            v.removeFromSuperview();
        }
        let mtm = self.mtm;
        let card = &self.ignored_card.view;
        let rows = ids.len().max(1);
        let h = CARD_PAD * 2.0 + rows as CGFloat * 36.0 + 34.0;
        card.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        if ids.is_empty() {
            let l = label(mtm, "No ignored apps", 14.0, unsafe { NSFontWeightRegular });
            l.setFrame(rect(CARD_PAD, h - CARD_PAD - 26.0, ROW_W, 19.0));
            l.setTextColor(Some(&p.sub));
            card.addSubview(&l);
            self.ignored_rows.push(as_view(&l));
        }
        for (i, id) in ids.iter().enumerate() {
            let top = CARD_PAD + i as CGFloat * 36.0;
            let icon = NSImageView::initWithFrame(mtm.alloc(), rect(CARD_PAD, h - top - 30.0, 28.0, 28.0));
            icon.setImage(app_icon(id).as_deref());
            let l = label(mtm, &app_name(id), 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
            l.setFrame(rect(CARD_PAD + 38.0, h - top - 24.0, ROW_W - 38.0 - 90.0, 19.0));
            l.setTextColor(Some(&p.ink));
            let (t, tl) = small_button(mtm, rect(CARD_PAD + ROW_W - 80.0, h - top - 28.0, 80.0, 26.0), "Remove", &self.target, sel!(unignore:));
            t.setTag(i as isize);
            t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Stop ignoring {}", app_name(id)))));
            ax::decorative(&icon);
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            add(card, &[&icon, &l, &t]);
            self.ignored_rows.push(as_view(&icon));
            self.ignored_rows.push(as_view(&l));
            self.ignored_rows.push(as_view(&t));
        }
        self.add_app.setFrame(rect(CARD_PAD + 1.0, CARD_PAD - 2.0, 200.0, 26.0));
        if unsafe { self.add_app.superview() }.is_none() {
            card.addSubview(&self.add_app);
        }
        self.layout();
    }

    /// Rebuild the app-groups card. Each group is one line: its name (type
    /// to rename), its apps' icons and an arrow. The open group (one at a
    /// time) also lists its apps with Remove, and "Add an app…" and Delete.
    /// Then "New group with…" starts another.
    fn show_groups(&mut self, groups: &[Group], running: &[(String, String)], p: &Palette) {
        for v in self.group_rows.drain(..) {
            v.removeFromSuperview();
        }
        self.name_fields.clear();
        let mtm = self.mtm;
        let target = self.target.clone();
        let card = self.groups_card.view.clone();
        const LINE: CGFloat = 36.0;
        const APP: CGFloat = 34.0;
        const ADD: CGFloat = 36.0;
        const GAP: CGFloat = 6.0;
        const HINT: CGFloat = 52.0;
        const ICON: CGFloat = 22.0;
        const MAX_ICONS: usize = 5;
        let open = self.open_group.filter(|g| *g < groups.len());
        let block = |g: usize, group: &Group| {
            LINE + if open == Some(g) { group.apps.len() as CGFloat * APP + ADD } else { 0.0 } + GAP
        };
        let blocks: CGFloat = groups.iter().enumerate().map(|(g, group)| block(g, group)).sum();
        let h = CARD_PAD * 2.0 + if groups.is_empty() { HINT } else { blocks } + 26.0;
        card.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        // Rows go top-down; the card is not flipped.
        let at = |top: CGFloat, height: CGFloat| h - top - height;
        let mut top = CARD_PAD;
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        if groups.is_empty() {
            let l = label(mtm, "Apps in a group stay sharp together: use one and the others' front windows stay clear too.", 12.0, unsafe { NSFontWeightRegular });
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
            l.setMaximumNumberOfLines(3);
            l.setFrame(rect(CARD_PAD, at(top, 44.0), ROW_W, 44.0));
            l.setTextColor(Some(&p.sub));
            card.addSubview(&l);
            rows.push(as_view(&l));
            top += HINT;
        }
        self.group_choices.clear();
        for (g, group) in groups.iter().enumerate() {
            let is_open = open == Some(g);
            let title = group_title(group);
            // The name: type to rename; Return or clicking away saves it.
            let name = NSTextField::initWithFrame(mtm.alloc(), rect(CARD_PAD, at(top, 26.0) - 4.0, 140.0, 26.0));
            name.setStringValue(&NSString::from_str(group.name.trim()));
            name.setPlaceholderString(Some(ns_string!("Name this group")));
            name.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightSemibold })));
            name.setBezeled(true);
            name.setBezelStyle(objc2_app_kit::NSTextFieldBezelStyle::RoundedBezel);
            name.setTag(g as isize);
            name.setAccessibilityLabel(Some(&NSString::from_str(&format!("Name of the group {title}"))));
            if let Some(c) = name.cell() {
                c.setSendsActionOnEndEditing(true);
            }
            unsafe {
                name.setTarget(Some(&target));
                name.setAction(Some(sel!(renameGroup:)));
            }
            card.addSubview(&name);
            rows.push(as_view(&name));
            self.name_fields.push(name);
            // Its apps, as icons.
            let mut x = CARD_PAD + 150.0;
            for id in group.apps.iter().take(MAX_ICONS) {
                let icon = NSImageView::initWithFrame(mtm.alloc(), rect(x, at(top, ICON) - 2.0, ICON, ICON));
                icon.setImage(app_icon(id).as_deref());
                icon.setToolTip(Some(&NSString::from_str(&app_name(id))));
                ax::decorative(&icon);
                card.addSubview(&icon);
                rows.push(as_view(&icon));
                x += ICON + 3.0;
            }
            if group.apps.len() > MAX_ICONS {
                let more = label(mtm, &format!("+{}", group.apps.len() - MAX_ICONS), 12.0, unsafe { NSFontWeightRegular });
                more.setFrame(rect(x + 2.0, at(top, 17.0) - 4.0, 30.0, 17.0));
                more.setTextColor(Some(&p.sub));
                card.addSubview(&more);
                rows.push(as_view(&more));
            }
            // Open or close it.
            let arrow = tile(mtm, rect(CARD_PAD + ROW_W - 28.0, at(top, 26.0) - 4.0, 28.0, 26.0), &target, sel!(toggleGroup:), "");
            arrow.setTag(g as isize);
            let glyph = symbol(mtm, if is_open { "chevron.up" } else { "chevron.down" }, 12.0);
            glyph.setFrame(rect(7.0, 6.0, 14.0, 14.0));
            glyph.setContentTintColor(Some(&p.ink));
            arrow.addSubview(&glyph);
            let spoken = format!("{} the group {title}", if is_open { "Close" } else { "Open" });
            arrow.setAccessibilityLabel(Some(&NSString::from_str(&spoken)));
            super::paint(&arrow, &p.tile, &p.tile_edge);
            card.addSubview(&arrow);
            rows.push(as_view(&arrow));
            top += LINE;

            let choices: Vec<(String, String)> = running.iter().filter(|(id, _)| !group.contains(id)).cloned().collect();
            if is_open {
                for (j, id) in group.apps.iter().enumerate() {
                    let icon = NSImageView::initWithFrame(mtm.alloc(), rect(CARD_PAD + 8.0, at(top, 24.0), 24.0, 24.0));
                    icon.setImage(app_icon(id).as_deref());
                    ax::decorative(&icon);
                    let app = app_name(id);
                    let l = label(mtm, &app, 13.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                    l.setFrame(rect(CARD_PAD + 40.0, at(top, 19.0) - 3.0, ROW_W - 40.0 - 90.0, 19.0));
                    l.setTextColor(Some(&p.ink));
                    let (t, tl) = small_button(mtm, rect(CARD_PAD + ROW_W - 80.0, at(top, 26.0), 80.0, 26.0), "Remove", &target, sel!(removeFromGroup:));
                    t.setTag(group_app_tag(g, j));
                    t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Remove {app} from {title}"))));
                    super::paint(&t, &p.tile, &p.tile_edge);
                    tl.setTextColor(Some(&p.ink));
                    add(&card, &[&icon, &l, &t]);
                    rows.extend([as_view(&icon), as_view(&l), as_view(&t)]);
                    top += APP;
                }
                let popup = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), rect(CARD_PAD + 1.0, at(top, 26.0), 180.0, 26.0), true);
                fill_pull_down(&popup, "Add an app…", &choices);
                popup.setTag(g as isize);
                popup.setAccessibilityLabel(Some(&NSString::from_str(&format!("Add a running app to {title}"))));
                unsafe {
                    popup.setTarget(Some(&target));
                    popup.setAction(Some(sel!(addToGroup:)));
                }
                let (t, tl) = small_button(mtm, rect(CARD_PAD + ROW_W - 80.0, at(top, 26.0), 80.0, 26.0), "Delete", &target, sel!(deleteGroup:));
                t.setTag(g as isize);
                t.setAccessibilityLabel(Some(&NSString::from_str(&format!("Delete the group {title}"))));
                super::paint(&t, &p.tile, &p.tile_edge);
                tl.setTextColor(Some(&super::ns(0.95, 0.35, 0.3, 1.0)));
                add(&card, &[&popup, &t]);
                rows.extend([as_view(&popup), as_view(&t)]);
                top += ADD;
            }
            self.group_choices.push(choices.into_iter().map(|(id, _)| id).collect());
            top += GAP;
        }
        let popup = NSPopUpButton::initWithFrame_pullsDown(mtm.alloc(), rect(CARD_PAD + 1.0, at(top, 26.0), 200.0, 26.0), true);
        fill_pull_down(&popup, "New group with…", running);
        popup.setAccessibilityLabel(Some(ns_string!("Start a new app group with a running app")));
        unsafe {
            popup.setTarget(Some(&target));
            popup.setAction(Some(sel!(newGroup:)));
        }
        card.addSubview(&popup);
        rows.push(as_view(&popup));
        self.new_group_choices = running.iter().map(|(id, _)| id.clone()).collect();
        self.group_rows = rows;
        self.layout();
    }

    /// Whether a group's name is being typed: the card must not be rebuilt
    /// under it.
    fn renaming(&self) -> bool {
        self.name_fields.iter().any(|f| f.currentEditor().is_some())
    }

    /// Whether a look's name is being typed (a new one, or a rename): the
    /// card must not be rebuilt under it.
    fn naming(&self) -> bool {
        self.look_fields.iter().flatten().chain(&self.new_look_field).any(|f| f.currentEditor().is_some())
    }

    /// The field look `i`'s name is typed in, to rename it.
    pub fn look_field(&self, i: usize) -> Option<Retained<NSTextField>> {
        self.look_fields.get(i).cloned().flatten()
    }

    /// The field a new look's name is typed in, while it is asked for.
    pub fn new_look_field(&self) -> Option<Retained<NSTextField>> {
        self.new_look_field.clone()
    }

    /// Show the card again, whatever it shows now: a name typed into it
    /// was refused, or the typing is over.
    pub fn redraw_looks(&mut self) {
        self.looks_shown = None;
    }

    /// Rebuild the saved-looks card: each look with its name (type to
    /// rename), a tick if the settings match it, Apply, and an arrow that
    /// opens its shortcut and Update, Rename and Delete; then "Save
    /// Current Look…", which asks for a name. A built-in look has no
    /// name field and only its shortcut to open.
    fn show_looks(&mut self, looks: &[Entry], p: &Palette) {
        for v in self.look_rows.drain(..) {
            v.removeFromSuperview();
        }
        self.look_fields.clear();
        self.new_look_field = None;
        let mtm = self.mtm;
        let target = self.target.clone();
        let card = self.looks_card.view.clone();
        const LINE: CGFloat = 36.0;
        const ROW: CGFloat = 34.0;
        const GAP: CGFloat = 6.0;
        const HINT: CGFloat = 70.0;
        const ERROR: CGFloat = 36.0;
        let open = self.open_look.filter(|i| *i < looks.len());
        let block = |i: usize, look: &Entry| LINE + if open == Some(i) { if look.built_in { ROW } else { 2.0 * ROW } } else { 0.0 } + GAP;
        let blocks: CGFloat = looks.iter().enumerate().map(|(i, l)| block(i, l)).sum();
        let error = self.look_error.clone().filter(|_| self.naming_look);
        // With none saved yet, what a look is comes first, above Focal's own.
        let none_saved = looks.iter().all(|l| l.built_in);
        let h = CARD_PAD * 2.0 + if none_saved { HINT } else { 0.0 } + blocks + 28.0 + if error.is_some() { ERROR } else { 0.0 };
        card.setFrameSize(objc2_foundation::NSSize::new(CARD_W, h));
        // Rows go top-down; the card is not flipped.
        let at = |top: CGFloat, height: CGFloat| h - top - height;
        let mut top = CARD_PAD;
        let mut rows: Vec<Retained<NSView>> = Vec::new();
        let wrapped = |text: &str, frame: NSRect, lines: isize| {
            let l = label(mtm, text, 12.0, unsafe { NSFontWeightRegular });
            l.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);
            l.setMaximumNumberOfLines(lines);
            l.setFrame(frame);
            l
        };
        let button = |frame: NSRect, text: &str, action: objc2::runtime::Sel, tag: usize, spoken: &str| {
            let (t, tl) = small_button(mtm, frame, text, &target, action);
            t.setTag(tag as isize);
            t.setAccessibilityLabel(Some(&NSString::from_str(spoken)));
            super::paint(&t, &p.tile, &p.tile_edge);
            tl.setTextColor(Some(&p.ink));
            (t, tl)
        };
        if none_saved {
            let text = "A look is the blur, tint, texture, gradient, screens, app-wide focus and app strip, under a name. Set Focal up the way you like it, save that as a look, and switch between looks in one click.";
            let l = wrapped(text, rect(CARD_PAD, at(top, 62.0), ROW_W, 62.0), 4);
            l.setTextColor(Some(&p.sub));
            card.addSubview(&l);
            rows.push(as_view(&l));
            top += HINT;
        }
        for (i, look) in looks.iter().enumerate() {
            let is_open = open == Some(i);
            let name = &look.name;
            // The name: type to rename; Return or clicking away saves it.
            if look.built_in {
                let l = label(mtm, name, 13.0, unsafe { NSFontWeightSemibold });
                l.setFrame(rect(CARD_PAD + 4.0, at(top, 19.0) - 7.0, 128.0, 19.0));
                l.setTextColor(Some(&p.ink));
                l.setToolTip(Some(&NSString::from_str(&format!("{name} comes with Focal"))));
                card.addSubview(&l);
                rows.push(as_view(&l));
                self.look_fields.push(None);
            } else {
                let field = NSTextField::initWithFrame(mtm.alloc(), rect(CARD_PAD, at(top, 26.0) - 4.0, 132.0, 26.0));
                field.setStringValue(&NSString::from_str(name));
                field.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightSemibold })));
                field.setBezeled(true);
                field.setBezelStyle(objc2_app_kit::NSTextFieldBezelStyle::RoundedBezel);
                field.setTag(i as isize);
                field.setAccessibilityLabel(Some(&NSString::from_str(&format!("Name of the look {name}"))));
                if let Some(c) = field.cell() {
                    c.setSendsActionOnEndEditing(true);
                }
                unsafe {
                    field.setTarget(Some(&target));
                    field.setAction(Some(sel!(renameLook:)));
                }
                card.addSubview(&field);
                rows.push(as_view(&field));
                self.look_fields.push(Some(field));
            }
            // A tick: the settings match this look exactly.
            if look.active {
                let tick = symbol(mtm, "checkmark", 12.0);
                tick.setFrame(rect(CARD_PAD + 138.0, at(top, 16.0) - 9.0, 16.0, 16.0));
                tick.setContentTintColor(Some(&p.ink));
                tick.setToolTip(Some(ns_string!("In use: the settings match this look")));
                ax::decorative(&tick);
                card.addSubview(&tick);
                rows.push(as_view(&tick));
            }
            let spoken = if look.active { format!("Apply the look {name}, in use now") } else { format!("Apply the look {name}") };
            let (t, _) = button(rect(CARD_PAD + ROW_W - 28.0 - 6.0 - 62.0, at(top, 26.0) - 4.0, 62.0, 26.0), "Apply", sel!(applyLook:), i, &spoken);
            card.addSubview(&t);
            rows.push(as_view(&t));
            // Open or close it.
            let arrow = tile(mtm, rect(CARD_PAD + ROW_W - 28.0, at(top, 26.0) - 4.0, 28.0, 26.0), &target, sel!(toggleLook:), "");
            arrow.setTag(i as isize);
            let glyph = symbol(mtm, if is_open { "chevron.up" } else { "chevron.down" }, 12.0);
            glyph.setFrame(rect(7.0, 6.0, 14.0, 14.0));
            glyph.setContentTintColor(Some(&p.ink));
            arrow.addSubview(&glyph);
            let spoken = format!("{} for the look {name}", if is_open { "Fewer options" } else { "More options" });
            arrow.setAccessibilityLabel(Some(&NSString::from_str(&spoken)));
            super::paint(&arrow, &p.tile, &p.tile_edge);
            card.addSubview(&arrow);
            rows.push(as_view(&arrow));
            top += LINE;

            if is_open {
                // Its shortcut: click to record, as on the Shortcuts card.
                let l = label(mtm, "Shortcut", 13.0, unsafe { objc2_app_kit::NSFontWeightMedium });
                l.setFrame(rect(CARD_PAD + 8.0, at(top, 19.0) - 3.0, 120.0, 19.0));
                l.setTextColor(Some(&p.ink));
                ax::decorative(&l);
                let row = SHORTCUTS.len() + i;
                let text = if self.recording == Some(row) { "Type a shortcut…".to_string() } else { shortcut_text(look.shortcut.as_deref().unwrap_or("")) };
                let (t, _) = button(rect(CARD_PAD + ROW_W - 112.0, at(top, 26.0), 112.0, 26.0), &text, sel!(record:), row, &format!("Shortcut to switch to the look {name}"));
                t.setAccessibilityHelp(Some(ns_string!("Press to type a new shortcut. Escape cancels; Delete clears it.")));
                let spoken = if self.recording == Some(row) { "waiting for a shortcut".to_string() } else { ax::spoken_shortcut(&text) };
                ax::describe_value(&t, &spoken);
                add(&card, &[&l, &t]);
                rows.extend([as_view(&l), as_view(&t)]);
                top += ROW;
                if !look.built_in {
                    let w = (ROW_W - 2.0 * 8.0) / 3.0;
                    let x = |k: CGFloat| CARD_PAD + k * (w + 8.0);
                    let (update, _) = button(rect(x(0.0), at(top, 26.0), w, 26.0), "Update", sel!(updateLook:), i, &format!("Update the look {name}"));
                    update.setToolTip(Some(ns_string!("Save the settings in use now into this look")));
                    update.setAccessibilityHelp(Some(ns_string!("Saves the settings in use now into this look")));
                    let (rename, _) = button(rect(x(1.0), at(top, 26.0), w, 26.0), "Rename", sel!(focusLook:), i, &format!("Rename the look {name}"));
                    let (delete, dl) = button(rect(x(2.0), at(top, 26.0), w, 26.0), "Delete", sel!(deleteLook:), i, &format!("Delete the look {name}"));
                    dl.setTextColor(Some(&super::ns(0.95, 0.35, 0.3, 1.0)));
                    add(&card, &[&update, &rename, &delete]);
                    rows.extend([as_view(&update), as_view(&rename), as_view(&delete)]);
                    top += ROW;
                }
            }
            top += GAP;
        }
        if self.naming_look {
            // The name of the new look: Return or Save saves it.
            let field = NSTextField::initWithFrame(mtm.alloc(), rect(CARD_PAD, at(top, 26.0), ROW_W - 2.0 * 6.0 - 52.0 - 58.0, 26.0));
            field.setPlaceholderString(Some(ns_string!("Name this look")));
            field.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightSemibold })));
            field.setBezeled(true);
            field.setBezelStyle(objc2_app_kit::NSTextFieldBezelStyle::RoundedBezel);
            field.setAccessibilityLabel(Some(ns_string!("Name of the new look")));
            unsafe {
                field.setTarget(Some(&target));
                field.setAction(Some(sel!(saveLookNamed:)));
            }
            let (save, _) = button(rect(CARD_PAD + ROW_W - 58.0 - 6.0 - 52.0, at(top, 26.0), 52.0, 26.0), "Save", sel!(saveLook:), 0, "Save the look");
            let (cancel, _) = button(rect(CARD_PAD + ROW_W - 58.0, at(top, 26.0), 58.0, 26.0), "Cancel", sel!(cancelLook:), 0, "Cancel");
            add(&card, &[&field, &save, &cancel]);
            rows.extend([as_view(&field), as_view(&save), as_view(&cancel)]);
            self.new_look_field = Some(field);
            if let Some(why) = &error {
                let l = wrapped(why, rect(CARD_PAD, at(top + 32.0, 32.0), ROW_W, 32.0), 2);
                l.setTextColor(Some(&super::ns(0.95, 0.35, 0.3, 1.0)));
                card.addSubview(&l);
                rows.push(as_view(&l));
            }
        } else {
            let (t, _) = button(rect(CARD_PAD, at(top, 26.0), 170.0, 26.0), "Save Current Look…", sel!(newLook:), 0, "Save Current Look…");
            t.setAccessibilityHelp(Some(ns_string!("Asks for a name, then saves the settings in use now as a look")));
            card.addSubview(&t);
            rows.push(as_view(&t));
        }
        self.look_names = looks.iter().map(|l| l.name.clone()).collect();
        self.look_rows = rows;
        self.layout();
    }

    /// Refill "Add a running app" with regular apps not yet ignored.
    fn refresh_running(&mut self, s: &Settings, running: &[(String, String)]) {
        let apps: Vec<(String, String)> = running.iter().filter(|(id, _)| !s.is_ignored(id)).cloned().collect();
        let ids: Vec<String> = apps.iter().map(|(id, _)| id.clone()).collect();
        if ids == self.running && self.add_app.numberOfItems() > 0 {
            return;
        }
        self.add_app.removeAllItems();
        // A pull-down shows its first item as the title.
        self.add_app.addItemWithTitle(ns_string!("Add a running app…"));
        for (_, name) in &apps {
            self.add_app.addItemWithTitle(&NSString::from_str(name));
        }
        self.running = ids;
    }

    pub fn set_recording(&mut self, i: Option<usize>) {
        self.recording = i;
    }

    /// Show `s`. Controls being dragged are left alone by AppKit.
    #[allow(clippy::too_many_arguments)] // the page's state, piece by piece
    pub fn update(
        &mut self,
        s: &Settings,
        blur_unavailable: bool,
        pinned: &[Pinned],
        screens: &[ScreenRow],
        phone: &PhonePanel,
        lock: &LockPanel,
        looks: &[Entry],
        hidden: (&[(String, usize)], bool),
        capture: Capture,
        guard: focal_core::onlooker::State,
        look: (bool, bool),
        p: &Palette,
    ) {
        let recolour = self.palette_look != Some(look);
        if recolour {
            for l in &self.inks {
                l.setTextColor(Some(&p.ink));
            }
            for l in &self.subs {
                l.setTextColor(Some(&p.sub));
            }
            for i in &self.icons {
                i.setContentTintColor(Some(&p.ink));
            }
            for c in self.cards.iter().chain([&self.looks_card, &self.ignored_card, &self.groups_card, &self.pins_card, &self.hidden_card, &self.lock_card, &self.presenter_card, &self.phone_card]) {
                super::paint(&c.view, &p.tile, &p.tile_edge);
            }
            self.lock_strength.paint(p);
            self.lock_time.paint(p);
            for c in &self.chips {
                super::paint(c, &p.tile, &p.tile_edge);
            }
            for c in &self.controls {
                if let Control::Segments(seg) = c {
                    seg.paint(p);
                }
            }
            for (t, l) in &self.resets {
                super::paint(t, &p.tile, &p.tile_edge);
                if self.armed.get().is_none_or(|i| !std::ptr::eq(&self.resets[i].1, l)) {
                    l.setTextColor(Some(&p.ink));
                }
            }
            *self.reset_ink.borrow_mut() = Some(p.ink.clone());
            for (_, l) in self.keys.iter().chain([&self.edit_file, &self.show_log]) {
                l.setTextColor(Some(&p.ink));
            }
            self.looks_shown = None;
            self.ignored_shown = None;
            self.screens_shown = None;
            self.groups_shown = None;
            self.pins_shown = None;
            self.hidden_shown = None;
            self.lock_shown = None;
            self.phone_shown = None;
            self.palette_look = Some(look);
        }
        for (row, control) in ROWS.iter().zip(&self.controls) {
            let v = value(s, row.field);
            match control {
                Control::Switch(sw) => {
                    // With Reduce Transparency on there is no blur to draw, so
                    // Blur-free is on whatever the file says, and locked.
                    let forced = row.field == Field::BlurFree && blur_unavailable;
                    sw.setState(if v != 0 || forced { NSControlStateValueOn } else { NSControlStateValueOff });
                    if row.field == Field::BlurFree && self.blur_unavailable != Some(blur_unavailable) {
                        sw.setEnabled(!blur_unavailable);
                        let detail = if blur_unavailable { BLUR_FREE_FORCED } else { row.detail.unwrap_or_default() };
                        sw.setAccessibilityHelp(Some(&NSString::from_str(detail)));
                        if let Some(l) = &self.blur_free_detail {
                            l.setStringValue(&NSString::from_str(detail));
                        }
                        self.blur_unavailable = Some(blur_unavailable);
                    }
                    // What captures get now, and why: the switch stays the
                    // setting, which Presenter Mode or the curtain only
                    // overrules while it is on.
                    if row.field == Field::ShowInCaptures && self.capture_shown != Some(capture) {
                        let caption = capture_caption(capture);
                        sw.setAccessibilityHelp(Some(&NSString::from_str(caption)));
                        if let Some(l) = &self.capture_detail {
                            l.setStringValue(&NSString::from_str(caption));
                        }
                        self.capture_shown = Some(capture);
                    }
                    // The guard's state, under its switch.
                    if row.field == Field::OnlookerGuard {
                        let text = guard.describe();
                        if self.guard_shown.as_deref() != Some(text.as_str()) {
                            let help = guard.help().map_or_else(|| text.clone(), |h| format!("{text}. {h}"));
                            sw.setAccessibilityHelp(Some(&NSString::from_str(&help)));
                            if let Some(l) = &self.guard_detail {
                                l.setStringValue(&NSString::from_str(&text));
                                l.setToolTip(Some(&NSString::from_str(&help)));
                            }
                            self.guard_shown = Some(text);
                        }
                    }
                }
                Control::Slider(sl, l, fmt) => {
                    sl.setDoubleValue(v as f64);
                    let text = fmt(v);
                    l.setStringValue(&NSString::from_str(&text));
                    ax::describe_value(sl, &spoken_value(&text));
                }
                Control::Segments(seg) => seg.choose(v.max(0) as usize, p),
            }
        }
        // Which look the Look card edits.
        let text = match (s.general.dark_look, look.0) {
            (false, _) => DARK_LOOK_SHARED,
            (true, true) => DARK_LOOK_DARK,
            (true, false) => DARK_LOOK_LIGHT,
        };
        if self.dark_look_shown != Some(text) {
            if let Some(l) = &self.dark_look_detail {
                l.setStringValue(&NSString::from_str(text));
            }
            let row = ROWS.iter().position(|r| r.field == Field::DarkLook);
            if let Some(Control::Switch(sw)) = row.and_then(|i| self.controls.get(i)) {
                sw.setAccessibilityHelp(Some(&NSString::from_str(text)));
            }
            self.dark_look_shown = Some(text);
        }
        // Corner Peek: warn if macOS already uses that corner.
        let corner = s.gestures.corner_peek;
        let taken = crate::displays::hot_corner_taken(corner);
        if recolour || self.corner_shown != Some((corner, taken)) {
            if let (Some(l), Some(Control::Segments(seg))) = (
                &self.corner_detail,
                ROWS.iter().position(|r| r.field == Field::CornerPeek).and_then(|i| self.controls.get(i)),
            ) {
                let text = if taken { CORNER_TAKEN } else { CORNER_HINT };
                l.setStringValue(&NSString::from_str(text));
                let orange = super::ns(0.95, 0.45, 0.2, 1.0);
                l.setTextColor(Some(if taken { &orange } else { &p.sub }));
                seg.track.setAccessibilityHelp(Some(&NSString::from_str(text)));
            }
            self.corner_shown = Some((corner, taken));
        }
        // The sensitivity warning (S8).
        let sensitivity = ROWS.iter().position(|r| r.field == Field::Sensitivity);
        if let Some(Control::Slider(_, l, _)) = sensitivity.and_then(|i| self.controls.get(i)) {
            let warn = s.gestures.sensitivity >= 8;
            let orange = super::ns(0.95, 0.45, 0.2, 1.0);
            l.setTextColor(Some(if warn { &orange } else { &p.sub }));
            if warn {
                l.setStringValue(&NSString::from_str(&format!("{} !", s.gestures.sensitivity)));
            }
        }
        let tint = s.effect.tint.to_lowercase();
        for (i, t) in self.swatches.iter().enumerate() {
            let on = swatch_name(i).is_some_and(|n| n == tint);
            ax::set_on(t, on);
            if let Some(layer) = t.layer() {
                layer.setBorderWidth(if on { 2.5 } else { 1.0 });
                layer.setBorderColor(Some(if on { &p.swatch_ring } else { &p.tile_edge }));
            }
        }
        let custom = tint.starts_with('#') && parse_tint(&tint).is_ok();
        if custom && self.hex.currentEditor().is_none() {
            self.hex.setStringValue(&NSString::from_str(&tint));
        }
        for (i, (t, l)) in self.keys.iter().enumerate() {
            let text = if self.recording == Some(i) { "Type a shortcut…".to_string() } else { shortcut_text(shortcut_spec(s, i)) };
            l.setStringValue(&NSString::from_str(&text));
            let spoken = if self.recording == Some(i) { "waiting for a shortcut".to_string() } else { ax::spoken_shortcut(&text) };
            ax::describe_value(t, &spoken);
        }
        let shown = (screens.to_vec(), s.displays.chosen.clone(), s.displays.blur_on == BlurOn::Chosen);
        if self.screens_shown.as_ref() != Some(&shown) {
            self.show_screens(screens, &s.displays.chosen, shown.2, p);
            self.screens_shown = Some(shown);
        }
        if self.ignored_shown.as_deref() != Some(s.rules.ignored_apps.as_slice()) {
            self.show_ignored(&s.rules.ignored_apps.clone(), p);
            self.ignored_shown = Some(s.rules.ignored_apps.clone());
        }
        let running = running_apps();
        self.refresh_running(s, &running);
        let ids: Vec<String> = running.iter().map(|(id, _)| id.clone()).collect();
        let shortcut = shortcut_text(&s.hotkeys.pin);
        let pins = (pinned.to_vec(), shortcut.clone());
        if self.pins_shown.as_ref() != Some(&pins) {
            self.show_pins(pinned, if shortcut == "None" { "a shortcut" } else { &shortcut }, p);
            self.pins_shown = Some(pins);
        }
        if self.hidden_shown.as_ref().is_none_or(|(apps, outlines)| apps.as_slice() != hidden.0 || *outlines != hidden.1) {
            self.show_hidden(hidden.0, hidden.1, p);
            self.hidden_shown = Some((hidden.0.to_vec(), hidden.1));
        }
        if self.lock_shown.as_ref() != Some(lock) {
            self.show_lock(lock, p);
            self.lock_shown = Some(lock.clone());
        }
        if self.phone_shown.as_ref() != Some(phone) {
            self.show_phone(phone, p);
            self.phone_shown = Some(phone.clone());
        }
        // The shortcut names, unless one is being typed.
        for (f, name) in self.presenter_fields.iter().zip([&s.presenter.start_shortcut, &s.presenter.end_shortcut]) {
            if f.currentEditor().is_none() && f.stringValue().to_string() != *name {
                f.setStringValue(&NSString::from_str(name));
            }
        }
        let shown: LooksShown = (looks.to_vec(), self.open_look, self.naming_look, self.look_error.clone(), self.recording);
        if self.looks_shown.as_ref() != Some(&shown) && !self.naming() {
            self.show_looks(looks, p);
            self.looks_shown = Some(shown);
        }
        let shown = (s.rules.groups.clone(), ids, self.open_group);
        if self.groups_shown.as_ref() != Some(&shown) && !self.renaming() {
            self.show_groups(&s.rules.groups.clone(), &running, p);
            self.groups_shown = Some(shown);
        }
        let _ = (&self.header_title, &self.header_sub, &self.back, &self.back_icon, &self.scroll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The capture switch's title and every caption fit their row, so none
    /// is cut short with an ellipsis (the label is 52 points short of the
    /// row: room for the switch).
    #[test]
    fn the_capture_switch_and_its_captions_fit() {
        use objc2::rc::Retained;
        use objc2::runtime::NSObject;
        let width = |text: &str, size: CGFloat, weight: CGFloat| -> CGFloat {
            let font = NSFont::systemFontOfSize_weight(size, weight);
            let attributes: Retained<NSObject> = unsafe { msg_send![objc2::class!(NSDictionary), dictionaryWithObject: &*font, forKey: ns_string!("NSFont")] };
            let size: objc2_foundation::NSSize = unsafe { msg_send![&*NSString::from_str(text), sizeWithAttributes: &*attributes] };
            size.width
        };
        // A label keeps 2 points clear of its text at each end.
        let room = ROW_W - 52.0 - 4.0;
        let title = width(CAPTURE_TITLE, 14.0, unsafe { objc2_app_kit::NSFontWeightMedium });
        println!("{CAPTURE_TITLE}: {title:.1} of {room:.1}");
        assert!(title <= room, "the title is {title:.1} points wide; the row has room for {room:.1}");
        for caption in [CAPTURE_SHOWN, CAPTURE_HIDDEN, CAPTURE_KEPT_PRESENTING, CAPTURE_KEPT_CURTAIN, CAPTURE_KEPT_LOCK] {
            let w = width(caption, 12.0, unsafe { NSFontWeightRegular });
            println!("{caption}: {w:.1} of {room:.1}");
            assert!(w <= room, "\"{caption}\" is {w:.1} points wide");
        }
        assert_eq!(capture_caption(Capture::Hidden), CAPTURE_HIDDEN);
        assert_eq!(capture_caption(Capture::Kept(Privacy::Presenting)), CAPTURE_KEPT_PRESENTING);
    }

    /// Every row's control writes what it reads, at both ends of its range.
    #[test]
    fn fields_round_trip() {
        for (tag, row) in ROWS.iter().enumerate() {
            assert_eq!(field(tag as isize), Some(row.field));
            let ends = match row.kind {
                Kind::Switch => (0, 1),
                Kind::Slider(min, max, _) => (min, max),
                Kind::Segments(labels) => (0, labels.len() as i64 - 1),
            };
            for v in [ends.0, ends.1] {
                let mut s = Settings::default();
                apply(&mut s, row.field, v);
                assert_eq!(value(&s, row.field), v, "{:?}", row.field);
            }
        }
        assert_eq!(field(ROWS.len() as isize), None);
    }


    #[test]
    fn time_limits_and_browser_notes() {
        assert_eq!(time_limit_choice(0), Some(0));
        assert_eq!(time_limit_choice(120), Some(3));
        assert_eq!(time_limit_choice(45), None);
        assert_eq!(nearest_time_limit(45), 1);
        assert_eq!(nearest_time_limit(500), 3);
        assert_eq!(TIME_LIMITS.len(), TIME_LIMIT_NAMES.len());
        assert!(TIME_LIMITS.iter().all(|m| (0..=focal_core::settings::MAX_TIME_LIMIT).contains(m)));
        let chrome = BrowserNote { pid: 1, name: "Chrome".into(), guest: true };
        assert!(browser_note(&chrome, false).1, "offers a Guest window");
        assert!(!browser_note(&chrome, true).1, "not twice while one is on its way");
        let safari = BrowserNote { pid: 2, name: "Safari".into(), guest: false };
        assert!(browser_note(&safari, false).0.contains("Safari profile"));
    }

    #[test]
    fn swatches_and_shortcuts() {
        assert_eq!(swatch_name(0).as_deref(), Some("accent"));
        assert!(swatch_name(PRESETS.len()).is_some());
        assert_eq!(swatch_name(PRESETS.len() + 1), None);
        let mut s = Settings::default();
        set_shortcut(&mut s, 1, "ctrl+alt+cmd+j".into());
        assert_eq!(shortcut_spec(&s, 1), "ctrl+alt+cmd+j");
        set_shortcut(&mut s, 3, "ctrl+alt+cmd+k".into());
        assert_eq!(s.hotkeys.pin, "ctrl+alt+cmd+k");
        assert_eq!(shortcut_spec(&Settings::default(), 4), "ctrl+alt+cmd+h", "Hide everything");
        assert_eq!(shortcut_spec(&Settings::default(), 5), "", "Presenter Mode: none to start with");
        set_shortcut(&mut s, 5, "ctrl+alt+cmd+m".into());
        assert_eq!(s.hotkeys.present, "ctrl+alt+cmd+m");
        set_shortcut(&mut s, 4, "ctrl+alt+cmd+y".into());
        assert_eq!(s.hotkeys.curtain, "ctrl+alt+cmd+y");
        assert_eq!(shortcut_spec(&Settings::default(), 6), "", "Hide part of a window: none to start with");
        set_shortcut(&mut s, 6, "ctrl+alt+cmd+b".into());
        assert_eq!(s.hotkeys.hide_part, "ctrl+alt+cmd+b");
        assert_eq!(shortcut_text(""), "None");
    }
}
