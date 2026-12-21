//! Settings (ADR-017): a versioned TOML file, hot-reloaded. Values out of
//! range are clamped and invalid entries fall back to their defaults, each
//! with a warning, so a typo never stops the app or loses the rest of the file.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::color::{TintColor, parse_tint};
use crate::hotkey::{Hotkey, parse_hotkey};

pub const VERSION: i64 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: i64,
    pub general: General,
    /// The look: in light mode, or always unless `general.dark_look`.
    pub effect: Effect,
    /// The look in dark mode, when `general.dark_look` is on (ADR-032).
    pub dark: Effect,
    pub gradient: Gradient,
    pub displays: Displays,
    pub gestures: Gestures,
    pub rules: Rules,
    pub hotkeys: Hotkeys,
    /// Guest Lock (ADR-038), on macOS and Windows.
    pub guest_lock: LockSettings,
    /// Saved looks: `[[looks]]` tables (see `looks`). None to start with.
    pub looks: Vec<crate::looks::Look>,
    /// Presenter Mode (see `presenter`): what to run as it starts and
    /// ends, and, while it is on, the settings to go back to.
    pub presenter: crate::presenter::Presenter,
    /// Hidden parts: `[[hidden]]` tables (see `hidden`). None to start with.
    pub hidden: Vec<crate::hidden::Hidden>,
    /// Focus sessions (ADR-043): the look to draw, the sound, the minutes
    /// by the icon. Nothing about a session itself is saved.
    pub focus: crate::focus::FocusSettings,
    /// Features still being tried out (ADR-030), each off by default.
    pub experimental: Experimental,
    /// The onlooker guard's tunables (`onlooker`, ADR-044). Whether it is
    /// on is `experimental.onlooker_guard`.
    pub onlooker_guard: crate::onlooker::GuardSettings,
}

/// `[experimental]` (ADR-030): features still being tried out. Each flag
/// is off by default, and turning one off returns exactly to how Focal
/// was without it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Experimental {
    /// The onlooker guard (ADR-044): watch the built-in camera and put the
    /// privacy curtain up while a second face is in view. macOS only; it
    /// asks for camera access when turned on.
    pub onlooker_guard: bool,
}

/// How a guest lock locks (ADR-038). Which windows is chosen each time,
/// never saved: window IDs don't outlive a session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockSettings {
    /// Also drop the keyboard shortcuts that switch apps or open
    /// something new. On macOS it needs Accessibility; without it the
    /// lock is Basic.
    pub strict: bool,
    /// Minutes until the locked windows are covered too, until the owner
    /// unlocks. 0: no limit.
    pub time_limit: i64,
}

/// The longest time limit, in minutes: a day.
pub const MAX_TIME_LIMIT: i64 = 24 * 60;


#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Blur as soon as Focal starts.
    pub start_enabled: bool,
    pub launch_at_login: bool,
    /// What a left click on the menu-bar icon does. Right-click always opens the menu.
    pub menu_bar_click: ClickAction,
    /// Dark mode has a look of its own, `[dark]`.
    pub dark_look: bool,
    /// How the blur comes and goes when it turns on or off (F11).
    pub reveal: Reveal,
    /// Show the apps behind the blur in a strip on it; a click brings one
    /// forward (ADR-035). macOS and Windows; on by default there since
    /// 2026-12-12. Linux has no strip, so it is off there.
    pub app_strip: bool,
    /// Look for a new version once a day and say when one is out (ADR-036).
    /// Nothing installs without a click. macOS and Windows; on Linux the
    /// package manager updates Focal.
    pub check_for_updates: bool,
    /// Take commands from a paired phone on the same network (ADR-037).
    /// Off by default; macOS and Windows.
    pub phone_remote: bool,
}

/// How the blur appears and disappears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reveal {
    /// Fade in and out.
    Fade,
    /// Grow out from the pointer, and draw back into it.
    Cursor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClickAction {
    Toggle,
    Menu,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effect {
    /// 0–100 (ADR-014).
    pub blur: i64,
    /// Keep the overlay but do not blur: tint and monochrome only.
    pub blur_free: bool,
    /// "accent", a preset name, or "#rrggbb".
    pub tint: String,
    /// 0–100, mapped to 0–60% alpha.
    pub tint_opacity: i64,
    /// 0–100: 0 = full colour, 100 = greyscale.
    pub monochrome: i64,
    /// 0–100.
    pub opacity: i64,
    /// 0–1000 ms.
    pub fade_ms: i64,
    /// A surface texture over the blur.
    pub texture: Texture,
    /// 0–100.
    pub texture_strength: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Texture {
    None,
    /// Fine film grain.
    Grain,
    /// Frosted glass: a cloudy haze with fine sparkle.
    Frost,
    /// Fogged glass with condensation droplets.
    Mist,
}

/// Limit the blur to a band that is deepest at one screen edge and fades
/// out towards the opposite one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gradient {
    pub edge: Edge,
    /// 0–100: how far across the screen the blur reaches from the edge.
    pub reach: i64,
    /// 0–100: 0 = a hard line at the reach; 100 = fading over all of it.
    pub softness: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    /// No gradient: blur the whole screen.
    None,
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    /// Each display keeps its own front window sharp.
    PerScreen,
    /// Only the focused window is sharp; other displays are fully blurred.
    Global,
}

/// Which screens Focal blurs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlurOn {
    /// Every connected screen.
    #[default]
    All,
    /// Only the screen with the window in use; the others are left alone.
    Active,
    /// Only the screens in `Displays::chosen`.
    Chosen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Displays {
    pub mode: DisplayMode,
    pub blur_on: BlurOn,
    /// With `BlurOn::Chosen`: the screens to blur, by `Display::key`. A
    /// screen that isn't connected stays on the list for when it's back.
    pub chosen: Vec<String>,
    /// Screenshots, recordings and screen shares show the blur, as the
    /// screen does (ADR-027). Off, they see the screen without it, except
    /// while it keeps the screen private (`plan::capture`). Only where
    /// `platform::CAPTURE_EXCLUSION`; elsewhere it is always on.
    pub show_in_captures: bool,
}

impl Displays {
    /// Blur `key`'s screen or leave it alone, switching to "Screens I
    /// choose". From "All screens" or "Screen in use", the list starts
    /// with every `connected` screen, so only the one asked for changes.
    pub fn set_screen(&mut self, key: &str, on: bool, connected: &[&str]) {
        if self.blur_on != BlurOn::Chosen {
            self.chosen = connected.iter().map(|k| (*k).to_string()).collect();
            self.blur_on = BlurOn::Chosen;
        }
        self.chosen.retain(|k| k != key);
        if on {
            self.chosen.push(key.to_string());
        }
    }

    /// Moving to "I choose" from another choice, with none of the
    /// `connected` screens chosen yet: start with all of them, so the blur
    /// carries on until a screen is switched off.
    pub fn start_choosing(&mut self, before: BlurOn, connected: &[&str]) {
        let none_chosen = !self.chosen.iter().any(|k| connected.contains(&k.as_str()));
        if before != BlurOn::Chosen && self.blur_on == BlurOn::Chosen && !connected.is_empty() && none_chosen {
            self.chosen = connected.iter().map(|k| (*k).to_string()).collect();
        }
    }

    /// Whether Focal blurs `display` now. `active`: the screen with the
    /// window in use, if any.
    pub fn blurs(&self, display: &crate::geometry::Display, active: Option<crate::geometry::DisplayId>) -> bool {
        match self.blur_on {
            BlurOn::All => true,
            // A window on no screen (being dragged between them, say):
            // blur them all rather than none.
            BlurOn::Active => active.is_none_or(|a| a == display.id),
            BlurOn::Chosen => !display.key.is_empty() && self.chosen.iter().any(|k| k == &display.key),
        }
    }
}

/// Pointer shakes (ADR-010, ADR-022).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gestures {
    /// Shake the pointer to turn the blur on or off.
    pub shake_toggle: bool,
    /// Hold Shift and shake to peek behind the blur.
    pub shake_peek: bool,
    /// 1–10; 8 and above can trigger in normal use (S8).
    pub sensitivity: i64,
    /// Click the desktop to clear the blur until a window has focus (F24).
    pub reveal_desktop: bool,
    /// Hide the blur while a file is being dragged, to show where it can go.
    pub hide_on_file_drag: bool,
    /// Corner Peek: the screen corner that peeks behind the blur (ADR-022).
    pub corner_peek: ScreenCorner,
}

/// A screen corner, or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScreenCorner {
    Off,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Default for Gestures {
    fn default() -> Self {
        Self { shake_toggle: true, shake_peek: true, sensitivity: 5, reveal_desktop: true, hide_on_file_drag: true, corner_peek: ScreenCorner::Off }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Apps that switch the blur off while they are frontmost (bundle ID on
    /// macOS, program file name on Windows, app ID on Linux: see
    /// `platform::APP_ID`).
    pub ignored_apps: Vec<String>,
    /// App-wide focus: every window of the app in use stays sharp, not
    /// just its front one (ADR-015).
    pub app_wide: bool,
    /// App groups: while one member is in front, the others' front windows
    /// stay sharp too (ADR-015).
    pub groups: Vec<Group>,
}

/// Apps that share focus, by app identifier (bundle ID on macOS).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub name: String,
    pub apps: Vec<String>,
}

impl Group {
    pub fn contains(&self, app_id: &str) -> bool {
        self.apps.iter().any(|a| a.eq_ignore_ascii_case(app_id))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle: String,
    pub ignore_app: String,
    pub settings: String,
    /// Pin the window in front, so it stays sharp (or unpin it).
    pub pin: String,
    /// Put the privacy curtain up over everything, or take it down.
    pub curtain: String,
    /// Turn Presenter Mode on or off. None to start with.
    pub present: String,
    /// Draw boxes over parts of the window in front, to keep them blurred
    /// (`hidden`). None to start with; macOS and Windows.
    pub hide_part: String,
    /// A shortcut for a saved look, by the look's name: `looks = { "Film" =
    /// "ctrl+alt+shift+1" }`. None to start with.
    pub looks: std::collections::BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            general: General::default(),
            effect: Effect::default(),
            dark: Effect::default(),
            gradient: Gradient::default(),
            displays: Displays::default(),
            gestures: Gestures::default(),
            rules: Rules::default(),
            hotkeys: Hotkeys::default(),
            guest_lock: LockSettings::default(),
            looks: Vec::new(),
            presenter: Default::default(),
            hidden: Vec::new(),
            focus: Default::default(),
            experimental: Experimental::default(),
            onlooker_guard: Default::default(),
        }
    }
}

impl Effect {
    /// Clamp every value in place, warning under `table`; returns the tint.
    pub(crate) fn validate(&mut self, table: &str, warnings: &mut Vec<String>) -> TintColor {
        for (name, value, lo, hi) in [
            ("blur", &mut self.blur, 0, 100),
            ("tint_opacity", &mut self.tint_opacity, 0, 100),
            ("monochrome", &mut self.monochrome, 0, 100),
            ("opacity", &mut self.opacity, 0, 100),
            ("fade_ms", &mut self.fade_ms, 0, 1000),
            ("texture_strength", &mut self.texture_strength, 0, 100),
        ] {
            let clamped = (*value).clamp(lo, hi);
            if clamped != *value {
                warnings.push(format!("{table}.{name} = {value} is outside {lo}–{hi}; using {clamped}"));
                *value = clamped;
            }
        }
        parse_tint(&self.tint).unwrap_or_else(|err| {
            warnings.push(format!("{table}.tint: {err}; using accent"));
            TintColor::Accent
        })
    }
}

impl Gradient {
    /// Clamp every value in place, warning under `table`.
    pub(crate) fn validate(&mut self, table: &str, warnings: &mut Vec<String>) {
        for (name, value) in [("reach", &mut self.reach), ("softness", &mut self.softness)] {
            let clamped = (*value).clamp(0, 100);
            if clamped != *value {
                warnings.push(format!("{table}.{name} = {value} is outside 0–100; using {clamped}"));
                *value = clamped;
            }
        }
    }
}

impl Default for General {
    fn default() -> Self {
        Self { start_enabled: true, launch_at_login: false, menu_bar_click: ClickAction::Toggle, dark_look: false, reveal: Reveal::Fade, app_strip: cfg!(any(target_os = "macos", windows)), check_for_updates: true, phone_remote: false }
    }
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            blur: 55,
            blur_free: false,
            tint: "accent".into(),
            tint_opacity: 15,
            monochrome: 0,
            opacity: 100,
            fade_ms: 220,
            texture: Texture::None,
            texture_strength: 40,
        }
    }
}

impl Default for Gradient {
    fn default() -> Self {
        Self { edge: Edge::None, reach: 60, softness: 70 }
    }
}

impl Default for Displays {
    fn default() -> Self {
        Self { mode: DisplayMode::PerScreen, blur_on: BlurOn::All, chosen: Vec::new(), show_in_captures: true }
    }
}

impl Default for Rules {
    fn default() -> Self {
        // Finder (File Explorer) owns the desktop; blurring "everything but
        // Finder" is never wanted. Linux has no such app.
        let ignored_apps = crate::platform::DEFAULT_IGNORED_APPS.iter().map(|a| a.to_string()).collect();
        Self { ignored_apps, app_wide: false, groups: Vec::new() }
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        let [toggle, ignore_app, settings, pin, curtain] = crate::platform::DEFAULT_HOTKEYS.map(String::from);
        Self { toggle, ignore_app, settings, pin, curtain, present: String::new(), hide_part: String::new(), looks: Default::default() }
    }
}

/// Settings after validation: what the engine and adapters use.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub tint: TintColor,
    /// The dark look's tint.
    pub dark_tint: TintColor,
    pub hotkeys: ResolvedHotkeys,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResolvedHotkeys {
    pub toggle: Option<Hotkey>,
    pub ignore_app: Option<Hotkey>,
    pub settings: Option<Hotkey>,
    pub pin: Option<Hotkey>,
    pub curtain: Option<Hotkey>,
    pub present: Option<Hotkey>,
    pub hide_part: Option<Hotkey>,
    /// The looks with a shortcut: each one's name and hotkey.
    pub looks: Vec<(String, Hotkey)>,
}

impl ResolvedHotkeys {
    /// Focal's own hotkeys of the settings file, set or not (the looks'
    /// are in `looks`).
    pub fn all(&self) -> [Option<Hotkey>; 7] {
        [self.toggle, self.ignore_app, self.settings, self.pin, self.curtain, self.present, self.hide_part]
    }
}

impl Settings {
    /// Clamp and check every value in place; returns the resolved values and
    /// one warning per problem.
    pub fn validate(&mut self) -> (Resolved, Vec<String>) {
        let mut warnings = Vec::new();
        if self.version > VERSION {
            warnings.push(format!("settings version {} is newer than this build ({VERSION}); unknown keys are ignored", self.version));
        }
        let tint = self.effect.validate("effect", &mut warnings);
        let dark_tint = self.dark.validate("dark", &mut warnings);
        self.gradient.validate("gradient", &mut warnings);
        crate::looks::validate(self, &mut warnings);
        crate::hidden::validate(&mut self.hidden, &mut warnings);
        if let Some(before) = &mut self.presenter.before {
            before.validate(&mut warnings);
        }
        for name in [&mut self.presenter.start_shortcut, &mut self.presenter.end_shortcut] {
            *name = crate::presenter::clean_shortcut_name(name);
        }
        self.focus.look = self.focus.look.split_whitespace().collect::<Vec<_>>().join(" ");
        self.onlooker_guard.validate(&mut warnings);
        // A file shared with a Mac can say it; here there's no guard yet.
        if self.experimental.onlooker_guard && !crate::platform::ONLOOKER_GUARD {
            warnings.push(format!("experimental.onlooker_guard = true: {}; it stays off", crate::onlooker::NOT_HERE));
            self.experimental.onlooker_guard = false;
        }
        for (name, value, lo, hi) in [
            ("gestures.sensitivity", &mut self.gestures.sensitivity, 1, 10),
            ("guest_lock.time_limit", &mut self.guest_lock.time_limit, 0, MAX_TIME_LIMIT),
        ] {
            let clamped = (*value).clamp(lo, hi);
            if clamped != *value {
                warnings.push(format!("{name} = {value} is outside {lo}–{hi}; using {clamped}"));
                *value = clamped;
            }
        }
        let mut hotkey = |name: &str, text: &str| {
            parse_hotkey(text).unwrap_or_else(|err| {
                warnings.push(format!("hotkeys.{name}: {err}; disabled"));
                None
            })
        };
        let mut hotkeys = ResolvedHotkeys {
            toggle: hotkey("toggle", &self.hotkeys.toggle),
            ignore_app: hotkey("ignore_app", &self.hotkeys.ignore_app),
            settings: hotkey("settings", &self.hotkeys.settings),
            pin: hotkey("pin", &self.hotkeys.pin),
            curtain: hotkey("curtain", &self.hotkeys.curtain),
            present: hotkey("present", &self.hotkeys.present),
            hide_part: hotkey("hide_part", &self.hotkeys.hide_part),
            looks: Vec::new(),
        };
        // A look's shortcut gives way to Focal's own.
        hotkeys.looks = crate::looks::resolve_shortcuts(self, &mut warnings);
        let mut seen = std::collections::HashSet::new();
        for (name, hk) in
            ["toggle", "ignore_app", "settings", "pin", "curtain", "present", "hide_part"].into_iter().zip(hotkeys.all())
        {
            if let Some(hk) = hk
                && !seen.insert(hk)
            {
                warnings.push(format!("hotkeys.{name}: {hk} is already used by another action"));
            }
        }
        self.rules.ignored_apps.retain(|a| !a.trim().is_empty());
        // A file shared with a Mac can say it; here captures can't be told
        // to leave the blur out, so they show it, as the screen does.
        if !self.displays.show_in_captures && !crate::platform::CAPTURE_EXCLUSION {
            warnings.push("displays.show_in_captures = false: this platform can't keep the blur out of captures yet; it shows in them".into());
            self.displays.show_in_captures = true;
        }
        let mut seen = std::collections::HashSet::new();
        self.displays.chosen.retain(|k| !k.trim().is_empty() && seen.insert(k.clone()));
        for g in &mut self.rules.groups {
            let mut seen = std::collections::HashSet::new();
            g.apps.retain(|a| !a.trim().is_empty() && seen.insert(a.to_ascii_lowercase()));
        }
        self.rules.groups.retain(|g| !g.apps.is_empty());
        (Resolved { tint, dark_tint, hotkeys }, warnings)
    }

    /// Whether the dark look is the one in use, in dark mode or not.
    pub fn dark_look_in_use(&self, dark_mode: bool) -> bool {
        self.general.dark_look && dark_mode
    }

    /// These settings as the panel, URLs and the command line edit them:
    /// `effect` is the look in use, so in dark mode with a dark look of
    /// its own, edits change the dark look. Turn the edited view back
    /// into settings with [`Settings::from_view`].
    pub fn editing_view(&self, dark_mode: bool) -> Settings {
        let mut view = self.clone();
        if self.dark_look_in_use(dark_mode) {
            view.effect = self.dark.clone();
        }
        view
    }

    /// The settings after `view` (from [`Settings::editing_view`] on
    /// these settings) was edited.
    pub fn from_view(&self, mut view: Settings, dark_mode: bool) -> Settings {
        if self.dark_look_in_use(dark_mode) {
            view.dark = std::mem::replace(&mut view.effect, self.effect.clone());
        }
        view
    }

    /// Put one card of the settings UI back to the defaults, and only that
    /// card's settings: 0 = LOOK (but not the blur level, which has a
    /// control of its own, or the texture), 1 = GRADIENT, 2 = TEXTURE.
    pub fn reset_card(&mut self, card: usize) {
        let d = Settings::default();
        match card {
            0 => {
                let e = &mut self.effect;
                e.blur_free = d.effect.blur_free;
                e.tint = d.effect.tint;
                e.tint_opacity = d.effect.tint_opacity;
                e.monochrome = d.effect.monochrome;
                e.opacity = d.effect.opacity;
                e.fade_ms = d.effect.fade_ms;
            }
            1 => self.gradient = d.gradient,
            2 => {
                self.effect.texture = d.effect.texture;
                self.effect.texture_strength = d.effect.texture_strength;
            }
            _ => {}
        }
    }

    /// Turn the dark look on or off. Turned on, it starts as a copy of the
    /// look in use, so nothing changes until it is edited.
    pub fn set_dark_look(&mut self, on: bool) {
        if on && !self.general.dark_look {
            self.dark = self.effect.clone();
        }
        self.general.dark_look = on;
    }

    /// The apps that share focus with `app_id`: the other members of every
    /// group it is in.
    pub fn group_mates(&self, app_id: &str) -> Vec<&str> {
        let mut mates: Vec<&str> = Vec::new();
        for g in self.rules.groups.iter().filter(|g| g.contains(app_id)) {
            for a in &g.apps {
                if !a.eq_ignore_ascii_case(app_id) && !mates.iter().any(|m| m.eq_ignore_ascii_case(a)) {
                    mates.push(a);
                }
            }
        }
        mates
    }

    pub fn is_ignored(&self, app_id: &str) -> bool {
        self.rules.ignored_apps.iter().any(|a| a.eq_ignore_ascii_case(app_id))
    }
}

/// Parse and validate a settings file's text. A syntax error rejects the
/// whole file (the caller keeps its previous settings); anything else is
/// repaired with a warning.
pub fn parse(text: &str) -> Result<(Settings, Resolved, Vec<String>), String> {
    let mut settings: Settings = toml::from_str(text).map_err(|e| e.to_string())?;
    let (resolved, warnings) = settings.validate();
    Ok((settings, resolved, warnings))
}

/// The settings file's text, with the lines that differ per platform
/// filled in (a macro, so the result stays a `&'static str`).
macro_rules! default_file {
    ($menu:literal, $displays:literal, $ignored:literal, $groups:literal, $hotkeys:literal, $lock:literal) => {
        concat!(r##"# Focal settings. Saved changes apply immediately.
version = 1

[general]
start_enabled = true        # blur as soon as Focal starts
launch_at_login = false
"##, $menu, r##"dark_look = false           # true: dark mode uses its own look, [dark] (same keys as [effect])
reveal = "fade"             # how the blur comes and goes: "fade", or "cursor" (grows from the pointer)

[effect]
blur = 55                   # 0–100
blur_free = false           # true: no blur, only tint and monochrome
tint = "accent"             # "accent", blue, purple, pink, red, orange, yellow, green, graphite, black, or "#rrggbb"
tint_opacity = 15           # 0–100
monochrome = 0              # 0–100 (100 = greyscale)
opacity = 100               # 0–100
fade_ms = 220               # 0–1000: fading in, out and between windows
texture = "none"            # "none", "grain", "frost" or "mist" (fogged glass with droplets)
texture_strength = 40       # 0–100

[gradient]
# Blur only part of the screen: deepest at one edge, fading out towards the other.
edge = "none"               # "none" (whole screen), "bottom", "top", "left" or "right"
reach = 60                  # 0–100: how far across the screen the blur goes
softness = 70               # 0–100: 0 = a hard line, 100 = fades over the whole reach

[displays]
mode = "per-screen"         # "per-screen": each display keeps its front window sharp; "global": only the focused window
blur_on = "all"             # which screens to blur: "all", "active" (only the one with the window in use) or "chosen"
chosen = []                 # with "chosen": the screens to blur, as listed by `focal status` (Settings › Displays fills it in)
"##, $displays, r##"
[gestures]
shake_toggle = true         # shake the pointer to turn the blur on or off
shake_peek = true           # hold Shift and shake to see behind the blur (2 s, or while Shift is held)
sensitivity = 5             # 1–10; 8 and above can trigger in normal use
reveal_desktop = true       # click the desktop to clear the blur until you pick a window
hide_on_file_drag = true    # hide the blur while you drag a file, to see where it can go
corner_peek = "off"         # push the pointer into this corner to peek: "off", "top-left", "top-right", "bottom-left" or "bottom-right"

[rules]
"##, $ignored, r##"app_wide = false            # true: every window of the app in use stays sharp, not just the front one
# App groups: while one member is in front, the others' front windows stay sharp too. For example:
"##, $groups, r##"groups = []

[hotkeys]
"##, $hotkeys, $lock)
    };
}

/// The file written on first run: every setting at its default, explained.
#[cfg(target_os = "macos")]
pub const DEFAULT_FILE: &str = default_file!(
    r##"menu_bar_click = "toggle"   # left click on the menu-bar icon: "toggle" or "menu"
app_strip = true            # list the apps behind the blur in a strip on it; click one to bring it forward
check_for_updates = true    # look for a new version once a day; nothing installs until you click
phone_remote = false        # true: a phone you paired can control Focal over this network (More settings › Phone)
"##,
    r##"show_in_captures = true     # false: screenshots, recordings and screen shares see the screen without the blur (Presenter Mode, Hide Everything and Guest Lock still show it)
"##,
    r##"# Apps that switch the blur off while they are in front (bundle IDs).
ignored_apps = ["com.apple.finder"]
"##,
    r##"# groups = [{ name = "Coding", apps = ["com.microsoft.VSCode", "com.google.Chrome"] }]
"##,
    r##"# Modifiers: ctrl, alt (option), shift, cmd. Use "" to disable.
toggle = "ctrl+alt+cmd+f"
ignore_app = "ctrl+alt+cmd+e"
settings = "ctrl+alt+cmd+comma"
pin = "ctrl+alt+cmd+p"          # pin the window in front so it stays sharp, or unpin it
curtain = "ctrl+alt+cmd+h"      # hide everything at once, every screen and window; again to show it
present = ""                    # turn Presenter Mode on or off; none to start with
hide_part = ""                  # draw boxes over parts of the window in front that stay blurred; none to start with
"##,
    r##"
[guest_lock]
# Lock the Mac to chosen windows until you unlock with Touch ID or your password:
# More settings › Guest Lock, or ctrl+alt+cmd+l for the window in front. A privacy
# lock for guests you trust, not a security boundary.
strict = false              # true: also block app switching, Spotlight and the app's shortcuts (needs Accessibility)
time_limit = 0              # minutes until the locked windows are covered too; 0: no limit

[presenter]
# Presenter Mode makes the screen safe to share: a strong blur over every screen,
# with no peeking. Turn it on in the menu, the panel or with `focal present on`.
start_shortcut = ""         # a shortcut in the Shortcuts app to run when Presenter Mode turns on; "" for none
end_shortcut = ""           # the same, when it turns off

[focus]
# Focus sessions: the blur on for a set time, from "Focus for" in the menu or
# `focal focus 25`. Nothing about a session is saved, only these.
look = ""                   # a saved look to use during sessions; "" for the look in use
sound = true                # a soft sound when a session's time is up
menu_bar_minutes = false    # show the minutes left next to the menu-bar icon

[experimental]
# Features still being tried out (ADR-030). Each is off until you turn it on.
onlooker_guard = false      # watch the built-in camera and hide everything while a second face is in view (asks for camera access)

[onlooker_guard]
# Frames are looked at in memory and never stored, sent or logged. The camera light is on while it watches.
frames = 2                  # a second face in this many frames in a row (3 a second) hides the screen; 1–10
clear_after = 3             # seconds with only you in view until it shows again; 1–60
only_looking = true         # count only faces turned towards the screen, not people walking past
battery_only = false        # watch only while on battery power
"##
);

/// The file written on first run: every setting at its default, explained.
#[cfg(windows)]
pub const DEFAULT_FILE: &str = default_file!(
    r##"menu_bar_click = "toggle"   # left click on the tray icon: "toggle" or "menu"
app_strip = true            # list the apps behind the blur in a strip on it; click one to bring it forward
check_for_updates = true    # look for a new version once a day; nothing installs until you click
phone_remote = false        # true: a phone you paired can control Focal over this network (Settings › Phone)
"##,
    r##"show_in_captures = true     # false: screenshots, recordings and screen shares see the screen without the blur (Presenter Mode, Hide Everything and Guest Lock still show it)
"##,
    r##"# Apps that switch the blur off while they are in front (program file names).
ignored_apps = ["explorer.exe"]
"##,
    r##"# groups = [{ name = "Coding", apps = ["Code.exe", "chrome.exe"] }]
"##,
    r##"# Modifiers: ctrl, alt, shift, win. Use "" to disable.
toggle = "ctrl+alt+shift+f"
ignore_app = "ctrl+alt+shift+e"
settings = "ctrl+alt+shift+comma"
pin = "ctrl+alt+shift+p"        # pin the window in front so it stays sharp, or unpin it
curtain = "ctrl+alt+shift+h"    # hide everything at once, every screen and window; again to show it
present = ""                    # turn Presenter Mode on or off; none to start with
hide_part = ""                  # draw boxes over parts of the window in front that stay blurred; none to start with
"##,
    r##"
[guest_lock]
# Lock the PC to the window in front until you unlock with Windows Hello:
# ctrl+alt+shift+l, or the tray menu. A privacy lock for guests you trust,
# not a security boundary.
strict = false              # true: also block app switching, the Windows key and the app's shortcuts
time_limit = 0              # minutes until the locked window is covered too; 0: no limit

[focus]
# Focus sessions: the blur on for a set time, from "Focus for" in the tray menu
# or `focal focus 25`. Nothing about a session is saved, only these.
look = ""                   # a saved look to use during sessions; "" for the look in use
sound = true                # a soft sound when a session's time is up
menu_bar_minutes = false    # show the minutes left on the tray icon

[experimental]
# Features still being tried out (ADR-030). Each is off until you turn it on.
onlooker_guard = false      # watch the front camera and hide everything while a second face is in view

[onlooker_guard]
# Frames are looked at in memory and never stored, sent or logged. The camera light is on while it watches.
frames = 2                  # a second face in this many frames in a row (3 a second) hides the screen; 1–10
clear_after = 3             # seconds with only you in view until it shows again; 1–60
only_looking = true         # Windows can't tell which way a face is turned, so every face counts there
battery_only = false        # watch only while on battery power
"##
);

/// The file written on first run: every setting at its default, explained.
#[cfg(not(any(target_os = "macos", windows)))]
pub const DEFAULT_FILE: &str = default_file!(
    r##"menu_bar_click = "toggle"   # left click on the tray icon: "toggle" or "menu"
"##,
    "",
    r##"# Apps that switch the blur off while they are in front (app IDs: the
# name of the app's .desktop file without the extension).
ignored_apps = []
"##,
    r##"# groups = [{ name = "Coding", apps = ["code", "google-chrome"] }]
"##,
    r##"# Modifiers: ctrl, alt, shift, super. Use "" to disable.
toggle = "ctrl+alt+shift+f"
ignore_app = "ctrl+alt+shift+e"
settings = "ctrl+alt+shift+comma"
pin = "ctrl+alt+shift+p"        # pin the window in front so it stays sharp, or unpin it
curtain = "ctrl+alt+shift+h"    # hide everything at once, every screen and window; again to show it
present = ""                    # turn Presenter Mode on or off; none to start with
"##,
    ""
);

/// Where the settings file lives: `~/Library/Application Support/Focal`
/// on macOS, `%APPDATA%\\Focal` on Windows, `$XDG_CONFIG_HOME/focal`
/// (`~/.config/focal`) on Linux.
pub fn default_path() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    if cfg!(windows) {
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or(home);
        appdata.join("Focal").join("settings.toml")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Focal/settings.toml")
    } else {
        crate::platform::xdg_dir("XDG_CONFIG_HOME", ".config").join("focal/settings.toml")
    }
}

/// How often the watcher checks the file. Short enough for live preview
/// from the panel; a stat of one file costs nothing noticeable.
const WATCH_INTERVAL: Duration = Duration::from_millis(200);

/// The settings file on disk.
pub struct SettingsFile {
    pub path: PathBuf,
}

impl SettingsFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Read the file, creating it with the defaults if it does not exist.
    pub fn load_or_create(&self) -> std::io::Result<String> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(dir) = self.path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(&self.path, DEFAULT_FILE)?;
                Ok(DEFAULT_FILE.to_string())
            }
            Err(e) => Err(e),
        }
    }

    /// Replace `rules.ignored_apps`, keeping the rest of the file, comments included.
    pub fn write_ignored_apps(&self, apps: &[String]) -> Result<(), String> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_else(|_| DEFAULT_FILE.to_string());
        let updated = set_ignored_apps(&text, apps)?;
        write_atomically(&self.path, &updated).map_err(|e| e.to_string())
    }

    /// Set one boolean, e.g. `general.launch_at_login`, keeping the rest of the file.
    pub fn write_bool(&self, table: &str, key: &str, value: bool) -> Result<(), String> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_else(|_| DEFAULT_FILE.to_string());
        let updated = set_value(&text, table, key, toml_edit::Value::from(value))?;
        write_atomically(&self.path, &updated).map_err(|e| e.to_string())
    }

    /// Write every setting, keeping the file's comments and layout.
    /// Returns the file's text, so a watcher can recognise this write.
    pub fn write_all(&self, settings: &Settings) -> Result<String, String> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_else(|_| DEFAULT_FILE.to_string());
        let updated = set_all(&text, settings)?;
        if updated != text {
            write_atomically(&self.path, &updated).map_err(|e| e.to_string())?;
        }
        Ok(updated)
    }

    /// Start a thread that polls the file every 200 ms and sends its text
    /// whenever it changes. Polling a single file's modification time costs
    /// nothing noticeable and works for editors that replace files on save.
    pub fn watch(&self) -> mpsc::Receiver<String> {
        let (tx, rx) = mpsc::channel();
        let path = self.path.clone();
        std::thread::Builder::new()
            .name("settings-watch".into())
            .spawn(move || {
                let stamp = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
                let mut last: Option<SystemTime> = stamp(&path);
                loop {
                    std::thread::sleep(WATCH_INTERVAL);
                    let now = stamp(&path);
                    if now != last {
                        last = now;
                        if let Ok(text) = std::fs::read_to_string(&path)
                            && tx.send(text).is_err()
                        {
                            return;
                        }
                    }
                }
            })
            .expect("spawn settings watcher");
        rx
    }
}

fn set_ignored_apps(text: &str, apps: &[String]) -> Result<String, String> {
    let mut array = toml_edit::Array::new();
    for a in apps {
        array.push(a.as_str());
    }
    set_value(text, "rules", "ignored_apps", toml_edit::Value::Array(array))
}

fn click_name(c: ClickAction) -> &'static str {
    match c {
        ClickAction::Toggle => "toggle",
        ClickAction::Menu => "menu",
    }
}

pub fn texture_name(t: Texture) -> &'static str {
    match t {
        Texture::None => "none",
        Texture::Grain => "grain",
        Texture::Frost => "frost",
        Texture::Mist => "mist",
    }
}

pub fn edge_name(e: Edge) -> &'static str {
    match e {
        Edge::None => "none",
        Edge::Bottom => "bottom",
        Edge::Top => "top",
        Edge::Left => "left",
        Edge::Right => "right",
    }
}

pub fn reveal_name(r: Reveal) -> &'static str {
    match r {
        Reveal::Fade => "fade",
        Reveal::Cursor => "cursor",
    }
}

pub fn corner_name(c: ScreenCorner) -> &'static str {
    match c {
        ScreenCorner::Off => "off",
        ScreenCorner::TopLeft => "top-left",
        ScreenCorner::TopRight => "top-right",
        ScreenCorner::BottomLeft => "bottom-left",
        ScreenCorner::BottomRight => "bottom-right",
    }
}

pub fn blur_on_name(b: BlurOn) -> &'static str {
    match b {
        BlurOn::All => "all",
        BlurOn::Active => "active",
        BlurOn::Chosen => "chosen",
    }
}

fn mode_name(m: DisplayMode) -> &'static str {
    match m {
        DisplayMode::PerScreen => "per-screen",
        DisplayMode::Global => "global",
    }
}

/// Every setting written into `text`, keeping its comments.
pub fn set_all(text: &str, s: &Settings) -> Result<String, String> {
    use toml_edit::Value;
    let mut out = text.to_string();
    // The dark look is written once it is in use; after that it stays.
    let dark_table = s.general.dark_look || text.lines().any(|l| l.trim() == "[dark]");
    let mut set = |table: &str, key: &str, v: Value| -> Result<(), String> {
        out = set_value(&out, table, key, v)?;
        Ok(())
    };
    set("general", "start_enabled", s.general.start_enabled.into())?;
    set("general", "launch_at_login", s.general.launch_at_login.into())?;
    set("general", "menu_bar_click", click_name(s.general.menu_bar_click).into())?;
    set("general", "dark_look", s.general.dark_look.into())?;
    set("general", "reveal", reveal_name(s.general.reveal).into())?;
    // Only macOS and Windows have the strip: Linux files don't gain the key.
    if cfg!(any(target_os = "macos", windows)) {
        set("general", "app_strip", s.general.app_strip.into())?;
    }
    // Linux files don't gain the key: the package manager updates Focal.
    if cfg!(any(target_os = "macos", windows)) {
        set("general", "check_for_updates", s.general.check_for_updates.into())?;
    }
    // Linux has no phone remote yet.
    if cfg!(any(target_os = "macos", windows)) {
        set("general", "phone_remote", s.general.phone_remote.into())?;
    }
    let effects: &[(&str, &Effect)] = if dark_table { &[("effect", &s.effect), ("dark", &s.dark)] } else { &[("effect", &s.effect)] };
    for (table, e) in effects {
        for (key, value) in effect_values(e) {
            set(table, key, value)?;
        }
    }
    for (key, value) in gradient_values(&s.gradient) {
        set("gradient", key, value)?;
    }
    set("displays", "mode", mode_name(s.displays.mode).into())?;
    set("displays", "blur_on", blur_on_name(s.displays.blur_on).into())?;
    let mut chosen = toml_edit::Array::new();
    for k in &s.displays.chosen {
        chosen.push(k.as_str());
    }
    set("displays", "chosen", Value::Array(chosen))?;
    // Only where captures can be told to leave the blur out: other files
    // don't gain the key.
    if crate::platform::CAPTURE_EXCLUSION {
        set("displays", "show_in_captures", s.displays.show_in_captures.into())?;
    }
    set("gestures", "shake_toggle", s.gestures.shake_toggle.into())?;
    set("gestures", "shake_peek", s.gestures.shake_peek.into())?;
    set("gestures", "sensitivity", s.gestures.sensitivity.into())?;
    set("gestures", "reveal_desktop", s.gestures.reveal_desktop.into())?;
    set("gestures", "hide_on_file_drag", s.gestures.hide_on_file_drag.into())?;
    set("gestures", "corner_peek", corner_name(s.gestures.corner_peek).into())?;
    let mut apps = toml_edit::Array::new();
    for a in &s.rules.ignored_apps {
        apps.push(a.as_str());
    }
    set("rules", "ignored_apps", Value::Array(apps))?;
    set("rules", "app_wide", s.rules.app_wide.into())?;
    let mut groups = toml_edit::Array::new();
    for g in &s.rules.groups {
        let mut apps = toml_edit::Array::new();
        for a in &g.apps {
            apps.push(a.as_str());
        }
        let mut t = toml_edit::InlineTable::new();
        t.insert("name", g.name.as_str().into());
        t.insert("apps", Value::Array(apps));
        groups.push(Value::InlineTable(t));
    }
    set("rules", "groups", Value::Array(groups))?;
    set("hotkeys", "toggle", s.hotkeys.toggle.as_str().into())?;
    set("hotkeys", "ignore_app", s.hotkeys.ignore_app.as_str().into())?;
    set("hotkeys", "settings", s.hotkeys.settings.as_str().into())?;
    set("hotkeys", "pin", s.hotkeys.pin.as_str().into())?;
    set("hotkeys", "curtain", s.hotkeys.curtain.as_str().into())?;
    set("hotkeys", "present", s.hotkeys.present.as_str().into())?;
    // Only macOS and Windows draw hidden parts so far: other files don't
    // gain the key.
    if cfg!(any(target_os = "macos", windows)) {
        set("hotkeys", "hide_part", s.hotkeys.hide_part.as_str().into())?;
    }
    // Linux has no Guest Lock yet.
    if cfg!(any(target_os = "macos", windows)) {
        set("guest_lock", "strict", s.guest_lock.strict.into())?;
        set("guest_lock", "time_limit", s.guest_lock.time_limit.into())?;
    }
    // The looks and their shortcuts: nothing is written until there is
    // one, so a file with no looks stays as it is.
    let mut doc: toml_edit::DocumentMut = out.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    set_look_shortcuts(&mut doc, &s.hotkeys.looks);
    crate::presenter::write(&mut doc, &s.presenter);
    crate::looks::write(&mut doc, &s.looks);
    // Hidden parts, the same way: no tables until there is one.
    crate::hidden::write(&mut doc, &s.hidden);
    crate::focus::write(&mut doc, &s.focus);
    crate::onlooker::write(&mut doc, s.experimental.onlooker_guard, &s.onlooker_guard);
    Ok(doc.to_string())
}

/// `[hotkeys] looks = { "Film" = "ctrl+alt+shift+1" }`, or `[hotkeys.looks]`
/// if the file has it that way. With no shortcuts the key goes.
fn set_look_shortcuts(doc: &mut toml_edit::DocumentMut, shortcuts: &std::collections::BTreeMap<String, String>) {
    use toml_edit::{InlineTable, Item, Value};
    let Some(hotkeys) = doc.get_mut("hotkeys").and_then(Item::as_table_like_mut) else { return };
    if shortcuts.is_empty() {
        hotkeys.remove("looks");
        return;
    }
    match hotkeys.get_mut("looks") {
        Some(Item::Table(t)) => {
            t.clear();
            for (name, spec) in shortcuts {
                t.insert(name, toml_edit::value(spec.as_str()));
            }
        }
        existing => {
            let mut table = InlineTable::new();
            for (name, spec) in shortcuts {
                table.insert(name, spec.as_str().into());
            }
            let mut value = Value::InlineTable(table);
            match existing.and_then(|i| i.as_value_mut()) {
                Some(old) => {
                    *value.decor_mut() = old.decor().clone();
                    *old = value;
                }
                None => {
                    hotkeys.insert("looks", Item::Value(value));
                }
            }
        }
    }
}

/// An `[effect]` table's keys and values, as the file has them.
pub(crate) fn effect_values(e: &Effect) -> Vec<(&'static str, toml_edit::Value)> {
    vec![
        ("blur", e.blur.into()),
        ("blur_free", e.blur_free.into()),
        ("tint", e.tint.as_str().into()),
        ("tint_opacity", e.tint_opacity.into()),
        ("monochrome", e.monochrome.into()),
        ("opacity", e.opacity.into()),
        ("fade_ms", e.fade_ms.into()),
        ("texture", texture_name(e.texture).into()),
        ("texture_strength", e.texture_strength.into()),
    ]
}

/// The `[gradient]` table's keys and values.
pub(crate) fn gradient_values(g: &Gradient) -> Vec<(&'static str, toml_edit::Value)> {
    vec![("edge", edge_name(g.edge).into()), ("reach", g.reach.into()), ("softness", g.softness.into())]
}

/// Set `[table] key = value`, keeping comments, order and the key's own
/// trailing comment.
fn set_value(text: &str, table: &str, key: &str, value: toml_edit::Value) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let entry = doc.entry(table).or_insert(toml_edit::table());
    let t = entry.as_table_mut().ok_or_else(|| format!("[{table}] is not a table"))?;
    match t.get_mut(key).and_then(|i| i.as_value_mut()) {
        Some(existing) => {
            let decor = existing.decor().clone();
            *existing = value;
            *existing.decor_mut() = decor;
        }
        None => {
            t.insert(key, toml_edit::Item::Value(value));
        }
    }
    Ok(doc.to_string())
}

fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_touches_only_its_card() {
        let d = Settings::default();
        let mut changed = d.clone();
        changed.effect.blur = d.effect.blur + 7;
        changed.effect.tint = "#123456".into();
        changed.effect.monochrome = d.effect.monochrome + 20;
        changed.effect.fade_ms = d.effect.fade_ms + 100;
        changed.effect.texture_strength = d.effect.texture_strength + 9;
        changed.gradient.reach = d.gradient.reach + 11;
        changed.rules.ignored_apps = vec!["com.example.app".into()];

        let mut s = changed.clone();
        s.reset_card(0);
        assert_eq!((s.effect.tint.as_str(), s.effect.monochrome, s.effect.fade_ms), (d.effect.tint.as_str(), d.effect.monochrome, d.effect.fade_ms));
        // The blur level and the texture are not on the LOOK card.
        assert_eq!((s.effect.blur, s.effect.texture_strength), (changed.effect.blur, changed.effect.texture_strength));
        assert_eq!(s.gradient, changed.gradient);

        let mut s = changed.clone();
        s.reset_card(1);
        assert_eq!(s.gradient, d.gradient);
        assert_eq!(s.effect, changed.effect);

        let mut s = changed.clone();
        s.reset_card(2);
        assert_eq!(s.effect.texture_strength, d.effect.texture_strength);
        assert_eq!((s.effect.tint.as_str(), s.gradient), (changed.effect.tint.as_str(), changed.gradient));
        assert_eq!(s.rules.ignored_apps, changed.rules.ignored_apps);
    }

    #[test]
    fn default_file_matches_defaults() {
        let (s, _, warnings) = parse(DEFAULT_FILE).unwrap();
        assert_eq!(s, Settings::default());
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn missing_sections_use_defaults() {
        let (s, _, _) = parse("[effect]\nblur = 10\n").unwrap();
        assert_eq!(s.effect.blur, 10);
        assert_eq!(s.effect.tint_opacity, 15);
        assert_eq!(s.rules.ignored_apps, crate::platform::DEFAULT_IGNORED_APPS);
    }

    #[test]
    fn repairs_bad_values_with_warnings() {
        let (s, r, w) = parse("[effect]\nblur = 300\ntint = \"teal\"\n[hotkeys]\ntoggle = \"ctrl+alt+hyper+x\"\n").unwrap();
        assert_eq!(s.effect.blur, 100);
        assert_eq!(r.tint, TintColor::Accent);
        assert_eq!(r.hotkeys.toggle, None);
        assert!(r.hotkeys.ignore_app.is_some());
        assert_eq!(w.len(), 3, "{w:?}");
    }

    #[test]
    fn warns_on_duplicate_hotkeys() {
        let text = format!("[hotkeys]\nignore_app = \"{}\"\n", crate::platform::DEFAULT_HOTKEYS[0]);
        let (_, _, w) = parse(&text).unwrap();
        assert!(w.iter().any(|m| m.contains("already used")), "{w:?}");
        let text = format!("[hotkeys]\ncurtain = \"{}\"\n", crate::platform::DEFAULT_HOTKEYS[3]);
        let (_, _, w) = parse(&text).unwrap();
        assert!(w.iter().any(|m| m.contains("hotkeys.curtain") && m.contains("already used")), "{w:?}");
    }

    #[test]
    fn the_curtain_hotkey_is_free_and_in_older_files_too() {
        let (s, r, w) = parse(DEFAULT_FILE).unwrap();
        assert!(w.is_empty(), "{w:?}");
        let curtain = r.hotkeys.curtain.expect("a curtain hotkey by default");
        assert_eq!(s.hotkeys.curtain, crate::platform::DEFAULT_HOTKEYS[4]);
        // Not one of Focal's other hotkeys, nor the fixed lock hotkey.
        let lock = crate::hotkey::parse_hotkey(crate::platform::LOCK_HOTKEY).unwrap();
        assert_eq!(r.hotkeys.all().iter().filter(|h| **h == Some(curtain)).count(), 1);
        assert_ne!(Some(curtain), lock);
        // All three of Control, Option (Alt) and Command (Shift on
        // Windows and Linux), as Focal's others: Cmd-H (Hide) and Cmd-Opt-H
        // (Hide Others) match their modifiers exactly, so this is a key of
        // its own.
        assert!(curtain.ctrl && curtain.alt && (curtain.cmd || curtain.shift), "{curtain}");
        // A file from before the curtain gets it.
        let (s, r, _) = parse("[hotkeys]\ntoggle = \"ctrl+alt+cmd+b\"\n").unwrap();
        assert_eq!(s.hotkeys.curtain, crate::platform::DEFAULT_HOTKEYS[4]);
        assert!(r.hotkeys.curtain.is_some());
        let (_, r, _) = parse("[hotkeys]\ncurtain = \"\"\n").unwrap();
        assert_eq!(r.hotkeys.curtain, None, "\"\" turns it off");
    }

    #[test]
    fn syntax_error_rejects_file() {
        assert!(parse("[effect\nblur = 1").is_err());
        assert!(parse("[effect]\nblur = \"high\"").is_err(), "wrong type is a file error");
    }

    #[test]
    fn edits_in_dark_mode_change_only_the_dark_look() {
        let mut s = Settings::default();
        s.effect.blur = 30;
        // Turning the dark look on starts it as a copy.
        s.set_dark_look(true);
        assert_eq!(s.dark, s.effect);
        let mut view = s.editing_view(true);
        view.effect.blur = 80;
        view.gradient.reach = 10;
        let after = s.from_view(view, true);
        assert_eq!((after.effect.blur, after.dark.blur), (30, 80));
        assert_eq!(after.gradient.reach, 10, "other settings are shared");
        // In light mode, edits change the light look.
        let mut view = after.editing_view(false);
        view.effect.blur = 45;
        let after = after.from_view(view, false);
        assert_eq!((after.effect.blur, after.dark.blur), (45, 80));
    }

    #[test]
    fn the_dark_look_is_written_once_in_use() {
        let mut s = Settings::default();
        let plain = set_all(DEFAULT_FILE, &s).unwrap();
        assert!(!plain.lines().any(|l| l.trim() == "[dark]"), "no [dark] table until it is in use");
        s.set_dark_look(true);
        s.dark.tint = "blue".into();
        let text = set_all(DEFAULT_FILE, &s).unwrap();
        let (back, _, warnings) = parse(&text).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(back.general.dark_look);
        assert_eq!(back.dark.tint, "blue");
    }

    #[test]
    fn editing_ignored_apps_keeps_comments() {
        let out = set_ignored_apps(DEFAULT_FILE, &["com.apple.finder".into(), "com.example.app".into()]).unwrap();
        assert!(out.contains("# Apps that switch the blur off"));
        assert!(out.contains("blur = 55                   # 0–100"));
        let (s, _, _) = parse(&out).unwrap();
        assert_eq!(s.rules.ignored_apps, vec!["com.apple.finder", "com.example.app"]);
    }

    #[test]
    fn setting_a_bool_keeps_its_comment() {
        let out = set_value(DEFAULT_FILE, "general", "launch_at_login", toml_edit::Value::from(true)).unwrap();
        assert!(out.contains("launch_at_login = true"));
        assert!(out.contains("start_enabled = true        # blur as soon as Focal starts"));
        assert!(parse(&out).unwrap().0.general.launch_at_login);
    }

    #[test]
    fn writing_everything_round_trips_and_keeps_comments() {
        let mut s = Settings::default();
        s.effect.blur = 12;
        s.effect.tint = "#112233".into();
        s.displays.mode = DisplayMode::Global;
        s.general.menu_bar_click = ClickAction::Menu;
        s.rules.ignored_apps.push("com.example.app".into());
        s.rules.groups.push(Group { name: "Coding".into(), apps: vec!["com.example.editor".into(), "com.example.browser".into()] });
        s.hotkeys.toggle = String::new();
        let out = set_all(DEFAULT_FILE, &s).unwrap();
        assert!(out.contains("# Apps that switch the blur off"));
        assert!(out.contains("blur = 12                   # 0–100"), "{out}");
        assert_eq!(parse(&out).unwrap().0, s);
        assert_eq!(set_all(DEFAULT_FILE, &Settings::default()).unwrap(), DEFAULT_FILE, "no-op write changes nothing");
    }

    #[test]
    #[cfg(any(target_os = "macos", windows))]
    fn focus_settings_are_saved_and_an_older_file_gains_them() {
        let mut s = Settings::default();
        s.focus.look = "  Deep   work ".into();
        s.focus.sound = false;
        s.focus.menu_bar_minutes = true;
        let _ = s.validate();
        assert_eq!(s.focus.look, "Deep work", "single-spaced and trimmed");
        let out = set_all(DEFAULT_FILE, &s).unwrap();
        assert!(out.contains("sound = false ") && out.contains("# a soft sound when"), "comments kept: {out}");
        assert_eq!(parse(&out).unwrap().0.focus, s.focus);
        // A file from before focus sessions: the defaults, and the table
        // with its note the first time anything is saved.
        let old = "version = 1\n[effect]\nblur = 30\n";
        let (o, _, _) = parse(old).unwrap();
        assert_eq!(o.focus, crate::focus::FocusSettings { look: String::new(), sound: true, menu_bar_minutes: false });
        let out = set_all(old, &o).unwrap();
        assert!(out.contains("[focus]") && out.contains("# Focus sessions"), "{out}");
        assert_eq!(parse(&out).unwrap().0, o);
    }

    #[test]
    fn groups_are_cleaned_and_matched_without_case() {
        let (s, _, _) = parse(
            "[rules]\ngroups = [{ name = \"Coding\", apps = [\"com.Example.Editor\", \"com.example.browser\", \"\", \"com.example.editor\"] },\n  { name = \"Empty\", apps = [] },\n  { name = \"Chat\", apps = [\"com.example.chat\", \"com.example.editor\"] }]\n",
        )
        .unwrap();
        assert_eq!(s.rules.groups.len(), 2, "the empty group is dropped");
        assert_eq!(s.rules.groups[0].apps, vec!["com.Example.Editor", "com.example.browser"], "blank and repeated apps dropped");
        assert_eq!(s.group_mates("com.example.EDITOR"), vec!["com.example.browser", "com.example.chat"]);
        assert_eq!(s.group_mates("com.example.chat"), vec!["com.example.editor"]);
        assert!(s.group_mates("com.example.other").is_empty());
    }

    #[test]
    fn hand_written_group_tables_are_read_and_rewritten() {
        let text = format!("{DEFAULT_FILE}\n[[rules.groups]]\nname = \"Coding\"\napps = [\"a.b\", \"c.d\"]\n");
        // The default file already has `groups = []` under [rules]; a
        // second definition is a syntax error, so test on a file without it.
        let text = text.replace("groups = []\n", "");
        let (s, _, w) = parse(&text).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.rules.groups[0].apps, vec!["a.b", "c.d"]);
        let out = set_all(&text, &s).unwrap();
        assert_eq!(parse(&out).unwrap().0, s);
    }

    #[test]
    fn guest_lock_settings_are_read_clamped_and_written() {
        let (s, _, w) = parse(DEFAULT_FILE).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.guest_lock, LockSettings::default());
        // A file from before Guest Lock: the defaults, and no warning.
        let (s, _, w) = parse("[general]\nstart_enabled = true\n").unwrap();
        assert!(w.is_empty() && s.guest_lock == LockSettings::default());
        let (s, _, w) = parse("[guest_lock]\nstrict = true\ntime_limit = 99999\n").unwrap();
        assert!(s.guest_lock.strict);
        assert_eq!(s.guest_lock.time_limit, MAX_TIME_LIMIT);
        assert!(w.iter().any(|w| w.contains("guest_lock.time_limit")), "{w:?}");
        let (s, _, _) = parse("[guest_lock]\ntime_limit = -5\n").unwrap();
        assert_eq!(s.guest_lock.time_limit, 0);
        // Written back, on the platforms that have it.
        let changed = Settings { guest_lock: LockSettings { strict: true, time_limit: 120 }, ..Default::default() };
        let out = set_all(DEFAULT_FILE, &changed).unwrap();
        let read = parse(&out).unwrap().0.guest_lock;
        if cfg!(any(target_os = "macos", windows)) {
            assert_eq!(read, changed.guest_lock);
            assert!(out.contains("# minutes until"), "comments kept");
        } else {
            assert_eq!(read, LockSettings::default(), "no [guest_lock] where there is no Guest Lock");
            assert!(!out.contains("[guest_lock]"));
        }
        // An old file gains the table when something is saved.
        let old = "[general]\nstart_enabled = true\n";
        let out = set_all(old, &changed).unwrap();
        assert_eq!(parse(&out).unwrap().0.guest_lock.strict, cfg!(any(target_os = "macos", windows)));
    }

    #[test]
    fn choosing_starts_with_every_connected_screen() {
        let mut d = Displays { blur_on: BlurOn::Chosen, ..Displays::default() };
        d.start_choosing(BlurOn::All, &["builtin", "a-b-c"]);
        assert_eq!(d.chosen, ["builtin", "a-b-c"]);
        // Already choosing: switching every screen off stays off.
        d.chosen.clear();
        d.start_choosing(BlurOn::Chosen, &["builtin", "a-b-c"]);
        assert!(d.chosen.is_empty());
        // A screen chosen earlier and still connected is kept as it was.
        d.chosen = vec!["a-b-c".into()];
        d.start_choosing(BlurOn::Active, &["builtin", "a-b-c"]);
        assert_eq!(d.chosen, ["a-b-c"]);
        // Other choices leave the list alone.
        let mut d = Displays::default();
        d.start_choosing(BlurOn::Chosen, &["builtin"]);
        assert!(d.chosen.is_empty());
    }

    #[test]
    fn blur_on_and_chosen_screens_round_trip() {
        let (s, _, warnings) = parse(DEFAULT_FILE).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!((s.displays.blur_on, s.displays.chosen.len()), (BlurOn::All, 0), "the file written on first run agrees");
        // A file from before has no keys: all screens, as before.
        assert_eq!(parse("[displays]\nmode = \"global\"\n").unwrap().0.displays.blur_on, BlurOn::All);
        let mut s = Settings::default();
        s.displays.blur_on = BlurOn::Chosen;
        s.displays.chosen = vec!["builtin".into(), "10ac-a0c4-1#2".into()];
        let text = set_all(DEFAULT_FILE, &s).unwrap();
        assert!(text.contains("blur_on = \"chosen\""), "{text}");
        assert_eq!(parse(&text).unwrap().0.displays, s.displays);
        assert!(parse("[displays]\nblur_on = \"some\"\n").is_err(), "an unknown choice is refused, like any other");
        // Blank and repeated keys are dropped.
        let (s, _, _) = parse("[displays]\nblur_on = \"chosen\"\nchosen = [\"a\", \"\", \"a\", \"b\"]\n").unwrap();
        assert_eq!(s.displays.chosen, ["a", "b"]);
    }

    #[test]
    fn the_app_strip_is_on_by_default_where_there_is_one() {
        let has_strip = cfg!(any(target_os = "macos", windows));
        assert_eq!(Settings::default().general.app_strip, has_strip);
        assert_eq!(parse(DEFAULT_FILE).unwrap().0.general.app_strip, has_strip, "the file written on first run agrees");
        // A file that says off keeps it off: the default only fills in a
        // missing key.
        assert!(!parse("[general]\napp_strip = false\n").unwrap().0.general.app_strip);
        assert_eq!(parse("[general]\nstart_enabled = true\n").unwrap().0.general.app_strip, has_strip);
    }

    #[test]
    fn showing_the_blur_in_captures_is_read_written_and_on_by_default() {
        let (s, _, w) = parse(DEFAULT_FILE).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert!(s.displays.show_in_captures, "the file written on first run: captures show the blur, as before");
        // A file from before the setting: on, and no warning.
        let (s, _, w) = parse("[displays]\nmode = \"global\"\n").unwrap();
        assert!(s.displays.show_in_captures && w.is_empty());
        let mut off = Settings::default();
        off.displays.show_in_captures = false;
        let text = set_all(DEFAULT_FILE, &off).unwrap();
        let (back, _, w) = parse(&text).unwrap();
        if crate::platform::CAPTURE_EXCLUSION {
            assert!(text.contains("show_in_captures = false     # false: screenshots"), "the comment is kept: {text}");
            assert!(!back.displays.show_in_captures && w.is_empty(), "{w:?}");
            assert_eq!(set_all(&text, &back).unwrap(), text, "saving again changes nothing");
        } else {
            // Nothing here can leave it out: the file doesn't gain the key,
            // and a file that says false (shared with a Mac) is read as on.
            assert!(!text.contains("show_in_captures"), "{text}");
            let (s, _, w) = parse("[displays]\nshow_in_captures = false\n").unwrap();
            assert!(s.displays.show_in_captures);
            assert!(w.iter().any(|m| m.contains("show_in_captures")), "{w:?}");
        }
        assert!(parse("[displays]\nshow_in_captures = \"no\"\n").is_err(), "a value of the wrong kind is a file error, like any other");
    }

    #[test]
    fn ignored_match_is_case_insensitive() {
        let mut s = Settings::default();
        s.rules.ignored_apps = vec!["com.apple.finder".into()];
        assert!(s.is_ignored("com.apple.Finder"));
    }
}
