//! The parts of the app controller that are the same on every platform:
//! timings, what the panel and commands remember to turn back on, how
//! requests from URLs and the command line become commands, how each
//! display's change is animated, the no-window grace period, and loading
//! and saving settings. The adapter keeps only what needs the OS: timers,
//! windows, drawing and menus.

use crate::command::{Command, Suspension};
use crate::engine::{Engine, Status};
use crate::plan::Plan;
use crate::remote::{Edit, Last, Switch};
use crate::settings::{self, Edge, Effect, Resolved, Settings, SettingsFile};

/// Safety re-check of focus and order (S4), and settings-file poll (s).
pub const TICK: f64 = 0.25;
/// Wait for displays to settle before rebuilding (ADR-021), in seconds.
pub const REBUILD_DELAY: f64 = 0.5;
/// Settings changed in the panel are saved this long after the last
/// change, so dragging a slider writes the file once (s).
pub const SAVE_DELAY: f64 = 0.3;
/// Frame interval while a fade runs (fast enough for 120 Hz displays).
pub const FRAME: f64 = 1.0 / 120.0;
/// An app that has just come to the front often has no window on screen
/// for a moment (it is launching, or still ordering its window in). Wait
/// this long (s) before treating "no window" as real, or every launch
/// flickers.
pub const NO_WINDOW_GRACE: f64 = 0.3;
/// The cursor reveal takes at least this long (s), so the sweep shows.
pub const REVEAL_TIME: f64 = 0.55;
/// While the privacy curtain is up, look at the windows this often (s). A
/// window that comes forward (a click passes through the blur, an app
/// opens one) lands in front of it; each look puts the curtain back on top.
/// A look is a round trip to the window server off the main thread, 1 to
/// 2 ms on the Mac (S2), as a guest lock's watch.
pub const CURTAIN_WATCH: f64 = 0.1;

/// How a display's overlay goes to its new target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    /// How long a full change takes (s); 0: at once.
    pub seconds: f64,
    /// Grow or shrink from the pointer (the cursor reveal) instead of fading.
    pub sweep: bool,
}

/// How a display's overlay changes for `plan`, on every platform.
/// `cursor`: the reveal from the pointer is chosen (and motion isn't
/// reduced). `shows_or_hides`: the overlay appears or goes, rather than
/// moving between windows.
///
/// The privacy curtain comes up at once, under about a frame: no fade and
/// no sweep, whatever the settings say. Taking it down is the plan after
/// it, which changes as the blur always does: a fade, or with the cursor
/// reveal a sweep (taking at least `REVEAL_TIME`, so it can be seen) where
/// the blur goes away entirely.
pub fn transition(plan: &Plan, cursor: bool, shows_or_hides: bool) -> Transition {
    if plan.curtain {
        return Transition { seconds: 0.0, sweep: false };
    }
    let fade = f64::from(plan.effect.fade_ms) / 1000.0;
    if cursor && shows_or_hides { Transition { seconds: fade.max(REVEAL_TIME), sweep: true } } else { Transition { seconds: fade, sweep: false } }
}

/// The gradient edge and monochrome amount to restore when the panel or a
/// command turns them back on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    pub edge: Edge,
    pub mono: i64,
}

impl Memory {
    /// Start from the settings in use: their edge and amount if on, else
    /// the bottom edge and full monochrome.
    pub fn new(s: &Settings) -> Self {
        Self {
            edge: match s.gradient.edge {
                Edge::None => Edge::Bottom,
                edge => edge,
            },
            mono: if s.effect.monochrome > 0 { s.effect.monochrome } else { 100 },
        }
    }

    pub fn last(&self) -> Last {
        Last { edge: self.edge, monochrome: self.mono }
    }

    /// Apply a URL or command-line edit to `current` (the editable view),
    /// remembering what it turned off. `screens`: the connected screens.
    /// `None`: nothing changed.
    pub fn apply_edit(&mut self, edit: &Edit, current: &Settings, screens: &[crate::geometry::Display]) -> Result<Option<Settings>, String> {
        let mut s = current.clone();
        edit.apply(&mut s, self.last(), screens)?;
        if current.gradient.edge != Edge::None && s.gradient.edge == Edge::None {
            self.edge = current.gradient.edge;
        }
        if current.effect.monochrome > 0 && s.effect.monochrome == 0 {
            self.mono = current.effect.monochrome;
        }
        Ok((s != *current).then_some(s))
    }

    /// The panel's monochrome switch: off remembers a partial value for
    /// the next on.
    pub fn toggle_mono(&mut self, e: &mut Effect) {
        e.monochrome = match e.monochrome {
            0 => self.mono,
            v => {
                self.mono = v;
                0
            }
        };
    }

    /// The panel's gradient switch: off remembers the edge for the next on.
    pub fn toggle_gradient(&mut self, s: &mut Settings) {
        s.gradient.edge = match s.gradient.edge {
            Edge::None => self.edge,
            edge => {
                self.edge = edge;
                Edge::None
            }
        };
    }
}

/// The command for "ignore the app in front" (on, off or toggle), or
/// `None` when it is already as asked.
pub fn ignore_frontmost(status: &Status, settings: &Settings, switch: Switch) -> Result<Option<Command>, String> {
    let Some(id) = status.frontmost.as_ref().and_then(|a| a.id.clone()) else {
        return Err("no app in front to ignore".into());
    };
    let ignored = settings.is_ignored(&id);
    Ok(match (ignored, switch.resolve(ignored)) {
        (false, true) => Some(Command::IgnoreApp(id)),
        (true, false) => Some(Command::UnignoreApp(id)),
        _ => None,
    })
}

/// A peek asked for by URL or command line: the command to start it. The
/// adapter ends it after the requested time with `Resume(Peek)`.
pub fn start_peek(engine: &Engine) -> Result<Command, String> {
    if engine.curtain() {
        return Err("everything is hidden; take the curtain down to see what's behind it".into());
    }
    if engine.presenting() {
        return Err("Presenter Mode is on, so peeking is off".into());
    }
    if !engine.enabled() {
        return Err("the blur is off, so there is nothing to peek behind".into());
    }
    Ok(Command::Suspend(Suspension::Peek))
}

/// Something to do with a saved look (`looks::Op`), from wherever it was
/// asked: the settings after it, validated, ready for
/// `Command::ApplySettings` and to be saved, and what was done, to say.
/// Applying a look is a change to the settings like any other. Not during
/// a guest lock, which holds every settings change.
pub fn look(engine: &Engine, op: &crate::looks::Op) -> Result<(Settings, Resolved, String), String> {
    if engine.lock().locked() {
        return Err(crate::lock::REFUSAL.into());
    }
    let mut s = engine.settings().clone();
    // Switching to "Presenting" turns Presenter Mode on (`looks::run`).
    let done = crate::looks::run(&mut s, op)?;
    let (r, warnings) = s.validate();
    for w in warnings {
        log::warn!("settings: {w}");
    }
    Ok((s, r, done))
}

/// Turn Presenter Mode on or off (`presenter`), from wherever it was
/// asked: the settings after it, validated, ready for
/// `Command::ApplySettings` and to be saved, and what was done, to say.
/// `None`: it is already as asked. Turning it on keeps the settings from
/// before in the settings themselves, so they are saved with it; turning
/// it off puts exactly those back. Not during a guest lock, which holds
/// every settings change.
pub fn present(engine: &Engine, switch: Switch) -> Result<Option<(Settings, Resolved, String)>, String> {
    if engine.lock().locked() {
        return Err(crate::lock::REFUSAL.into());
    }
    let on = engine.presenting();
    if switch.resolve(on) == on {
        return Ok(None);
    }
    let mut s = engine.settings().clone();
    let done = if on {
        crate::presenter::stop(&mut s);
        crate::presenter::SAID_OFF
    } else {
        crate::presenter::start(&mut s, engine.enabled());
        crate::presenter::SAID_ON
    };
    let (r, warnings) = s.validate();
    for w in warnings {
        log::warn!("settings: {w}");
    }
    Ok(Some((s, r, done.to_string())))
}

/// A focus session asked for (ADR-043), from wherever: the command to
/// send, or why it can't be done now, to say.
pub fn focus(engine: &Engine, op: crate::focus::Op) -> Result<Command, String> {
    match engine.focus_refusal(op) {
        Some(why) => Err(why.to_string()),
        None => Ok(Command::Focus(op)),
    }
}

/// The changelog, told which version is running. Focal makes no network
/// requests (ADR-026), so it can't check for updates itself: the page, in
/// the browser, compares this version with the latest release.
pub fn updates_url() -> String {
    format!("https://tryfocal.elabo.me/changelog?have={}", env!("CARGO_PKG_VERSION"))
}

/// Holds off "the front app has no window" for [`NO_WINDOW_GRACE`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoWindowGrace {
    since: Option<f64>,
}

impl NoWindowGrace {
    /// `no_window`: the plan says the front app has no window. Returns how
    /// long (s) to keep what is on screen before looking again, or `None`
    /// to draw the plan now.
    pub fn wait(&mut self, no_window: bool, now: f64) -> Option<f64> {
        if !no_window {
            self.since = None;
            return None;
        }
        let left = *self.since.get_or_insert(now) + NO_WINDOW_GRACE - now;
        (left > 0.0).then_some(left)
    }
}

/// The text of our last save. The file watcher reads it back a moment
/// later, maybe after newer changes: applying it then would undo them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveEcho {
    written: Option<String>,
}

impl SaveEcho {
    pub fn saved(&mut self, text: String) {
        self.written = Some(text);
    }

    /// Whether `text`, just read from the file, is our own last save.
    /// Other text means the file has moved on: our save can't come back,
    /// so it is forgotten, and a later file with the same text is applied
    /// (the settings window switching something off and on again).
    pub fn is_echo(&mut self, text: &str) -> bool {
        if self.written.as_deref() == Some(text) {
            return true;
        }
        self.written = None;
        false
    }
}

/// Read the settings file (writing the defaults if there is none). A file
/// with errors is reported and the defaults are used until it is fixed.
pub fn load(file: &SettingsFile) -> (Settings, Resolved) {
    let text = file.load_or_create().unwrap_or_else(|e| {
        log::error!("cannot read {}: {e}; using defaults", file.path.display());
        settings::DEFAULT_FILE.to_string()
    });
    match settings::parse(&text) {
        Ok((s, r, warnings)) => {
            for w in warnings {
                log::warn!("settings: {w}");
            }
            (s, r)
        }
        Err(e) => {
            log::error!("settings file has an error, using defaults until it is fixed: {e}");
            let mut s = Settings::default();
            let (r, _) = s.validate();
            (s, r)
        }
    }
}

/// The settings file's new text: the settings to apply, or `None` if it
/// has an error or changes nothing.
pub fn reload(engine: &Engine, text: &str) -> Option<(Settings, Resolved)> {
    match settings::parse(text) {
        Ok((s, r, warnings)) => {
            for w in warnings {
                log::warn!("settings: {w}");
            }
            if &s != engine.settings() || &r != engine.resolved() {
                log::info!("settings reloaded");
                Some((s, r))
            } else {
                None
            }
        }
        Err(e) => {
            log::error!("settings file not applied, fix it and save again: {e}");
            None
        }
    }
}

/// The settings after an edit to the editable view (light or dark look),
/// validated, ready for `Command::ApplySettings`.
pub fn from_view(engine: &Engine, view: Settings) -> (Settings, Resolved) {
    let mut s = engine.settings().from_view(view, engine.environment().dark);
    let (r, warnings) = s.validate();
    for w in warnings {
        log::warn!("settings: {w}");
    }
    (s, r)
}

/// Number items that read the same: "Safari", "Safari" become
/// "Safari · window 1", "Safari · window 2" (windows have no titles to
/// tell them apart without extra permissions).
pub fn number_duplicates(names: &mut [String]) {
    let original = names.to_vec();
    for (i, name) in names.iter_mut().enumerate() {
        if original.iter().filter(|n| **n == original[i]).count() > 1 {
            let k = original[..=i].iter().filter(|n| **n == original[i]).count();
            *name = format!("{} · window {k}", original[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::App;
    use crate::settings::Texture;

    fn status_with(id: Option<&str>) -> Status {
        Status {
            enabled: true,
            suspended: Vec::new(),
            bypass: None,
            frontmost: Some(App { pid: 7, id: id.map(String::from), name: None }),
            blur_unavailable: false,
            focused_pinned: false,
            pins: 0,
            locked: false,
            curtain: false,
            presenting: false,
            front_ignored: false,
            look: None,
            displays: Vec::new(),
            active_display: None,
            capture: crate::plan::Capture::Shown,
            focus: None,
            onlooker: crate::onlooker::State::Off,
            curtain_by_guard: false,
        }
    }

    #[test]
    fn memory_starts_from_the_settings() {
        let mut s = Settings::default();
        s.gradient.edge = Edge::None;
        s.effect.monochrome = 0;
        assert_eq!(Memory::new(&s), Memory { edge: Edge::Bottom, mono: 100 });
        s.gradient.edge = Edge::Left;
        s.effect.monochrome = 40;
        assert_eq!(Memory::new(&s), Memory { edge: Edge::Left, mono: 40 });
    }

    #[test]
    fn edits_remember_what_they_turn_off() {
        let mut s = Settings::default();
        s.gradient.edge = Edge::Top;
        s.effect.monochrome = 60;
        let mut m = Memory::new(&s);
        let off = m.apply_edit(&Edit::Ambient(Switch::Off), &s, &[]).unwrap().unwrap();
        assert_eq!(off.gradient.edge, Edge::None);
        let off = m.apply_edit(&Edit::Monochrome(Switch::Off), &off, &[]).unwrap().unwrap();
        assert_eq!(off.effect.monochrome, 0);
        assert_eq!(m, Memory { edge: Edge::Top, mono: 60 });
        let on = m.apply_edit(&Edit::Ambient(Switch::On), &off, &[]).unwrap().unwrap();
        assert_eq!(on.gradient.edge, Edge::Top);
        let on = m.apply_edit(&Edit::Monochrome(Switch::Toggle), &on, &[]).unwrap().unwrap();
        assert_eq!(on.effect.monochrome, 60);
        assert_eq!(m.apply_edit(&Edit::Ambient(Switch::On), &on, &[]), Ok(None), "no change");
        let grain = m.apply_edit(&Edit::Grain(30), &on, &[]).unwrap().unwrap();
        assert_eq!(grain.effect.texture, Texture::Grain);
    }

    #[test]
    fn panel_switches_remember_partial_values() {
        let mut s = Settings::default();
        s.effect.monochrome = 35;
        s.gradient.edge = Edge::Right;
        let mut m = Memory::new(&s);
        m.toggle_mono(&mut s.effect);
        assert_eq!(s.effect.monochrome, 0);
        m.toggle_mono(&mut s.effect);
        assert_eq!(s.effect.monochrome, 35);
        m.toggle_gradient(&mut s);
        assert_eq!(s.gradient.edge, Edge::None);
        m.toggle_gradient(&mut s);
        assert_eq!(s.gradient.edge, Edge::Right);
    }

    #[test]
    fn ignore_frontmost_by_switch() {
        let mut settings = Settings::default();
        settings.rules.ignored_apps = vec!["a.b".into()];
        let ignored = status_with(Some("a.b"));
        let other = status_with(Some("c.d"));
        assert_eq!(ignore_frontmost(&other, &settings, Switch::On), Ok(Some(Command::IgnoreApp("c.d".into()))));
        assert_eq!(ignore_frontmost(&ignored, &settings, Switch::On), Ok(None));
        assert_eq!(ignore_frontmost(&ignored, &settings, Switch::Toggle), Ok(Some(Command::UnignoreApp("a.b".into()))));
        assert_eq!(ignore_frontmost(&other, &settings, Switch::Off), Ok(None));
        assert!(ignore_frontmost(&status_with(None), &settings, Switch::On).is_err());
    }

    #[test]
    fn no_window_grace() {
        let mut g = NoWindowGrace::default();
        assert_eq!(g.wait(false, 1.0), None);
        let close = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 1e-9);
        assert!(close(g.wait(true, 1.0), NO_WINDOW_GRACE));
        let left = g.wait(true, 1.1).unwrap();
        assert!((left - (NO_WINDOW_GRACE - 0.1)).abs() < 1e-9);
        assert_eq!(g.wait(true, 1.0 + NO_WINDOW_GRACE), None, "grace over: draw it");
        assert_eq!(g.wait(false, 2.0), None);
        assert!(close(g.wait(true, 2.0), NO_WINDOW_GRACE), "a new grace after a window showed");
    }

    #[test]
    fn save_echo() {
        let mut e = SaveEcho::default();
        assert!(!e.is_echo("x"));
        e.saved("x".into());
        assert!(e.is_echo("x"));
        assert!(e.is_echo("x"), "the watcher may report one save twice");
        assert!(!e.is_echo("y"));
        assert!(!e.is_echo("x"), "changed and changed back by someone else");
    }

    #[test]
    fn numbers_duplicates() {
        let mut names: Vec<String> = ["Safari", "Notes", "Safari", "Safari"].map(String::from).to_vec();
        number_duplicates(&mut names);
        assert_eq!(names, ["Safari · window 1", "Notes", "Safari · window 2", "Safari · window 3"]);
    }

    #[test]
    fn reload_ignores_unchanged_and_broken_files() {
        let (s, r, _) = settings::parse(settings::DEFAULT_FILE).unwrap();
        let engine = Engine::new(s, r);
        assert_eq!(reload(&engine, settings::DEFAULT_FILE), None);
        assert_eq!(reload(&engine, "blur = ["), None);
        let (s, _) = reload(&engine, "[effect]\nblur = 12\n").unwrap();
        assert_eq!(s.effect.blur, 12);
    }

    #[test]
    fn peek_needs_the_blur_on() {
        let (s, r, _) = settings::parse(settings::DEFAULT_FILE).unwrap();
        let mut engine = Engine::new(s, r);
        engine.handle(Command::On, crate::command::Source::Cli);
        assert_eq!(start_peek(&engine), Ok(Command::Suspend(Suspension::Peek)));
        engine.handle(Command::Off, crate::command::Source::Cli);
        assert!(start_peek(&engine).is_err());
        engine.handle(Command::On, crate::command::Source::Cli);
        engine.handle(Command::Curtain(Switch::On), crate::command::Source::Cli);
        assert!(start_peek(&engine).unwrap_err().contains("curtain"), "nothing to peek behind the curtain");
    }

    #[test]
    fn a_look_is_a_settings_change_like_any_other() {
        use crate::looks::Op;
        let (s, r, _) = settings::parse(settings::DEFAULT_FILE).unwrap();
        let mut engine = Engine::new(s, r);
        let apply = |engine: &mut Engine, op: Op| {
            let (s, r, said) = look(engine, &op)?;
            let actions = engine.handle(Command::ApplySettings(Box::new((s, r))), crate::command::Source::Menu);
            Ok::<_, String>((said, actions))
        };
        assert_eq!(engine.status().look, None);
        assert_eq!(apply(&mut engine, Op::Save("Default".into())).unwrap().0, "Saved \"Default\"");
        assert_eq!(engine.status().look.as_deref(), Some("Default"), "the settings match it");
        // Change the look by hand: no look is in use; then switch back.
        let (s, r, _) = settings::parse("[effect]\nblur = 9\n[[looks]]\nname = \"Default\"\n").unwrap();
        engine.handle(Command::ApplySettings(Box::new((s, r))), crate::command::Source::SettingsFile);
        assert_eq!((engine.plan().effect.blur_radius, engine.status().look), (crate::plan::blur_radius(9), None));
        apply(&mut engine, Op::Apply("default".into())).unwrap();
        assert_eq!(engine.settings().effect.blur, Settings::default().effect.blur);
        assert_eq!(engine.plan().effect.blur_radius, crate::plan::blur_radius(Settings::default().effect.blur), "drawn at once, as any change");
        assert_eq!(engine.status().look.as_deref(), Some("Default"));
        // A shortcut is registered as the settings are applied.
        let (_, actions) = apply(&mut engine, Op::Shortcut("Default".into(), "ctrl+alt+shift+1".into())).unwrap();
        assert!(matches!(actions.as_slice(), [crate::engine::Action::RegisterHotkeys(h)] if h.looks.len() == 1), "{actions:?}");
        assert!(apply(&mut engine, Op::Apply("Nope".into())).is_err());
        // A guest lock holds every settings change, looks too.
        engine.allow_guest_lock();
        engine.observe(crate::geometry::Snapshot {
            displays: vec![crate::geometry::Display::new(1, crate::geometry::Rect::new(0.0, 0.0, 800.0, 600.0))],
            windows: vec![crate::geometry::Window { id: 7, pid: 42, frame: crate::geometry::Rect::new(0.0, 0.0, 300.0, 200.0) }],
            frontmost: Some(App { pid: 42, id: None, name: None }),
            ..Default::default()
        });
        engine.handle(Command::Lock, crate::command::Source::Hotkey);
        assert_eq!(look(&engine, &Op::Apply("Default".into())), Err(crate::lock::REFUSAL.to_string()));
    }

    #[test]
    fn presenter_mode_is_a_settings_change_that_can_be_undone() {
        use crate::looks::Op;
        let (s, r, _) = settings::parse("[effect]\nblur = 30\ntint = \"red\"\n[general]\napp_strip = true\n").unwrap();
        let original = s.clone();
        let mut engine = Engine::new(s, r);
        let apply = |engine: &mut Engine, s: Settings, r: Resolved| engine.handle(Command::ApplySettings(Box::new((s, r))), crate::command::Source::Menu);
        assert_eq!(present(&engine, Switch::Off), Ok(None), "already off");
        let (s, r, said) = present(&engine, Switch::Toggle).unwrap().unwrap();
        assert_eq!(said, "Presenter Mode is on");
        assert_eq!(apply(&mut engine, s, r), vec![crate::engine::Action::Presenting(true)]);
        assert!(engine.presenting());
        assert_eq!((engine.settings().effect.blur, engine.settings().effect.tint.as_str(), engine.settings().general.app_strip), (crate::presenter::MIN_BLUR, "red", false));
        assert_eq!(present(&engine, Switch::On), Ok(None), "already on");
        assert!(start_peek(&engine).unwrap_err().contains("Presenter Mode"));

        // A change while presenting, then a look, change the settings in
        // use only.
        let (s, r, _) = look(&engine, &Op::Save("While presenting".into())).unwrap();
        apply(&mut engine, s, r);
        let mut s = engine.settings().clone();
        s.effect.tint = "blue".into();
        let (r, _) = s.validate();
        apply(&mut engine, s, r);
        let (s, r, said) = present(&engine, Switch::Off).unwrap().unwrap();
        assert_eq!(said, "Presenter Mode is off");
        assert_eq!(apply(&mut engine, s, r), vec![crate::engine::Action::Presenting(false)]);
        let mut expected = original.clone();
        expected.looks = engine.settings().looks.clone();
        assert_eq!(engine.settings(), &expected, "as before, but for the look saved meanwhile");
        assert_eq!(engine.settings().looks.len(), 1);

        // Switching to the Presenting look is turning Presenter Mode on.
        let (s, r, said) = look(&engine, &Op::Apply("presenting".into())).unwrap();
        assert_eq!(said, "Presenter Mode is on");
        assert_eq!(apply(&mut engine, s, r), vec![crate::engine::Action::Presenting(true)]);
        assert_eq!(engine.status().look.as_deref(), Some("Presenting"));
        // Picked again after a change: the look is put back; what was kept stays.
        let mut s = engine.settings().clone();
        s.effect.blur = 5;
        let (r, _) = s.validate();
        apply(&mut engine, s, r);
        let (s, r, _) = look(&engine, &Op::Apply("Presenting".into())).unwrap();
        assert!(apply(&mut engine, s, r).is_empty(), "still on: nothing started");
        assert_eq!(engine.settings().effect.blur, crate::presenter::MIN_BLUR);
        let (s, r, _) = present(&engine, Switch::Off).unwrap().unwrap();
        apply(&mut engine, s, r);
        assert_eq!(engine.settings(), &expected);

        // A guest lock holds every settings change.
        engine.allow_guest_lock();
        engine.observe(crate::geometry::Snapshot {
            displays: vec![crate::geometry::Display::new(1, crate::geometry::Rect::new(0.0, 0.0, 800.0, 600.0))],
            windows: vec![crate::geometry::Window { id: 7, pid: 42, frame: crate::geometry::Rect::new(0.0, 0.0, 300.0, 200.0) }],
            frontmost: Some(App { pid: 42, id: None, name: None }),
            ..Default::default()
        });
        engine.handle(Command::Lock, crate::command::Source::Hotkey);
        assert_eq!(present(&engine, Switch::On), Err(crate::lock::REFUSAL.to_string()));
    }

    #[test]
    fn the_curtain_comes_up_at_once_and_goes_as_the_blur_does() {
        let (s, r, _) = settings::parse("[effect]\nfade_ms = 400\n").unwrap();
        let mut engine = Engine::new(s, r);
        engine.observe(crate::geometry::Snapshot {
            displays: vec![crate::geometry::Display::new(1, crate::geometry::Rect::new(0.0, 0.0, 800.0, 600.0))],
            ..Default::default()
        });
        let fade = Transition { seconds: 0.4, sweep: false };
        assert_eq!(transition(&engine.plan(), false, true), fade);
        assert_eq!(transition(&engine.plan(), true, true), Transition { seconds: REVEAL_TIME, sweep: true }, "the cursor reveal");
        assert_eq!(transition(&engine.plan(), true, false), fade, "between windows it always fades");
        engine.handle(Command::Curtain(Switch::On), crate::command::Source::Hotkey);
        let up = engine.plan();
        for (cursor, shows) in [(false, true), (true, true), (true, false)] {
            assert_eq!(transition(&up, cursor, shows), Transition { seconds: 0.0, sweep: false }, "no fade, no sweep");
        }
        engine.handle(Command::Curtain(Switch::Off), crate::command::Source::Hotkey);
        assert_eq!(transition(&engine.plan(), false, false), fade, "down: the usual fade");
    }
}
