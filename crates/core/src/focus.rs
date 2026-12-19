//! Focus sessions (ADR-043): the blur on for a set time, then back to how
//! it was, with a soft sound and a notification.
//!
//! - Starting turns the blur on and remembers whether it was on before.
//!   With `[focus] look` naming a saved look, that look is *drawn* during
//!   the session (`Engine::plan`); the settings keep the person's own, so
//!   nothing about a session is ever written.
//! - The time runs on the engine's clock (`Engine::tick`), the same one as
//!   Guest Lock's time limit, which the adapters make count sleep. A
//!   session whose time ran out while nobody could see it (asleep, the
//!   session switched out, or noticed more than [`LATE`] seconds after)
//!   ends quietly: no sound and no notification.
//! - Turning the blur off by hand during a session asks first, once
//!   (`Engine::handle`, `Action::AskEndFocus`).
//!
//! No statistics, history or streaks: a session lives in memory only.

use serde::{Deserialize, Serialize};

use crate::looks::Look;
use crate::settings::Settings;

/// The lengths offered in the menus, in minutes.
pub const PRESETS: [u32; 3] = [15, 25, 50];
/// `focal focus` with no length.
pub const DEFAULT_MINUTES: u32 = 25;
/// The longest session, in minutes (Custom… and the command line).
pub const MAX_MINUTES: u32 = 480;
/// A session whose end is noticed this late (s) ended while nobody was
/// there to hear it, so it ends quietly.
pub const LATE: f64 = 5.0;
/// The question asked when the blur is turned off during a session goes
/// by itself after this long (s), as "Keep Focusing".
pub const ASK_FOR: f64 = 10.0;

/// The words, the same on every platform.
pub const DONE_TITLE: &str = "Focus session done";
pub const DONE_BODY: &str = "Nicely done. The blur is back to how you had it.";
pub const ASK_TITLE: &str = "End your focus session?";
pub const KEEP: &str = "Keep Focusing";
pub const END: &str = "End Session";
pub const FOCUS_FOR: &str = "Focus for";
pub const CUSTOM: &str = "Custom…";
/// Said when a session can't start while presenting.
pub const PRESENTING: &str = "Presenter Mode is on, so the blur is already held on; turn it off to start a focus session.";
/// Said when there is no session to end.
pub const NONE: &str = "there is no focus session to end";

/// `[focus]` in the settings file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FocusSettings {
    /// A saved look to draw during sessions; "" for the look in use.
    pub look: String,
    /// Play a soft sound when a session's time is up.
    pub sound: bool,
    /// Show the minutes left next to the menu-bar icon.
    pub menu_bar_minutes: bool,
}

impl Default for FocusSettings {
    fn default() -> Self {
        Self { look: String::new(), sound: true, menu_bar_minutes: false }
    }
}

/// Something to do with a focus session, from wherever it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Start one of this many minutes (or start again, with this length).
    Start(u32),
    /// End it now and put back what was there before.
    Stop,
    /// The answer to "End your focus session?": end it and turn the blur
    /// off (`true`), or keep focusing.
    Answer(bool),
}

/// How a session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Its time ran out. `quiet`: nobody was there to hear it (asleep,
    /// switched out, or noticed late), so no sound and no notification.
    TimeUp { quiet: bool },
    /// End Session: what was there before comes back.
    Stopped,
    /// The blur was turned off, and the session with it.
    TurnedOff,
}

impl Ended {
    /// Whether the adapter plays the sound (if the settings allow) and
    /// posts the notification.
    pub fn announced(self) -> bool {
        self == Ended::TimeUp { quiet: false }
    }
}

/// A session in progress. Never saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    minutes: u32,
    /// When it ends (s, the engine's clock).
    ends: f64,
    /// The blur was on before the first start.
    enabled_before: bool,
    /// The look drawn during it, if `[focus] look` named one.
    look: Option<Look>,
    /// "End your focus session?" is showing.
    asking: bool,
}

impl Session {
    pub fn new(minutes: u32, now: f64, enabled_before: bool, look: Option<Look>) -> Self {
        let minutes = minutes.clamp(1, MAX_MINUTES);
        Self { minutes, ends: now + f64::from(minutes) * 60.0, enabled_before, look, asking: false }
    }

    /// Start again with a new length, keeping what comes back at the end.
    pub fn restart(&mut self, minutes: u32, now: f64) {
        self.minutes = minutes.clamp(1, MAX_MINUTES);
        self.ends = now + f64::from(self.minutes) * 60.0;
    }

    /// The length asked for, in minutes.
    pub fn minutes(&self) -> u32 {
        self.minutes
    }

    pub fn ends(&self) -> f64 {
        self.ends
    }

    pub fn enabled_before(&self) -> bool {
        self.enabled_before
    }

    pub fn look(&self) -> Option<&Look> {
        self.look.as_ref()
    }

    /// The person changed the look during the session: theirs shows from
    /// now on.
    pub fn drop_look(&mut self) {
        self.look = None;
    }

    pub fn asking(&self) -> bool {
        self.asking
    }

    pub fn set_asking(&mut self, asking: bool) {
        self.asking = asking;
    }

    /// To the millisecond: `ends` is `now` plus whole minutes, and the sum
    /// can come back a hair over (60.00000000000001 s), which would read
    /// as a minute more than the session has.
    pub fn seconds_left(&self, now: f64) -> f64 {
        ((self.ends - now) * 1000.0).round().max(0.0) / 1000.0
    }

    /// Whole minutes left, rounded up: "1 min left" until the very end.
    pub fn minutes_left(&self, now: f64) -> u32 {
        (self.seconds_left(now) / 60.0).ceil() as u32
    }

    /// How much of the session is left, 1 at the start to 0 at the end
    /// (the ring round the menu-bar icon).
    pub fn fraction_left(&self, now: f64) -> f64 {
        (self.seconds_left(now) / (f64::from(self.minutes) * 60.0)).clamp(0.0, 1.0)
    }

    /// Whether the time ran out by `now`.
    pub fn over(&self, now: f64) -> bool {
        now >= self.ends
    }

    /// Whether `now` is so long after the end that nobody heard it.
    pub fn late(&self, now: f64) -> bool {
        now - self.ends > LATE
    }
}

/// The session's first menu line: "Focusing · 18 min left".
pub fn label(minutes_left: u32) -> String {
    format!("Focusing · {} min left", minutes_left.max(1))
}

/// The minutes next to the menu-bar icon: "18m".
pub fn short_label(minutes_left: u32) -> String {
    format!("{}m", minutes_left.max(1))
}

/// A preset's menu item: "25 Minutes".
pub fn preset_label(minutes: u32) -> String {
    format!("{minutes} Minutes")
}

/// The look to draw during a session, as the settings say: the saved
/// look `[focus] look` names (case doesn't matter), if there is one.
/// Built-in looks don't count: "Presenting" is Presenter Mode's.
pub fn session_look(s: &Settings) -> Option<Look> {
    let name = s.focus.look.trim();
    if name.is_empty() {
        return None;
    }
    let found = s.looks.iter().find(|l| l.name.eq_ignore_ascii_case(name)).cloned();
    if found.is_none() {
        log::info!("focus: no saved look \"{name}\"; using the look in use");
    }
    found
}

/// A length typed in Custom…, a URL or the command line: "25", "25m",
/// "25 min", "1h" or "1h30". From 1 to [`MAX_MINUTES`].
pub fn parse_minutes(text: &str) -> Result<u32, String> {
    let t = text.trim().to_ascii_lowercase().replace(' ', "");
    let bad = || format!("\"{}\" is not a length: use minutes from 1 to {MAX_MINUTES}, e.g. 25 or 1h30", text.trim());
    let number = |s: &str| -> Result<u32, String> { if s.is_empty() { Ok(0) } else { s.parse::<u32>().map_err(|_| bad()) } };
    let minutes = if let Some((h, m)) = t.split_once('h') {
        let m = m.trim_end_matches("min").trim_end_matches('m');
        number(h)?.checked_mul(60).and_then(|h| h.checked_add(number(m).ok()?)).ok_or_else(bad)?
    } else {
        let m = t.strip_suffix("minutes").or_else(|| t.strip_suffix("mins")).or_else(|| t.strip_suffix("min")).or_else(|| t.strip_suffix('m')).unwrap_or(&t);
        if m.is_empty() {
            return Err(bad());
        }
        number(m)?
    };
    if minutes == 0 || minutes > MAX_MINUTES {
        return Err(format!("a focus session is 1 to {MAX_MINUTES} minutes; {minutes} isn't"));
    }
    Ok(minutes)
}

/// Write `[focus]` into the settings document (macOS and Windows only:
/// other files don't gain the table). A file that has none gets it with a
/// note, the first time anything is saved.
pub(crate) fn write(doc: &mut toml_edit::DocumentMut, f: &FocusSettings) {
    use toml_edit::{Item, Table, value};
    if !cfg!(any(target_os = "macos", windows)) {
        return;
    }
    if !doc.contains_key("focus") {
        let mut t = Table::new();
        t.decor_mut().set_prefix(NOTE);
        doc.insert("focus", Item::Table(t));
    }
    let Some(t) = doc.get_mut("focus").and_then(Item::as_table_like_mut) else { return };
    for (key, v) in [("look", value(f.look.as_str())), ("sound", value(f.sound)), ("menu_bar_minutes", value(f.menu_bar_minutes))] {
        match t.get_mut(key) {
            Some(Item::Value(old)) => {
                let decor = old.decor().clone();
                if let Item::Value(mut new) = v {
                    *new.decor_mut() = decor;
                    *old = new;
                }
            }
            _ => {
                t.insert(key, v);
            }
        }
    }
}

const NOTE: &str = "\n# Focus sessions: the blur on for a set time, from \"Focus for\" in the menu or\n# `focal focus 25`. Nothing about a session is saved, only these.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_read_the_ways_people_type_them() {
        assert_eq!(parse_minutes("25"), Ok(25));
        assert_eq!(parse_minutes(" 25m "), Ok(25));
        assert_eq!(parse_minutes("25 min"), Ok(25));
        assert_eq!(parse_minutes("45 minutes"), Ok(45));
        assert_eq!(parse_minutes("1h"), Ok(60));
        assert_eq!(parse_minutes("1h30"), Ok(90));
        assert_eq!(parse_minutes("1H30M"), Ok(90));
        assert_eq!(parse_minutes("8h"), Ok(MAX_MINUTES));
        for bad in ["", "0", "-5", "abc", "8h1", "481", "m", "25.5", "99999999999"] {
            assert!(parse_minutes(bad).is_err(), "{bad:?} is refused");
        }
    }

    #[test]
    fn the_time_left_counts_down_and_rounds_up() {
        let s = Session::new(25, 100.0, false, None);
        assert_eq!(s.minutes_left(100.0), 25);
        assert_eq!(s.minutes_left(100.0 + 60.0 * 7.0 + 1.0), 18, "18 minutes and a bit: 18");
        assert_eq!(s.minutes_left(100.0 + 25.0 * 60.0 - 10.0), 1, "the last seconds still say 1 min");
        assert_eq!(label(s.minutes_left(100.0 + 25.0 * 60.0 - 10.0)), "Focusing · 1 min left");
        // A start where `now + 60 - now` isn't exactly 60: still 1 min.
        for start in [4.001, 4.004, 10.215, 12345.678] {
            let s = Session::new(1, start, false, None);
            assert_eq!(s.minutes_left(start), 1, "started at {start}");
            assert_eq!(s.seconds_left(start), 60.0, "started at {start}");
        }
        assert!((s.fraction_left(100.0 + 12.5 * 60.0) - 0.5).abs() < 1e-9);
        assert!(!s.over(100.0 + 25.0 * 60.0 - 0.01));
        assert!(s.over(100.0 + 25.0 * 60.0));
        assert!(!s.late(100.0 + 25.0 * 60.0 + LATE));
        assert!(s.late(100.0 + 25.0 * 60.0 + LATE + 0.1));
        assert_eq!(s.fraction_left(1e9), 0.0);
    }

    #[test]
    fn lengths_are_kept_in_range() {
        assert_eq!(Session::new(0, 0.0, true, None).minutes(), 1);
        assert_eq!(Session::new(10_000, 0.0, true, None).minutes(), MAX_MINUTES);
    }

    #[test]
    fn the_session_look_is_a_saved_one_by_name() {
        let mut s = Settings::default();
        assert_eq!(session_look(&s), None, "none chosen");
        s.focus.look = "Deep Work".into();
        assert_eq!(session_look(&s), None, "chosen, but not saved (deleted or renamed)");
        crate::looks::run(&mut s, &crate::looks::Op::Save("Deep work".into())).unwrap();
        assert_eq!(session_look(&s).map(|l| l.name), Some("Deep work".into()), "case doesn't matter");
        s.focus.look = crate::presenter::NAME.into();
        assert_eq!(session_look(&s), None, "the built-in Presenting look is Presenter Mode's");
    }
}
