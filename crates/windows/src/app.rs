//! The controller: owns the engine and the overlays, turns window events,
//! hotkeys, timers and system messages into observations and commands, and
//! draws the plan. Everything runs on one thread, in its message loop.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use focal_core::color::Rgb;
use focal_core::controller::{self, FRAME, Memory, NoWindowGrace, REBUILD_DELAY, REVEAL_TIME, SAVE_DELAY, SaveEcho, TICK};
use focal_core::corner::{self, CornerPeek};
use focal_core::remote::Request;
use focal_core::settings::{Reveal, ScreenCorner};
use focal_core::shake::{Gestures, Sample};
use focal_core::settings::{self, SettingsFile};
use focal_core::{Action, Bypass, Command, Engine, Snapshot, Source, Suspension, Target};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Compositor;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::{NIN_SELECT, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::displays::{self, Screen};
use crate::env::Preferences;
use crate::overlay::{self, DisplayOverlays, Sweep};
use crate::strip::{self, Look, Row, Strip};
use crate::tray::{self, Item, Tray};
use crate::windowlist::{self, Kind};
use crate::remote::{WM_REMOTE, WM_REMOTE_QUIT};
use crate::{hotkeys, login, pointer, remote};

const MAIN_CLASS: PCWSTR = w!("FocalMain");

/// Timers on the main window.
const TIMER_TICK: usize = 1;
const TIMER_FRAME: usize = 2;
const TIMER_FOLLOW_UP: usize = 3;
const TIMER_GRACE: usize = 4;
const TIMER_REBUILD: usize = 5;
const TIMER_OBSERVE: usize = 6;
/// Save settings changed by a command, once they stop changing.
const TIMER_SAVE: usize = 7;
/// End a peek asked for by a command.
const TIMER_PEEK: usize = 8;
/// Pointer sampling for the gestures (fast while it moves, slow when still).
const TIMER_SAMPLE: usize = 9;
/// Frames of the app strip's motion, while one runs.
const TIMER_STRIP: usize = 10;
/// Hide the app strip once there has been nothing to list for a moment.
const TIMER_STRIP_HIDE: usize = 11;

/// Windows often reports a new foreground window before raising it (spike
/// S5): look again this long after each foreground change (ms).
const FOLLOW_UP_MS: u32 = 50;
/// Window events come in bursts: observe once, this long after the first.
const OBSERVE_SOON_MS: u32 = 16;
/// How long the app strip waits, with nothing to list, before it goes.
/// Switching apps passes through such a moment.
const STRIP_GRACE_MS: u32 = 300;

const PBT_APMSUSPEND: usize = 0x4;
const PBT_APMRESUMESUSPEND: usize = 0x7;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;

struct Controller {
    main: HWND,
    instance: HINSTANCE,
    compositor: Compositor,
    engine: Engine,
    file: SettingsFile,
    settings_rx: Receiver<String>,
    screens: Vec<Screen>,
    overlays: Vec<DisplayOverlays>,
    clock: Instant,
    no_window: NoWindowGrace,
    grace_pending: bool,
    animating: bool,
    prefs: Preferences,
    accent: Rgb,
    /// Program file names by process, for the windows on screen.
    app_ids: HashMap<i32, Option<String>>,
    /// The last status line, to log changes.
    described: String,
    tray: Tray,
    own_pid: i32,
    /// What commands turn back on (gradient edge, monochrome level).
    memory: Memory,
    written: SaveEcho,
    /// Who asked for the running peek.
    peek_source: Source,
    /// Shake to toggle and Shift-shake to peek (ADR-010, ADR-022).
    gestures: Gestures,
    /// Corner Peek's state.
    corner: CornerPeek,
    /// Pointer sampling: `Some(fast)` while on.
    sampling: Option<bool>,
    /// The pointer's last position (physical pixels), and when it moved (ms).
    pointer: (i32, i32),
    pointer_moved_ms: f64,
    /// Where the last show or hide that grows from the pointer started.
    reveal_from: Option<Sweep>,
    /// A drag is on and the blur is hidden for it.
    file_drag: bool,
    /// The strip of apps behind the blur (ADR-035): `None` if it could
    /// not be made. Then what it was last laid out for, and the window it
    /// sits below while it shows.
    strip: Option<Strip>,
    strip_shown: Option<focal_core::strip::Strip>,
    strip_below: Option<u64>,
    /// The strip is along the bottom (it stays there while it can).
    strip_bottom: bool,
    /// `TIMER_STRIP_HIDE` and `TIMER_STRIP` are running.
    strip_hide_pending: bool,
    strip_animating: bool,
}

/// Whether the blur shows and hides by growing from the pointer: chosen,
/// and Windows' animation effects are on (otherwise it fades, as on macOS
/// with Reduce Motion).
fn sweeps(settings: &focal_core::Settings) -> bool {
    settings.general.reveal == Reveal::Cursor && crate::env::animations_enabled()
}

thread_local! {
    static APP: RefCell<Option<Controller>> = const { RefCell::new(None) };
    static MAIN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// Explorer broadcasts this when the taskbar is (re)created.
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// Open a page in the default browser. Focal itself never goes online
/// (ADR-026): the browser does.
fn open_link(link: &str) {
    let shown = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(link), None, None, SW_SHOWNORMAL) };
    if shown.0 as isize <= 32 {
        log::error!("could not open {link}");
    }
}

/// Run `f` on the controller, or `None` if it is busy (a re-entrant call).
fn with<R>(f: impl FnOnce(&mut Controller) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Observe shortly, coalescing a burst of events.
fn observe_soon() {
    unsafe {
        SetTimer(Some(MAIN.get()), TIMER_OBSERVE, OBSERVE_SOON_MS, None);
    }
}

impl Controller {
    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    fn handle(&mut self, command: Command, source: Source) {
        for action in self.engine.handle(command, source) {
            self.run_action(action);
        }
        // The gesture settings may have changed.
        self.gestures.configure(&self.engine.settings().gestures);
        self.render();
        self.update_sampler();
    }

    /// One pointer sample for the gestures.
    fn sample(&mut self) {
        let Some(p) = pointer::read() else { return };
        let t = self.now() * 1000.0;
        if (p.x, p.y) != self.pointer {
            self.pointer = (p.x, p.y);
            self.pointer_moved_ms = t;
        }
        self.watch_drag(&p);
        let sample = Sample { t, x: p.dip.0, y: p.dip.1, buttons: p.buttons, shift: p.shift };
        if let Some(command) = self.gestures.push(sample) {
            log::info!("shake: {command:?}");
            self.handle(command, Source::Gesture);
        }
        let corner = self.engine.settings().gestures.corner_peek;
        let command = if corner == ScreenCorner::Off || !self.engine.enabled() {
            self.corner.stop()
        } else {
            let displays: Vec<focal_core::Rect> = displays::as_displays(&self.screens).into_iter().map(|d| d.frame).collect();
            let in_zone = corner::in_corner((f64::from(p.x), f64::from(p.y)), &displays, corner);
            self.corner.push(t, p.dip.0, p.dip.1, in_zone, p.buttons)
        };
        if let Some(command) = command {
            log::info!("corner peek: {command:?}");
            self.handle(command, Source::Gesture);
        }
        self.update_sampler();
    }

    /// Hide the blur while something is dragged, so you can see where to
    /// drop it, until the button comes up or the drag is cancelled.
    fn watch_drag(&mut self, p: &pointer::Pointer) {
        if !self.file_drag {
            if p.buttons && self.watches_drags() && pointer::drag_image_shown() {
                self.file_drag = true;
                log::info!("drag started: blur hidden");
                self.handle(Command::Suspend(Suspension::FileDrag), Source::System);
            }
        } else if !p.buttons || !pointer::drag_image_shown() {
            self.file_drag = false;
            log::info!("drag ended");
            self.handle(Command::Resume(Suspension::FileDrag), Source::System);
        }
    }

    fn watches_drags(&self) -> bool {
        self.engine.settings().gestures.hide_on_file_drag && self.engine.enabled()
    }

    /// Start, stop or change the rate of pointer sampling.
    fn update_sampler(&mut self) {
        let t = self.now() * 1000.0;
        let want = (self.gestures.enabled() || self.watches_drags() || self.file_drag).then_some(t - self.pointer_moved_ms < pointer::IDLE_MS);
        if self.sampling == want {
            return;
        }
        self.sampling = want;
        unsafe {
            match want {
                Some(fast) => {
                    let ms = if fast { pointer::SAMPLE_FAST_MS } else { pointer::SAMPLE_SLOW_MS };
                    SetTimer(Some(self.main), TIMER_SAMPLE, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(self.main), TIMER_SAMPLE);
                }
            }
        }
    }

    fn run_action(&mut self, action: Action) {
        match action {
            Action::PersistIgnoredApps(apps) => {
                if let Err(e) = self.file.write_ignored_apps(&apps) {
                    log::error!("could not save the ignore list: {e}");
                }
            }
            Action::RegisterHotkeys(h) => hotkeys::register(self.main, &h),
            Action::SetLaunchAtLogin(on) => login::set(on),
            // The window runs in a process of its own (settings_window.rs);
            // a second one only brings the first to the front.
            Action::OpenSettings => {
                // Let it come in front of whatever is in front now.
                unsafe {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                let opened = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--settings").spawn());
                if let Err(e) = opened {
                    log::error!("could not open the settings window: {e}");
                }
            }
            Action::Quit => {
                self.tray.remove();
                for d in &self.overlays {
                    d.close();
                }
                if let Some(strip) = &mut self.strip {
                    strip.close();
                }
                log::info!("quit");
                unsafe { PostQuitMessage(0) };
            }
        }
    }

    fn ours(&self) -> Vec<HWND> {
        self.overlays.iter().flat_map(DisplayOverlays::hwnds).collect()
    }

    /// Read the screen into the engine and draw the plan.
    fn observe(&mut self) {
        let ours = self.ours();
        let mut windows = windowlist::app_windows(&ours);
        let fg = unsafe { GetForegroundWindow() };
        let monitors: Vec<_> = self.screens.iter().map(|s| s.rect).collect();
        if let Some(full) = windowlist::full_screen_topmost(fg, &monitors) {
            windows.insert(0, full);
        }
        let previous = self.engine.snapshot().frontmost.clone();
        let frontmost = if fg.is_invalid() || windowlist::pid_of(fg) == self.own_pid || windowlist::kind(fg) == Kind::Shell {
            // The shell in front (Start, Alt-Tab, the taskbar), or our own
            // tray menu: keep what was there. Ordering below the shell
            // would cover every app.
            previous
        } else {
            Some(windowlist::app(windowlist::pid_of(fg)))
        };
        self.app_ids.retain(|pid, _| windows.iter().any(|w| w.pid == *pid));
        let mut app_ids = std::collections::BTreeMap::new();
        for w in &windows {
            if let Some(id) = self.app_ids.entry(w.pid).or_insert_with(|| windowlist::exe_name(w.pid)) {
                app_ids.insert(w.pid, id.clone());
            }
        }
        let snapshot = Snapshot { displays: displays::as_displays(&self.screens), windows, frontmost, desktop_focus: None, app_ids };
        self.engine.observe(snapshot);
        self.render();
    }

    fn render(&mut self) {
        let plan = self.engine.plan();
        let now = self.now();
        if let Some(left) = self.no_window.wait(plan.bypass == Some(Bypass::NoFocusedWindow), now) {
            // Keep what is on screen; look again when the grace is over.
            if !self.grace_pending {
                self.grace_pending = true;
                unsafe { SetTimer(Some(self.main), TIMER_GRACE, (left * 1000.0).ceil() as u32, None) };
            }
            return;
        }
        let duration = f64::from(plan.effect.fade_ms) / 1000.0;
        let cursor = sweeps(self.engine.settings());
        let mut sweep_started = false;
        for op in &plan.overlays {
            let Some(d) = self.overlays.iter_mut().find(|d| d.display == op.display) else { continue };
            let target = if op.visible { Target::Below(op.below) } else { Target::Hidden };
            // Showing or hiding (not moving between windows): with the
            // reveal from the pointer, it grows from there, and takes a
            // moment longer than a fade so it can be seen.
            let shows_or_hides = (d.fader.target() == Target::Hidden) != (target == Target::Hidden);
            let duration = if cursor && shows_or_hides {
                sweep_started = true;
                duration.max(REVEAL_TIME)
            } else {
                duration
            };
            if d.fader.target() != target {
                log::debug!("display {}: {:?} → {target:?}", d.display, d.fader.target());
            }
            d.fader.set(target, now, duration);
        }
        if sweep_started && let Some(p) = pointer::read() {
            self.reveal_from = Some(Sweep::new((f64::from(p.x), f64::from(p.y)), p.scale, &self.screens));
        }
        self.update_strip(&plan);
        self.draw(true);
        self.update_status();
    }

    /// What decides the strip's colours.
    fn strip_look(&self) -> Look {
        let env = self.engine.environment();
        Look { dark: env.dark, contrast: env.increase_contrast, solid: env.reduce_transparency }
    }

    /// Show the apps behind the blur on the display in use, or hide the
    /// strip: it is off, there is no blur, or nothing is behind it.
    fn update_strip(&mut self, plan: &focal_core::Plan) {
        if self.strip.is_none() {
            return;
        }
        let wanted = self.engine.settings().general.app_strip;
        let model = wanted.then(|| focal_core::strip::behind(self.engine.snapshot(), plan)).flatten();
        let look = self.strip_look();
        let redraw = self.strip.as_ref().is_some_and(|s| s.look_changed(look) || s.stale());
        if model.is_none() || model != self.strip_shown || redraw {
            self.strip_below = model.as_ref().and_then(|m| self.lay_out_strip(m));
            self.strip_shown = model;
        }
        if self.strip_below.is_some() {
            self.cancel_strip_hide();
        } else if !wanted || !self.engine.active() {
            // Turned off, or the blur is going: the strip goes with it.
            self.cancel_strip_hide();
            self.hide_strip();
        } else if !self.strip_hide_pending && self.strip.as_ref().is_some_and(Strip::is_showing) {
            // Switching apps passes through a moment with nothing to list.
            // The strip waits that out instead of blinking.
            self.strip_hide_pending = true;
            unsafe { SetTimer(Some(self.main), TIMER_STRIP_HIDE, STRIP_GRACE_MS, None) };
        }
        self.sync_strip_timer();
    }

    /// Draw `model`'s apps and put the strip where it fits. Returns the
    /// window to order it below, or `None` if there is no room for it (or
    /// that window runs as administrator: Focal can't order below those).
    fn lay_out_strip(&mut self, model: &focal_core::strip::Strip) -> Option<u64> {
        let screen = *self.screens.iter().find(|s| s.id == model.display)?;
        if windowlist::elevated(HWND(model.below as *mut _)) {
            return None;
        }
        let look = self.strip_look();
        let scale = displays::scale(&screen);
        let (w, h) = self.strip.as_mut()?.prepare(&model.apps, look, scale)?;
        // The strip's margins are in DIPs: place it in DIPs, then go back
        // to pixels.
        let dip = |r: focal_core::Rect| focal_core::Rect::new(r.x / scale, r.y / scale, r.w / scale, r.h / scale);
        let work = displays::work_area(&screen);
        let area = dip(displays::to_rect(work));
        let clear: Vec<focal_core::Rect> = model.clear.iter().map(|r| dip(*r)).collect();
        let Some(frame) = focal_core::strip::place(area, w, h, &clear, self.strip_bottom) else {
            log::debug!("app strip: no room on display {} beside the window in use", model.display);
            return None;
        };
        self.strip_bottom = frame.y + frame.h / 2.0 > area.y + area.h / 2.0;
        let row = Row { left: work.left, top: (frame.y * scale).round() as i32, width: work.right - work.left, scale };
        log::debug!("app strip: {} app(s) on display {} at {row:?}", model.apps.len(), model.display);
        self.strip.as_mut()?.show(row);
        Some(model.below)
    }

    fn hide_strip(&mut self) {
        if let Some(strip) = &mut self.strip {
            strip.hide();
        }
        // Shown again later, it starts along the top.
        self.strip_bottom = false;
    }

    fn cancel_strip_hide(&mut self) {
        if std::mem::take(&mut self.strip_hide_pending) {
            unsafe {
                let _ = KillTimer(Some(self.main), TIMER_STRIP_HIDE);
            }
        }
    }

    /// Keep frames coming while the strip moves, and only then.
    fn sync_strip_timer(&mut self) {
        let animating = self.strip.as_ref().is_some_and(Strip::animating);
        if animating != self.strip_animating {
            self.strip_animating = animating;
            unsafe {
                if animating {
                    SetTimer(Some(self.main), TIMER_STRIP, (FRAME * 1000.0).max(1.0) as u32, None);
                } else {
                    let _ = KillTimer(Some(self.main), TIMER_STRIP);
                }
            }
        }
    }

    /// The mouse button came up on the strip at `x` (its click window's
    /// pixels). Returns the window to bring forward, if it was a click on
    /// an app.
    fn strip_released(&mut self, x: i32) -> Option<HWND> {
        let window = self.strip.as_mut()?.release(x)?;
        log::info!("app strip: switching to {}", windowlist::exe_name(windowlist::pid_of(window)).unwrap_or_else(|| "a window".into()));
        Some(window)
    }

    fn toggle_hint(&self) -> Option<String> {
        self.engine.resolved().hotkeys.toggle.map(|h| h.to_string())
    }

    /// Log a new state, and show it on the tray icon.
    fn update_status(&mut self) {
        let status = self.engine.status();
        let text = focal_core::status::describe(&status);
        if text != self.described {
            log::info!("{text}");
            self.described = text;
        }
        let tip = focal_core::status::tooltip(&status, self.toggle_hint().as_deref());
        self.tray.update(tray::glyph(&status), &tip);
    }

    /// The tray menu for the state now.
    fn menu(&self) -> Vec<Item> {
        let status = self.engine.status();
        let m = focal_core::status::menu_text(&status);
        let toggle = match self.toggle_hint() {
            // A tab puts the hotkey on the right, as menus show shortcuts.
            Some(hk) => format!("{}\t{hk}", m.toggle),
            None => m.toggle,
        };
        let action = |id, label: String, enabled| Item::Action { id, label, enabled, checked: false };
        vec![
            Item::Text(focal_core::status::describe(&status)),
            Item::Separator,
            action(tray::ID_TOGGLE, toggle, true),
            Item::Separator,
            action(tray::ID_IGNORE, m.ignore, m.ignore_enabled),
            action(tray::ID_PIN, m.pin, m.pin_enabled),
            action(tray::ID_UNPIN_ALL, m.unpin_all, m.unpin_all_enabled),
            Item::Separator,
            Item::Action {
                id: tray::ID_LOGIN,
                label: "Launch at Login".into(),
                enabled: true,
                checked: self.engine.settings().general.launch_at_login,
            },
            action(tray::ID_SETTINGS, "Settings…".into(), true),
            Item::Separator,
            Item::Text(format!("Focal {}", env!("CARGO_PKG_VERSION"))),
            action(tray::ID_UPDATES, "Check for Updates…".into(), true),
            action(tray::ID_QUIT, "Quit Focal".into(), true),
        ]
    }

    fn menu_chosen(&mut self, id: u32) {
        match id {
            tray::ID_TOGGLE => self.handle(Command::Toggle, Source::Menu),
            tray::ID_IGNORE => self.handle(Command::ToggleIgnoreFrontmost, Source::Menu),
            tray::ID_PIN => self.handle(Command::TogglePinFocused, Source::Menu),
            tray::ID_UNPIN_ALL => self.handle(Command::UnpinAll, Source::Menu),
            tray::ID_LOGIN => {
                let next = !self.engine.settings().general.launch_at_login;
                if let Err(e) = self.file.write_bool("general", "launch_at_login", next) {
                    log::error!("could not save launch_at_login: {e}");
                    return;
                }
                // Apply now rather than on the watcher's next poll.
                if let Ok(text) = std::fs::read_to_string(&self.file.path)
                    && let Some((s, r)) = controller::reload(&self.engine, &text)
                {
                    self.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
                }
            }
            tray::ID_SETTINGS => self.handle(Command::OpenSettings, Source::Menu),
            tray::ID_UPDATES => open_link(&controller::updates_url()),
            tray::ID_QUIT => self.handle(Command::Quit, Source::Menu),
            _ => {}
        }
    }

    /// A click on the tray icon: toggle, or `true` to show the menu.
    fn tray_clicked(&mut self, secondary: bool) -> bool {
        let wants_menu = secondary || self.engine.settings().general.menu_bar_click == focal_core::settings::ClickAction::Menu;
        if !wants_menu {
            self.handle(Command::Toggle, Source::Menu);
        }
        wants_menu
    }

    /// Draw every display now; keep frames coming while a fade runs.
    fn draw(&mut self, reorder: bool) {
        let now = self.now();
        let plan = self.engine.plan();
        let reveal = self.reveal_from.filter(|_| sweeps(self.engine.settings()));
        // The strip sits between an overlay and its window.
        let between = self.strip.as_ref().map(Strip::hwnds).unwrap_or_default();
        for d in &self.overlays {
            let mask = plan.overlays.iter().find(|o| o.display == d.display).map_or(&[][..], |o| o.mask.as_slice());
            d.draw(now, &plan.effect, self.accent, mask, reveal, reorder, &between);
        }
        // After the overlays: one that moved went directly below the
        // window, above the strip.
        if let (Some(strip), Some(below)) = (&mut self.strip, self.strip_below) {
            strip.place(HWND(below as *mut _));
            if !strip.is_showing() {
                // It could not be placed (the window closed, or runs as
                // administrator) and hid itself.
                self.strip_below = None;
                self.strip_shown = None;
            }
        }
        let animating = self.overlays.iter().any(|d| d.fader.animating(now));
        if animating != self.animating {
            self.animating = animating;
            unsafe {
                if animating {
                    SetTimer(Some(self.main), TIMER_FRAME, (FRAME * 1000.0).max(1.0) as u32, None);
                } else {
                    let _ = KillTimer(Some(self.main), TIMER_FRAME);
                }
            }
        }
    }

    /// The display preferences or the accent colour may have changed.
    fn check_environment(&mut self) {
        let env = self.prefs.environment();
        let accent = self.prefs.accent();
        if env != self.engine.environment() || accent != self.accent {
            self.engine.set_environment(env);
            self.accent = accent;
            self.render();
        }
    }

    fn tick(&mut self) {
        if let Some(text) = self.settings_rx.try_iter().last()
            && !self.written.is_echo(&text)
            && let Some((s, r)) = controller::reload(&self.engine, &text)
        {
            self.handle(Command::ApplySettings(Box::new((s, r))), Source::SettingsFile);
        }
        self.check_environment();
        // The safety poll: windows can move without an event we listen to.
        self.observe();
    }

    /// Displays changed: hide now, rebuild once things settle (ADR-021).
    fn schedule_rebuild(&mut self, why: &str) {
        log::info!("{why}: rebuilding overlays");
        self.handle(Command::Suspend(Suspension::DisplayRebuild), Source::System);
        unsafe { SetTimer(Some(self.main), TIMER_REBUILD, (REBUILD_DELAY * 1000.0) as u32, None) };
    }

    fn rebuild(&mut self) {
        for d in self.overlays.drain(..) {
            d.close();
        }
        // Laid out again for the new displays at the next observation.
        if let Some(strip) = &mut self.strip {
            strip.hide_now();
        }
        self.strip_shown = None;
        self.strip_below = None;
        self.strip_bottom = false;
        self.cancel_strip_hide();
        self.sync_strip_timer();
        self.screens = displays::screens();
        self.overlays = build_overlays(&self.compositor, self.instance, &self.screens);
        log::info!("overlays rebuilt for {} display(s)", self.screens.len());
        self.handle(Command::Resume(Suspension::DisplayRebuild), Source::System);
        self.observe();
    }

    /// The settings as the user edits them: the dark look's when in use.
    fn editable(&self) -> settings::Settings {
        self.engine.settings().editing_view(self.engine.environment().dark)
    }

    /// Apply edited settings now; save them once they stop changing.
    fn change_settings(&mut self, view: settings::Settings) {
        let (s, r) = controller::from_view(&self.engine, view);
        self.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
        unsafe { SetTimer(Some(self.main), TIMER_SAVE, (SAVE_DELAY * 1000.0) as u32, None) };
    }

    /// A request from a URL or the command line (ADR-016). Replies with
    /// the state afterwards.
    fn remote(&mut self, request: Request, source: Source) -> std::result::Result<serde_json::Value, String> {
        match request {
            Request::Status => {}
            // Reply first: quitting ends the process.
            Request::Command(Command::Quit) => unsafe {
                let _ = PostMessageW(Some(self.main), WM_REMOTE_QUIT, WPARAM((source == Source::Url) as usize), LPARAM(0));
            },
            Request::Command(command) => self.handle(command, source),
            Request::IgnoreFrontmost(switch) => {
                if let Some(command) = controller::ignore_frontmost(&self.engine.status(), self.engine.settings(), switch)? {
                    self.handle(command, source);
                }
            }
            Request::Edit(edit) => {
                if let Some(s) = self.memory.apply_edit(&edit, &self.editable()) {
                    self.change_settings(s);
                }
            }
            Request::Peek(seconds) => {
                let command = controller::start_peek(&self.engine)?;
                self.handle(command, source);
                self.peek_source = source;
                unsafe { SetTimer(Some(self.main), TIMER_PEEK, (seconds * 1000.0).round() as u32, None) };
            }
        }
        self.update_status();
        Ok(focal_core::status::json(&self.engine.status(), &self.editable()))
    }

    fn timer(&mut self, id: usize) {
        match id {
            TIMER_TICK => self.tick(),
            TIMER_FRAME => self.draw(false),
            TIMER_GRACE => {
                self.grace_pending = false;
                self.observe();
            }
            TIMER_REBUILD => self.rebuild(),
            TIMER_SAVE => match self.file.write_all(self.engine.settings()) {
                Ok(text) => self.written.saved(text),
                Err(e) => log::error!("could not save settings: {e}"),
            },
            TIMER_PEEK => self.handle(Command::Resume(Suspension::Peek), self.peek_source),
            TIMER_SAMPLE => self.sample(),
            TIMER_STRIP => {
                if let Some(strip) = &mut self.strip {
                    strip.step();
                }
                self.sync_strip_timer();
            }
            TIMER_STRIP_HIDE => {
                self.strip_hide_pending = false;
                if self.strip_below.is_none() {
                    self.hide_strip();
                    self.sync_strip_timer();
                }
            }
            // One-shot timers: observe once more.
            TIMER_FOLLOW_UP | TIMER_OBSERVE => self.observe(),
            _ => {}
        }
    }
}

fn build_overlays(c: &Compositor, instance: HINSTANCE, screens: &[Screen]) -> Vec<DisplayOverlays> {
    screens
        .iter()
        .filter_map(|s| DisplayOverlays::new(c, instance, s).inspect_err(|e| log::error!("display {}: no overlay: {e}", s.id)).ok())
        .collect()
}

/// A foreground change: look now, and again once the window is raised.
/// Other window events: look shortly.
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, id_child: i32, _: u32, _: u32) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || hwnd.is_invalid() {
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        if with(Controller::observe).is_none() {
            observe_soon();
        }
        unsafe { SetTimer(Some(MAIN.get()), TIMER_FOLLOW_UP, FOLLOW_UP_MS, None) };
    } else if unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd {
        observe_soon();
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let id = wparam.0;
            if matches!(id, TIMER_FOLLOW_UP | TIMER_OBSERVE | TIMER_GRACE | TIMER_REBUILD | TIMER_SAVE | TIMER_PEEK | TIMER_STRIP_HIDE) {
                unsafe {
                    let _ = KillTimer(Some(hwnd), id);
                }
            }
            if with(|c| c.timer(id)).is_none() && !matches!(id, TIMER_FRAME | TIMER_TICK | TIMER_SAMPLE | TIMER_STRIP) {
                observe_soon();
            }
            LRESULT(0)
        }
        tray::WM_TRAY => {
            // Version 4: the event is in the low word.
            let event = (lparam.0 & 0xffff) as u32;
            let secondary = match event {
                // NIN_KEYSELECT (NIN_SELECT | NINF_KEY) is missing from the bindings.
                NIN_SELECT | 0x401 => false,
                WM_CONTEXTMENU => true,
                _ => return LRESULT(0),
            };
            if with(|c| c.tray_clicked(secondary)) == Some(true) {
                // Shown outside the controller: the menu runs a message loop.
                let items = with(|c| c.menu()).unwrap_or_default();
                if let Some(id) = tray::pop_menu(hwnd, &items) {
                    with(|c| c.menu_chosen(id));
                }
            }
            LRESULT(0)
        }
        WM_REMOTE => {
            let job = unsafe { remote::take(lparam) };
            match with(|c| c.remote(job.request.clone(), job.source)) {
                Some(answer) => {
                    let _ = job.reply.send(answer);
                }
                // Busy (a menu is open, say): try again on a later turn.
                None => remote::retry(hwnd, job),
            }
            LRESULT(0)
        }
        WM_REMOTE_QUIT => {
            let source = if wparam.0 == 1 { Source::Url } else { Source::Cli };
            with(|c| c.handle(Command::Quit, source));
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.get() => {
            with(|c| c.tray.recreate());
            LRESULT(0)
        }
        WM_HOTKEY => {
            if let Some(command) = hotkeys::command(wparam.0 as i32) {
                with(|c| c.handle(command, Source::Hotkey));
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            with(|c| c.schedule_rebuild("displays changed"));
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            with(|c| {
                c.check_environment();
                // A light or dark taskbar: glyphs to match.
                c.tray.refresh();
            });
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_POWERBROADCAST => {
            match wparam.0 {
                PBT_APMSUSPEND => {
                    with(|c| c.handle(Command::Suspend(Suspension::Sleep), Source::System));
                }
                PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC => {
                    with(|c| {
                        c.handle(Command::Resume(Suspension::Sleep), Source::System);
                        c.schedule_rebuild("woke from sleep");
                    });
                }
                _ => {}
            }
            LRESULT(1)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Overlays never take clicks or focus.
unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The mouse's place in a window, from a mouse message.
fn mouse_x(lparam: LPARAM) -> i32 {
    i32::from((lparam.0 & 0xffff) as u16 as i16)
}

/// The app strip's windows. Only the click window gets the mouse; neither
/// ever takes focus (ADR-033).
unsafe extern "system" fn strip_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // The class has no cursor of its own: without this the pointer
        // keeps the shape it had over the last window.
        WM_SETCURSOR => {
            unsafe { SetCursor(LoadCursorW(None, IDC_ARROW).ok()) };
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            with(|c| {
                if let Some(strip) = &mut c.strip {
                    strip.press(mouse_x(lparam));
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            // Brought forward outside the controller: Windows may send
            // window events back while it switches.
            if let Some(window) = with(|c| c.strip_released(mouse_x(lparam))).flatten() {
                strip::bring_forward(window);
                // Look again now and once the window is raised, as after
                // any foreground change: the event for this one may not
                // come, since Focal caused it.
                observe_soon();
                unsafe { SetTimer(Some(MAIN.get()), TIMER_FOLLOW_UP, FOLLOW_UP_MS, None) };
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn register_class(instance: HINSTANCE, name: PCWSTR, proc: WNDPROC) -> Result<()> {
    let wc = WNDCLASSW { lpfnWndProc: proc, hInstance: instance, lpszClassName: name, ..Default::default() };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(windows::core::Error::from_thread());
    }
    Ok(())
}

/// Window events worth a fresh look, beyond foreground changes.
const EVENTS: [(u32, u32); 5] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
    (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
];

fn start(url: Option<String>) -> Result<DispatcherQueueController> {
    unsafe {
        if let Err(e) = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) {
            log::warn!("per-monitor DPI awareness: {e}");
        }
    }
    // Windows.UI.Composition needs a dispatcher queue on this thread.
    let options = DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_STA,
    };
    let queue = unsafe { CreateDispatcherQueueController(options)? };
    let compositor = Compositor::new()?;
    let instance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
    register_class(instance, MAIN_CLASS, Some(main_proc))?;
    register_class(instance, overlay::CLASS, Some(overlay_proc))?;
    register_class(instance, strip::CLASS, Some(strip_proc))?;
    // Hidden, top-level (not message-only) so it gets broadcasts such as
    // WM_DISPLAYCHANGE and WM_SETTINGCHANGE.
    let main = unsafe {
        CreateWindowExW(WS_EX_TOOLWINDOW, MAIN_CLASS, w!("Focal"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?
    };
    MAIN.set(main);
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });

    let file = SettingsFile::new(settings::default_path());
    let (settings, resolved) = controller::load(&file);
    log::info!("Focal {} starting; settings: {}", env!("CARGO_PKG_VERSION"), file.path.display());
    let settings_rx = file.watch();
    let screens = displays::screens();
    let overlays = build_overlays(&compositor, instance, &screens);
    // Without it everything else still works.
    let strip = Strip::new(&compositor, instance).inspect_err(|e| log::warn!("the app strip is unavailable: {e}")).ok();
    let prefs = Preferences::new();
    let mut engine = Engine::new(settings, resolved);
    engine.set_environment(prefs.environment());
    let accent = prefs.accent();
    let startup = engine.startup_actions();
    let memory = Memory::new(engine.settings());
    let gestures = Gestures::new(&engine.settings().gestures);
    let controller = Controller {
        main,
        instance,
        compositor,
        engine,
        file,
        settings_rx,
        screens,
        overlays,
        clock: Instant::now(),
        no_window: NoWindowGrace::default(),
        grace_pending: false,
        animating: false,
        prefs,
        accent,
        app_ids: HashMap::new(),
        described: String::new(),
        tray: Tray::new(main),
        own_pid: std::process::id() as i32,
        memory,
        written: SaveEcho::default(),
        peek_source: Source::Cli,
        gestures,
        corner: CornerPeek::default(),
        sampling: None,
        pointer: (0, 0),
        pointer_moved_ms: 0.0,
        reveal_from: None,
        file_drag: false,
        strip,
        strip_shown: None,
        strip_below: None,
        strip_bottom: false,
        strip_hide_pending: false,
        strip_animating: false,
    };
    APP.with(|a| *a.borrow_mut() = Some(controller));

    for (min, max) in EVENTS {
        let hook = unsafe { SetWinEventHook(min, max, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
        if hook.is_invalid() {
            log::warn!("window events {min:#x}–{max:#x} unavailable");
        }
    }
    unsafe { SetTimer(Some(main), TIMER_TICK, (TICK * 1000.0) as u32, None) };
    remote::register_urls();
    remote::listen(main);
    with(|c| {
        for action in startup {
            c.run_action(action);
        }
        c.observe();
        c.update_sampler();
        // The `focal://` URL that started Focal.
        if let Some(url) = url {
            log::info!("url: {url}");
            match focal_core::remote::parse(&url).and_then(|r| c.remote(r, Source::Url)) {
                Ok(_) => {}
                Err(e) => log::warn!("url {url}: {e}"),
            }
        }
    });
    Ok(queue)
}

/// Run Focal until it quits. `url`: a `focal://` URL that started it, to
/// carry out once it is up.
pub fn run(url: Option<String>) {
    let _queue = match start(url) {
        Ok(q) => q,
        Err(e) => {
            log::error!("Focal could not start: {e}");
            std::process::exit(1);
        }
    };
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
