//! The state machine (docs/08 §8.5): Off, On, Suspended (peeking is a
//! suspension). No modes yet. The adapter feeds it commands and screen
//! observations, carries out the actions it returns, and renders `plan()`.

use std::collections::BTreeSet;

use crate::command::{Command, Source, Suspension};
use crate::geometry::{App, Snapshot, WindowId};
use crate::plan::{Bypass, Environment, Plan, plan_with_pins};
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
    CheckForUpdates,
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
    /// The focused window is pinned.
    pub focused_pinned: bool,
    /// How many windows are pinned.
    pub pins: usize,
}

pub struct Engine {
    settings: Settings,
    resolved: Resolved,
    enabled: bool,
    suspensions: BTreeSet<Suspension>,
    snapshot: Snapshot,
    environment: Environment,
    /// Windows the user pinned, in the order pinned, with their process:
    /// they stay sharp whatever is in front. Kept for this session only;
    /// window IDs don't outlive it.
    pins: Vec<(WindowId, i32)>,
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
            pins: Vec::new(),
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

    /// The pinned windows and their processes, in the order pinned.
    pub fn pinned(&self) -> &[(WindowId, i32)] {
        &self.pins
    }

    fn is_pinned(&self, id: WindowId) -> bool {
        self.pins.iter().any(|(p, _)| *p == id)
    }

    pub fn plan(&self) -> Plan {
        let pins: Vec<WindowId> = self.pins.iter().map(|(id, _)| *id).collect();
        let mut p = if self.settings.dark_look_in_use(self.environment.dark) {
            let view = self.settings.editing_view(true);
            let resolved = Resolved { tint: self.resolved.dark_tint, ..self.resolved.clone() };
            plan_with_pins(&view, &resolved, &self.snapshot, &pins, self.active())
        } else {
            plan_with_pins(&self.settings, &self.resolved, &self.snapshot, &pins, self.active())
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
            focused_pinned: self.snapshot.focused_window().is_some_and(|w| self.is_pinned(w.id)),
            pins: self.pins.len(),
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
            Command::PinFocused(_) | Command::TogglePinFocused => {
                let Some((id, pid)) = self.snapshot.focused_window().map(|w| (w.id, w.pid)) else {
                    log::info!("pin: no window has focus");
                    return Vec::new();
                };
                let pin = match command {
                    Command::PinFocused(on) => on,
                    _ => !self.is_pinned(id),
                };
                if pin && !self.is_pinned(id) {
                    self.pins.push((id, pid));
                } else if !pin {
                    self.pins.retain(|(p, _)| *p != id);
                }
            }
            Command::Pin(id, pid) => {
                if !self.is_pinned(id) {
                    self.pins.push((id, pid));
                }
            }
            Command::Unpin(id) => self.pins.retain(|(p, _)| *p != id),
            Command::UnpinAll => self.pins.clear(),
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
            Command::CheckForUpdates => return vec![Action::CheckForUpdates],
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
            app_ids: Default::default(),
        });
        e
    }

    #[test]
    fn pinning_the_focused_window() {
        let mut e = engine();
        // A second app's window, under the editor's.
        let mut snap = e.snapshot().clone();
        snap.windows.push(Window { id: 8, pid: 43, frame: Rect::new(400.0, 300.0, 300.0, 200.0) });
        e.observe(snap.clone());
        assert!(e.plan().overlays[0].mask.is_empty());
        e.handle(Command::TogglePinFocused, Source::Hotkey);
        assert!(e.status().focused_pinned);
        // The other app comes to the front: the pinned editor window stays sharp.
        snap.windows.swap(0, 1);
        snap.frontmost = Some(App { pid: 43, id: Some("com.example.browser".into()), name: None });
        e.observe(snap.clone());
        assert!(!e.status().focused_pinned);
        assert_eq!(e.status().pins, 1);
        assert_eq!(e.plan().overlays[0].mask.len(), 1);
        assert_eq!(e.pinned(), &[(7, 42)]);
        e.handle(Command::Pin(8, 43), Source::Menu);
        e.handle(Command::Pin(8, 43), Source::Menu);
        assert_eq!(e.pinned(), &[(7, 42), (8, 43)], "a chosen window, once");
        e.handle(Command::Unpin(8), Source::Menu);
        e.handle(Command::Unpin(99), Source::Menu);
        assert_eq!(e.status().pins, 1, "unpinning another window changes nothing");
        e.handle(Command::Unpin(7), Source::Menu);
        assert!(e.plan().overlays[0].mask.is_empty());
        snap.windows.swap(0, 1);
        snap.frontmost = Some(App { pid: 42, id: Some("com.example.editor".into()), name: None });
        e.observe(snap);
        e.handle(Command::TogglePinFocused, Source::Hotkey);
        e.handle(Command::UnpinAll, Source::Menu);
        assert_eq!(e.status().pins, 0);
        // Pinning twice is still pinned; unpinning something unpinned is fine.
        e.handle(Command::PinFocused(true), Source::Url);
        e.handle(Command::PinFocused(true), Source::Url);
        assert_eq!(e.status().pins, 1);
        e.handle(Command::PinFocused(false), Source::Url);
        e.handle(Command::PinFocused(false), Source::Url);
        assert_eq!(e.status().pins, 0);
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
        let defaults: Vec<String> = crate::platform::DEFAULT_IGNORED_APPS.iter().map(|a| a.to_string()).collect();
        let a = e.handle(Command::ToggleIgnoreFrontmost, Source::Hotkey);
        assert_eq!(a, vec![Action::PersistIgnoredApps([defaults.clone(), vec!["com.example.editor".into()]].concat())]);
        assert_eq!(e.status().bypass, Some(Bypass::IgnoredApp("com.example.editor".into())));
        let a = e.handle(Command::ToggleIgnoreFrontmost, Source::Hotkey);
        assert_eq!(a, vec![Action::PersistIgnoredApps(defaults)]);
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
