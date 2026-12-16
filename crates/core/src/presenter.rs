//! Presenter Mode: one switch that makes the screen safe to share (the
//! "presenter profile" of ADR-027). It builds on saved looks (`looks`):
//!
//! - Turning it on keeps the settings from before ([`Before`]) and applies
//!   the built-in, read-only look "Presenting" ([`look`]): a strong blur
//!   over the whole of every screen, with the tint and texture in use.
//! - While it is on, nothing shows what is behind the blur
//!   (`plan::plan_presenting`, `Engine::presenting_refusal`): Peek, Corner
//!   Peek, shake-peek, a click on the desktop and a file drag are off; the
//!   blur can't be turned off (a shake, the toggle hotkey, the menu, a
//!   command); an ignored app in front doesn't pause it; and with no
//!   window in use, every screen is covered.
//! - Changing a setting while presenting changes the settings in use and
//!   nothing else: what was kept from before is not touched.
//! - Turning it off puts back exactly what was kept, whatever was changed
//!   meanwhile.
//!
//! What was kept lives in the settings file, as `[presenter.before]`, and
//! is written in the same save as the Presenting look itself. So the two
//! can't disagree, and a restart in between changes nothing: Focal starts
//! still presenting, and turning it off still restores. Presenter Mode is
//! on exactly while that table is there.
//!
//! On macOS a shortcut from the Shortcuts app can run when presenting
//! starts and when it ends (`start_shortcut`, `end_shortcut`); the adapter
//! runs it and logs how it went.
//!
//! Nothing here detects a shared screen: the switch is manual (see
//! docs/screen-sharing-detection-research.md).

use serde::{Deserialize, Serialize};

use crate::looks::Look;
use crate::settings::{BlurOn, Edge, Effect, Gradient, Settings};

/// The built-in look's name.
pub const NAME: &str = "Presenting";
/// The least blur while presenting, 0–100: enough that text behind it
/// can't be read. A stronger blur of the user's is kept.
pub const MIN_BLUR: i64 = 80;
/// The longest shortcut name, in characters.
pub const MAX_SHORTCUT_NAME: usize = 200;
/// Said when something asks to turn the blur off while presenting.
pub const BLUR_STAYS_ON: &str = "Presenter Mode is on, so the blur stays on. Turn Presenter Mode off first.";

/// `[presenter]` in the settings file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presenter {
    /// macOS: the name of a shortcut in the Shortcuts app to run when
    /// presenting starts. Empty: none.
    pub start_shortcut: String,
    /// The same, for when presenting ends.
    pub end_shortcut: String,
    /// Presenter Mode is on: the settings to go back to. Written by Focal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Before>,
}

/// What Presenter Mode changes, as it was before: everything a look
/// holds, exactly (the dark look and the chosen screens even when they
/// weren't in use), and whether the blur was on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    /// Whether the blur was on (turning Presenter Mode on turns it on).
    /// `None`: whoever turned Presenter Mode on couldn't tell (a settings
    /// window in a process of its own, a hand-edited file). The engine
    /// fills it in as it starts presenting; if it never could, the blur
    /// stays as it is when presenting ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub dark_look: bool,
    pub effect: Effect,
    pub dark: Effect,
    pub gradient: Gradient,
    pub blur_on: BlurOn,
    pub chosen: Vec<String>,
    pub app_wide: bool,
    pub app_strip: bool,
}

impl Default for Before {
    fn default() -> Self {
        Self::capture(&Settings::default(), None)
    }
}

impl Before {
    fn capture(s: &Settings, enabled: Option<bool>) -> Self {
        Self {
            enabled,
            dark_look: s.general.dark_look,
            effect: s.effect.clone(),
            dark: s.dark.clone(),
            gradient: s.gradient.clone(),
            blur_on: s.displays.blur_on,
            chosen: s.displays.chosen.clone(),
            app_wide: s.rules.app_wide,
            app_strip: s.general.app_strip,
        }
    }

    fn restore(self, s: &mut Settings) {
        s.general.dark_look = self.dark_look;
        s.effect = self.effect;
        s.dark = self.dark;
        s.gradient = self.gradient;
        s.displays.blur_on = self.blur_on;
        s.displays.chosen = self.chosen;
        s.rules.app_wide = self.app_wide;
        s.general.app_strip = self.app_strip;
    }

    /// Clamp what a hand-edited file may hold, as for `[effect]`.
    pub(crate) fn validate(&mut self, warnings: &mut Vec<String>) {
        self.effect.validate("presenter.before.effect", warnings);
        self.dark.validate("presenter.before.dark", warnings);
        self.gradient.validate("presenter.before.gradient", warnings);
    }
}

/// Whether Presenter Mode is on.
pub fn on(s: &Settings) -> bool {
    s.presenter.before.is_some()
}

/// An effect as shown while presenting: a real blur of at least
/// [`MIN_BLUR`], fully opaque and in colour. The tint and the texture
/// stay as they are.
fn safe(e: &mut Effect) {
    e.blur = e.blur.max(MIN_BLUR);
    e.blur_free = false;
    e.opacity = 100;
    e.monochrome = 0;
}

/// The built-in look "Presenting", for these settings: their own tint,
/// texture and app-wide focus, with a blur nothing can be read through,
/// over the whole of every screen (no gradient: ADR-027's "Deep mode"),
/// in colour, and without the app strip, which names the apps behind the
/// blur. Read-only: it is made from the settings each time, never saved.
pub fn look(s: &Settings) -> Look {
    let mut look = Look::capture(NAME.to_string(), s);
    safe(&mut look.effect);
    if let Some(dark) = &mut look.dark {
        safe(dark);
    }
    look.gradient.edge = Edge::None;
    look.blur_on = BlurOn::All;
    look.chosen.clear();
    look.app_strip = false;
    look
}

/// Said when Presenter Mode turns on, and off.
pub const ON_SAID: &str = "Presenter Mode is on";
pub const OFF_SAID: &str = "Presenter Mode is off";

/// Whether `name` names the Presenting look. Switching to it turns
/// Presenter Mode on, wherever it is asked from (`looks::run`).
pub fn is_look(name: &str) -> bool {
    name.trim().to_lowercase() == NAME.to_lowercase()
}

/// Turn Presenter Mode on: keep the settings from before (the first
/// time: turning it on again keeps what was first kept) and apply the
/// Presenting look. `enabled`: whether the blur is on now, if the caller
/// can tell (see [`Before::enabled`]).
pub fn start(s: &mut Settings, enabled: Option<bool>) {
    if s.presenter.before.is_none() {
        s.presenter.before = Some(Before::capture(s, enabled));
    }
    look(s).apply_to(s);
}

/// Turn Presenter Mode off: put back exactly what was kept. Returns
/// whether it was presenting. (The blur itself goes back to on or off in
/// the engine, as the settings without `[presenter.before]` are applied.)
pub fn stop(s: &mut Settings) -> bool {
    let Some(before) = s.presenter.before.take() else { return false };
    before.restore(s);
    true
}

/// The shortcut to run as presenting starts (`true`) or ends, if one is set.
pub fn shortcut(s: &Settings, started: bool) -> Option<&str> {
    let name = if started { &s.presenter.start_shortcut } else { &s.presenter.end_shortcut };
    let name = name.trim();
    (!name.is_empty()).then_some(name)
}

/// A shortcut's name as it is kept: trimmed, without characters that
/// can't be typed, and no longer than [`MAX_SHORTCUT_NAME`].
pub fn clean_shortcut_name(text: &str) -> String {
    text.trim().chars().filter(|c| !c.is_control()).take(MAX_SHORTCUT_NAME).collect::<String>().trim().to_string()
}

/// Kept above `[presenter.before]`, so someone reading the file knows
/// what it is.
const BEFORE_NOTE: &str = "\n# Presenter Mode is on. Focal wrote this: the settings to go back to when it is\n# turned off. Deleting it ends Presenter Mode without going back to them.\n";

/// Write `[presenter]` into the settings document: the two shortcut names
/// (macOS only: other platforms have no Shortcuts app, so their files
/// don't gain the keys), and `[presenter.before]` while presenting.
pub(crate) fn write(doc: &mut toml_edit::DocumentMut, p: &Presenter) {
    write_with(doc, p, cfg!(target_os = "macos"));
}

/// [`write`], with or without the shortcut names (`shortcuts`).
fn write_with(doc: &mut toml_edit::DocumentMut, p: &Presenter, shortcuts: bool) {
    use toml_edit::{Array, Item, Table, Value};
    if !shortcuts && p.before.is_none() && !doc.contains_key("presenter") {
        return;
    }
    let entry = doc.entry("presenter").or_insert(toml_edit::table());
    let Some(table) = entry.as_table_mut() else { return };
    // Set a value, keeping the comment beside it.
    fn put(t: &mut Table, key: &str, value: Value) {
        match t.get_mut(key).and_then(Item::as_value_mut) {
            Some(existing) => {
                let decor = existing.decor().clone();
                *existing = value;
                *existing.decor_mut() = decor;
            }
            None => {
                t.insert(key, Item::Value(value));
            }
        }
    }
    if shortcuts {
        put(table, "start_shortcut", p.start_shortcut.as_str().into());
        put(table, "end_shortcut", p.end_shortcut.as_str().into());
    }
    let Some(b) = &p.before else {
        table.remove("before");
        if table.is_empty() {
            doc.remove("presenter");
        }
        return;
    };
    // Focal's own table: written whole each time.
    let mut before = Table::new();
    before.decor_mut().set_prefix(BEFORE_NOTE);
    if let Some(enabled) = b.enabled {
        put(&mut before, "enabled", enabled.into());
    }
    put(&mut before, "dark_look", b.dark_look.into());
    put(&mut before, "blur_on", crate::settings::blur_on_name(b.blur_on).into());
    let mut chosen = Array::new();
    for k in &b.chosen {
        chosen.push(k.as_str());
    }
    put(&mut before, "chosen", Value::Array(chosen));
    put(&mut before, "app_wide", b.app_wide.into());
    put(&mut before, "app_strip", b.app_strip.into());
    for (name, values) in [
        ("effect", crate::settings::effect_values(&b.effect)),
        ("dark", crate::settings::effect_values(&b.dark)),
        ("gradient", crate::settings::gradient_values(&b.gradient)),
    ] {
        let mut t = Table::new();
        for (key, value) in values {
            put(&mut t, key, value);
        }
        before.insert(name, Item::Table(t));
    }
    table.insert("before", Item::Table(before));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{DEFAULT_FILE, Texture, parse, set_all};

    /// Settings nobody should share a screen with: a weak blur over half
    /// the screen, see-through, grey, on one screen, with the app strip.
    fn unsafe_settings() -> Settings {
        let mut s = Settings::default();
        s.effect.blur = 20;
        s.effect.opacity = 60;
        s.effect.monochrome = 70;
        s.effect.tint = "orange".into();
        s.effect.tint_opacity = 33;
        s.effect.texture = Texture::Frost;
        s.effect.texture_strength = 55;
        s.gradient.edge = Edge::Bottom;
        s.gradient.reach = 45;
        s.displays.blur_on = BlurOn::Chosen;
        s.displays.chosen = vec!["builtin".into()];
        s.rules.app_wide = true;
        s.general.app_strip = true;
        s
    }

    #[test]
    fn the_presenting_look_is_safe_to_share_and_keeps_the_tint_and_texture() {
        let s = unsafe_settings();
        let look = look(&s);
        assert_eq!(look.name, "Presenting");
        let e = &look.effect;
        assert_eq!((e.blur, e.blur_free, e.opacity, e.monochrome), (MIN_BLUR, false, 100, 0), "a strong, opaque blur in colour");
        assert_eq!((e.tint.as_str(), e.tint_opacity, e.texture, e.texture_strength), ("orange", 33, Texture::Frost, 55), "the user's tint and texture");
        assert_eq!((look.gradient.edge, look.gradient.reach), (Edge::None, 45), "the whole screen; the gradient's shape is kept for later");
        assert_eq!((look.blur_on, look.chosen.len(), look.app_strip, look.app_wide), (BlurOn::All, 0, false, true));

        // A stronger blur is kept; blur-free is not a blur.
        let mut s = Settings::default();
        s.effect.blur = 95;
        s.effect.blur_free = true;
        let e = super::look(&s).effect;
        assert_eq!((e.blur, e.blur_free), (95, false));

        // With a look for dark mode, both are made safe.
        s.general.dark_look = true;
        s.dark.blur = 10;
        s.dark.monochrome = 100;
        let dark = super::look(&s).dark.expect("the dark look");
        assert_eq!((dark.blur, dark.monochrome), (MIN_BLUR, 0));
        assert!(is_look(" presenting ") && is_look("PRESENTING") && !is_look("Presenter"));
    }

    #[test]
    fn on_keeps_what_was_there_and_off_puts_exactly_that_back() {
        let original = unsafe_settings();
        let mut s = original.clone();
        assert!(!on(&s));
        start(&mut s, Some(false));
        assert!(on(&s));
        assert!(look(&s).matches(&s), "the Presenting look is what is in use");
        assert_eq!((s.effect.blur, s.displays.blur_on, s.general.app_strip, s.gradient.edge), (MIN_BLUR, BlurOn::All, false, Edge::None));
        assert_eq!(s.displays.chosen, ["builtin"], "the chosen screens stay listed");

        // Changing settings while presenting changes the ones in use only.
        let kept = s.presenter.before.clone();
        s.effect.blur = 90;
        s.effect.tint = "blue".into();
        s.rules.app_wide = false;
        s.displays.chosen.push("another".into());
        s.general.dark_look = true;
        s.dark.blur = 5;
        assert_eq!(s.presenter.before, kept, "what was kept is not touched");
        // On again (a second switch, the look picked again): still the first.
        start(&mut s, Some(true));
        assert_eq!(s.presenter.before, kept);
        assert_eq!(kept.as_ref().and_then(|b| b.enabled), Some(false), "the blur was off before");

        assert!(stop(&mut s));
        assert_eq!(s, original, "exactly as before, whatever was changed meanwhile");
        assert!(!stop(&mut s), "not presenting: nothing to put back");
    }

    #[test]
    fn what_a_look_doesnt_hold_is_left_alone() {
        let mut s = unsafe_settings();
        start(&mut s, Some(true));
        // Changed while presenting: not Presenter Mode's to undo.
        s.rules.ignored_apps.push("com.example.app".into());
        s.hotkeys.pin = "ctrl+alt+shift+k".into();
        s.gestures.sensitivity = 9;
        s.presenter.start_shortcut = "Lights".into();
        stop(&mut s);
        assert!(s.rules.ignored_apps.contains(&"com.example.app".to_string()));
        assert_eq!((s.hotkeys.pin.as_str(), s.gestures.sensitivity, s.presenter.start_shortcut.as_str()), ("ctrl+alt+shift+k", 9, "Lights"));
    }

    #[test]
    fn it_survives_a_restart_through_the_settings_file() {
        let original = unsafe_settings();
        let file = set_all(DEFAULT_FILE, &original).unwrap();
        let mut s = original.clone();
        start(&mut s, Some(true));
        s.effect.blur = 88;
        let presenting = set_all(&file, &s).unwrap();
        assert!(presenting.contains("[presenter.before]") && presenting.contains("# Presenter Mode is on."), "{presenting}");
        for table in ["[presenter.before.effect]", "[presenter.before.dark]", "[presenter.before.gradient]"] {
            assert!(presenting.contains(table), "{table} in:\n{presenting}");
        }

        // Focal starts again and reads the file: still presenting, with
        // everything it needs to go back.
        let (mut again, _, warnings) = parse(&presenting).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(again, s);
        assert!(on(&again));
        assert_eq!(set_all(&presenting, &again).unwrap(), presenting, "writing again changes nothing");

        assert_eq!(again.presenter.before.as_ref().and_then(|b| b.enabled), Some(true), "and whether the blur was on");
        assert!(stop(&mut again));
        assert_eq!(again, original);
        let after = set_all(&presenting, &again).unwrap();
        assert_eq!(after, file, "the file is as it was before presenting, to the byte");
        assert!(!after.contains("before"));
    }

    #[test]
    fn the_file_has_nothing_of_it_until_it_is_used() {
        let (s, _, w) = parse(DEFAULT_FILE).unwrap();
        assert!(w.is_empty() && !on(&s));
        assert_eq!(s.presenter, Presenter::default());
        assert!(!DEFAULT_FILE.contains("before"));
        // The shortcut names are for the Shortcuts app: macOS only.
        assert_eq!(DEFAULT_FILE.contains("[presenter]"), cfg!(target_os = "macos"));
        let written = set_all("[effect]\nblur = 40\n", &parse("[effect]\nblur = 40\n").unwrap().0).unwrap();
        assert_eq!(written.contains("[presenter]"), cfg!(target_os = "macos"), "{written}");
        // A file from before Presenter Mode reads as not presenting.
        assert!(!on(&parse("[effect]\nblur = 40\n").unwrap().0));
    }

    #[test]
    fn a_hand_edited_before_table_is_read_and_repaired() {
        // Half a table: the rest is the defaults, and bad values are clamped.
        let text = "[presenter.before]\nenabled = false\napp_strip = true\n[presenter.before.effect]\nblur = 300\n[presenter.before.gradient]\nreach = -3\n";
        let (mut s, _, w) = parse(text).unwrap();
        assert!(on(&s));
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!(s.presenter.before.as_ref().and_then(|b| b.enabled), Some(false));
        assert!(stop(&mut s));
        assert_eq!((s.effect.blur, s.gradient.reach, s.general.app_strip), (100, 0, true));
        assert_eq!(s.effect.tint_opacity, Settings::default().effect.tint_opacity);
        assert!(parse("[presenter.before]\nblur_on = \"some\"\n").is_err(), "a wrong value is a file error, as anywhere");
        // Written by something that couldn't tell whether the blur was on:
        // the key is left out, and read back as not known.
        let mut s = Settings::default();
        start(&mut s, None);
        let text = set_all(DEFAULT_FILE, &s).unwrap();
        assert!(text.contains("[presenter.before]") && !text.lines().any(|l| l.starts_with("enabled")), "{text}");
        assert_eq!(parse(&text).unwrap().0.presenter.before.and_then(|b| b.enabled), None);
    }

    /// Windows and Linux files have no `[presenter]` table until Presenter
    /// Mode is on, and none again after: checked here on every platform.
    #[test]
    fn without_shortcut_names_the_table_comes_and_goes_and_leaves_the_file_as_it_was() {
        let text = "# Mine.\n[effect]\nblur = 40   # the usual\n\n[hotkeys]\ntoggle = \"\"\n";
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        write_with(&mut doc, &Presenter::default(), false);
        assert_eq!(doc.to_string(), text, "not presenting: nothing is written");
        let mut s = Settings::default();
        start(&mut s, Some(true));
        write_with(&mut doc, &s.presenter, false);
        let presenting = doc.to_string();
        assert!(presenting.contains("[presenter.before]") && !presenting.contains("start_shortcut"), "{presenting}");
        assert_eq!(parse(&presenting).unwrap().0.presenter.before, s.presenter.before, "read back whole");
        // Written again while presenting: the same text.
        write_with(&mut doc, &s.presenter, false);
        assert_eq!(doc.to_string(), presenting);
        stop(&mut s);
        write_with(&mut doc, &s.presenter, false);
        assert_eq!(doc.to_string(), text, "off: the file is as it was, to the byte");
    }

    #[test]
    fn shortcut_names() {
        let mut s = Settings::default();
        assert_eq!((shortcut(&s, true), shortcut(&s, false)), (None, None), "none by default");
        s.presenter.start_shortcut = "  Meeting Lights ".into();
        s.presenter.end_shortcut = "   ".into();
        assert_eq!((shortcut(&s, true), shortcut(&s, false)), (Some("Meeting Lights"), None));
        assert_eq!(clean_shortcut_name("  Do Not\tDisturb\n "), "Do NotDisturb");
        assert_eq!(clean_shortcut_name(&"x".repeat(500)).chars().count(), MAX_SHORTCUT_NAME);
        assert_eq!(clean_shortcut_name(" \n "), "");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_shortcut_names_are_written_and_keep_their_comments() {
        let mut s = Settings::default();
        s.presenter.start_shortcut = "Meeting \"Lights\"".into();
        let text = set_all(DEFAULT_FILE, &s).unwrap();
        // However the quotes in the name are written, the key keeps its line.
        let line = text.lines().find(|l| l.starts_with("start_shortcut")).expect("the key is there");
        assert!(line.contains("Lights"), "{line}");
        assert!(text.contains("# a shortcut in the Shortcuts app to run when Presenter Mode turns on"), "{text}");
        assert_eq!(parse(&text).unwrap().0.presenter, s.presenter);
    }
}
