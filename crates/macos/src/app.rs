//! Wires the core engine to macOS: observations in, overlays and the
//! menu-bar item out. Everything here runs on the main thread except the
//! window-list read, which runs on a background queue (ADR-005).

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command as Process;
use std::ptr::NonNull;
use std::sync::mpsc::Receiver;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDidChangeScreenParametersNotification, NSColor,
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplicationActivationOptions, NSColorSpace, NSEvent, NSEventMask, NSEventModifierFlags, NSPasteboard, NSPasteboardNameDrag, NSRunningApplication, NSSystemColorsDidChangeNotification, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidWakeNotification,
    NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
    NSWorkspaceSessionDidBecomeActiveNotification, NSWorkspaceSessionDidResignActiveNotification,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSArray, NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNotificationName, NSObjectProtocol, NSTimer,
    ns_string,
};

use focal_core::color::Rgb;
use focal_core::corner::{self, CornerPeek};
use focal_core::desktop::DesktopFocus;
use focal_core::plan::Environment;
use focal_core::controller::{self, FRAME, Memory, NoWindowGrace, REBUILD_DELAY, REVEAL_TIME, SAVE_DELAY, SaveEcho, TICK};
use focal_core::remote::Request;
use focal_core::settings::{self, Edge, Reveal, ScreenCorner, SettingsFile, Texture};
use focal_core::shake::{Gestures, Sample};
use focal_core::{Action, App, Bypass, Command, EffectParams, Engine, Snapshot, Source, Suspension, Target};

use crate::displays::{self, Screen};
use crate::hotkeys::{HotkeyAction, Hotkeys};
use crate::overlay::DisplaySpaces;
use crate::panel::{self, AppStrip, Panel, PanelAction, PanelState, StripEntry};
use crate::windowlist::Hit;
use crate::remote;
use crate::phone;
use crate::statusbar::{self, StatusBar};
use crate::{login, windowlist};


/// Whether the blur shows and hides by sweeping from the pointer: chosen,
/// and the user has not asked for less motion (then it fades, ADR-023).
fn sweeps(settings: &focal_core::Settings) -> bool {
    settings.general.reveal == Reveal::Cursor && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
/// Pointer sampling for shake gestures (S8): fast while the pointer moves,
/// slow while it is still. NSEvent's pointer position needs no permission.
const SAMPLE_FAST: f64 = 1.0 / 120.0;
const SAMPLE_SLOW: f64 = 1.0 / 15.0;
/// Still for this long (ms): drop to the slow rate.
const POINTER_IDLE_MS: f64 = 500.0;

pub fn settings_path() -> PathBuf {
    settings::default_path()
}

/// Windows smaller than this either way aren't offered by "Pin a window…".
const PICK_MIN: f64 = 120.0;

/// A window offered by "Pin a window…".
#[derive(Clone, Debug)]
struct WindowChoice {
    id: u64,
    pid: i32,
    label: String,
    /// The owning app's bundle ID, for its icon.
    app: Option<String>,
}

struct Controller {
    /// What the items of the last "Pin a window…" menu were.
    picker: Vec<WindowChoice>,
    /// Bundle IDs by process, for app groups (`None`: the process has none).
    bundle_ids: std::collections::HashMap<i32, Option<String>>,
    mtm: MainThreadMarker,
    engine: Engine,
    file: SettingsFile,
    settings_rx: Receiver<String>,
    screens: Vec<Screen>,
    overlays: Vec<DisplaySpaces>,
    /// The active Space changed: pick each display's overlay pair again
    /// at the next observation.
    space_changed: bool,
    /// Mission Control is open: the blur is paused.
    mission_control: bool,
    /// A Space is sliding: observations change nothing until it ends.
    sliding: bool,
    /// Effect and accent from the last render, for fade frames.
    drawn: Option<(EffectParams, Rgb)>,
    /// Runs only while a fade is in progress.
    frame_timer: Option<Retained<NSTimer>>,
    clock: std::time::Instant,
    /// When the front app was first seen without a window, and the timer
    /// that looks again once the grace period is over.
    no_window: NoWindowGrace,
    grace_timer: Option<Retained<NSTimer>>,
    gestures: Gestures,
    /// The pointer-sampling timer and whether it runs at the fast rate.
    sampler: Option<(Retained<NSTimer>, bool)>,
    pointer: (f64, f64),
    pointer_moved_ms: f64,
    status: StatusBar,
    panel: Panel,
    /// The gradient edge and monochrome amount to restore when the panel
    /// turns them back on.
    memory: Memory,
    save_timer: Option<Retained<NSTimer>>,
    /// Our last save, which the watcher reads back.
    written: SaveEcho,
    status_cache: Option<(String, bool, Option<String>, String)>,
    hotkeys: Hotkeys,
    queue: DispatchRetained<DispatchQueue>,
    query_in_flight: bool,
    query_again: bool,
    stack: Vec<u64>,
    own_pid: i32,
    rebuild_timer: Option<Retained<NSTimer>>,
    /// Ends a peek asked for by URL or command line.
    peek_timer: Option<Retained<NSTimer>>,
    /// The desktop was clicked and may still have focus (F24).
    desktop_focus: Option<DesktopFocus>,
    /// Where the blur last started to show or hide from, and how far it
    /// has to go to reach every display's corners (the cursor reveal).
    reveal_from: Option<((f64, f64), f64)>,
    /// Corner Peek's state (ADR-022).
    corner: CornerPeek,
    /// Each display's app-wide holes, from the last plan.
    masks: Vec<(u32, Vec<focal_core::plan::MaskStep>)>,
    /// While the left button is down: the drag pasteboard's count at the
    /// press, and whether a file drag has begun since.
    drag_watch: Option<DragWatch>,
    /// The strip of apps behind the blur (ADR-035), what it was last laid
    /// out for, and the window it sits below while it shows.
    strip: AppStrip,
    strip_shown: Option<focal_core::strip::Strip>,
    strip_below: Option<u64>,
    /// The strip is along the bottom (it stays there while it can).
    strip_bottom: bool,
    /// Hides the strip once there has been nothing to list for a moment.
    strip_hide_timer: Option<Retained<NSTimer>>,
    /// The phone remote (ADR-037): paired phones, the listener while it is
    /// on, why it couldn't start, and the setting it last followed.
    phone: focal_core::phone::Phone,
    phone_server: Option<focal_core::phone::http::Server>,
    phone_error: Option<String>,
    phone_wanted: bool,
    /// Redraws the panel when a pairing code runs out.
    phone_timer: Option<Retained<NSTimer>>,
    /// Display names of apps in the ignore list and groups, for phones.
    phone_names: std::collections::HashMap<String, String>,
}

struct DragWatch {
    timer: Retained<NSTimer>,
    start: isize,
    dragging: bool,
}

thread_local! {
    static APP: RefCell<Option<Controller>> = const { RefCell::new(None) };
}

/// Run `f` on the controller, or `None` if it is busy (re-entrant call).
fn with<R>(f: impl FnOnce(&mut Controller) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Handle a command now, or on the next main-queue turn if the controller
/// is busy (e.g. a menu action while the menu is being shown).
fn send(command: Command, source: Source) {
    let busy = APP.with(|a| match a.try_borrow_mut() {
        Ok(mut guard) => {
            if let Some(c) = guard.as_mut() {
                c.handle(command.clone(), source);
            }
            false
        }
        Err(_) => true,
    });
    if busy {
        DispatchQueue::main().exec_async(move || send(command, source));
    }
}

/// Carry out a URL or command-line request; `None` if the controller is
/// busy. Replies with the state afterwards.
fn run_remote(request: Request, source: Source) -> Option<Result<serde_json::Value, String>> {
    with(|c| c.remote(request, source))
}

/// A call from a phone, on the main thread (ADR-037).
fn phone_api(path: &str, body: &[u8], peer: std::net::IpAddr) -> Option<(u16, String)> {
    with(|c| c.phone_call(path, body, peer))
}

/// The time now, in Unix seconds, for "last used".
fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A scheduled check found an update, or it was seen: refresh the
/// menu-bar item, on the next main-queue turn (Sparkle may call in while
/// the controller is busy).
pub fn update_reminder_changed() {
    DispatchQueue::main().exec_async(|| {
        with(|c| c.update_status(true));
    });
}

/// Open a web page in the default browser. Focal itself never goes online
/// (ADR-026): the browser does.
pub fn open_link(link: &str) {
    if let Some(url) = objc2_foundation::NSURL::URLWithString(&objc2_foundation::NSString::from_str(link)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

pub fn dispatch(command: Command) {
    send(command, Source::Menu);
}

pub fn hotkey_pressed(action: HotkeyAction) {
    let command = match action {
        HotkeyAction::Toggle => Command::Toggle,
        HotkeyAction::IgnoreApp => Command::ToggleIgnoreFrontmost,
        HotkeyAction::Settings => Command::OpenSettings,
        HotkeyAction::Pin => Command::TogglePinFocused,
    };
    send(command, Source::Hotkey);
}

pub fn status_item_clicked(secondary: bool) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let menu = with(|c| {
        if !statusbar::wants_menu(c.engine.settings().general.menu_bar_click, secondary) {
            let state = c.panel_state();
            if let Some(anchor) = c.status.anchor(c.mtm) {
                c.panel.toggle(anchor, &state);
            }
            return None;
        }
        c.panel.close();
        c.update_status(true);
        Some(c.status.handles())
    });
    // Shown outside the borrow: menu actions run while it tracks.
    if let Some(Some((item, menu))) = menu {
        statusbar::pop_menu(mtm, &item, &menu);
    }
}

/// Something was clicked or dragged in the panel.
pub fn panel_action(action: PanelAction) {
    // The window menu tracks the mouse, and picking runs while it does:
    // build it with the app's state, show it without.
    if action == PanelAction::PinPicker {
        if let Some(Some((menu, view))) = with(|c| c.window_menu()) {
            panel::pop_window_menu(&menu, &view);
        }
        return;
    }
    let again = action.clone();
    if with(move |c| c.panel_action(action)).is_none() {
        DispatchQueue::main().exec_async(move || panel_action(again));
    }
}

/// How long an app gets to come forward before it is asked again.
const ACTIVATE_WAIT: f64 = 0.35;
/// How long the strip waits, with nothing to list, before it goes.
const STRIP_GRACE: f64 = 0.3;
/// After a click in the strip, look at the windows again this soon: the
/// app's windows come up a moment after it activates, and the strip
/// settles sooner than the next regular look (`TICK`).
const STRIP_SETTLE: f64 = 0.12;

/// An app of the strip was clicked: bring it forward, every window, as
/// the Dock and the app switcher do. (One window of it can't be picked:
/// that needs Accessibility access, ADR-009.)
pub fn strip_clicked(pid: i32) {
    let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else { return };
    let name = app.localizedName().map(|n| n.to_string()).unwrap_or_default();
    // Lit at once, after this click is handled: the chip is still tracking
    // the mouse now.
    DispatchQueue::main().exec_async(move || {
        with(|c| c.strip.chosen(pid));
    });
    let sent = app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
    log::info!("app strip: switching to {name} (pid {pid}, request sent: {sent})");
    let settle = RcBlock::new(|_t: NonNull<NSTimer>| {
        with(Controller::request_observation);
    });
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(STRIP_SETTLE, false, &settle) };
    // macOS may turn down a request from an app that is not in front
    // (cooperative activation, macOS 14 and later; S9). Opening the app
    // again, as a click on its Dock icon does, always brings it forward.
    let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
        let front = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
        if front == Some(pid) {
            return;
        }
        let Some(url) = app.bundleURL() else { return };
        log::info!("app strip: {name} did not come forward; opening it instead");
        let configuration = objc2_app_kit::NSWorkspaceOpenConfiguration::configuration();
        NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(&url, &configuration, None);
    });
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(ACTIVATE_WAIT, false, &block) };
}

pub fn close_panel() {
    with(|c| c.panel.close());
}

/// A click outside the panel. On the menu-bar icon it is left to the
/// icon's own action, which closes the panel: closing here too would
/// have that action open it again.
pub fn panel_outside_click() {
    with(|c| {
        if !c.panel.on_anchor(NSEvent::mouseLocation()) {
            c.panel.close();
        }
    });
}

pub fn toggle_launch_at_login() {
    with(|c| {
        let next = !c.engine.settings().general.launch_at_login;
        if let Err(e) = c.file.write_bool("general", "launch_at_login", next) {
            log::error!("could not save launch_at_login: {e}");
            return;
        }
        // Apply now rather than on the watcher's next poll.
        c.reload_settings_file();
    });
}

/// The process that owns the desktop: Finder.
fn desktop_owner() -> Option<i32> {
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!("com.apple.finder"));
    apps.firstObject().map(|a| a.processIdentifier())
}

/// A mouse click anywhere (a global monitor: no permission needed).
fn mouse_down(left: bool) {
    with(|c| {
        c.check_desktop_click();
        if left {
            c.watch_for_drag();
        }
    });
}

/// How often to look for a file drag while the left button is down.
const DRAG_POLL: f64 = 0.05;

/// Pasteboard types that mean files: real ones and promised ones (dragged
/// out of Photos, Mail and the like).
const FILE_TYPES: [&str; 3] = ["public.file-url", "com.apple.pasteboard.promised-file-url", "com.apple.NSFilePromiseItemMetaData"];

fn drag_pasteboard() -> Retained<NSPasteboard> {
    NSPasteboard::pasteboardWithName(unsafe { NSPasteboardNameDrag })
}

/// Whether the drag pasteboard holds files.
fn dragging_files(pb: &NSPasteboard) -> bool {
    pb.types().is_some_and(|types| types.iter().any(|t| FILE_TYPES.contains(&t.to_string().as_str())))
}

fn frontmost_app() -> Option<App> {
    let a = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(App {
        pid: a.processIdentifier(),
        id: a.bundleIdentifier().map(|s| s.to_string()),
        name: a.localizedName().map(|s| s.to_string()),
    })
}

fn accent() -> Rgb {
    let c = NSColor::controlAccentColor();
    match c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) {
        Some(c) => Rgb { r: c.redComponent(), g: c.greenComponent(), b: c.blueComponent() },
        None => Rgb::hex(0x0A84FF),
    }
}

impl Controller {
    fn handle(&mut self, command: Command, source: Source) {
        for action in self.engine.handle(command, source) {
            self.run_action(action);
        }
        crate::updater::follow(self.engine.settings().general.check_for_updates);
        self.follow_phone();
        self.render();
    }

    /// Start or stop listening for phones as the setting changes.
    fn follow_phone(&mut self) {
        let wanted = self.engine.settings().general.phone_remote;
        if wanted == self.phone_wanted {
            return;
        }
        self.phone_wanted = wanted;
        if wanted {
            match phone::start(phone_api) {
                Ok(server) => {
                    self.phone_server = Some(server);
                    self.phone_error = None;
                }
                Err(e) => {
                    log::error!("phone: could not listen on port {}: {e}", focal_core::phone::port());
                    let port = focal_core::phone::port();
                    self.phone_error = Some(if e.kind() == std::io::ErrorKind::AddrInUse {
                        format!("Another app is using port {port}, so your phone can't reach Focal. Quit that app, then turn this off and on again.")
                    } else {
                        format!("Focal couldn't listen on port {port}: {e}")
                    });
                }
            }
        } else {
            self.phone.cancel_pairing();
            self.phone.flush();
            self.phone_error = None;
            // On another thread: the listener may be waiting for this one
            // to answer a phone, and stopping waits for the listener.
            if let Some(server) = self.phone_server.take() {
                std::thread::spawn(move || server.stop());
            }
        }
    }

    /// Answer a phone's API call (`focal_core::phone::api`).
    fn phone_call(&mut self, path: &str, body: &[u8], peer: std::net::IpAddr) -> (u16, String) {
        use focal_core::phone::{self as core_phone, Step};
        if self.phone_server.is_none() {
            return (503, r#"{"ok":false,"error":"off","message":"Control from your phone is off in Focal's settings."}"#.into());
        }
        let (code, reply) = match core_phone::api(&mut self.phone, path, body, peer, std::time::Instant::now(), unix_now()) {
            Step::Reply(code, reply) => (code, reply),
            Step::Paired(code, reply) => {
                self.schedule_phone_expiry();
                // Bring the question to the person's attention.
                panel::announce(self.mtm, "A phone asks to control Focal. Allow or deny it in More settings.");
                (code, reply)
            }
            Step::Run(a) => {
                if a.op != core_phone::Op::Status {
                    log::info!("phone \"{}\": {:?}", self.phone.name(&a.device).unwrap_or("?"), a.op);
                }
                let outcome = self.phone_op(&a);
                let state = self.phone_state(&a.device);
                let body = match outcome {
                    Ok(result) => serde_json::json!({ "ok": true, "result": result, "state": state }),
                    Err(message) => serde_json::json!({ "ok": false, "message": message, "state": state }),
                };
                let reply = a.reply(&body);
                if a.op == core_phone::Op::Forget {
                    self.phone.remove_id(&a.device);
                }
                reply
            }
        };
        if self.panel.is_open() {
            let state = self.panel_state();
            self.panel.update(&state);
        }
        (code, reply.to_string())
    }

    /// Do what a paired phone asked. The answer is what it asked for, if
    /// that is more than the state (the windows that can be pinned).
    fn phone_op(&mut self, a: &focal_core::phone::Authorised) -> Result<serde_json::Value, String> {
        use focal_core::phone::Op;
        use serde_json::{Value, json};
        match &a.op {
            Op::Status | Op::Forget => {}
            Op::Cmd { .. } => {
                let request = a.op.request().ok_or("unknown command")?;
                self.remote(request, Source::Phone)?;
            }
            Op::Set { path, value } => {
                let current = self.editable();
                let view = focal_core::phone::apply_set(&current, path, value)?;
                if view != current {
                    self.change_settings(view);
                }
            }
            Op::Reset { card } => {
                let mut view = self.editable();
                view.reset_card(*card);
                self.change_settings(view);
            }
            Op::Windows => {
                let windows: Vec<Value> = self.window_choices().iter().map(|w| json!({ "id": w.id, "pid": w.pid, "label": w.label })).collect();
                return Ok(json!({ "windows": windows }));
            }
            Op::Pin { id, pid } => {
                // Only a window that is on offer, so a phone can't pin
                // something Focal wouldn't list.
                if !self.window_choices().iter().any(|w| w.id == *id && w.pid == *pid) {
                    return Err("That window isn't on screen any more".into());
                }
                self.handle(Command::Pin(*id, *pid), Source::Phone);
                self.request_observation();
            }
            Op::Unpin { id } => {
                if self.engine.pinned().iter().any(|(w, _)| w == id) {
                    self.handle(Command::Unpin(*id), Source::Phone);
                }
            }
            Op::CheckUpdates => crate::updater::check_quietly(unix_now())?,
            Op::Invite => {
                let secret = self.phone.invite(&a.device, unix_now())?;
                return Ok(json!({ "secret": secret }));
            }
        }
        self.update_status(false);
        Ok(Value::Null)
    }

    /// What a phone is shown (`focal_core::phone::state`): the state, the
    /// settings as the panel edits them, and what only the Mac knows.
    fn phone_state(&mut self, device: &str) -> serde_json::Value {
        use crate::updater::Quiet;
        use serde_json::{Value, json};
        let view = self.editable();
        let status = focal_core::status::json(&self.engine.status(), &view);
        let apps = panel::running_apps();
        // Names for the apps in the lists, running or not. Looking one up
        // reads its bundle, so each is looked up once.
        let mut names = serde_json::Map::new();
        let listed = view.rules.ignored_apps.iter().chain(view.rules.groups.iter().flat_map(|g| g.apps.iter()));
        for id in listed {
            let name = match apps.iter().find(|(a, _)| a.eq_ignore_ascii_case(id)) {
                Some((_, name)) => name.clone(),
                None => self.phone_names.entry(id.clone()).or_insert_with(|| panel::app_name(id)).clone(),
            };
            names.insert(id.clone(), Value::String(name));
        }
        let accent = accent();
        let hex = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let checked = crate::updater::quiet().map(|(at, how)| {
            let (result, message) = match how {
                Quiet::Checking => ("checking", None),
                Quiet::Done => ("done", None),
                Quiet::Failed(m) => ("failed", Some(m)),
            };
            json!({ "at": at, "result": result, "message": message })
        });
        let mac = json!({
            "name": phone::computer_name(),
            "device": self.phone.name(device),
            "now": unix_now(),
            "dark": self.engine.settings().dark_look_in_use(self.engine.environment().dark),
            "accent": format!("#{:02x}{:02x}{:02x}", hex(accent.r), hex(accent.g), hex(accent.b)),
            "apps": apps.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
            "names": names,
            "pinned": self.pinned().iter().map(|p| json!({ "id": p.id, "name": p.name })).collect::<Vec<_>>(),
            "hot_corner_taken": displays::hot_corner_taken(view.gestures.corner_peek),
            "update": {
                "can_check": crate::updater::available(),
                "waiting": crate::updater::waiting(),
                "checked": checked,
                "changelog": controller::updates_url(),
            },
        });
        focal_core::phone::state(&status, &view, mac)
    }

    /// Redraw the panel when the pairing code on show runs out.
    fn schedule_phone_expiry(&mut self) {
        if let Some(t) = self.phone_timer.take() {
            t.invalidate();
        }
        let Some(ends) = self.phone.pairing_ends() else { return };
        let wait = ends.saturating_duration_since(std::time::Instant::now()).as_secs_f64() + 0.05;
        let block = RcBlock::new(|_t: NonNull<NSTimer>| {
            with(|c| {
                c.phone_timer = None;
                let state = c.panel_state();
                c.panel.update(&state);
            });
        });
        self.phone_timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(wait, false, &block) });
    }

    /// What the panel shows of the phone remote.
    fn phone_panel(&self) -> panel::PhonePanel {
        let on = self.engine.settings().general.phone_remote;
        let listening = self.phone_server.is_some();
        panel::PhonePanel {
            on,
            listening,
            error: self.phone_error.clone(),
            host: if listening { phone::host_name() } else { None },
            address: if listening { phone::address() } else { None },
            view: self.phone.view(std::time::Instant::now(), unix_now()),
        }
    }

    fn run_action(&mut self, action: Action) {
        match action {
            Action::PersistIgnoredApps(apps) => {
                if let Err(e) = self.file.write_ignored_apps(&apps) {
                    log::error!("could not save the ignore list: {e}");
                }
            }
            Action::RegisterHotkeys(h) => {
                self.hotkeys.register(&[
                    (HotkeyAction::Toggle, h.toggle),
                    (HotkeyAction::IgnoreApp, h.ignore_app),
                    (HotkeyAction::Settings, h.settings),
                    (HotkeyAction::Pin, h.pin),
                ]);
            }
            Action::SetLaunchAtLogin(on) => login::set(on),
            Action::OpenSettings => {
                let state = self.panel_state();
                match self.status.anchor(self.mtm) {
                    Some(anchor) => self.panel.open_more(anchor, &state),
                    // No menu-bar item to drop the panel from (hidden by the
                    // system, say): the settings file is the fallback.
                    None => {
                        log::warn!("no menu-bar item for the panel; opening the settings file instead");
                        self.reveal(&self.file.path.clone(), true);
                    }
                }
            }
            Action::CheckForUpdates => crate::updater::check_now(self.mtm),
            Action::Quit => {
                for d in &self.overlays {
                    d.close();
                }
                self.strip.close();
                log::info!("quit");
                std::process::exit(0);
            }
        }
    }

    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    fn render(&mut self) {
        let plan = self.engine.plan();
        let now = self.now();
        let duration = f64::from(plan.effect.fade_ms) / 1000.0;
        if let Some(left) = self.no_window.wait(plan.bypass == Some(Bypass::NoFocusedWindow), now) {
            // Keep what is on screen; look again when the grace is over.
            if self.grace_timer.is_none() {
                let block = RcBlock::new(|_t: NonNull<NSTimer>| {
                    with(|c| {
                        c.grace_timer = None;
                        c.request_observation();
                    });
                });
                self.grace_timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(left, false, &block) });
            }
            return;
        }
        let cursor = sweeps(self.engine.settings());
        let mut sweep_started = false;
        for op in &plan.overlays {
            let Some(d) = self.overlays.iter_mut().find(|d| d.display == op.display) else { continue };
            let d = d.current_mut();
            let target = if op.visible { Target::Below(op.below) } else { Target::Hidden };
            // Showing or hiding (not moving between windows): with the
            // cursor reveal, it sweeps from the pointer, and takes a moment
            // longer than a fade so the sweep can be seen.
            let shows_or_hides = (d.fader.target() == Target::Hidden) != (target == Target::Hidden);
            let duration = if cursor && shows_or_hides {
                sweep_started = true;
                duration.max(REVEAL_TIME)
            } else {
                duration
            };
            if d.fader.target() != target {
                let window = op.below.and_then(|id| self.engine.snapshot().windows.iter().find(|w| w.id == id).cloned());
                log::debug!(
                    "display {}: {:?} → {target:?} over {duration:.2}s (window {window:?})",
                    d.display,
                    d.fader.target()
                );
            }
            d.fader.set(target, now, duration);
        }
        if sweep_started {
            let p = NSEvent::mouseLocation();
            let reach = self
                .screens
                .iter()
                .flat_map(|s| {
                    let f = s.frame;
                    [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
                        .map(|(u, v)| (f.origin.x + u * f.size.width - p.x).hypot(f.origin.y + v * f.size.height - p.y))
                })
                .fold(0.0, f64::max);
            self.reveal_from = Some(((p.x, p.y), reach));
        }
        let accent = accent();
        let active = self.engine.active();
        for d in &mut self.overlays {
            if !active {
                d.hide_others(now);
            }
            d.restyle_others(now, &plan.effect, accent);
        }
        self.masks = plan.overlays.iter().map(|o| (o.display, o.mask.clone())).collect();
        self.drawn = Some((plan.effect, accent));
        self.update_strip(&plan);
        if self.draw(now, true) {
            log::debug!("overlays re-ordered: {:?}", plan.overlays);
        }
        self.update_status(false);
    }

    /// Draw every display at `now`, and keep frames coming while a fade runs.
    fn draw(&mut self, now: f64, reorder: bool) -> bool {
        let Some((effect, accent)) = self.drawn else { return false };
        // The strip sits between an overlay and its window: one of ours.
        let ours: Vec<u64> = self.overlays.iter().flat_map(DisplaySpaces::numbers).chain([self.strip.number()]).collect();
        let mut moved = false;
        for d in &self.overlays {
            let mask = self.masks.iter().find(|(id, _)| *id == d.display).map_or(&[][..], |(_, m)| m.as_slice());
            let reveal = self.reveal_from.filter(|_| sweeps(self.engine.settings()));
            moved |= d.current().draw(now, &effect, accent, mask, reveal, &self.stack, &ours, reorder);
        }
        if let Some(below) = self.strip_below {
            // An overlay that moved went directly below the window, above
            // the strip, and the list does not show that yet. Between
            // observations the list is old, so only that case is acted on.
            let stack = (reorder && !moved).then_some(self.stack.as_slice());
            if reorder || moved || !self.strip.is_visible() {
                self.strip.place(below, stack);
            }
        }
        let animating = self.overlays.iter().any(|d| d.current().fader.animating(now));
        match (&self.frame_timer, animating) {
            (None, true) => {
                let block = RcBlock::new(|_t: NonNull<NSTimer>| {
                    with(|c| c.draw(c.now(), false));
                });
                self.frame_timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(FRAME, true, &block) });
            }
            (Some(t), false) => {
                t.invalidate();
                self.frame_timer = None;
            }
            _ => {}
        }
        moved
    }

    /// Show the apps behind the blur on the display in use, or hide the
    /// strip: it is off, there is no blur, or nothing is behind it.
    fn update_strip(&mut self, plan: &focal_core::Plan) {
        let wanted = self.engine.settings().general.app_strip;
        let model = wanted.then(|| focal_core::strip::behind(self.engine.snapshot(), plan)).flatten();
        if model.is_none() || model != self.strip_shown || self.strip.look_changed() || self.strip.stale() {
            self.strip_below = model.as_ref().and_then(|m| self.lay_out_strip(m));
            self.strip_shown = model;
        }
        if self.strip_below.is_some() {
            if let Some(t) = self.strip_hide_timer.take() {
                t.invalidate();
            }
            return;
        }
        // Turned off, or the blur is going: the strip goes with it.
        if !wanted || !self.engine.active() {
            if let Some(t) = self.strip_hide_timer.take() {
                t.invalidate();
            }
            self.hide_strip();
            return;
        }
        // Switching apps passes through a moment with nothing to list (the
        // new app is in front, its windows not yet), for an observation or
        // two. The strip waits that out instead of blinking.
        if self.strip_hide_timer.is_none() && self.strip.is_showing() {
            let block = RcBlock::new(|_t: NonNull<NSTimer>| {
                with(|c| {
                    c.strip_hide_timer = None;
                    if c.strip_below.is_none() {
                        c.hide_strip();
                    }
                });
            });
            self.strip_hide_timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(STRIP_GRACE, false, &block) });
        }
    }

    fn hide_strip(&mut self) {
        self.strip.hide();
        // Shown again later, it starts along the top.
        self.strip_bottom = false;
    }

    /// Draw `model`'s apps and put the strip where it fits. Returns the
    /// window to order it below, or `None` if there is nothing to show or
    /// no room for it.
    fn lay_out_strip(&mut self, model: &focal_core::strip::Strip) -> Option<u64> {
        // Apps as the Dock and the app switcher list them: background
        // helpers have windows too, but are not apps to switch to.
        let apps: Vec<StripEntry> = model
            .apps
            .iter()
            .filter_map(|a| {
                let app = NSRunningApplication::runningApplicationWithProcessIdentifier(a.pid)?;
                if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
                    return None;
                }
                let name = app.localizedName().or_else(|| app.bundleIdentifier())?.to_string();
                Some(StripEntry { pid: a.pid, name, windows: a.windows })
            })
            .collect();
        if apps.is_empty() {
            return None;
        }
        let screen = self.screens.iter().find(|s| s.id == model.display)?;
        let area = displays::usable(self.mtm, screen)?;
        let (w, h) = self.strip.prepare(&apps);
        let Some(frame) = focal_core::strip::place(area, w, h, &model.clear, self.strip_bottom) else {
            log::debug!("app strip: no room on display {} beside the window in use", model.display);
            return None;
        };
        self.strip_bottom = frame.y + frame.h / 2.0 > area.y + area.h / 2.0;
        self.strip.show(displays::to_cocoa(screen, frame));
        log::debug!("app strip: {:?} on display {} at {frame:?}", apps.iter().map(|a| (a.name.as_str(), a.windows)).collect::<Vec<_>>(), model.display);
        Some(model.below)
    }

    /// The settings as the panel, URLs and the command line edit them:
    /// the look is the one in use (the dark look in dark mode, if there is
    /// one). `change_settings` takes the edited view back.
    fn editable(&self) -> settings::Settings {
        self.engine.settings().editing_view(self.engine.environment().dark)
    }

    fn panel_state(&self) -> PanelState {
        let s = &self.editable();
        let status = self.engine.status();
        let front = status.frontmost.as_ref().filter(|a| a.id.is_some());
        PanelState {
            enabled: status.enabled,
            front: front.map(|a| (a.name.clone().or_else(|| a.id.clone()).unwrap_or_default(), a.pid)),
            front_ignored: front.and_then(|a| a.id.as_deref()).is_some_and(|id| s.is_ignored(id)),
            shake: s.gestures.shake_toggle,
            peek: s.gestures.shake_peek,
            pinned: self.pinned(),
            blur: s.effect.blur,
            tint: s.effect.tint_opacity,
            texture: s.effect.texture,
            texture_strength: s.effect.texture_strength,
            mono: s.effect.monochrome > 0,
            gradient: (s.gradient.edge != Edge::None).then_some(s.gradient.edge),
            toggle_hint: self.engine.resolved().hotkeys.toggle.map(|h| h.to_string()),
            blur_unavailable: status.blur_unavailable,
            settings: s.clone(),
            phone: self.phone_panel(),
        }
    }

    /// The display preferences or light/dark mode changed.
    fn environment_changed(&mut self) {
        self.engine.set_environment(display_environment());
        self.render();
        self.update_status(true);
    }

    /// A request from a URL or the command line (ADR-016).
    fn remote(&mut self, request: Request, source: Source) -> Result<serde_json::Value, String> {
        match request {
            Request::Status => {}
            // Reply first: quitting ends the process.
            Request::Command(Command::Quit) => DispatchQueue::main().exec_async(move || send(Command::Quit, source)),
            Request::Command(command) => self.handle(command, source),
            Request::IgnoreFrontmost(switch) => {
                if let Some(command) = controller::ignore_frontmost(&self.engine.status(), self.engine.settings(), switch)? {
                    self.handle(command, source);
                }
            }
            Request::Edit(edit) => {
                // Remembers what to turn back on, as the panel does.
                if let Some(s) = self.memory.apply_edit(&edit, &self.editable()) {
                    self.change_settings(s);
                }
            }
            Request::Peek(seconds) => {
                let command = controller::start_peek(&self.engine)?;
                self.handle(command, source);
                if let Some(t) = self.peek_timer.take() {
                    t.invalidate();
                }
                let block = RcBlock::new(move |_t: NonNull<NSTimer>| {
                    with(|c| c.peek_timer = None);
                    send(Command::Resume(Suspension::Peek), source);
                });
                self.peek_timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) });
            }
        }
        self.update_status(false);
        let status = self.engine.status();
        // The look in use, as the commands that change it see it.
        Ok(focal_core::status::json(&status, &self.editable()))
    }

    fn reveal(&self, path: &std::path::Path, edit: bool) {
        let flag = if edit { "-t" } else { "-R" };
        if let Err(e) = Process::new("/usr/bin/open").arg(flag).arg(path).spawn() {
            log::error!("could not open {}: {e}", path.display());
        }
    }

    fn panel_action(&mut self, action: PanelAction) {
        match action {
            PanelAction::Power => self.handle(Command::Toggle, Source::Menu),
            PanelAction::IgnoreFront => self.handle(Command::ToggleIgnoreFrontmost, Source::Menu),
            PanelAction::ShowPins | PanelAction::ShowGroups => {
                let section = if action == PanelAction::ShowPins { panel::Section::Pins } else { panel::Section::Groups };
                let state = self.panel_state();
                self.panel.show_section(&state, section);
                return;
            }
            PanelAction::UnpinWindow(i) => {
                if let Some((id, _)) = self.engine.pinned().get(i).copied() {
                    self.handle(Command::Unpin(id), Source::Menu);
                }
            }
            PanelAction::PickWindow(i) => {
                let Some(w) = self.picker.get(i).cloned() else { return };
                self.handle(Command::Pin(w.id, w.pid), Source::Menu);
                self.request_observation();
            }
            // Shown outside the app's state: see `panel_action`.
            PanelAction::PinPicker => return,
            PanelAction::UnpinAll => self.handle(Command::UnpinAll, Source::Menu),
            PanelAction::More => {
                let state = self.panel_state();
                self.panel.show_more(&state);
                return;
            }
            PanelAction::Back => {
                let state = self.panel_state();
                self.panel.show_quick(&state);
                return;
            }
            PanelAction::Unignore(i) => {
                if let Some(id) = self.engine.settings().rules.ignored_apps.get(i).cloned() {
                    self.handle(Command::UnignoreApp(id), Source::Menu);
                }
            }
            PanelAction::AddIgnored(i) => {
                if let Some(id) = self.panel.running_app(i) {
                    self.handle(Command::IgnoreApp(id), Source::Menu);
                }
            }
            PanelAction::ToggleGroup(g) => {
                self.panel.toggle_group(g);
                let state = self.panel_state();
                self.panel.refresh(&state);
                return;
            }
            PanelAction::Record(i) => {
                let state = self.panel_state();
                self.panel.start_recording(i, &state);
                return;
            }
            PanelAction::EditFile => {
                self.panel.close();
                self.reveal(&self.file.path.clone(), true);
                return;
            }
            PanelAction::PhonePair => {
                if let Err(e) = self.phone.start_pairing(std::time::Instant::now()) {
                    log::error!("phone: {e}");
                }
                self.schedule_phone_expiry();
            }
            PanelAction::PhoneAllow => {
                if let Some(name) = self.phone.allow(unix_now()) {
                    panel::announce(self.mtm, &format!("{name} can now control Focal"));
                }
            }
            PanelAction::PhoneDeny => self.phone.deny(),
            PanelAction::PhoneCancel => self.phone.cancel_pairing(),
            PanelAction::PhoneRemove(i) => self.phone.remove(i),
            PanelAction::FollowCreator => {
                self.panel.close();
                open_link(panel::CREATOR_URL);
                return;
            }
            PanelAction::CheckUpdates => {
                self.panel.close();
                crate::updater::check_now(self.mtm);
                return;
            }
            PanelAction::ShowLog => {
                self.panel.close();
                let log = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Library/Logs/Focal/focal.log");
                self.reveal(&log, false);
                return;
            }
            change => {
                let mut s = self.editable();
                match change.clone() {
                    PanelAction::Edit(field, v) => panel::apply_field(&mut s, field, v),
                    PanelAction::Reset(i) => {
                        if !self.panel.confirm_reset(i) {
                            return;
                        }
                        panel::reset_card(&mut s, i);
                    }
                    PanelAction::NewGroup(i) => {
                        let Some(id) = self.panel.new_group_app(i) else { return };
                        s.rules.groups.push(settings::Group { name: String::new(), apps: vec![id] });
                        // Open it, ready for the next app.
                        self.panel.open_group(Some(s.rules.groups.len() - 1));
                    }
                    PanelAction::AddToGroup(g, i) => {
                        let Some(id) = self.panel.group_app(g, i) else { return };
                        match s.rules.groups.get_mut(g) {
                            Some(group) if !group.contains(&id) => group.apps.push(id),
                            _ => return,
                        }
                    }
                    PanelAction::RemoveFromGroup(g, j) => {
                        // A group left empty is dropped as the settings are checked.
                        match s.rules.groups.get_mut(g) {
                            Some(group) if j < group.apps.len() => {
                                group.apps.remove(j);
                                if group.apps.is_empty() {
                                    self.panel.open_group(None);
                                }
                            }
                            _ => return,
                        }
                    }
                    PanelAction::DeleteGroup(g) => {
                        if g >= s.rules.groups.len() {
                            return;
                        }
                        s.rules.groups.remove(g);
                        self.panel.open_group(None);
                    }
                    PanelAction::RenameGroup(g, name) => {
                        let name = name.trim().to_string();
                        match s.rules.groups.get_mut(g) {
                            Some(group) if group.name != name => group.name = name,
                            _ => return,
                        }
                    }
                    PanelAction::TintPreset(i) => {
                        if let Some(name) = panel::swatch_name(i) {
                            s.effect.tint = name;
                        }
                    }
                    PanelAction::TintHex(text) => {
                        let text = text.trim().to_lowercase();
                        if focal_core::color::parse_tint(&text).is_err() {
                            objc2_app_kit::NSBeep();
                            return;
                        }
                        s.effect.tint = text;
                    }
                    PanelAction::Recorded(i, spec) => {
                        self.panel.stop_recording();
                        match spec {
                            Some(spec) => panel::set_shortcut(&mut s, i, spec),
                            None => {
                                let state = self.panel_state();
                                self.panel.refresh(&state);
                                return;
                            }
                        }
                    }
                    _ => {}
                }
                let e = &mut s.effect;
                match change {
                    PanelAction::Shake => s.gestures.shake_toggle = !s.gestures.shake_toggle,
                    PanelAction::Blur(v) => e.blur = v,
                    PanelAction::Tint(v) => e.tint_opacity = v,
                    PanelAction::TextureStrength(v) => {
                        e.texture_strength = v;
                        // Raising the strength with no texture picks one.
                        if v > 0 && e.texture == Texture::None {
                            e.texture = Texture::Grain;
                        }
                    }
                    PanelAction::Texture(t) => e.texture = t,
                    // Off remembers a partial value for the next on.
                    PanelAction::Mono => self.memory.toggle_mono(e),
                    PanelAction::Gradient => self.memory.toggle_gradient(&mut s),
                    PanelAction::PhoneRemote(on) => s.general.phone_remote = on,
                    _ => {}
                }
                self.change_settings(s);
            }
        }
        let state = self.panel_state();
        self.panel.update(&state);
    }

    /// Apply `view` (from `editable`, edited) now and save it to the file
    /// shortly.
    fn change_settings(&mut self, view: settings::Settings) {
        let (s, r) = controller::from_view(&self.engine, view);
        self.gestures.configure(&s.gestures);
        self.handle(Command::ApplySettings(Box::new((s, r))), Source::Menu);
        self.update_sampler();
        if let Some(t) = self.save_timer.take() {
            t.invalidate();
        }
        let block = RcBlock::new(|_t: NonNull<NSTimer>| {
            with(|c| {
                c.save_timer = None;
                match c.file.write_all(c.engine.settings()) {
                    Ok(text) => c.written.saved(text),
                    Err(e) => log::error!("could not save settings: {e}"),
                }
            });
        });
        self.save_timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(SAVE_DELAY, false, &block) });
    }

    fn update_status(&mut self, force: bool) {
        if self.panel.is_open() {
            let state = self.panel_state();
            self.panel.update(&state);
        }
        let status = self.engine.status();
        let login = self.engine.settings().general.launch_at_login;
        let hint = self.engine.resolved().hotkeys.toggle.map(|h| h.to_string());
        let front = status.frontmost.as_ref().and_then(|a| a.name.clone()).unwrap_or_default();
        let key = (focal_core::status::describe(&status), login, hint.clone(), front);
        if self.status_cache.as_ref().map(|k| &k.0) != Some(&key.0) {
            log::info!("{}", key.0);
        }
        if force || self.status_cache.as_ref() != Some(&key) {
            self.status.update(self.mtm, &status, login, hint);
            self.status_cache = Some(key);
        }
    }

    fn request_observation(&mut self) {
        if self.query_in_flight {
            self.query_again = true;
            return;
        }
        self.query_in_flight = true;
        let front = frontmost_app();
        let pid = self.own_pid;
        let pins: Vec<u64> = self.engine.pinned().iter().map(|(id, _)| *id).collect();
        self.queue.exec_async(move || {
            let obs = windowlist::observe(pid);
            // Pinned windows that have closed: forget them.
            let closed: Vec<u64> = pins.into_iter().filter(|id| !windowlist::window_exists(*id)).collect();
            DispatchQueue::main().exec_async(move || {
                let again = with(|c| {
                    c.query_in_flight = false;
                    c.follow_mission_control(obs.mission_control);
                    if c.wait_for_slide(&obs.desktop) {
                        return false;
                    }
                    if std::mem::take(&mut c.space_changed) {
                        let now = c.now();
                        for d in &mut c.overlays {
                            if let Some(note) = d.follow_space(c.mtm, now, &obs.stack) {
                                log::debug!("display {}: new Space, overlay {note}", d.display);
                            }
                        }
                    }
                    c.stack = obs.stack;
                    for id in closed {
                        log::debug!("pinned window {id} closed; unpinning it");
                        c.engine.handle(Command::Unpin(id), Source::System);
                    }
                    let app_ids = c.app_ids(&obs.windows);
                    let mut snapshot = Snapshot {
                        displays: displays::as_displays(&c.screens),
                        windows: obs.windows,
                        frontmost: front,
                        desktop_focus: None,
                        app_ids,
                    };
                    let now = c.now();
                    if c.desktop_focus.as_mut().is_some_and(|f| !f.keep(&snapshot, now)) {
                        c.desktop_focus = None;
                    }
                    snapshot.desktop_focus = c.desktop_focus.clone();
                    c.engine.observe(snapshot);
                    c.render();
                    std::mem::take(&mut c.query_again)
                });
                if again == Some(true) {
                    with(Controller::request_observation);
                }
            });
        });
    }

    /// Build the menu of windows to pin, remembering what each item is.
    fn window_menu(&mut self) -> Option<(Retained<objc2_app_kit::NSMenu>, Retained<objc2_app_kit::NSView>)> {
        self.picker = self.window_choices();
        let items: Vec<(String, Option<String>)> =
            self.picker.iter().map(|w| (w.label.clone(), w.app.clone())).collect();
        self.panel.window_menu(&items)
    }

    /// Windows that can be pinned, not pinned yet: the windows on screen,
    /// by app and size. (Titles and minimised windows would need
    /// Accessibility or Screen Recording access; Focal asks for neither.)
    fn window_choices(&self) -> Vec<WindowChoice> {
        let pinned: Vec<u64> = self.engine.pinned().iter().map(|(id, _)| *id).collect();
        let apps: Vec<(i32, String, Option<String>)> = NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular && a.processIdentifier() != self.own_pid)
            .map(|a| {
                let bundle = a.bundleIdentifier().map(|s| s.to_string());
                let name = a.localizedName().map(|s| s.to_string()).or_else(|| bundle.clone()).unwrap_or_default();
                (a.processIdentifier(), name, bundle)
            })
            .collect();
        let mut out = Vec::new();
        for w in &self.engine.snapshot().windows {
            // Slivers are parts of a window, not windows: a full-screen
            // browser lists its toolbar as separate 41 and 81 pt high strips.
            if pinned.contains(&w.id) || w.frame.w < PICK_MIN || w.frame.h < PICK_MIN {
                continue;
            }
            let Some((pid, name, bundle)) = apps.iter().find(|(pid, _, _)| *pid == w.pid) else { continue };
            let label = format!("{name} · {}×{}", w.frame.w.round(), w.frame.h.round());
            out.push(WindowChoice { id: w.id, pid: *pid, label, app: bundle.clone() });
        }
        out.sort_by_key(|w| w.label.to_lowercase());
        out
    }

    /// The pinned windows, with their apps' names and bundle IDs.
    fn pinned(&self) -> Vec<panel::Pinned> {
        let mut list: Vec<panel::Pinned> = self
            .engine
            .pinned()
            .iter()
            .map(|&(id, pid)| {
                let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
                let bundle = app.as_ref().and_then(|a| a.bundleIdentifier()).map(|s| s.to_string());
                let name = app.as_ref().and_then(|a| a.localizedName()).map(|s| s.to_string());
                let name = name.or_else(|| bundle.clone()).unwrap_or_else(|| "A window".into());
                panel::Pinned { id, name, app: bundle }
            })
            .collect();
        // Windows that read the same (an app's, without titles): number them.
        let mut names: Vec<String> = list.iter().map(|p| p.name.clone()).collect();
        controller::number_duplicates(&mut names);
        for (p, name) in list.iter_mut().zip(names) {
            p.name = name;
        }
        list
    }

    /// The bundle IDs of the apps owning `windows`, for app groups. Each
    /// process is looked up once, while it has windows on screen.
    fn app_ids(&mut self, windows: &[focal_core::Window]) -> std::collections::BTreeMap<i32, String> {
        self.bundle_ids.retain(|pid, _| windows.iter().any(|w| w.pid == *pid));
        let mut ids = std::collections::BTreeMap::new();
        for w in windows {
            let id = self.bundle_ids.entry(w.pid).or_insert_with(|| {
                NSRunningApplication::runningApplicationWithProcessIdentifier(w.pid)
                    .and_then(|a| a.bundleIdentifier())
                    .map(|s| s.to_string())
            });
            if let Some(id) = id {
                ids.insert(w.pid, id.clone());
            }
        }
        ids
    }

    /// A click: if it is on bare desktop, the desktop takes focus and the
    /// blur clears (F24); a click on a window gives focus back to windows.
    /// The hit test reads the window list, so it runs off the main thread.
    fn check_desktop_click(&mut self) {
        if !self.engine.settings().gestures.reveal_desktop || !self.engine.enabled() {
            return;
        }
        let p = NSEvent::mouseLocation();
        let (Some(point), Some(owner)) = (displays::to_cg(&self.screens, p.x, p.y), desktop_owner()) else {
            return;
        };
        let own = self.own_pid;
        self.queue.exec_async(move || {
            let hit = windowlist::hit_test(own, owner, point);
            DispatchQueue::main().exec_async(move || {
                with(|c| c.desktop_clicked(hit, owner));
            });
        });
    }

    /// The left button went down somewhere. A drag that starts now writes
    /// to the drag pasteboard (any app, no permission needed), so look at
    /// its count until the button comes up. Global monitors don't see the
    /// events of a drag in progress, so this polls rather than listens.
    fn watch_for_drag(&mut self) {
        if !self.engine.settings().gestures.hide_on_file_drag || !self.engine.enabled() {
            return;
        }
        if let Some(w) = self.drag_watch.take() {
            w.timer.invalidate();
            if w.dragging {
                self.handle(Command::Resume(Suspension::FileDrag), Source::System);
            }
        }
        let block = RcBlock::new(|_t: NonNull<NSTimer>| {
            with(Controller::drag_tick);
        });
        let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(DRAG_POLL, true, &block) };
        self.drag_watch = Some(DragWatch { timer, start: drag_pasteboard().changeCount(), dragging: false });
    }

    fn drag_tick(&mut self) {
        let Some(w) = &mut self.drag_watch else { return };
        let held = NSEvent::pressedMouseButtons() & 1 != 0;
        if !w.dragging && held {
            let pb = drag_pasteboard();
            if pb.changeCount() != w.start && dragging_files(&pb) {
                w.dragging = true;
                log::debug!("file drag started");
                self.handle(Command::Suspend(Suspension::FileDrag), Source::System);
                self.update_status(false);
            }
            return;
        }
        if !held {
            let was_dragging = w.dragging;
            w.timer.invalidate();
            self.drag_watch = None;
            if was_dragging {
                log::debug!("file drag ended");
                self.handle(Command::Resume(Suspension::FileDrag), Source::System);
                self.update_status(false);
            }
        }
    }

    fn desktop_clicked(&mut self, hit: Hit, owner: i32) {
        match hit {
            Hit::Desktop { owner_front } => {
                log::debug!("desktop clicked");
                self.desktop_focus = Some(DesktopFocus::new(owner, owner_front, self.now()));
            }
            Hit::Window if self.desktop_focus.is_some() => self.desktop_focus = None,
            Hit::Window | Hit::Chrome => return,
        }
        self.request_observation();
    }

    /// Pause the blur while Mission Control is open (`Suspension::MissionControl`).
    fn follow_mission_control(&mut self, open: bool) {
        if std::mem::replace(&mut self.mission_control, open) == open {
            return;
        }
        log::debug!("Mission Control {}", if open { "opened: pausing the blur" } else { "closed" });
        let command = if open { Command::Suspend(Suspension::MissionControl) } else { Command::Resume(Suspension::MissionControl) };
        self.handle(command, Source::System);
        self.update_status(false);
    }

    /// Whether a Space is sliding (`desktop` from the window list). If so,
    /// change nothing until it ends: mid-slide the list mixes both Spaces'
    /// windows, so a plan would place overlays against windows that are
    /// arriving. Each Space's overlays slide with it, so there is nothing
    /// to do meanwhile. The Space-change notification right after the
    /// slide (or the regular tick, if a swipe is cancelled) looks again.
    fn wait_for_slide(&mut self, desktop: &[focal_core::Rect]) -> bool {
        let displays: Vec<focal_core::Rect> = self.screens.iter().map(|s| s.cg_frame).collect();
        if !focal_core::space_sliding(desktop, &displays) {
            if std::mem::take(&mut self.sliding) {
                log::debug!("the Space slide ended");
            }
            return false;
        }
        if !std::mem::replace(&mut self.sliding, true) {
            log::debug!("a Space is sliding: waiting for it to end");
        }
        true
    }

    fn reload_settings_file(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.file.path) else { return };
        self.apply_settings_text(&text);
    }

    fn apply_settings_text(&mut self, text: &str) {
        if let Some((s, r)) = controller::reload(&self.engine, text) {
            self.gestures.configure(&s.gestures);
            self.handle(Command::ApplySettings(Box::new((s, r))), Source::SettingsFile);
            self.update_sampler();
        }
    }

    /// One pointer sample for the shake detector.
    fn sample(&mut self) {
        let t = self.now() * 1000.0;
        let p = NSEvent::mouseLocation();
        if (p.x, p.y) != self.pointer {
            self.pointer = (p.x, p.y);
            self.pointer_moved_ms = t;
        }
        let sample = Sample {
            t,
            x: p.x,
            y: p.y,
            buttons: NSEvent::pressedMouseButtons() != 0,
            shift: NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift),
        };
        if let Some(command) = self.gestures.push(sample) {
            log::info!("shake: {command:?}");
            self.handle(command, Source::Gesture);
        }
        let corner = self.engine.settings().gestures.corner_peek;
        let command = if corner == ScreenCorner::Off || !self.engine.enabled() {
            self.corner.stop()
        } else {
            let displays: Vec<focal_core::Rect> = self.screens.iter().map(|s| s.cg_frame).collect();
            let in_zone = displays::to_cg(&self.screens, p.x, p.y).is_some_and(|q| corner::in_corner(q, &displays, corner));
            self.corner.push(t, p.x, p.y, in_zone, sample.buttons)
        };
        if let Some(command) = command {
            log::info!("corner peek: {command:?}");
            self.handle(command, Source::Gesture);
        }
        self.update_sampler();
    }

    /// Start, stop or change the rate of pointer sampling.
    fn update_sampler(&mut self) {
        let t = self.now() * 1000.0;
        let want = self.gestures.enabled().then_some(t - self.pointer_moved_ms < POINTER_IDLE_MS);
        if self.sampler.as_ref().map(|(_, fast)| *fast) == want {
            return;
        }
        if let Some((timer, _)) = self.sampler.take() {
            timer.invalidate();
        }
        if let Some(fast) = want {
            let block = RcBlock::new(|_t: NonNull<NSTimer>| {
                with(Controller::sample);
            });
            let interval = if fast { SAMPLE_FAST } else { SAMPLE_SLOW };
            let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(interval, true, &block) };
            self.sampler = Some((timer, fast));
        }
    }

    fn tick(&mut self) {
        if let Some(text) = self.settings_rx.try_iter().last()
            && !self.written.is_echo(&text)
        {
            self.apply_settings_text(&text);
        }
        for d in &self.overlays {
            d.ensure_effect();
        }
        self.request_observation();
    }

    /// Any environment change: hide now, rebuild once things settle (ADR-021).
    fn schedule_rebuild(&mut self, why: &str) {
        log::info!("{why}: rebuilding overlays");
        self.handle(Command::Suspend(Suspension::DisplayRebuild), Source::System);
        if let Some(t) = self.rebuild_timer.take() {
            t.invalidate();
        }
        let block = RcBlock::new(|_t: NonNull<NSTimer>| {
            with(Controller::rebuild);
        });
        self.rebuild_timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(REBUILD_DELAY, false, &block) });
    }

    fn rebuild(&mut self) {
        self.rebuild_timer = None;
        for d in self.overlays.drain(..) {
            d.close();
        }
        // Laid out again for the new displays at the next observation.
        self.strip.hide_now();
        if let Some(t) = self.strip_hide_timer.take() {
            t.invalidate();
        }
        self.strip_shown = None;
        self.strip_below = None;
        self.screens = displays::screens(self.mtm);
        self.overlays = self.screens.iter().map(|s| DisplaySpaces::new(self.mtm, s)).collect();
        self.stack.clear();
        log::info!("overlays rebuilt for displays {:?}", self.screens.iter().map(|s| s.id).collect::<Vec<_>>());
        self.handle(Command::Resume(Suspension::DisplayRebuild), Source::System);
        self.request_observation();
    }
}

fn observe(center: &NSNotificationCenter, name: &NSNotificationName, f: impl Fn() + 'static) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
    let block = RcBlock::new(move |_n: NonNull<NSNotification>| f());
    unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) }
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("Focal must start on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    // Never take focus from the user's app (ADR-033).
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);

    let file = SettingsFile::new(settings_path());
    let (settings, resolved) = controller::load(&file);
    let settings_gestures = settings.gestures.clone();
    let memory = Memory::new(&settings);
    log::info!("Focal {} starting; settings: {}", env!("CARGO_PKG_VERSION"), file.path.display());
    crate::updater::start(mtm, settings.general.check_for_updates);
    let settings_rx = file.watch();
    let screens = displays::screens(mtm);
    let overlays = screens.iter().map(|s| DisplaySpaces::new(mtm, s)).collect();
    let mut controller = Controller {
        picker: Vec::new(),
        bundle_ids: std::collections::HashMap::new(),
        mtm,
        engine: Engine::new(settings, resolved),
        file,
        settings_rx,
        screens,
        overlays,
        space_changed: false,
        mission_control: false,
        sliding: false,
        drawn: None,
        frame_timer: None,
        clock: std::time::Instant::now(),
        no_window: NoWindowGrace::default(),
        grace_timer: None,
        gestures: Gestures::new(&settings_gestures),
        sampler: None,
        pointer: (f64::NAN, f64::NAN),
        pointer_moved_ms: 0.0,
        status: StatusBar::new(mtm),
        panel: Panel::new(mtm),
        memory,
        save_timer: None,
        written: SaveEcho::default(),
        status_cache: None,
        hotkeys: Hotkeys::new(),
        queue: DispatchQueue::new("focal.windowlist", None),
        query_in_flight: false,
        query_again: false,
        stack: Vec::new(),
        own_pid: std::process::id() as i32,
        rebuild_timer: None,
        peek_timer: None,
        desktop_focus: None,
        masks: Vec::new(),
        corner: CornerPeek::default(),
        reveal_from: None,
        drag_watch: None,
        strip: AppStrip::new(mtm),
        strip_shown: None,
        strip_below: None,
        strip_bottom: false,
        strip_hide_timer: None,
        phone: focal_core::phone::Phone::load(focal_core::phone::devices_path()),
        phone_server: None,
        phone_error: None,
        phone_wanted: false,
        phone_timer: None,
        phone_names: std::collections::HashMap::new(),
    };
    controller.update_sampler();
    controller.follow_phone();
    controller.engine.set_environment(display_environment());
    for action in controller.engine.startup_actions() {
        controller.run_action(action);
    }
    controller.render();
    APP.with(|a| *a.borrow_mut() = Some(controller));

    let ws = NSWorkspace::sharedWorkspace().notificationCenter();
    let default = NSNotificationCenter::defaultCenter();
    let refresh = || {
        with(Controller::request_observation);
    };
    let _observers = unsafe {
        [
            observe(&ws, NSWorkspaceDidActivateApplicationNotification, refresh),
            observe(&ws, NSWorkspaceActiveSpaceDidChangeNotification, || {
                with(|c| {
                    c.space_changed = true;
                    c.request_observation();
                });
            }),
            observe(&ws, NSWorkspaceWillSleepNotification, || send(Command::Suspend(Suspension::Sleep), Source::System)),
            observe(&ws, NSWorkspaceScreensDidSleepNotification, || send(Command::Suspend(Suspension::Sleep), Source::System)),
            observe(&ws, NSWorkspaceDidWakeNotification, || {
                send(Command::Resume(Suspension::Sleep), Source::System);
                with(|c| c.schedule_rebuild("woke up"));
            }),
            observe(&ws, NSWorkspaceScreensDidWakeNotification, || {
                send(Command::Resume(Suspension::Sleep), Source::System);
                with(|c| c.schedule_rebuild("displays woke up"));
            }),
            observe(&ws, NSWorkspaceSessionDidResignActiveNotification, || {
                send(Command::Suspend(Suspension::SessionInactive), Source::System)
            }),
            observe(&ws, NSWorkspaceSessionDidBecomeActiveNotification, || {
                send(Command::Resume(Suspension::SessionInactive), Source::System);
                with(|c| c.schedule_rebuild("session active again"));
            }),
            observe(&default, NSApplicationDidChangeScreenParametersNotification, || {
                with(|c| c.schedule_rebuild("displays changed"));
            }),
            observe(&ws, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, || {
                with(Controller::environment_changed);
            }),
            observe(&default, NSSystemColorsDidChangeNotification, || {
                with(Controller::render);
            }),
            // Light or dark mode changed (by hand or on a schedule). The
            // app's appearance follows on the next turn, so read it then.
            observe(&NSDistributedNotificationCenter::defaultCenter(), ns_string!("AppleInterfaceThemeChangedNotification"), || {
                DispatchQueue::main().exec_async(|| {
                    with(Controller::environment_changed);
                });
            }),
        ]
    };
    let _url_handler = remote::handle_urls(mtm, run_remote);
    let left_clicks = RcBlock::new(|_e: NonNull<NSEvent>| mouse_down(true));
    let right_clicks = RcBlock::new(|_e: NonNull<NSEvent>| mouse_down(false));
    let _click_monitors = [
        NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &left_clicks),
        NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::RightMouseDown, &right_clicks),
    ];
    remote::listen(focal_core::remote::socket_path(), run_remote);
    let tick = RcBlock::new(|_t: NonNull<NSTimer>| {
        with(Controller::tick);
    });
    let _timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(TICK, true, &tick) };
    with(Controller::request_observation);
    app.run();
}

/// The display preferences that change what Focal can draw (ADR-032):
/// Reduce Transparency and Increase Contrast in System Settings ›
/// Accessibility › Display.
fn display_environment() -> Environment {
    let ws = NSWorkspace::sharedWorkspace();
    Environment {
        dark: MainThreadMarker::new().is_some_and(|mtm| {
            let appearance = NSApplication::sharedApplication(mtm).effectiveAppearance();
            let names = NSArray::from_slice(&[unsafe { NSAppearanceNameAqua }, unsafe { NSAppearanceNameDarkAqua }]);
            appearance.bestMatchFromAppearancesWithNames(&names).is_some_and(|n| &*n == unsafe { NSAppearanceNameDarkAqua })
        }),
        reduce_transparency: ws.accessibilityDisplayShouldReduceTransparency(),
        increase_contrast: ws.accessibilityDisplayShouldIncreaseContrast(),
    }
}
