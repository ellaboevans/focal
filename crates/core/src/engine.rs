//! The state machine (docs/08 §8.5): Off, On, Suspended (peeking is a
//! suspension). No modes yet. The adapter feeds it commands and screen
//! observations, carries out the actions it returns, and renders `plan()`.

use std::collections::BTreeSet;

use crate::command::{Command, Source, Suspension};
use crate::geometry::{App, Snapshot};
use crate::plan::{Bypass, Environment, Plan, plan};
use crate::settings::{Resolved, ResolvedHotkeys, Settings};

/// Side effects the adapter must carry out.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Write the ignore list back to the settings file.
    PersistIgnoredApps(Vec<String>),
    /// (Re-)register the global hotkeys.
    RegisterHotkeys(ResolvedHotkeys),
    SetLaunchAtLogin(bool),
    OpenSettings,
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub enabled: bool,
    pub suspended: Vec<Suspension>,
    pub bypass: Option<Bypass>,
    pub frontmost: Option<App>,
    /// The blur can't be drawn now (Reduce Transparency is on), so the
    /// overlay is blur-free with a tint.
    pub blur_unavailable: bool,
}

pub struct Engine {
    settings: Settings,
    resolved: Resolved,
    enabled: bool,
    suspensions: BTreeSet<Suspension>,
    snapshot: Snapshot,
    environment: Environment,
}

impl Engine {
    pub fn new(settings: Settings, resolved: Resolved) -> Self {
        let enabled = settings.general.start_enabled;
        Self {
            settings,
            resolved,
            enabled,
            suspensions: BTreeSet::new(),
            snapshot: Snapshot::default(),
            environment: Environment::default(),
        }
    }

    /// Actions to run once at start-up.
    pub fn startup_actions(&self) -> Vec<Action> {
        vec![
            Action::RegisterHotkeys(self.resolved.hotkeys.clone()),
            Action::SetLaunchAtLogin(self.settings.general.launch_at_login),
        ]
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn resolved(&self) -> &Resolved {
        &self.resolved
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn active(&self) -> bool {
        self.enabled && self.suspensions.is_empty()
    }

    pub fn observe(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// The system display preferences, as the adapter last read them.
    pub fn set_environment(&mut self, environment: Environment) {
        if environment != self.environment {
            log::info!("display preferences: {environment:?}");
        }
        self.environment = environment;
    }

    pub fn environment(&self) -> Environment {
        self.environment
    }

    pub fn plan(&self) -> Plan {
        let mut p = if self.settings.dark_look_in_use(self.environment.dark) {
            let view = self.settings.editing_view(true);
            let resolved = Resolved { tint: self.resolved.dark_tint, ..self.resolved.clone() };
            plan(&view, &resolved, &self.snapshot, self.active())
        } else {
            plan(&self.settings, &self.resolved, &self.snapshot, self.active())
        };
        p.effect = self.environment.adapt(p.effect);
        p
    }

    pub fn status(&self) -> Status {
        Status {
            enabled: self.enabled,
            suspended: self.suspensions.iter().copied().collect(),
            bypass: self.plan().bypass,
            frontmost: self.snapshot.frontmost.clone(),
            blur_unavailable: self.environment.blur_unavailable() && !self.settings.effect.blur_free,
        }
    }

    pub fn handle(&mut self, command: Command, source: Source) -> Vec<Action> {
        match &command {
            Command::ApplySettings(_) => log::debug!("command ApplySettings from {source:?}"),
            other => log::debug!("command {other:?} from {source:?}"),
        }
        match command {
            // Turning the blur on or off ends a peek.
            Command::Toggle => {
                self.enabled = !self.enabled;
                self.suspensions.remove(&Suspension::Peek);
                self.suspensions.remove(&Suspension::CornerPeek);
            }
            Command::On | Command::Off => {
                self.enabled = command == Command::On;
                self.suspensions.remove(&Suspension::Peek);
                self.suspensions.remove(&Suspension::CornerPeek);
            }
            Command::ToggleIgnoreFrontmost => {
                let Some(id) = self.snapshot.frontmost.as_ref().and_then(|a| a.id.clone()) else {
                    log::info!("ignore: the frontmost app has no identifier");
                    return Vec::new();
                };
                return if self.settings.is_ignored(&id) { self.unignore(&id) } else { self.ignore(id) };
            }
            Command::IgnoreApp(id) => return self.ignore(id),
            Command::UnignoreApp(id) => return self.unignore(&id),
            Command::ApplySettings(new) => {
                let (settings, resolved) = *new;
                let mut actions = Vec::new();
                if resolved.hotkeys != self.resolved.hotkeys {
                    actions.push(Action::RegisterHotkeys(resolved.hotkeys.clone()));
                }
                if settings.general.launch_at_login != self.settings.general.launch_at_login {
                    actions.push(Action::SetLaunchAtLogin(settings.general.launch_at_login));
                }
                self.settings = settings;
                self.resolved = resolved;
                return actions;
            }
            // Peeking only makes sense while the blur is on.
            Command::Suspend(Suspension::Peek | Suspension::CornerPeek) if !self.enabled => {}
            Command::Suspend(reason) => {
                self.suspensions.insert(reason);
            }
            Command::Resume(reason) => {
                self.suspensions.remove(&reason);
            }
            Command::OpenSettings => return vec![Action::OpenSettings],
            Command::Quit => return vec![Action::Quit],
        }
        Vec::new()
    }

    fn ignore(&mut self, id: String) -> Vec<Action> {
        if self.settings.is_ignored(&id) {
            return Vec::new();
        }
        self.settings.rules.ignored_apps.push(id);
        vec![Action::PersistIgnoredApps(self.settings.rules.ignored_apps.clone())]
    }

    fn unignore(&mut self, id: &str) -> Vec<Action> {
        let before = self.settings.rules.ignored_apps.len();
        self.settings.rules.ignored_apps.retain(|a| !a.eq_ignore_ascii_case(id));
        if self.settings.rules.ignored_apps.len() == before {
            return Vec::new();
        }
        vec![Action::PersistIgnoredApps(self.settings.rules.ignored_apps.clone())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Display, Rect, Window};
    use crate::settings::parse;

    #[test]
    fn peeking_hides_the_overlay_until_resumed_and_toggling_ends_it() {
        let mut e = engine();
        assert!(e.plan().overlays[0].visible);
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        assert!(!e.plan().overlays[0].visible);
        assert!(e.enabled(), "peeking leaves Focal on");
        e.handle(Command::Resume(Suspension::Peek), Source::Gesture);
        assert!(e.plan().overlays[0].visible);
        // A plain shake during a peek turns the blur off and ends the peek;
        // the next one turns it back on, not into a peek.
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        e.handle(Command::Toggle, Source::Gesture);
        e.handle(Command::Toggle, Source::Gesture);
        assert!(e.plan().overlays[0].visible);
    }

    #[test]
    fn reduce_transparency_draws_a_tint_and_says_so() {
        let mut e = engine();
        assert!(!e.plan().effect.blur_free);
        e.set_environment(Environment { reduce_transparency: true, ..Default::default() });
        assert!(e.plan().effect.blur_free);
        assert!(e.status().blur_unavailable);
        assert!(!e.settings().effect.blur_free, "the file is left alone");
        e.set_environment(Environment::default());
        assert!(!e.plan().effect.blur_free);
        assert!(!e.status().blur_unavailable);
    }

    #[test]
    fn dark_mode_draws_the_dark_look_when_there_is_one() {
        let mut e = engine();
        let mut s = e.settings().clone();
        s.effect.blur = 20;
        s.set_dark_look(true);
        s.dark.blur = 90;
        s.dark.tint = "red".into();
        let (r, _) = s.validate();
        e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
        let light = e.plan().effect;
        e.set_environment(Environment { dark: true, ..Default::default() });
        let dark = e.plan().effect;
        assert!(dark.blur_radius > light.blur_radius);
        assert_ne!(dark.tint, light.tint, "the dark look's own tint");
        // Without a dark look, dark mode looks the same as light.
        let mut s = e.settings().clone();
        s.set_dark_look(false);
        let (r, _) = s.validate();
        e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
        assert_eq!(e.plan().effect, light);
    }

    #[test]
    fn no_peek_while_the_blur_is_off() {
        let mut e = engine();
        e.handle(Command::Off, Source::Hotkey);
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        e.handle(Command::On, Source::Hotkey);
        assert!(e.plan().overlays[0].visible, "no stale peek left behind");
    }

    fn engine() -> Engine {
        let mut s = Settings::default();
        let (r, _) = s.validate();
        let mut e = Engine::new(s, r);
        e.observe(Snapshot {
            displays: vec![Display { id: 1, frame: Rect::new(0.0, 0.0, 1000.0, 800.0) }],
            windows: vec![Window { id: 7, pid: 42, frame: Rect::new(10.0, 10.0, 300.0, 200.0) }],
            frontmost: Some(App { pid: 42, id: Some("com.example.editor".into()), name: Some("Editor".into()) }),
            desktop_focus: None,
        });
        e
    }

    #[test]
    fn toggle_and_suspend() {
        let mut e = engine();
        assert!(e.active() && e.plan().overlays[0].visible);
        e.handle(Command::Toggle, Source::Hotkey);
        assert!(!e.active() && !e.plan().overlays[0].visible);
        e.handle(Command::Toggle, Source::Menu);
        e.handle(Command::Suspend(Suspension::Sleep), Source::System);
        e.handle(Command::Suspend(Suspension::DisplayRebuild), Source::System);
        e.handle(Command::Resume(Suspension::Sleep), Source::System);
        assert!(!e.active(), "still rebuilding displays");
        e.handle(Command::Resume(Suspension::DisplayRebuild), Source::System);
        assert!(e.active());
    }

    #[test]
    fn ignore_frontmost_round_trip() {
        let mut e = engine();
        let a = e.handle(Command::ToggleIgnoreFrontmost, Source::Hotkey);
        assert_eq!(a, vec![Action::PersistIgnoredApps(vec!["com.apple.finder".into(), "com.example.editor".into()])]);
        assert_eq!(e.status().bypass, Some(Bypass::IgnoredApp("com.example.editor".into())));
        let a = e.handle(Command::ToggleIgnoreFrontmost, Source::Hotkey);
        assert_eq!(a, vec![Action::PersistIgnoredApps(vec!["com.apple.finder".into()])]);
        assert_eq!(e.status().bypass, None);
    }

    #[test]
    fn applying_settings_reports_what_changed() {
        let mut e = engine();
        let (s, r, _) = parse("[general]\nlaunch_at_login = true\n[hotkeys]\ntoggle = \"ctrl+alt+cmd+b\"\n").unwrap();
        let a = e.handle(Command::ApplySettings(Box::new((s, r.clone()))), Source::SettingsFile);
        assert_eq!(a, vec![Action::RegisterHotkeys(r.hotkeys), Action::SetLaunchAtLogin(true)]);
        let (s, r, _) = parse("[general]\nlaunch_at_login = true\n[hotkeys]\ntoggle = \"ctrl+alt+cmd+b\"\n[effect]\nblur = 5\n").unwrap();
        assert!(e.handle(Command::ApplySettings(Box::new((s, r))), Source::SettingsFile).is_empty());
        assert_eq!(e.settings().effect.blur, 5);
    }
}
