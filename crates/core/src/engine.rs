//! The state machine (docs/08 §8.5): Off, On, Suspended (peeking is a
//! suspension). Over all of them, two states that cover the screen: a guest
//! lock (ADR-038) and the privacy curtain. The adapter feeds it commands
//! and screen observations, carries out the actions it returns, and
//! renders `plan()`.

use std::collections::BTreeSet;

use crate::command::{Command, Source, Suspension};
use crate::geometry::{App, Snapshot, WindowId};
use crate::lock::{GuestLock, Strength, Summary};
use crate::plan::{Bypass, Environment, Plan, plan_curtain, plan_locked, plan_locked_under, plan_presenting, plan_with_pins};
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
    /// Open the layer for drawing hidden parts over the window in front
    /// (`hidden`), or take it down if it is up.
    HidePart,
    CheckForUpdates,
    Quit,
    /// Show the system's own unlock prompt (Touch ID, the login password,
    /// Windows Hello) and send back `Command::OwnerAnswered`.
    VerifyOwner,
    /// A guest lock started: put the barrier up, and with `Strict` the
    /// keyboard filter.
    LockStarted(Strength),
    /// The guest lock ended: take the barrier down.
    LockEnded(Summary),
    /// The privacy curtain went up (`true`) or came down: the plan says
    /// what to draw; this is for what goes with it (close the panel, keep
    /// the blur in front of new windows, tell VoiceOver).
    Curtain(bool),
    /// Presenter Mode turned on (`true`) or off (`presenter`): the
    /// settings applied say what to draw; this is for what goes with it
    /// (run the person's shortcut, tell VoiceOver).
    Presenting(bool),
    /// A focus session started (or started again) for this many minutes
    /// (ADR-043): keep the clock ticking and show the time left.
    FocusStarted(u32),
    /// The blur was turned off by hand during a session: ask, in Focal's
    /// own non-activating style, whether to end it, and send back
    /// `focus::Op::Answer`.
    AskEndFocus,
    /// The session ended: take the question down if it is up, and with
    /// `Ended::announced`, play the sound (if `[focus] sound`) and post
    /// "Focus session done". The plan already shows what came back.
    FocusEnded(crate::focus::Ended),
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
    /// Locked to chosen windows (Guest Lock, ADR-038).
    pub locked: bool,
    /// The privacy curtain is up: every display is covered.
    pub curtain: bool,
    /// Presenter Mode is on (`presenter`).
    pub presenting: bool,
    /// The app in front is on the ignore list (while presenting it is
    /// blurred around all the same).
    pub front_ignored: bool,
    /// The look in use (`looks::active`), if any.
    pub look: Option<String>,
    /// The connected screens, and the one with the window in use.
    pub displays: Vec<crate::geometry::Display>,
    pub active_display: Option<crate::geometry::DisplayId>,
    /// Whether screenshots, recordings and screen shares show the blur.
    pub capture: crate::plan::Capture,
    /// A focus session is on (ADR-043).
    pub focus: Option<FocusStatus>,
    /// The onlooker guard (ADR-044): what it is doing, or why not.
    pub onlooker: crate::onlooker::State,
    /// The curtain is up because the guard saw a second face (not the
    /// owner's own Hide Everything).
    pub curtain_by_guard: bool,
}

/// A focus session, as the menu, the panel and `focal status` show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusStatus {
    /// The length asked for.
    pub minutes: u32,
    /// Whole minutes left, rounded up ("18 min left").
    pub minutes_left: u32,
    pub seconds_left: u32,
    /// "End your focus session?" is showing.
    pub asking: bool,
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
    /// Guest Lock (ADR-038). Never saved.
    lock: GuestLock,
    /// The privacy curtain is up (`plan_curtain`). Never saved: a restart
    /// starts with it down.
    curtain: bool,
    /// The adapter can put up a barrier and verify the owner. Without
    /// both, a lock would refuse every command and stop nothing.
    can_lock: bool,
    /// The adapter keeps the lock's blur under the locked windows
    /// (`plan_locked_under`, Windows) instead of in front of every window
    /// with holes cut for them (`plan_locked`, macOS).
    lock_under: bool,
    /// The adapter can filter the keyboard now (on macOS: Accessibility is
    /// granted), so a lock may be Strict.
    strict_available: bool,
    /// The adapter's clock at the last `tick` (seconds).
    now: f64,
    /// During a lock: what stays locked even inside a locked window's hole
    /// (the Dock's strip). From the adapter.
    lock_obstacles: Vec<crate::geometry::Rect>,
    /// Parts of locked windows caught though they show (`set_lock_controls`).
    lock_controls: Vec<(WindowId, crate::geometry::Rect)>,
    /// During a lock: processes the adapter has just told to hide. Their
    /// windows are on their way off the screen, so the blur isn't painted
    /// over the locked windows for them. They still can't be clicked.
    lock_leaving: Vec<i32>,
    /// A focus session (ADR-043). Never saved.
    focus: Option<crate::focus::Session>,
    /// The onlooker guard's count over time (ADR-044). Never saved.
    guard: crate::onlooker::Guard,
    /// What the adapter knows about camera access, power and the lid.
    guard_conditions: crate::onlooker::Conditions,
    /// The curtain is up because the guard put it up: the guard takes it
    /// down when only one face is left, and the owner's shortcut takes it
    /// down and rests the guard. The owner's own curtain is never the
    /// guard's to lift.
    curtain_by_guard: bool,
    /// During a session with a look: the settings with that look on them,
    /// for drawing only (`plan`). `settings` stays the person's own, so
    /// nothing about the session is written.
    drawn: Option<(Settings, Resolved)>,
    /// What `tick` found to do (a session's time ran out), handed out by
    /// the next `handle` or `take_actions`.
    pending: Vec<Action>,
}

impl Engine {
    pub fn new(settings: Settings, resolved: Resolved) -> Self {
        // Started while presenting (the file says so): the blur is on,
        // whatever "blur when Focal starts" says.
        let enabled = settings.general.start_enabled || crate::presenter::on(&settings);
        Self {
            settings,
            resolved,
            enabled,
            suspensions: BTreeSet::new(),
            snapshot: Snapshot::default(),
            environment: Environment::default(),
            pins: Vec::new(),
            lock: GuestLock::default(),
            curtain: false,
            can_lock: false,
            lock_under: false,
            strict_available: false,
            now: 0.0,
            lock_obstacles: Vec::new(),
            lock_controls: Vec::new(),
            lock_leaving: Vec::new(),
            focus: None,
            guard: Default::default(),
            guard_conditions: Default::default(),
            curtain_by_guard: false,
            drawn: None,
            pending: Vec::new(),
        }
    }

    /// The adapter has a barrier and a way to verify the owner, so
    /// `Command::Lock` may start a guest lock.
    pub fn allow_guest_lock(&mut self) {
        self.can_lock = true;
    }

    /// During a lock, plan the blur under the locked windows (see
    /// `plan_locked_under`).
    pub fn plan_lock_under(&mut self) {
        self.lock_under = true;
    }

    /// Whether the keyboard filter can run now. The permission can come
    /// and go at any time, so the adapter says so before each lock.
    pub fn set_strict_available(&mut self, available: bool) {
        self.strict_available = available;
    }

    /// Where the Dock is, as far as the adapter can tell (see
    /// `lock::obstacles_on`).
    pub fn set_lock_obstacles(&mut self, obstacles: Vec<crate::geometry::Rect>) {
        self.lock_obstacles = obstacles;
    }

    /// The parts of locked windows that catch clicks though they are
    /// painted sharp: a browser's tabs and toolbar (`lock::browser_controls`).
    pub fn set_lock_controls(&mut self, controls: Vec<(WindowId, crate::geometry::Rect)>) {
        self.lock_controls = controls;
    }

    /// The processes whose windows are leaving the screen (just told to
    /// hide): see `lock_leaving`.
    pub fn set_lock_leaving(&mut self, pids: Vec<i32>) {
        self.lock_leaving = pids;
    }

    /// What catches clicks during a lock, display by display. Every window
    /// counts, leaving or not: a click never reaches one that isn't locked.
    pub fn lock_cover(&self) -> Vec<crate::lock::Cover> {
        self.lock.cover_with(&self.snapshot, &self.lock_obstacles, &self.lock_controls)
    }

    /// Where the Dock is dimmed during a lock: its strip on each display,
    /// but not where a locked window is full screen (`lock::obstacles_on`).
    pub fn lock_dock_strips(&self) -> Vec<crate::geometry::Rect> {
        if !self.lock.locked() {
            return Vec::new();
        }
        let locked: Vec<WindowId> = self.lock.windows().iter().map(|(id, _)| *id).collect();
        self.snapshot.displays.iter().flat_map(|d| crate::lock::obstacles_on(&self.snapshot, d.frame, &locked, &self.lock_obstacles)).collect()
    }

    pub fn lock(&self) -> &GuestLock {
        &self.lock
    }

    /// A locked window closed: its hole goes, and the lock stays on.
    pub fn locked_window_closed(&mut self, id: WindowId) {
        self.lock.window_closed(id);
    }

    /// The adapter's clock (seconds, counting sleep). `true`: a lock's
    /// time limit or a focus session's time just ran out, so draw again.
    /// A session's end is also an `Action::FocusEnded`, handed out by the
    /// next `handle` or by `take_actions`.
    pub fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        let mut redraw = self.lock.tick(now);
        if let Some(session) = &self.focus
            && session.over(now)
        {
            // Nobody saw or heard it end: asleep, switched out, or noticed
            // late (the clock only moves on when something wakes Focal).
            let away = self.suspensions.iter().any(|s| matches!(s, Suspension::Sleep | Suspension::SessionInactive));
            let quiet = away || session.late(now) || self.lock.locked();
            let ended = crate::focus::Ended::TimeUp { quiet };
            self.end_focus(ended);
            self.pending.push(Action::FocusEnded(ended));
            redraw = true;
        }
        redraw
    }

    /// What the adapter knows about camera access, power and the lid, for
    /// the onlooker guard (`onlooker_state`).
    pub fn set_onlooker_conditions(&mut self, c: crate::onlooker::Conditions) {
        if c != self.guard_conditions {
            log::info!("onlooker guard: {c:?}");
        }
        self.guard_conditions = c;
    }

    /// What the onlooker guard is doing, or why not. The camera runs only
    /// in `Watching` and `Raised` (`State::camera`).
    pub fn onlooker_state(&self) -> crate::onlooker::State {
        use crate::onlooker::{Access, State};
        if !crate::platform::ONLOOKER_GUARD {
            return State::Unavailable;
        }
        if !self.settings.experimental.onlooker_guard {
            return State::Off;
        }
        let c = self.guard_conditions;
        match c.access {
            Access::NotAsked => return State::Asking,
            Access::Denied => return State::NoAccess,
            Access::Granted => {}
        }
        if !c.lid_open || self.suspensions.iter().any(|s| matches!(s, Suspension::Sleep | Suspension::SessionInactive)) {
            return State::Asleep;
        }
        if self.settings.onlooker_guard.battery_only && c.on_battery != Some(true) {
            return State::OnPower;
        }
        if self.lock.locked() || (self.curtain && !self.curtain_by_guard) {
            return State::Covered;
        }
        if let Some(left) = self.guard.paused(self.now) {
            return State::Paused(left);
        }
        if self.curtain_by_guard { State::Raised } else { State::Watching }
    }

    /// Whether the curtain is up because the guard saw a second face.
    pub fn curtain_by_guard(&self) -> bool {
        self.curtain_by_guard
    }

    /// A frame's faces from the guard's camera, at `now` (the adapter's
    /// clock). Frames that arrive after the camera was meant to stop are
    /// ignored. Never a `Command`: commands are logged, and nothing about a
    /// frame is (ADR-044).
    pub fn onlooker_frame(&mut self, faces: &[crate::onlooker::Face], now: f64) -> Vec<Action> {
        use crate::onlooker::Decision;
        self.tick(now);
        let mut actions = std::mem::take(&mut self.pending);
        if !self.onlooker_state().camera() {
            return actions;
        }
        match self.guard.frame(faces, now, &self.settings.onlooker_guard) {
            Some(Decision::Raise) if !self.curtain && !self.lock.locked() => {
                self.curtain = true;
                self.curtain_by_guard = true;
                self.suspensions.remove(&Suspension::Peek);
                self.suspensions.remove(&Suspension::CornerPeek);
                log::info!("onlooker guard: a second face; everything is hidden");
                actions.push(Action::Curtain(true));
            }
            Some(Decision::Raise) => self.guard.not_raised(),
            Some(Decision::Lift) if self.curtain && self.curtain_by_guard => {
                self.curtain = false;
                self.curtain_by_guard = false;
                log::info!("onlooker guard: one face again; everything shows");
                actions.push(Action::Curtain(false));
            }
            _ => {}
        }
        actions
    }

    /// The adapter stopped the guard's camera. Its count starts again when
    /// the camera is back. While asleep a curtain it put up stays up (the
    /// Mac wakes into it, and frames take it down); for any other reason
    /// (turned off, on power with "only on battery", no camera access) it
    /// can't tell when to take it down, so it does now.
    pub fn onlooker_camera_stopped(&mut self) -> Vec<Action> {
        self.guard.camera_stopped();
        if self.curtain_by_guard && self.onlooker_state() != crate::onlooker::State::Asleep {
            return self.lift_guard_curtain();
        }
        Vec::new()
    }

    fn lift_guard_curtain(&mut self) -> Vec<Action> {
        self.guard.not_raised();
        if !(self.curtain && self.curtain_by_guard) {
            return Vec::new();
        }
        self.curtain = false;
        self.curtain_by_guard = false;
        log::info!("onlooker guard: stopped watching; everything shows");
        vec![Action::Curtain(false)]
    }

    /// What `tick` found to do since the last `handle`.
    pub fn take_actions(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.pending)
    }

    /// The focus session in progress, if any (ADR-043).
    pub fn focus(&self) -> Option<&crate::focus::Session> {
        self.focus.as_ref()
    }

    /// The engine's clock at the last `tick`.
    pub fn now(&self) -> f64 {
        self.now
    }

    /// Why a focus session can't start or end now, if it can't. The
    /// adapter says so where someone asked.
    pub fn focus_refusal(&self, op: crate::focus::Op) -> Option<&'static str> {
        use crate::focus::Op;
        if self.lock.locked() {
            return Some(crate::lock::REFUSAL);
        }
        match op {
            Op::Start(_) if self.presenting() => Some(crate::focus::PRESENTING),
            Op::Stop if self.focus.is_none() => Some(crate::focus::NONE),
            _ => None,
        }
    }

    /// The settings drawn: during a focus session with a look, the
    /// settings with that look on them; otherwise the settings. For what
    /// the adapter draws itself (the app strip), never for editing or
    /// saving.
    pub fn drawn_settings(&self) -> &Settings {
        self.drawn.as_ref().map_or(&self.settings, |(s, _)| s)
    }

    /// Work out `drawn` again after the settings changed.
    fn redraw_focus_look(&mut self) {
        self.drawn = self.focus.as_ref().and_then(|f| f.look()).map(|look| {
            let mut s = self.settings.clone();
            look.apply_to(&mut s);
            let (r, _) = s.validate();
            (s, r)
        });
    }

    /// End the session: the blur goes back to how it was before it (or
    /// off, when that is why it ended), and the look drawn with it.
    fn end_focus(&mut self, how: crate::focus::Ended) {
        let Some(session) = self.focus.take() else { return };
        self.enabled = match how {
            crate::focus::Ended::TurnedOff => false,
            _ => session.enabled_before(),
        };
        self.drawn = None;
        log::info!("focus session ended: {how:?}");
    }

    /// Start, end or answer for a focus session (ADR-043).
    fn handle_focus(&mut self, op: crate::focus::Op) -> Vec<Action> {
        use crate::focus::{Ended, Op, Session};
        if let Some(why) = self.focus_refusal(op) {
            log::info!("focus: {why}");
            return Vec::new();
        }
        match op {
            Op::Start(minutes) => {
                if let Some(session) = &mut self.focus {
                    session.restart(minutes, self.now);
                    log::info!("focus session started again: {} min", session.minutes());
                    return vec![Action::FocusStarted(session.minutes())];
                }
                let session = Session::new(minutes, self.now, self.enabled, crate::focus::session_look(&self.settings));
                let minutes = session.minutes();
                let look = session.look().map(|l| format!(", look \"{}\"", l.name)).unwrap_or_default();
                log::info!("focus session started: {minutes} min{look}");
                self.focus = Some(session);
                self.enabled = true;
                self.suspensions.remove(&Suspension::Peek);
                self.suspensions.remove(&Suspension::CornerPeek);
                self.redraw_focus_look();
                vec![Action::FocusStarted(minutes)]
            }
            Op::Stop => {
                self.end_focus(Ended::Stopped);
                vec![Action::FocusEnded(Ended::Stopped)]
            }
            Op::Answer(end) => match &mut self.focus {
                Some(session) if !end => {
                    session.set_asking(false);
                    Vec::new()
                }
                Some(_) => {
                    self.end_focus(Ended::TurnedOff);
                    self.suspensions.remove(&Suspension::Peek);
                    self.suspensions.remove(&Suspension::CornerPeek);
                    vec![Action::FocusEnded(Ended::TurnedOff)]
                }
                None => Vec::new(),
            },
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
        self.enabled && self.suspensions.iter().all(|s| self.covered(*s))
    }

    /// Whether suspension `s` leaves the blur as it is because the adapter
    /// covers it instead: Mission Control while presenting or under the
    /// curtain. Mission Control draws every window sharp over the blur, so
    /// only covering the screen hides them (`Plan::cover_mission_control`).
    fn covered(&self, s: Suspension) -> bool {
        s == Suspension::MissionControl && !self.lock.locked() && (self.presenting() || self.curtain)
    }

    /// Whether the privacy curtain is up.
    pub fn curtain(&self) -> bool {
        self.curtain
    }

    /// Whether Presenter Mode is on (`presenter`). It lives in the
    /// settings, so it is still on after a restart.
    pub fn presenting(&self) -> bool {
        crate::presenter::on(&self.settings)
    }

    /// Why `command` is refused while presenting, if it is: turning the
    /// blur off (a shake, the toggle hotkey, the menu, the panel, a URL,
    /// the command line, a phone). The blur stays on until Presenter Mode
    /// is turned off. The adapter says why where someone asked.
    pub fn presenting_refusal(&self, command: &Command) -> Option<&'static str> {
        (self.presenting() && matches!(command, Command::Off | Command::Toggle)).then_some(crate::presenter::BLUR_STAYS_ON)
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
        // During a focus session with a look, that look is drawn.
        let (base, base_resolved) = self.drawn.as_ref().map_or((&self.settings, &self.resolved), |(s, r)| (s, r));
        let dark = base.dark_look_in_use(self.environment.dark);
        let view = dark.then(|| base.editing_view(true));
        let dark_resolved = dark.then(|| Resolved { tint: base_resolved.dark_tint, ..base_resolved.clone() });
        let settings = view.as_ref().unwrap_or(base);
        let resolved = dark_resolved.as_ref().unwrap_or(base_resolved);
        let mut p = if self.lock.locked() {
            // Guest Lock (ADR-038): the blur shows whether it was on or not,
            // whatever is in front, until the displays can't be drawn on.
            // Peeks and file drags don't show what is behind it, and
            // Mission Control hides the lock's blur by itself, in step with
            // its animation (the adapter makes it Transient).
            let paused = self
                .suspensions
                .iter()
                .any(|s| matches!(s, Suspension::DisplayRebuild | Suspension::Sleep | Suspension::SessionInactive));
            let locked: Vec<WindowId> = self.lock.windows().iter().map(|(id, _)| *id).collect();
            // What is painted leaves out windows on their way off screen.
            let staying = (!self.lock_leaving.is_empty()).then(|| {
                let mut s = self.snapshot.clone();
                s.windows.retain(|w| !self.lock_leaving.contains(&w.pid));
                s
            });
            let snapshot = staying.as_ref().unwrap_or(&self.snapshot);
            let mut p = if self.lock_under {
                plan_locked_under(settings, resolved, snapshot, &locked, !paused)
            } else {
                plan_locked(settings, resolved, snapshot, &locked, &self.lock_obstacles, !paused)
            };
            p.effect = crate::lock::effect(p.effect);
            p
        } else if self.curtain {
            // The privacy curtain: every display, whatever is in front and
            // whatever the blur was doing. Peeks, file drags and Mission
            // Control don't open it. Displays changing don't either: the
            // overlays already up keep covering until the new ones are.
            let paused = self.suspensions.iter().any(|s| matches!(s, Suspension::Sleep | Suspension::SessionInactive));
            plan_curtain(settings, resolved, &self.snapshot, !paused)
        } else {
            let pins: Vec<WindowId> = self.pins.iter().map(|(id, _)| *id).collect();
            if self.presenting() {
                // Nothing lets the screen behind the blur show.
                plan_presenting(settings, resolved, &self.snapshot, &pins, self.active())
            } else {
                plan_with_pins(settings, resolved, &self.snapshot, &pins, self.active())
            }
        };
        p.effect = self.environment.adapt(p.effect);
        p.cover_mission_control = self.suspensions.contains(&Suspension::MissionControl) && self.covered(Suspension::MissionControl);
        p.capture = self.capture();
        p
    }

    /// Whether captures show the blur now, and why (`plan::capture`).
    pub fn capture(&self) -> crate::plan::Capture {
        crate::plan::capture(self.settings.displays.show_in_captures, self.lock.locked(), self.curtain, self.presenting())
    }

    pub fn status(&self) -> Status {
        Status {
            enabled: self.enabled,
            suspended: self.suspensions.iter().copied().filter(|s| !self.covered(*s)).collect(),
            bypass: self.plan().bypass,
            frontmost: self.snapshot.frontmost.clone(),
            blur_unavailable: self.environment.blur_unavailable() && !self.settings.effect.blur_free,
            focused_pinned: self.snapshot.focused_window().is_some_and(|w| self.is_pinned(w.id)),
            pins: self.pins.len(),
            locked: self.lock.locked(),
            curtain: self.curtain,
            presenting: self.presenting(),
            front_ignored: self.snapshot.frontmost.as_ref().and_then(|a| a.id.as_deref()).is_some_and(|id| self.settings.is_ignored(id)),
            look: crate::looks::active(&self.settings),
            displays: self.snapshot.displays.clone(),
            active_display: self.snapshot.focused_window().and_then(|w| self.snapshot.display_of(w)),
            capture: self.capture(),
            onlooker: self.onlooker_state(),
            curtain_by_guard: self.curtain && self.curtain_by_guard,
            focus: self.focus.as_ref().map(|f| FocusStatus {
                minutes: f.minutes(),
                minutes_left: f.minutes_left(self.now),
                seconds_left: f.seconds_left(self.now).ceil() as u32,
                asking: f.asking(),
            }),
        }
    }

    /// Carry out `command`; returns what the adapter must do, starting
    /// with anything `tick` found since the last call.
    pub fn handle(&mut self, command: Command, source: Source) -> Vec<Action> {
        let mut actions = std::mem::take(&mut self.pending);
        actions.extend(self.handle_command(command, source));
        actions
    }

    fn handle_command(&mut self, command: Command, source: Source) -> Vec<Action> {
        match &command {
            Command::ApplySettings(_) => log::debug!("command ApplySettings from {source:?}"),
            other => log::debug!("command {other:?} from {source:?}"),
        }
        if let Err(why) = self.lock.check_command(&command, source) {
            log::info!("command from {source:?} refused: {why}");
            return Vec::new();
        }
        if let Some(why) = self.presenting_refusal(&command) {
            log::info!("command from {source:?} refused: {why}");
            return Vec::new();
        }
        // Turning the blur off during a focus session. By hand (a
        // shortcut, a shake, the menu or the panel) it asks first, once:
        // while the question is up, more of the same don't ask again. From
        // a command, a URL or a phone nobody is here to ask, so the
        // session ends with the blur.
        let turning_off = command == Command::Off || (command == Command::Toggle && self.enabled);
        if turning_off && let Some(session) = &mut self.focus {
            if matches!(source, Source::Hotkey | Source::Gesture | Source::Menu) {
                if session.asking() {
                    return Vec::new();
                }
                session.set_asking(true);
                return vec![Action::AskEndFocus];
            }
            self.end_focus(crate::focus::Ended::TurnedOff);
            self.suspensions.remove(&Suspension::Peek);
            self.suspensions.remove(&Suspension::CornerPeek);
            return vec![Action::FocusEnded(crate::focus::Ended::TurnedOff)];
        }
        match command {
            Command::Focus(op) => return self.handle_focus(op),
            Command::Lock => {
                // The window in front, then the pinned ones.
                let front = self.snapshot.focused_window().map(|w| (w.id, w.pid));
                let windows: Vec<(WindowId, i32)> = front.into_iter().chain(self.pins.iter().copied()).collect();
                return self.start_lock(&windows);
            }
            Command::LockWindows(chosen) => {
                // Only windows on screen now, with the process they had when
                // chosen: a window ID is never reused while its window
                // lives, but a closed one's could be by now.
                let windows: Vec<(WindowId, i32)> =
                    chosen.into_iter().filter(|(id, pid)| self.snapshot.windows.iter().any(|w| w.id == *id && w.pid == *pid)).collect();
                if windows.is_empty() {
                    log::info!("lock: none of the chosen windows is on screen");
                    return Vec::new();
                }
                return self.start_lock(&windows);
            }
            Command::Unlock => return if self.lock.ask() { vec![Action::VerifyOwner] } else { Vec::new() },
            Command::OwnerAnswered(proof) => return self.lock.answer(proof).map(Action::LockEnded).into_iter().collect(),
            Command::SystemLocked => self.lock.system_locked(),
            Command::OwnerSignedIn => return self.lock.owner_signed_in().map(Action::LockEnded).into_iter().collect(),
            Command::Curtain(switch) => {
                let up = switch.resolve(self.curtain);
                // Asked to keep the guard's curtain up: it is the owner's
                // now, and the guard won't take it down.
                if up && self.curtain && self.curtain_by_guard {
                    self.curtain_by_guard = false;
                    self.guard.not_raised();
                    log::info!("privacy curtain: kept up by the owner");
                    return Vec::new();
                }
                // A lock refuses the command before this (`check_command`),
                // and covers what it should already.
                if up == self.curtain || (up && self.lock.locked()) {
                    return Vec::new();
                }
                self.curtain = up;
                // The owner took the guard's curtain down (the shortcut, the
                // menu, a command): the guard rests a minute.
                if !up && self.curtain_by_guard {
                    self.curtain_by_guard = false;
                    self.guard.owner_lifted(self.now);
                    log::info!("onlooker guard: the owner showed the screen; resting {} s", crate::onlooker::PAUSE_AFTER_OWNER);
                }
                log::info!("privacy curtain {}", if up { "up" } else { "down" });
                // Nothing to peek behind, and none left over for after.
                self.suspensions.remove(&Suspension::Peek);
                self.suspensions.remove(&Suspension::CornerPeek);
                return vec![Action::Curtain(up)];
            }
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
                let (mut settings, resolved) = *new;
                let mut actions = Vec::new();
                // Presenter Mode turning on ends a focus session first, so
                // what it keeps from before is what was there before the
                // session too.
                if self.focus.is_some() && self.settings.presenter.before.is_none() && crate::presenter::on(&settings) {
                    self.end_focus(crate::focus::Ended::Stopped);
                    actions.push(Action::FocusEnded(crate::focus::Ended::Stopped));
                }
                // The look changed during a session (a slider, another
                // look): the person took over, so theirs shows from now on.
                if let Some(session) = &mut self.focus
                    && session.look().is_some()
                    && !crate::looks::Look::capture(String::new(), &self.settings).matches(&settings)
                {
                    log::info!("focus: the look was changed; showing it for the rest of the session");
                    session.drop_look();
                }
                // The guard turned off: forget what it learned, and take
                // down a curtain it put up.
                if self.settings.experimental.onlooker_guard && !settings.experimental.onlooker_guard {
                    actions.extend(self.lift_guard_curtain());
                    self.guard.reset();
                }
                if resolved.hotkeys != self.resolved.hotkeys {
                    actions.push(Action::RegisterHotkeys(resolved.hotkeys.clone()));
                }
                if settings.general.launch_at_login != self.settings.general.launch_at_login {
                    actions.push(Action::SetLaunchAtLogin(settings.general.launch_at_login));
                }
                // Presenter Mode turned on or off (it lives in the
                // settings). On: the blur comes on, and a peek in progress
                // ends. Off: the blur goes back to how it was before.
                match (&self.settings.presenter.before, crate::presenter::on(&settings)) {
                    (None, true) => {
                        // Whether the blur was on before is the engine's to
                        // say: settings made elsewhere (Windows' Settings
                        // window, a hand edit) can't know. The adapter saves
                        // this at once.
                        if let Some(before) = &mut settings.presenter.before {
                            before.enabled = self.enabled;
                        }
                        self.enabled = true;
                        // Nothing left showing what is behind the blur: a
                        // peek or a file drag in progress ends.
                        for s in [Suspension::Peek, Suspension::CornerPeek, Suspension::FileDrag] {
                            self.suspensions.remove(&s);
                        }
                        actions.push(Action::Presenting(true));
                    }
                    (Some(before), false) => {
                        self.enabled = before.enabled;
                        actions.push(Action::Presenting(false));
                    }
                    _ => {}
                }
                self.settings = settings;
                self.resolved = resolved;
                self.redraw_focus_look();
                return actions;
            }
            // Peeking only makes sense while the blur is on, and never
            // behind the curtain or while presenting.
            Command::Suspend(Suspension::Peek | Suspension::CornerPeek) if !self.enabled || self.curtain || self.presenting() => {}
            // While presenting a file drag doesn't hide the blur.
            Command::Suspend(Suspension::FileDrag) if self.presenting() => {}
            Command::Suspend(reason) => {
                self.suspensions.insert(reason);
            }
            Command::Resume(reason) => {
                self.suspensions.remove(&reason);
            }
            Command::OpenSettings => return vec![Action::OpenSettings],
            Command::HidePart => return vec![Action::HidePart],
            Command::CheckForUpdates => return vec![Action::CheckForUpdates],
            Command::Quit => return vec![Action::Quit],
        }
        Vec::new()
    }

    /// Start a guest lock to `windows`, as the settings say: Strict if
    /// asked for and the adapter can filter the keyboard, with the time
    /// limit if there is one.
    fn start_lock(&mut self, windows: &[(WindowId, i32)]) -> Vec<Action> {
        if !self.can_lock {
            log::info!("lock: not available on this platform yet");
            return Vec::new();
        }
        // A lock shows the window in front: under the curtain that would
        // be a hole the owner didn't ask for.
        if self.curtain {
            log::info!("lock: the privacy curtain is up; take it down first");
            return Vec::new();
        }
        let wanted = &self.settings.guest_lock;
        let strength = if wanted.strict && self.strict_available { Strength::Strict } else { Strength::Basic };
        if wanted.strict && !self.strict_available {
            let why = if cfg!(target_os = "macos") { "needs Accessibility, which Focal doesn't have" } else { "can't filter the keyboard here" };
            log::warn!("lock: Strict {why}; locking without the keyboard filter");
        }
        let limit = (wanted.time_limit > 0).then_some(wanted.time_limit as f64 * 60.0);
        match self.lock.start(windows, strength, limit, self.now) {
            Ok(()) => vec![Action::LockStarted(strength)],
            Err(why) => {
                log::info!("lock: {why}");
                Vec::new()
            }
        }
    }

    fn ignore(&mut self, id: String) -> Vec<Action> {
        if self.settings.is_ignored(&id) {
            return Vec::new();
        }
        self.settings.rules.ignored_apps.push(id);
        self.redraw_focus_look();
        vec![Action::PersistIgnoredApps(self.settings.rules.ignored_apps.clone())]
    }

    fn unignore(&mut self, id: &str) -> Vec<Action> {
        let before = self.settings.rules.ignored_apps.len();
        self.settings.rules.ignored_apps.retain(|a| !a.eq_ignore_ascii_case(id));
        if self.settings.rules.ignored_apps.len() == before {
            return Vec::new();
        }
        self.redraw_focus_look();
        vec![Action::PersistIgnoredApps(self.settings.rules.ignored_apps.clone())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Display, Rect, Window};
    use crate::remote::Switch;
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
    fn hiding_part_of_a_window_is_the_adapters_to_draw() {
        let mut e = engine();
        let before = (e.enabled(), e.settings().clone());
        // The command only asks for the drawing layer: nothing changes
        // until a box is drawn, which is a settings change like any other.
        assert_eq!(e.handle(Command::HidePart, Source::Hotkey), vec![Action::HidePart]);
        assert_eq!((e.enabled(), e.settings().clone()), before);
        // Boxes are no part of the focus effect: with the blur off, the
        // plan shows nothing and the boxes are still the settings'.
        let (mut s, r, _) = parse("[[hidden]]\napp = \"org.example.Editor\"\nleft = 0\nwidth = 100\ntop = 0\nheight = 50\n").unwrap();
        s.general.start_enabled = false;
        e.handle(Command::ApplySettings(Box::new((s, r))), Source::SettingsFile);
        e.handle(Command::Off, Source::Menu);
        assert!(!e.plan().overlays.iter().any(|o| o.visible));
        assert_eq!(e.settings().hidden.len(), 1);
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

    #[cfg(target_os = "macos")]
    mod onlooker_guard {
        use super::*;
        use crate::onlooker::{Access, Conditions, FPS, Face, PAUSE_AFTER_OWNER, State};

        const DT: f64 = 1.0 / FPS;

        fn face(x: f64, w: f64) -> Face {
            Face { confidence: 0.9, yaw: Some(5.0), x, y: 0.3, w, h: w * 1.3 }
        }
        /// The owner, close, moving a little as people do.
        fn owner(i: usize) -> Face {
            face(0.40 + 0.012 * (i % 2) as f64, 0.20)
        }
        /// Someone over the shoulder.
        fn other(i: usize) -> Face {
            face(0.72 + 0.01 * ((i / 2) % 2) as f64, 0.11)
        }

        /// An engine with the guard on and camera access granted.
        fn guarded() -> Engine {
            let mut e = engine();
            let mut s = e.settings().clone();
            s.experimental.onlooker_guard = true;
            let (r, _) = s.validate();
            e.handle(Command::ApplySettings(Box::new((s, r))), Source::SettingsFile);
            e.set_onlooker_conditions(Conditions { access: Access::Granted, ..Default::default() });
            e
        }

        /// Frames `from..from+n`, each with these faces; every action.
        fn frames(e: &mut Engine, from: usize, n: usize, faces: impl Fn(usize) -> Vec<Face>) -> Vec<(usize, Action)> {
            (from..from + n).flat_map(|i| e.onlooker_frame(&faces(i), i as f64 * DT).into_iter().map(move |a| (i, a))).collect()
        }

        #[test]
        fn off_by_default_and_frames_do_nothing() {
            let mut e = engine();
            assert_eq!(e.onlooker_state(), State::Off);
            assert!(!e.onlooker_state().camera());
            assert!(frames(&mut e, 0, 10, |i| vec![owner(i), other(i)]).is_empty());
            assert!(!e.curtain());
            let json = crate::status::json(&e.status(), e.settings());
            assert_eq!(json["onlooker_guard"]["on"], false);
            assert_eq!(json["onlooker_guard"]["state"], "off");
        }

        #[test]
        fn a_second_face_hides_everything_and_its_going_shows_it_again() {
            let mut e = guarded();
            assert_eq!(e.onlooker_state(), State::Watching);
            assert!(frames(&mut e, 0, 20, |i| vec![owner(i)]).is_empty());
            assert_eq!(frames(&mut e, 20, 2, |i| vec![owner(i), other(i)]), vec![(21, Action::Curtain(true))]);
            let st = e.status();
            assert!(e.plan().curtain && st.curtain && st.curtain_by_guard);
            assert_eq!(e.onlooker_state(), State::Raised);
            assert_eq!(crate::status::describe(&st), "Everything is hidden: someone else is looking");
            assert_eq!(crate::status::json(&st, e.settings())["onlooker_guard"]["curtain"], true);
            assert!(frames(&mut e, 22, 30, |i| vec![owner(i), other(i)]).is_empty(), "stays up while they look");
            // They go: 3 s with only the owner (9 frames), then it shows.
            assert_eq!(frames(&mut e, 52, 12, |i| vec![owner(i)]), vec![(61, Action::Curtain(false))]);
            assert!(!e.curtain() && !e.status().curtain_by_guard);
            assert_eq!(e.onlooker_state(), State::Watching);
        }

        #[test]
        fn the_owners_shortcut_shows_the_screen_and_rests_the_guard_a_minute() {
            let mut e = guarded();
            frames(&mut e, 0, 2, |i| vec![owner(i), other(i)]);
            assert!(e.curtain_by_guard());
            assert_eq!(e.handle(Command::Curtain(Switch::Toggle), Source::Hotkey), vec![Action::Curtain(false)]);
            assert!(!e.curtain());
            assert!(matches!(e.onlooker_state(), State::Paused(s) if (s - PAUSE_AFTER_OWNER).abs() < 1.0));
            assert!(!e.onlooker_state().camera(), "the camera rests too");
            assert_eq!(crate::status::json(&e.status(), e.settings())["onlooker_guard"]["state"], "paused");
            // Frames still arriving while resting change nothing.
            let rest = (PAUSE_AFTER_OWNER * FPS) as usize;
            assert!(frames(&mut e, 2, rest - 4, |i| vec![owner(i), other(i)]).is_empty());
            // After the minute it watches again.
            e.tick((rest + 3) as f64 * DT);
            assert_eq!(e.onlooker_state(), State::Watching);
            assert_eq!(frames(&mut e, rest + 3, 2, |i| vec![owner(i), other(i)]), vec![(rest + 4, Action::Curtain(true))]);
        }

        #[test]
        fn the_owners_own_curtain_is_never_the_guards_to_lift() {
            let mut e = guarded();
            e.handle(Command::Curtain(Switch::On), Source::Hotkey);
            assert_eq!(e.onlooker_state(), State::Covered, "nothing to watch for: the camera is off");
            assert!(frames(&mut e, 0, 30, |i| vec![owner(i)]).is_empty());
            assert!(e.curtain() && !e.curtain_by_guard());
            // The guard's curtain, kept up by the owner, becomes theirs.
            let mut e = guarded();
            frames(&mut e, 0, 2, |i| vec![owner(i), other(i)]);
            assert!(e.handle(Command::Curtain(Switch::On), Source::Cli).is_empty());
            assert!(e.curtain() && !e.curtain_by_guard());
            assert!(frames(&mut e, 2, 30, |i| vec![owner(i)]).is_empty(), "stays up");
            assert!(e.curtain());
        }

        #[test]
        fn camera_access_is_asked_for_and_without_it_nothing_watches() {
            let mut e = guarded();
            e.set_onlooker_conditions(Conditions { access: Access::NotAsked, ..Default::default() });
            assert_eq!(e.onlooker_state(), State::Asking);
            assert!(frames(&mut e, 0, 5, |i| vec![owner(i), other(i)]).is_empty());
            e.set_onlooker_conditions(Conditions { access: Access::Denied, ..Default::default() });
            assert_eq!(e.onlooker_state(), State::NoAccess);
            assert_eq!(crate::status::json(&e.status(), e.settings())["onlooker_guard"]["state"], "no-camera-access");
        }

        #[test]
        fn asleep_locked_or_lid_closed_the_camera_stops_and_its_curtain_waits() {
            let mut e = guarded();
            frames(&mut e, 0, 2, |i| vec![owner(i), other(i)]);
            e.handle(Command::Suspend(Suspension::Sleep), Source::System);
            assert_eq!(e.onlooker_state(), State::Asleep);
            assert!(e.onlooker_camera_stopped().is_empty(), "the Mac wakes into the curtain");
            assert!(frames(&mut e, 2, 20, |i| vec![owner(i)]).is_empty(), "late frames are ignored");
            e.handle(Command::Resume(Suspension::Sleep), Source::System);
            assert_eq!(frames(&mut e, 100, 12, |i| vec![owner(i)]), vec![(109, Action::Curtain(false))]);
            // The session switched out, or the lid closed: asleep too.
            e.handle(Command::Suspend(Suspension::SessionInactive), Source::System);
            assert_eq!(e.onlooker_state(), State::Asleep);
            e.handle(Command::Resume(Suspension::SessionInactive), Source::System);
            e.set_onlooker_conditions(Conditions { access: Access::Granted, lid_open: false, on_battery: None });
            assert_eq!(e.onlooker_state(), State::Asleep);
        }

        #[test]
        fn only_on_battery_waits_for_battery_and_unplugging_starts_it() {
            let mut e = guarded();
            let mut s = e.settings().clone();
            s.onlooker_guard.battery_only = true;
            let (r, _) = s.validate();
            e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
            e.set_onlooker_conditions(Conditions { access: Access::Granted, on_battery: Some(true), lid_open: true });
            assert_eq!(e.onlooker_state(), State::Watching);
            frames(&mut e, 0, 2, |i| vec![owner(i), other(i)]);
            // Plugged in while raised: the camera stops, and with it the
            // guard's curtain (nothing would take it down otherwise).
            e.set_onlooker_conditions(Conditions { access: Access::Granted, on_battery: Some(false), lid_open: true });
            assert_eq!(e.onlooker_state(), State::OnPower);
            assert_eq!(e.onlooker_camera_stopped(), vec![Action::Curtain(false)]);
            assert!(!e.curtain());
            // A Mac with no battery never watches with "only on battery".
            e.set_onlooker_conditions(Conditions { access: Access::Granted, on_battery: None, lid_open: true });
            assert_eq!(e.onlooker_state(), State::OnPower);
        }

        #[test]
        fn turning_it_off_takes_its_curtain_down_and_forgets() {
            let mut e = guarded();
            frames(&mut e, 0, 2, |i| vec![owner(i), other(i)]);
            let mut s = e.settings().clone();
            s.experimental.onlooker_guard = false;
            let (r, _) = s.validate();
            let actions = e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
            assert_eq!(actions, vec![Action::Curtain(false)]);
            assert!(!e.curtain());
            assert_eq!(e.onlooker_state(), State::Off);
        }

        #[test]
        fn a_guest_lock_covers_enough_and_the_guard_waits() {
            let mut e = guarded();
            e.allow_guest_lock();
            e.handle(Command::Lock, Source::Hotkey);
            assert_eq!(e.onlooker_state(), State::Covered);
            assert!(frames(&mut e, 0, 10, |i| vec![owner(i), other(i)]).is_empty());
            assert!(!e.status().curtain);
        }
    }

    mod focus_sessions {
        use super::*;
        use crate::focus::{Ended, Op};

        const MIN: f64 = 60.0;

        fn start(e: &mut Engine, minutes: u32) -> Vec<Action> {
            e.handle(Command::Focus(Op::Start(minutes)), Source::Menu)
        }

        #[test]
        fn starting_turns_the_blur_on_and_shows_the_time_left() {
            let mut e = engine();
            e.handle(Command::Off, Source::Menu);
            e.tick(100.0);
            assert_eq!(start(&mut e, 25), vec![Action::FocusStarted(25)]);
            assert!(e.enabled() && e.plan().overlays[0].visible);
            e.tick(100.0 + 7.0 * MIN);
            let st = e.status();
            assert_eq!(st.focus, Some(FocusStatus { minutes: 25, minutes_left: 18, seconds_left: 18 * 60, asking: false }));
            assert_eq!(crate::status::describe(&st), "Focusing · 18 min left");
            assert_eq!(crate::status::menu_text(&st).focusing.as_deref(), Some("Focusing · 18 min left"));
            assert_eq!(crate::status::json(&st, e.settings())["focus"]["minutes_left"], 18);
        }

        #[test]
        fn a_peek_in_progress_ends_when_a_session_starts() {
            let mut e = engine();
            e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
            start(&mut e, 15);
            assert!(e.plan().overlays[0].visible);
        }

        #[test]
        fn ending_early_puts_back_how_the_blur_was() {
            // Off before: off again after.
            let mut e = engine();
            e.handle(Command::Off, Source::Menu);
            start(&mut e, 25);
            assert_eq!(e.handle(Command::Focus(Op::Stop), Source::Menu), vec![Action::FocusEnded(Ended::Stopped)]);
            assert!(!e.enabled());
            assert_eq!(e.status().focus, None);
            // On before: still on.
            let mut e = engine();
            start(&mut e, 25);
            e.handle(Command::Focus(Op::Stop), Source::Cli);
            assert!(e.enabled());
            // Nothing to end.
            assert!(e.handle(Command::Focus(Op::Stop), Source::Cli).is_empty());
            assert_eq!(e.focus_refusal(Op::Stop), Some(crate::focus::NONE));
        }

        #[test]
        fn starting_again_keeps_what_comes_back_at_the_end() {
            let mut e = engine();
            e.handle(Command::Off, Source::Menu);
            e.tick(0.0);
            start(&mut e, 15);
            e.tick(10.0 * MIN);
            assert_eq!(start(&mut e, 50), vec![Action::FocusStarted(50)]);
            assert_eq!(e.status().focus.map(|f| f.minutes_left), Some(50), "the new length, from now");
            e.tick(60.0 * MIN);
            assert_eq!(e.take_actions(), vec![Action::FocusEnded(Ended::TimeUp { quiet: false })]);
            assert!(!e.enabled(), "off, as before the first start");
        }

        #[test]
        fn the_time_running_out_ends_it_with_the_sound_and_the_notification() {
            let mut e = engine();
            e.handle(Command::Off, Source::Menu);
            e.tick(0.0);
            start(&mut e, 1);
            assert!(!e.tick(59.0), "not yet");
            assert!(e.take_actions().is_empty());
            assert!(e.tick(60.5), "draw again: the blur goes");
            let actions = e.take_actions();
            assert_eq!(actions, vec![Action::FocusEnded(Ended::TimeUp { quiet: false })]);
            assert!(matches!(actions[0], Action::FocusEnded(end) if end.announced()));
            assert!(!e.enabled() && !e.plan().overlays[0].visible);
            assert!(e.take_actions().is_empty(), "said once");
            assert!(!e.tick(200.0));
        }

        #[test]
        fn the_end_comes_with_the_next_command_if_nobody_asked_for_it() {
            let mut e = engine();
            e.tick(0.0);
            start(&mut e, 1);
            e.tick(61.0);
            // A command arrives before the adapter took the actions.
            let actions = e.handle(Command::Suspend(Suspension::FileDrag), Source::System);
            assert_eq!(actions, vec![Action::FocusEnded(Ended::TimeUp { quiet: false })]);
        }

        #[test]
        fn a_session_that_ends_while_asleep_ends_quietly_on_waking() {
            let mut e = engine();
            e.handle(Command::Off, Source::Menu);
            e.tick(0.0);
            start(&mut e, 25);
            // The Mac sleeps ten minutes in, and wakes two hours later: the
            // clock counts the sleep, so the session is over by then.
            e.tick(10.0 * MIN);
            e.handle(Command::Suspend(Suspension::Sleep), Source::System);
            e.tick(130.0 * MIN);
            let actions = e.handle(Command::Resume(Suspension::Sleep), Source::System);
            assert_eq!(actions, vec![Action::FocusEnded(Ended::TimeUp { quiet: true })]);
            assert!(!matches!(actions[0], Action::FocusEnded(end) if end.announced()), "no sound, no notification");
            assert!(!e.enabled(), "back to how it was");
            assert_eq!(e.status().focus, None);
        }

        #[test]
        fn a_session_still_running_after_sleep_goes_on() {
            let mut e = engine();
            e.tick(0.0);
            start(&mut e, 50);
            e.handle(Command::Suspend(Suspension::Sleep), Source::System);
            e.tick(20.0 * MIN);
            assert!(e.handle(Command::Resume(Suspension::Sleep), Source::System).is_empty());
            assert_eq!(e.status().focus.map(|f| f.minutes_left), Some(30), "sleep counted");
        }

        #[test]
        fn an_end_noticed_late_or_switched_out_is_quiet() {
            let mut e = engine();
            e.tick(0.0);
            start(&mut e, 1);
            e.tick(60.0 + crate::focus::LATE + 1.0);
            assert_eq!(e.take_actions(), vec![Action::FocusEnded(Ended::TimeUp { quiet: true })]);

            let mut e = engine();
            e.tick(0.0);
            start(&mut e, 1);
            e.handle(Command::Suspend(Suspension::SessionInactive), Source::System);
            e.tick(61.0);
            assert_eq!(e.take_actions(), vec![Action::FocusEnded(Ended::TimeUp { quiet: true })]);
        }

        /// The engine with a saved look "Deep" (blur 90) and a weaker
        /// look in use (blur 20); `[focus] look` names "Deep".
        fn engine_with_a_focus_look() -> Engine {
            let mut e = engine();
            let mut s = e.settings().clone();
            s.effect.blur = 90;
            crate::looks::run(&mut s, &crate::looks::Op::Save("Deep".into())).unwrap();
            s.effect.blur = 20;
            s.focus.look = "Deep".into();
            let (r, _) = s.validate();
            e.handle(Command::ApplySettings(Box::new((s, r))), Source::SettingsFile);
            e
        }

        #[test]
        fn the_session_look_is_drawn_and_never_saved_and_the_look_before_comes_back() {
            let mut e = engine_with_a_focus_look();
            let before = e.settings().clone();
            let own = e.plan().effect;
            e.tick(0.0);
            start(&mut e, 25);
            let during = e.plan().effect;
            assert!(during.blur_radius > own.blur_radius, "Deep is drawn");
            assert_eq!(e.drawn_settings().effect.blur, 90);
            assert_eq!(e.settings(), &before, "the settings (and so the file) keep the person's own look");
            assert_eq!(e.status().look, None, "the looks menu shows the person's look, not the session's");
            // Ignoring an app during the session keeps the session's look.
            e.handle(Command::IgnoreApp("com.example.other".into()), Source::Menu);
            assert_eq!(e.plan().effect, during);
            // The time runs out: the look from before comes back.
            e.tick(25.0 * MIN);
            assert_eq!(e.plan().effect, own);
            assert_eq!(e.drawn_settings(), e.settings());
        }

        #[test]
        fn ending_early_also_puts_the_look_back() {
            let mut e = engine_with_a_focus_look();
            let own = e.plan().effect;
            start(&mut e, 25);
            assert_ne!(e.plan().effect, own);
            e.handle(Command::Focus(Op::Stop), Source::Menu);
            assert_eq!(e.plan().effect, own);
        }

        #[test]
        fn changing_the_look_during_a_session_shows_the_change() {
            let mut e = engine_with_a_focus_look();
            start(&mut e, 25);
            let mut s = e.settings().clone();
            s.effect.blur = 40;
            let (r, _) = s.validate();
            e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
            assert_eq!(e.drawn_settings().effect.blur, 40, "the person took over");
            assert!(e.status().focus.is_some(), "the session goes on");
            // A change that isn't to the look keeps the session's look.
            let mut e = engine_with_a_focus_look();
            start(&mut e, 25);
            let mut s = e.settings().clone();
            s.gestures.sensitivity = 7;
            let (r, _) = s.validate();
            e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
            assert_eq!(e.drawn_settings().effect.blur, 90);
        }

        #[test]
        fn a_missing_focus_look_draws_the_look_in_use() {
            let mut e = engine_with_a_focus_look();
            let mut s = e.settings().clone();
            s.focus.look = "Gone".into();
            let (r, _) = s.validate();
            e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
            let own = e.plan().effect;
            start(&mut e, 25);
            assert_eq!(e.plan().effect, own);
        }

        #[test]
        fn turning_the_blur_off_by_hand_asks_once() {
            let mut e = engine();
            start(&mut e, 25);
            for source in [Source::Hotkey, Source::Gesture, Source::Menu] {
                assert_eq!(e.handle(Command::Toggle, source), vec![Action::AskEndFocus], "{source:?} asks");
                assert!(e.handle(Command::Toggle, source).is_empty(), "while asking, not again");
                assert!(e.handle(Command::Off, Source::Menu).is_empty());
                assert!(e.enabled() && e.status().focus.is_some_and(|f| f.asking));
                // Keep Focusing.
                assert!(e.handle(Command::Focus(Op::Answer(false)), Source::Menu).is_empty());
                assert!(e.enabled() && e.status().focus.is_some_and(|f| !f.asking));
            }
            // End Session: the session ends and the blur goes off, which is
            // what was asked, without the sound.
            e.handle(Command::Off, Source::Hotkey);
            let actions = e.handle(Command::Focus(Op::Answer(true)), Source::Menu);
            assert_eq!(actions, vec![Action::FocusEnded(Ended::TurnedOff)]);
            assert!(!e.enabled() && e.status().focus.is_none());
            // An answer with no session changes nothing.
            assert!(e.handle(Command::Focus(Op::Answer(true)), Source::Menu).is_empty());
        }

        #[test]
        fn turning_the_blur_off_from_afar_ends_the_session() {
            for source in [Source::Cli, Source::Url, Source::Phone] {
                let mut e = engine();
                start(&mut e, 25);
                assert_eq!(e.handle(Command::Off, source), vec![Action::FocusEnded(Ended::TurnedOff)], "{source:?}");
                assert!(!e.enabled());
            }
        }

        #[test]
        fn turning_the_blur_on_or_peeking_doesnt_ask() {
            let mut e = engine();
            start(&mut e, 25);
            assert!(e.handle(Command::On, Source::Hotkey).is_empty());
            assert!(e.handle(Command::Suspend(Suspension::Peek), Source::Gesture).is_empty());
            assert!(!e.plan().overlays[0].visible, "peeking is fine during a session");
        }

        #[test]
        fn no_session_while_presenting_and_presenting_ends_one() {
            let mut e = engine();
            e.handle(Command::Off, Source::Menu);
            start(&mut e, 25);
            let mut s = e.settings().clone();
            crate::presenter::start(&mut s, e.enabled());
            let (r, _) = s.validate();
            let actions = e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
            assert_eq!(actions, vec![Action::FocusEnded(Ended::Stopped), Action::Presenting(true)]);
            assert_eq!(e.settings().presenter.before.as_ref().map(|b| b.enabled), Some(false), "off, from before the session");
            assert_eq!(e.focus_refusal(Op::Start(25)), Some(crate::focus::PRESENTING));
            assert!(start(&mut e, 25).is_empty());
            assert!(e.status().focus.is_none());
            assert!(!crate::status::menu_text(&e.status()).focus_enabled);
        }

        #[test]
        fn a_guest_lock_holds_the_session_and_its_end_is_quiet() {
            let mut e = engine();
            e.allow_guest_lock();
            e.handle(Command::Off, Source::Menu);
            e.tick(0.0);
            start(&mut e, 1);
            e.handle(Command::Lock, Source::Hotkey);
            assert!(e.status().locked);
            assert!(e.handle(Command::Focus(Op::Stop), Source::Menu).is_empty(), "refused during a lock");
            assert!(e.handle(Command::Focus(Op::Start(50)), Source::Phone).is_empty());
            assert_eq!(e.focus_refusal(Op::Start(5)), Some(crate::lock::REFUSAL));
            e.tick(61.0);
            assert_eq!(e.take_actions(), vec![Action::FocusEnded(Ended::TimeUp { quiet: true })]);
            assert!(e.plan().overlays[0].visible, "the lock still covers");
        }

        #[test]
        fn under_the_curtain_a_session_starts_and_carries_on_after() {
            let mut e = engine();
            e.handle(Command::Curtain(Switch::On), Source::Hotkey);
            assert_eq!(start(&mut e, 25), vec![Action::FocusStarted(25)]);
            e.handle(Command::Curtain(Switch::Off), Source::Hotkey);
            assert!(e.status().focus.is_some() && e.enabled());
        }

        #[test]
        fn a_new_engine_has_no_session() {
            // Nothing about a session is saved: a restart starts with none.
            let s = Settings::default();
            let (r, _) = s.clone().validate();
            assert!(Engine::new(s, r).status().focus.is_none());
        }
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
            displays: vec![Display::new(1, Rect::new(0.0, 0.0, 1000.0, 800.0))],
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
    fn a_lock_under_the_locked_windows_keeps_windows_in_front_whole() {
        let mut e = engine();
        e.allow_guest_lock();
        e.plan_lock_under();
        // The editor (7) in front, a second app's window (8) behind it.
        let mut snap = e.snapshot().clone();
        snap.windows.push(Window { id: 8, pid: 43, frame: Rect::new(400.0, 300.0, 300.0, 200.0) });
        e.observe(snap.clone());
        e.handle(Command::Lock, Source::Hotkey);
        let p = e.plan();
        assert_eq!(p.overlays[0].below, Some(7), "directly under the locked window");
        assert!(p.overlays[0].visible);
        assert!(p.overlays[0].mask.is_empty(), "no hole: the locked window is above the blur");

        // Another app's window comes in front of it: the blur stays under
        // the locked window, so that window is whole and sharp (until the
        // watchdog sends it away), never cut by a hole.
        snap.windows.insert(0, Window { id: 9, pid: 50, frame: Rect::new(100.0, 100.0, 400.0, 300.0) });
        e.observe(snap.clone());
        let p = e.plan();
        assert_eq!(p.overlays[0].below, Some(7));
        assert!(p.overlays[0].mask.is_empty());

        // A pinned window behind the one in front is locked too: a hole for
        // it, the blur still under the front one.
        e.handle(Command::Unlock, Source::Hotkey);
        e.handle(Command::OwnerAnswered(crate::lock::Proof::Verified), Source::System);
        assert!(!e.status().locked);
        snap.windows.remove(0);
        e.observe(snap.clone());
        e.handle(Command::Pin(8, 43), Source::Menu);
        e.handle(Command::Lock, Source::Hotkey);
        let p = e.plan();
        assert_eq!(p.overlays[0].below, Some(7));
        assert_eq!(p.overlays[0].mask, vec![crate::plan::MaskStep { frame: Rect::new(400.0, 300.0, 300.0, 200.0), clear: true }]);

        // None of the locked windows on screen (minimised, another
        // desktop): nothing to sit under, so the adapter covers everything.
        snap.windows.clear();
        e.observe(snap);
        let p = e.plan();
        assert_eq!(p.overlays[0].below, None);
        assert!(p.overlays[0].visible);
    }

    #[test]
    fn locking_to_the_window_in_front() {
        use crate::lock::Proof;
        let mut e = engine();
        assert!(e.handle(Command::Lock, Source::Menu).is_empty(), "an adapter with no barrier can't lock");
        assert!(!e.status().locked);
        e.allow_guest_lock();
        // A second app's window, pinned from the menu, behind the editor's.
        let mut snap = e.snapshot().clone();
        snap.windows.push(Window { id: 8, pid: 43, frame: Rect::new(400.0, 300.0, 300.0, 200.0) });
        e.observe(snap.clone());
        e.handle(Command::Pin(8, 43), Source::Menu);
        assert_eq!(e.handle(Command::Lock, Source::Hotkey), vec![Action::LockStarted(Strength::Basic)]);
        assert!(e.status().locked);
        assert_eq!(e.lock().windows(), &[(7, 42), (8, 43)], "the window in front and the pinned one");
        assert!(e.handle(Command::Lock, Source::Hotkey).is_empty(), "already locked");

        // Nothing a guest can reach changes anything.
        assert!(e.handle(Command::Quit, Source::Url).is_empty());
        assert!(e.handle(Command::Quit, Source::Menu).is_empty());
        e.handle(Command::Off, Source::Hotkey);
        e.handle(Command::UnpinAll, Source::Phone);
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        assert!(e.active() && e.status().pins == 1 && e.status().locked);
        assert!(e.handle(Command::OwnerAnswered(Proof::Verified), Source::Url).is_empty(), "a forged answer");
        assert!(e.handle(Command::OwnerAnswered(Proof::Verified), Source::System).is_empty(), "an answer nobody asked for");
        assert!(e.status().locked);

        // The blur shows over everything, with holes at the locked windows. Another app's window in front is
        // filled back in over the one it overlaps.
        snap.windows.insert(0, Window { id: 9, pid: 50, frame: Rect::new(250.0, 100.0, 300.0, 300.0) });
        snap.frontmost = Some(App { pid: 50, id: Some("com.example.mail".into()), name: None });
        e.observe(snap);
        let o = &e.plan().overlays[0];
        assert!(o.visible && o.below.is_none(), "above everything");
        let steps: Vec<(u64, bool)> = o.mask.iter().map(|m| (if m.frame.x == 10.0 { 7 } else if m.frame.x == 400.0 { 8 } else { 9 }, m.clear)).collect();
        assert_eq!(steps, [(8, true), (7, true), (9, false)], "bottom to top: both locked windows cut out, the one in front filled back in");
        assert!(!e.plan().effect.blur_free && e.plan().effect.gradient.is_none());
        // Mission Control hides it by itself; pausing would only add a
        // fade out and back in, late.
        e.handle(Command::Suspend(Suspension::MissionControl), Source::System);
        assert!(e.plan().overlays[0].visible);
        e.handle(Command::Resume(Suspension::MissionControl), Source::System);
        e.handle(Command::Suspend(Suspension::Peek), Source::System);
        assert!(e.plan().overlays[0].visible, "no peeking behind a lock");
        e.handle(Command::Resume(Suspension::Peek), Source::System);
        e.handle(Command::Suspend(Suspension::Sleep), Source::System);
        assert!(!e.plan().overlays[0].visible, "the displays are asleep");
        e.handle(Command::Resume(Suspension::Sleep), Source::System);

        // The owner: a failed try, then the system says yes.
        assert_eq!(e.handle(Command::Unlock, Source::Hotkey), vec![Action::VerifyOwner]);
        assert!(e.handle(Command::Unlock, Source::Menu).is_empty(), "one prompt at a time");
        assert!(e.handle(Command::OwnerAnswered(Proof::Failed), Source::System).is_empty());
        assert_eq!(e.handle(Command::Unlock, Source::Menu), vec![Action::VerifyOwner]);
        let ended = e.handle(Command::OwnerAnswered(Proof::Verified), Source::System);
        assert_eq!(ended, vec![Action::LockEnded(Summary { failed_attempts: 1 })]);
        assert!(!e.status().locked);
        assert!(e.plan().overlays[0].visible, "back as it was (the Off above was refused)");
        assert_eq!(e.handle(Command::Quit, Source::Menu), vec![Action::Quit], "commands work again");
    }

    #[test]
    fn locking_to_chosen_windows_as_the_settings_say() {
        let mut e = engine();
        e.allow_guest_lock();
        let mut snap = e.snapshot().clone();
        snap.windows.push(Window { id: 8, pid: 43, frame: Rect::new(400.0, 300.0, 300.0, 200.0) });
        e.observe(snap);
        // Gone, or a window ID now owned by another process: left out.
        let chosen = vec![(8, 43), (99, 42), (7, 50)];
        assert_eq!(e.handle(Command::LockWindows(chosen), Source::Menu), vec![Action::LockStarted(Strength::Basic)]);
        assert_eq!(e.lock().windows(), &[(8, 43)]);
        assert!(e.handle(Command::LockWindows(vec![(7, 42)]), Source::Menu).is_empty(), "already locked");
        e.handle(Command::SystemLocked, Source::System);
        e.handle(Command::OwnerSignedIn, Source::System);
        assert!(e.handle(Command::LockWindows(vec![(99, 42)]), Source::Menu).is_empty(), "nothing chosen is on screen");
        assert!(!e.status().locked);

        // A paired phone can start a lock (ADR-037), but never end one.
        assert_eq!(e.handle(Command::LockWindows(vec![(8, 43)]), Source::Phone), vec![Action::LockStarted(Strength::Basic)]);
        assert!(e.handle(Command::Unlock, Source::Phone).is_empty(), "a phone can't unlock");
        assert!(e.status().locked);
        e.handle(Command::SystemLocked, Source::System);
        e.handle(Command::OwnerSignedIn, Source::System);
        assert!(!e.status().locked);

        // Strict and a time limit, from the settings.
        let mut s = e.settings().clone();
        s.guest_lock.strict = true;
        s.guest_lock.time_limit = 30;
        let (r, _) = s.validate();
        e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
        e.tick(100.0);
        // Without Accessibility, Strict can't filter: the lock is Basic.
        assert_eq!(e.handle(Command::Lock, Source::Hotkey), vec![Action::LockStarted(Strength::Basic)]);
        e.handle(Command::SystemLocked, Source::System);
        e.handle(Command::OwnerSignedIn, Source::System);
        e.set_strict_available(true);
        assert_eq!(e.handle(Command::Lock, Source::Hotkey), vec![Action::LockStarted(Strength::Strict)]);
        assert_eq!(e.lock().strength(), Some(Strength::Strict));
        assert!(!e.tick(100.0 + 30.0 * 60.0 - 1.0));
        assert!(e.tick(100.0 + 30.0 * 60.0), "thirty minutes on: the time is up");
        assert!(e.lock().expired() && e.lock().windows().is_empty());
    }

    #[test]
    fn the_docks_strip_is_blurred_over_a_locked_window() {
        let mut e = engine();
        e.allow_guest_lock();
        e.handle(Command::Lock, Source::Hotkey);
        // The editor (10,10 300×200) reaches under a Dock along y 150–200.
        e.set_lock_obstacles(vec![Rect::new(0.0, 150.0, 1000.0, 50.0)]);
        let mask = e.plan().overlays[0].mask.clone();
        assert_eq!(mask.last().map(|m| (m.frame, m.clear)), Some((Rect::new(0.0, 150.0, 1000.0, 50.0), false)), "{mask:?}");
        assert!(e.lock_cover()[0].rects.iter().any(|r| r.y <= 160.0 && r.y + r.h >= 190.0 && r.x <= 50.0 && r.x + r.w >= 50.0));
    }

    #[test]
    fn a_window_on_its_way_out_isnt_painted_but_still_cant_be_clicked() {
        let mut e = engine();
        e.allow_guest_lock();
        e.handle(Command::Lock, Source::Hotkey);
        // Another app's window comes in front of the locked editor (10,10 300×200).
        let mut snap = e.snapshot().clone();
        snap.windows.insert(0, Window { id: 9, pid: 50, frame: Rect::new(100.0, 50.0, 300.0, 300.0) });
        e.observe(snap);
        let filled = |e: &Engine| e.plan().overlays[0].mask.iter().any(|m| !m.clear);
        let caught = |e: &Engine| e.lock_cover()[0].rects.iter().any(|r| r.x <= 150.0 && r.x + r.w > 150.0 && r.y <= 100.0 && r.y + r.h > 100.0);
        assert!(filled(&e) && caught(&e), "blurred over the editor, and caught");
        // Told to hide: not painted over the editor any more, still caught.
        e.set_lock_leaving(vec![50]);
        assert!(!filled(&e), "the editor shows whole");
        assert!(caught(&e), "a click there still doesn't reach the other app");
        e.set_lock_leaving(Vec::new());
        assert!(filled(&e), "it didn't go: blurred again");
    }

    #[test]
    fn the_dock_is_dimmed_except_under_a_full_screen_locked_window() {
        let mut e = engine();
        e.allow_guest_lock();
        assert!(e.lock_dock_strips().is_empty(), "no lock");
        e.handle(Command::Lock, Source::Hotkey);
        let dock = Rect::new(0.0, 730.0, 1000.0, 70.0);
        e.set_lock_obstacles(vec![dock]);
        assert_eq!(e.lock_dock_strips(), vec![dock]);
        let mut snap = e.snapshot().clone();
        snap.windows[0].frame = Rect::new(0.0, 0.0, 1000.0, 800.0);
        e.observe(snap);
        assert!(e.lock_dock_strips().is_empty(), "the film is full screen: nothing is dimmed over it");
    }

    #[test]
    fn a_lock_shows_the_blur_even_when_it_was_off() {
        let mut e = engine();
        e.allow_guest_lock();
        e.handle(Command::Off, Source::Menu);
        assert!(!e.plan().overlays[0].visible);
        e.handle(Command::Lock, Source::Hotkey);
        assert!(e.plan().overlays[0].visible);
        e.handle(Command::SystemLocked, Source::System);
        e.handle(Command::OwnerSignedIn, Source::System);
        assert!(!e.plan().overlays[0].visible, "off again once unlocked");
    }

    #[test]
    fn signing_back_in_ends_a_lock() {
        let mut e = engine();
        e.allow_guest_lock();
        e.handle(Command::Lock, Source::Menu);
        assert!(e.handle(Command::OwnerSignedIn, Source::System).is_empty(), "the lock screen was never up");
        e.handle(Command::SystemLocked, Source::System);
        assert!(e.handle(Command::OwnerSignedIn, Source::Cli).is_empty(), "only the system can say so");
        assert_eq!(e.handle(Command::OwnerSignedIn, Source::System), vec![Action::LockEnded(Summary { failed_attempts: 0 })]);
        // With no window in front there is nothing to lock to.
        let mut snap = e.snapshot().clone();
        snap.windows.clear();
        e.observe(snap);
        assert!(e.handle(Command::Lock, Source::Menu).is_empty());
        assert!(!e.status().locked);
    }

    #[test]
    fn the_curtain_covers_everything_and_the_same_command_lifts_it() {
        use crate::remote::Switch;
        let mut e = engine();
        // The editor's window is pinned, and its app is ignored: normally
        // nothing is blurred at all.
        e.handle(Command::TogglePinFocused, Source::Hotkey);
        e.handle(Command::ToggleIgnoreFrontmost, Source::Hotkey);
        assert!(e.plan().overlays.iter().all(|o| !o.visible));
        assert_eq!(e.handle(Command::Curtain(Switch::Toggle), Source::Hotkey), vec![Action::Curtain(true)]);
        let p = e.plan();
        assert!(p.curtain && p.bypass.is_none());
        assert_eq!(p.overlays[0], crate::plan::OverlayPlan { display: 1, visible: true, below: None, mask: vec![] });
        assert!(e.status().curtain && !e.status().locked, "a curtain, not a lock");
        assert!(e.handle(Command::Curtain(Switch::On), Source::Cli).is_empty(), "already up");
        // The blur's own switch changes nothing under it.
        e.handle(Command::Off, Source::Menu);
        assert!(e.plan().overlays[0].visible);
        // The same key lifts it, with nothing to verify.
        assert_eq!(e.handle(Command::Curtain(Switch::Toggle), Source::Hotkey), vec![Action::Curtain(false)]);
        assert!(!e.status().curtain && !e.plan().curtain);
        assert!(!e.plan().overlays[0].visible, "back to what the blur says: off");
        assert!(e.handle(Command::Curtain(Switch::Off), Source::Url).is_empty(), "already down");
    }

    #[test]
    fn nothing_opens_the_curtain_but_lifting_it() {
        use crate::remote::Switch;
        let mut e = engine();
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        e.handle(Command::Curtain(Switch::On), Source::Hotkey);
        assert!(e.status().suspended.is_empty(), "a peek in progress ends");
        // Peeks are refused; the system's pauses don't open it either.
        for s in [Suspension::Peek, Suspension::CornerPeek] {
            e.handle(Command::Suspend(s), Source::Gesture);
        }
        assert!(e.status().suspended.is_empty());
        for s in [Suspension::FileDrag, Suspension::MissionControl, Suspension::DisplayRebuild] {
            e.handle(Command::Suspend(s), Source::System);
            assert!(e.plan().overlays[0].visible, "{s:?}");
            e.handle(Command::Resume(s), Source::System);
        }
        // A clicked desktop doesn't.
        let mut snap = e.snapshot().clone();
        snap.desktop_focus = Some(crate::desktop::DesktopFocus::new(42, Some(7), 0.0));
        e.observe(snap);
        assert!(e.plan().overlays[0].visible);
        // Asleep: nothing to draw on, and it is still up on waking.
        e.handle(Command::Suspend(Suspension::Sleep), Source::System);
        assert!(!e.plan().overlays[0].visible);
        e.handle(Command::Resume(Suspension::Sleep), Source::System);
        assert!(e.plan().overlays[0].visible && e.status().curtain);
        e.handle(Command::Curtain(Switch::Off), Source::Hotkey);
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        assert_eq!(e.status().suspended, vec![Suspension::Peek], "peeking works again");
    }

    #[test]
    fn the_curtain_and_a_guest_lock_never_overlap() {
        use crate::remote::Switch;
        let mut e = engine();
        e.allow_guest_lock();
        // Under the curtain a lock would show the window in front.
        e.handle(Command::Curtain(Switch::On), Source::Hotkey);
        assert!(e.handle(Command::Lock, Source::Hotkey).is_empty());
        assert!(e.handle(Command::LockWindows(vec![(7, 42)]), Source::Menu).is_empty());
        assert!(!e.status().locked);
        e.handle(Command::Curtain(Switch::Off), Source::Hotkey);
        // During a lock the curtain isn't offered: the lock covers enough.
        e.handle(Command::Lock, Source::Hotkey);
        for source in [Source::Hotkey, Source::Menu, Source::Url, Source::Cli, Source::Phone] {
            assert!(e.handle(Command::Curtain(Switch::Toggle), source).is_empty(), "{source:?}");
        }
        assert!(!e.status().curtain && !e.plan().curtain);
        e.handle(Command::SystemLocked, Source::System);
        e.handle(Command::OwnerSignedIn, Source::System);
        assert_eq!(e.handle(Command::Curtain(Switch::Toggle), Source::Hotkey), vec![Action::Curtain(true)]);
    }

    /// Turn Presenter Mode on or off the way the adapters do.
    fn present(e: &mut Engine, on: bool) -> Vec<Action> {
        let mut s = e.settings().clone();
        if on {
            crate::presenter::start(&mut s, e.enabled());
        } else {
            crate::presenter::stop(&mut s);
        }
        let (r, _) = s.validate();
        e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu)
    }

    #[test]
    fn captures_leave_the_blur_out_only_while_nothing_keeps_the_screen_private() {
        use crate::plan::{Capture, Privacy};
        let mut e = engine();
        e.allow_guest_lock();
        assert_eq!((e.plan().capture, e.status().capture), (Capture::Shown, Capture::Shown), "the default: as before");
        let mut s = e.settings().clone();
        s.displays.show_in_captures = false;
        let (r, _) = s.validate();
        e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
        if !crate::platform::CAPTURE_EXCLUSION {
            // Nothing can leave it out here: it shows, as on screen.
            assert_eq!(e.plan().capture, Capture::Shown);
            return;
        }
        assert_eq!(e.plan().capture, Capture::Hidden);
        assert!(!e.plan().capture.shown());
        // Presenter Mode: whatever the setting says. Its blur is for the share.
        present(&mut e, true);
        assert_eq!(e.plan().capture, Capture::Kept(Privacy::Presenting));
        // The curtain over it: the curtain is named.
        e.handle(Command::Curtain(Switch::On), Source::Menu);
        assert_eq!(e.plan().capture, Capture::Kept(Privacy::Curtain));
        e.handle(Command::Curtain(Switch::Off), Source::Menu);
        present(&mut e, false);
        assert_eq!(e.plan().capture, Capture::Hidden, "off again: as the setting says");
        // A guest lock, with the blur off before: still in captures.
        e.handle(Command::Off, Source::Menu);
        e.handle(Command::Lock, Source::Hotkey);
        assert!(e.lock().locked());
        assert_eq!((e.plan().capture, e.status().capture), (Capture::Kept(Privacy::GuestLock), Capture::Kept(Privacy::GuestLock)));
        // The setting doesn't change any of it while the screen is shown again.
        assert!(!e.settings().displays.show_in_captures);
    }

    #[test]
    fn presenter_mode_turns_the_blur_on_and_puts_it_back() {
        let mut e = engine();
        e.handle(Command::Off, Source::Menu);
        assert!(!e.presenting() && !e.status().presenting);
        assert_eq!(present(&mut e, true), vec![Action::Presenting(true)]);
        assert!(e.presenting() && e.status().presenting && e.enabled(), "one switch: the blur comes on");
        assert!(e.plan().overlays[0].visible);
        assert_eq!(e.plan().effect.blur_radius, crate::plan::blur_radius(crate::presenter::MIN_BLUR));
        assert_eq!(e.status().look.as_deref(), Some("Presenting"));
        // Any other settings change while presenting says nothing.
        let mut s = e.settings().clone();
        s.effect.blur = 90;
        let (r, _) = s.validate();
        assert!(e.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu).is_empty());
        assert_eq!(present(&mut e, false), vec![Action::Presenting(false)]);
        assert!(!e.presenting() && !e.enabled(), "off again, as it was");
        assert_eq!(e.settings().effect.blur, Settings::default().effect.blur);
        // With the blur on before, it stays on after.
        e.handle(Command::On, Source::Menu);
        present(&mut e, true);
        present(&mut e, false);
        assert!(e.enabled());
    }

    #[test]
    fn nothing_shows_behind_the_blur_while_presenting() {
        let mut e = engine();
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        present(&mut e, true);
        assert!(e.status().suspended.is_empty(), "a peek in progress ends");
        for s in [Suspension::Peek, Suspension::CornerPeek] {
            e.handle(Command::Suspend(s), Source::Gesture);
        }
        assert!(e.status().suspended.is_empty() && e.plan().overlays[0].visible, "no peeking");
        // A click on the desktop doesn't clear the blur.
        let mut snap = e.snapshot().clone();
        snap.desktop_focus = Some(crate::desktop::DesktopFocus::new(42, Some(7), 0.0));
        e.observe(snap);
        assert!(e.settings().gestures.reveal_desktop, "the setting itself is left alone");
        assert_eq!(e.plan().bypass, None);
        assert!(e.plan().overlays[0].visible);
        // Off: both work again.
        present(&mut e, false);
        assert_eq!(e.plan().bypass, Some(Bypass::Desktop));
        e.handle(Command::Suspend(Suspension::Peek), Source::Gesture);
        assert_eq!(e.status().suspended, vec![Suspension::Peek]);
    }

    #[test]
    fn mission_control_is_covered_while_presenting_or_under_the_curtain() {
        use crate::remote::Switch;
        let mc = Suspension::MissionControl;
        // Normally it pauses the blur, and nothing covers it.
        let mut e = engine();
        e.handle(Command::Suspend(mc), Source::System);
        assert!(!e.plan().overlays[0].visible && !e.plan().cover_mission_control);
        assert_eq!(e.status().suspended, vec![mc]);
        // Presenting: the blur stays as it is, and the adapter covers it.
        present(&mut e, true);
        let p = e.plan();
        assert!(p.overlays[0].visible && p.cover_mission_control, "covered, the blur kept underneath");
        assert!(e.status().suspended.is_empty(), "not a pause");
        e.handle(Command::Resume(mc), Source::System);
        assert!(e.plan().overlays[0].visible && !e.plan().cover_mission_control, "closed: uncovered");
        // Turned off while it is open: it pauses the blur, as it normally does.
        e.handle(Command::Suspend(mc), Source::System);
        present(&mut e, false);
        assert!(!e.plan().cover_mission_control);
        assert_eq!(e.status().suspended, vec![mc]);
        e.handle(Command::Resume(mc), Source::System);
        // Under the curtain too.
        e.handle(Command::Curtain(Switch::On), Source::Hotkey);
        e.handle(Command::Suspend(mc), Source::System);
        assert!(e.plan().overlays[0].visible && e.plan().cover_mission_control);
        e.handle(Command::Curtain(Switch::Off), Source::Hotkey);
        assert!(!e.plan().cover_mission_control, "lifted: a pause again");
    }

    #[test]
    fn the_blur_cant_be_turned_off_while_presenting_from_anywhere() {
        let mut e = engine();
        present(&mut e, true);
        let sources = [Source::Gesture, Source::Hotkey, Source::Menu, Source::Url, Source::Cli, Source::Phone];
        for source in sources {
            for command in [Command::Off, Command::Toggle] {
                assert_eq!(e.presenting_refusal(&command), Some(crate::presenter::BLUR_STAYS_ON));
                assert!(e.handle(command.clone(), source).is_empty());
                assert!(e.enabled() && e.plan().overlays[0].visible, "{command:?} from {source:?}");
            }
        }
        assert_eq!(e.presenting_refusal(&Command::On), None, "on is fine");
        e.handle(Command::On, Source::Cli);
        assert_eq!(e.presenting_refusal(&Command::TogglePinFocused), None, "only turning the blur off is held");
        // Off again, it works as before.
        present(&mut e, false);
        assert_eq!(e.presenting_refusal(&Command::Toggle), None);
        e.handle(Command::Toggle, Source::Gesture);
        assert!(!e.enabled(), "a shake turns the blur off again");
    }

    #[test]
    fn a_file_drag_or_an_ignored_app_doesnt_uncover_the_screen_while_presenting() {
        let mut e = engine();
        e.handle(Command::ToggleIgnoreFrontmost, Source::Menu);
        assert!(e.status().front_ignored);
        assert_eq!(e.plan().bypass, Some(Bypass::IgnoredApp("com.example.editor".into())));
        e.handle(Command::Suspend(Suspension::FileDrag), Source::System);
        present(&mut e, true);
        assert!(e.status().suspended.is_empty(), "a drag in progress no longer hides it");
        assert_eq!(e.plan().bypass, None, "the ignored editor in front is blurred around");
        assert!(e.plan().overlays[0].visible && e.status().front_ignored);
        e.handle(Command::Suspend(Suspension::FileDrag), Source::System);
        assert!(e.status().suspended.is_empty() && e.plan().overlays[0].visible, "a new drag doesn't hide it");
        e.handle(Command::Resume(Suspension::FileDrag), Source::System);
        // The desktop clicked: Finder in front, with no window.
        let mut snap = e.snapshot().clone();
        snap.frontmost = Some(App { pid: 99, id: Some("com.apple.finder".into()), name: Some("Finder".into()) });
        snap.desktop_focus = Some(crate::desktop::DesktopFocus::new(99, None, 0.0));
        e.observe(snap);
        let p = e.plan();
        assert!(p.on_top && p.overlays[0].visible && p.overlays[0].below.is_none(), "everything covered");
        present(&mut e, false);
        assert!(!e.plan().overlays[0].visible, "off: the desktop click clears the blur again");
        e.handle(Command::Suspend(Suspension::FileDrag), Source::System);
        assert_eq!(e.status().suspended, vec![Suspension::FileDrag], "and a drag hides it again");
    }

    #[test]
    fn presenting_turned_on_elsewhere_still_goes_back_to_the_blur_as_it_was() {
        // Windows' Settings window picks "Presenting" in a process of its
        // own, which can't know the blur is off here.
        let mut e = engine();
        e.handle(Command::Off, Source::Menu);
        let mut s = e.settings().clone();
        crate::looks::run(&mut s, &crate::looks::Op::Apply("Presenting".into())).unwrap();
        assert_eq!(s.presenter.before.as_ref().map(|b| b.enabled), Some(true), "it guessed on");
        let (r, _) = s.validate();
        assert_eq!(e.handle(Command::ApplySettings(Box::new((s, r))), Source::SettingsFile), vec![Action::Presenting(true)]);
        assert_eq!(e.settings().presenter.before.as_ref().map(|b| b.enabled), Some(false), "the engine knows better");
        assert!(e.enabled());
        assert_eq!(present(&mut e, false), vec![Action::Presenting(false)]);
        assert!(!e.enabled(), "off again, as it was");
    }

    #[test]
    fn started_while_presenting_it_is_still_presenting() {
        // What a restart reads from the file: presenting, and
        // "blur when Focal starts" off.
        let mut s = Settings::default();
        s.general.start_enabled = false;
        crate::presenter::start(&mut s, false);
        let (r, _) = s.validate();
        let mut e = Engine::new(s, r);
        assert!(e.presenting() && e.enabled(), "the blur is on while presenting, whatever the start setting");
        assert_eq!(present(&mut e, false), vec![Action::Presenting(false)]);
        assert!(!e.enabled(), "and off again after, as it was before");
        assert_eq!(e.settings(), &{ let mut d = Settings::default(); d.general.start_enabled = false; d });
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
