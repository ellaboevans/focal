//! Focal Settings: a separate process (ADR-033) so the always-running
//! overlay process never loads a UI toolkit. It edits the settings file,
//! which stays the single source of truth; Focal picks changes up within
//! about 200 ms, so the effect previews live behind this window.

#[cfg(target_os = "macos")]
mod mac;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{Color, ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};

use focal_core::color::{PRESETS, parse_tint};
use focal_core::hotkey::parse_hotkey;
use focal_core::settings::{self, ClickAction, DisplayMode, Edge, Effect, Settings, SettingsFile, Texture};

slint::include_modules!();

/// Wait this long after the last change before writing (a slider drag
/// produces many changes).
const SAVE_DELAY: Duration = Duration::from_millis(80);

const SHORTCUTS: [&str; 3] = ["Turn the blur on or off", "Ignore the app in front", "Open Focal Settings"];

struct State {
    file: SettingsFile,
    settings: Settings,
    /// Bundle IDs behind the "Add a running app" menu entries.
    running_ids: Vec<String>,
    recording: Option<usize>,
}

type Shared = Rc<RefCell<State>>;

fn rgb(c: focal_core::color::Rgb) -> Color {
    Color::from_rgb_f32(c.r as f32, c.g as f32, c.b as f32)
}

fn shortcut_text(spec: &str) -> String {
    match parse_hotkey(spec) {
        Ok(Some(hk)) => hk.to_string(),
        Ok(None) => "None".into(),
        Err(_) => format!("Invalid ({spec})"),
    }
}

fn app_name(id: &str) -> String {
    #[cfg(target_os = "macos")]
    if let Some(name) = mac::app_name(id) {
        return name;
    }
    id.rsplit('.').next().unwrap_or(id).to_string()
}

/// Settings → window.
fn show(ui: &SettingsWindow, state: &State) {
    let s = &state.settings;
    ui.set_start_enabled(s.general.start_enabled);
    ui.set_launch_at_login(s.general.launch_at_login);
    ui.set_click_action(match s.general.menu_bar_click {
        ClickAction::Toggle => 0,
        ClickAction::Menu => 1,
    });
    let e = &s.effect;
    ui.set_blur(e.blur as f32);
    ui.set_blur_free(e.blur_free);
    ui.set_tint(e.tint.to_ascii_lowercase().into());
    ui.set_custom_tint(if e.tint.starts_with('#') { e.tint.clone().into() } else { SharedString::new() });
    ui.set_tint_opacity(e.tint_opacity as f32);
    ui.set_monochrome(e.monochrome as f32);
    ui.set_overlay_opacity(e.opacity as f32);
    ui.set_fade_ms(e.fade_ms as f32);
    ui.set_texture_kind(match e.texture {
        Texture::None => 0,
        Texture::Grain => 1,
        Texture::Frost => 2,
        Texture::Mist => 3,
    });
    ui.set_texture_strength(e.texture_strength as f32);
    let g = &s.gradient;
    ui.set_gradient_edge(match g.edge {
        Edge::None => 0,
        Edge::Bottom => 1,
        Edge::Top => 2,
        Edge::Left => 3,
        Edge::Right => 4,
    });
    ui.set_gradient_reach(g.reach as f32);
    ui.set_gradient_softness(g.softness as f32);
    ui.set_shake_toggle(s.gestures.shake_toggle);
    ui.set_shake_peek(s.gestures.shake_peek);
    ui.set_shake_sensitivity(s.gestures.sensitivity as f32);
    ui.set_display_mode(match s.displays.mode {
        DisplayMode::PerScreen => 0,
        DisplayMode::Global => 1,
    });
    let ignored: Vec<IgnoredApp> = s
        .rules
        .ignored_apps
        .iter()
        .map(|id| {
            #[cfg(target_os = "macos")]
            let icon = mac::app_icon(id);
            #[cfg(not(target_os = "macos"))]
            let icon: Option<slint::Image> = None;
            IgnoredApp {
                name: app_name(id).into(),
                id: id.into(),
                has_icon: icon.is_some(),
                icon: icon.unwrap_or_default(),
            }
        })
        .collect();
    ui.set_ignored(ModelRc::new(VecModel::from(ignored)));
    show_shortcuts(ui, state);
}

fn show_shortcuts(ui: &SettingsWindow, state: &State) {
    let h = &state.settings.hotkeys;
    let slots: Vec<ShortcutSlot> = [&h.toggle, &h.ignore_app, &h.settings]
        .into_iter()
        .enumerate()
        .map(|(i, spec)| ShortcutSlot {
            title: SHORTCUTS[i].into(),
            label: shortcut_text(spec).into(),
            recording: state.recording == Some(i),
        })
        .collect();
    ui.set_shortcuts(ModelRc::new(VecModel::from(slots)));
    let mut copy = state.settings.clone();
    let (_, warnings) = copy.validate();
    let warning = warnings.into_iter().filter(|w| w.starts_with("hotkeys.")).collect::<Vec<_>>().join("\n");
    ui.set_shortcut_warning(warning.into());
}

/// Window → settings (everything bound to a control).
fn read(ui: &SettingsWindow, s: &mut Settings) {
    s.general.start_enabled = ui.get_start_enabled();
    s.general.launch_at_login = ui.get_launch_at_login();
    s.general.menu_bar_click = if ui.get_click_action() == 1 { ClickAction::Menu } else { ClickAction::Toggle };
    s.effect.blur = ui.get_blur().round() as i64;
    s.effect.blur_free = ui.get_blur_free();
    s.effect.tint_opacity = ui.get_tint_opacity().round() as i64;
    s.effect.monochrome = ui.get_monochrome().round() as i64;
    s.effect.opacity = ui.get_overlay_opacity().round() as i64;
    // Whole tens of milliseconds: finer steps cannot be seen.
    s.effect.fade_ms = ((ui.get_fade_ms() / 10.0).round() * 10.0) as i64;
    s.effect.texture = [Texture::None, Texture::Grain, Texture::Frost, Texture::Mist]
        .get(ui.get_texture_kind() as usize)
        .copied()
        .unwrap_or(Texture::None);
    s.effect.texture_strength = ui.get_texture_strength().round() as i64;
    s.gradient.edge = [Edge::None, Edge::Bottom, Edge::Top, Edge::Left, Edge::Right]
        .get(ui.get_gradient_edge() as usize)
        .copied()
        .unwrap_or(Edge::None);
    s.gradient.reach = ui.get_gradient_reach().round() as i64;
    s.gradient.softness = ui.get_gradient_softness().round() as i64;
    s.gestures.shake_toggle = ui.get_shake_toggle();
    s.gestures.shake_peek = ui.get_shake_peek();
    s.gestures.sensitivity = ui.get_shake_sensitivity().round() as i64;
    s.displays.mode = if ui.get_display_mode() == 1 { DisplayMode::Global } else { DisplayMode::PerScreen };
}

fn refresh_running(ui: &SettingsWindow, state: &mut State) {
    #[cfg(target_os = "macos")]
    let apps = mac::running_apps();
    #[cfg(not(target_os = "macos"))]
    let apps: Vec<(String, String)> = Vec::new();
    let apps: Vec<(String, String)> =
        apps.into_iter().filter(|(id, _)| !state.settings.is_ignored(id)).collect();
    let mut names: Vec<SharedString> = vec!["Add a running app…".into()];
    names.extend(apps.iter().map(|(_, name)| SharedString::from(name.as_str())));
    state.running_ids = apps.into_iter().map(|(id, _)| id).collect();
    ui.set_running(ModelRc::new(VecModel::from(names)));
    ui.set_running_index(0);
}

fn main() -> Result<(), slint::PlatformError> {
    let file = SettingsFile::new(settings::default_path());
    let (settings, error) = match file.load_or_create().map_err(|e| e.to_string()).and_then(|t| settings::parse(&t)) {
        Ok((s, _, _)) => (s, String::new()),
        Err(e) => (
            Settings::default(),
            format!("The settings file has an error, so the defaults are shown. Changing anything here rewrites the values. ({e})"),
        ),
    };

    let ui = SettingsWindow::new()?;
    #[cfg(target_os = "macos")]
    ui.global::<Theme>().set_accent(rgb(mac::accent()));
    let accent = ui.global::<Theme>().get_accent();
    let mut swatches = vec![Swatch { name: "accent".into(), label: "Accent".into(), color: accent }];
    swatches.extend(PRESETS.iter().map(|(name, hex)| Swatch {
        name: (*name).into(),
        label: name.to_string().into(),
        color: rgb(focal_core::color::Rgb::hex(*hex)),
    }));
    ui.set_swatches(ModelRc::new(VecModel::from(swatches)));
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_settings_path(file.path.display().to_string().into());
    ui.set_log_path(log_path().into());
    ui.set_file_error(error.into());

    let state: Shared = Rc::new(RefCell::new(State { file, settings, running_ids: Vec::new(), recording: None }));
    show(&ui, &state.borrow());
    refresh_running(&ui, &mut state.borrow_mut());

    // Debounced save.
    let save_timer = Rc::new(Timer::default());
    let schedule_save = {
        let state = state.clone();
        let timer = save_timer.clone();
        move || {
            let state = state.clone();
            timer.start(TimerMode::SingleShot, SAVE_DELAY, move || {
                let s = state.borrow();
                if let Err(e) = s.file.write_all(&s.settings) {
                    eprintln!("focal-settings: could not save: {e}");
                }
            });
        }
    };
    let schedule_save = Rc::new(schedule_save);

    ui.on_changed({
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        move || {
            let ui = ui.unwrap();
            read(&ui, &mut state.borrow_mut().settings);
            save();
        }
    });

    ui.on_set_tint({
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        move |text| {
            let ui = ui.unwrap();
            let text = text.trim().to_ascii_lowercase();
            match parse_tint(&text) {
                Ok(_) => {
                    ui.set_tint_error(SharedString::new());
                    ui.set_tint(text.clone().into());
                    ui.set_custom_tint(if text.starts_with('#') { text.clone().into() } else { SharedString::new() });
                    let mut st = state.borrow_mut();
                    // Picking a colour with no tint strength would show nothing.
                    if st.settings.effect.tint_opacity == 0 {
                        st.settings.effect.tint_opacity = 15;
                        ui.set_tint_opacity(15.0);
                    }
                    st.settings.effect.tint = text;
                    drop(st);
                    save();
                }
                Err(_) => ui.set_tint_error("Use the form #rrggbb, for example #4060ff.".into()),
            }
        }
    });

    ui.on_restore_appearance({
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        move || {
            let ui = ui.unwrap();
            {
                // The texture lives on its own page, with its own reset.
                let e = &mut state.borrow_mut().settings.effect;
                *e = Effect { texture: e.texture, texture_strength: e.texture_strength, ..Effect::default() };
            }
            show(&ui, &state.borrow());
            save();
        }
    });

    ui.on_restore_shape({
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        move || {
            let ui = ui.unwrap();
            {
                let s = &mut state.borrow_mut().settings;
                let d = Effect::default();
                s.gradient = Default::default();
                s.effect.texture = d.texture;
                s.effect.texture_strength = d.texture_strength;
            }
            show(&ui, &state.borrow());
            save();
        }
    });

    ui.on_remove_ignored({
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        move |i| {
            let ui = ui.unwrap();
            let mut st = state.borrow_mut();
            if (i as usize) < st.settings.rules.ignored_apps.len() {
                st.settings.rules.ignored_apps.remove(i as usize);
            }
            show(&ui, &st);
            refresh_running(&ui, &mut st);
            drop(st);
            save();
        }
    });

    let add_app = {
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        Rc::new(move |id: String| {
            let ui = ui.unwrap();
            let mut st = state.borrow_mut();
            if !st.settings.is_ignored(&id) {
                st.settings.rules.ignored_apps.push(id);
            }
            show(&ui, &st);
            refresh_running(&ui, &mut st);
            drop(st);
            save();
        })
    };

    ui.on_add_running({
        let (state, add) = (state.clone(), add_app.clone());
        move |i| {
            let id = state.borrow().running_ids.get(i as usize).cloned();
            if let Some(id) = id {
                add(id);
            }
        }
    });

    ui.on_choose_app({
        let add = add_app.clone();
        move || {
            #[cfg(target_os = "macos")]
            if let Some(id) = mac::choose_app() {
                add(id);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = &add;
        }
    });

    ui.on_record_shortcut({
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        move |i| {
            let i = i as usize;
            if state.borrow().recording.is_some() {
                return;
            }
            state.borrow_mut().recording = Some(i);
            show_shortcuts(&ui.unwrap(), &state.borrow());
            #[cfg(target_os = "macos")]
            {
                let (ui, state, save) = (ui.clone(), state.clone(), save.clone());
                mac::record_hotkey(move |result| {
                    let ui = ui.unwrap();
                    let mut st = state.borrow_mut();
                    st.recording = None;
                    if let Some(hk) = result {
                        let spec = hk.spec();
                        let h = &mut st.settings.hotkeys;
                        *[&mut h.toggle, &mut h.ignore_app, &mut h.settings][i] = spec;
                        drop(st);
                        save();
                        st = state.borrow_mut();
                    }
                    show_shortcuts(&ui, &st);
                });
            }
            #[cfg(not(target_os = "macos"))]
            let _ = &save;
        }
    });

    ui.on_clear_shortcut({
        let (ui, state, save) = (ui.as_weak(), state.clone(), schedule_save.clone());
        move |i| {
            let mut st = state.borrow_mut();
            let h = &mut st.settings.hotkeys;
            if let Some(slot) = [&mut h.toggle, &mut h.ignore_app, &mut h.settings].into_iter().nth(i as usize) {
                slot.clear();
            }
            show_shortcuts(&ui.unwrap(), &st);
            drop(st);
            save();
        }
    });

    ui.on_edit_settings({
        let state = state.clone();
        move || {
            let path = state.borrow().file.path.clone();
            let _ = std::process::Command::new("/usr/bin/open").arg("-t").arg(path).spawn();
        }
    });
    ui.on_reveal_settings({
        let state = state.clone();
        move || {
            let path = state.borrow().file.path.clone();
            reveal(path);
        }
    });
    ui.on_reveal_log(move || reveal(log_path()));

    // Follow edits made elsewhere (the Ignore hotkey, a text editor).
    let rx = state.borrow().file.watch();
    let follow = Timer::default();
    follow.start(TimerMode::Repeated, Duration::from_millis(250), {
        let (ui, state) = (ui.as_weak(), state.clone());
        move || {
            let Some(text) = rx.try_iter().last() else { return };
            let Ok((parsed, _, _)) = settings::parse(&text) else { return };
            let ui = ui.unwrap();
            let mut st = state.borrow_mut();
            if parsed != st.settings {
                st.settings = parsed;
                show(&ui, &st);
                refresh_running(&ui, &mut st);
            }
            ui.set_file_error(SharedString::new());
        }
    });

    #[cfg(target_os = "macos")]
    mac::bring_to_front();
    // Development aid: capture every page of this window, then quit.
    #[cfg(target_os = "macos")]
    let _shots = std::env::var("FOCAL_SETTINGS_SHOT").ok().map(|dir| screenshot_pages(&ui, dir));
    ui.run()
}

#[cfg(target_os = "macos")]
fn screenshot_pages(ui: &SettingsWindow, dir: String) -> Timer {
    let step = std::cell::Cell::new(0);
    let timer = Timer::default();
    let ui = ui.as_weak();
    timer.start(TimerMode::Repeated, Duration::from_millis(700), move || {
        let ui = ui.unwrap();
        let n = step.get();
        step.set(n + 1);
        // Even steps switch page, odd steps capture it once it has drawn.
        let page = n / 2;
        if page > 7 {
            let _ = slint::quit_event_loop();
            return;
        }
        if n % 2 == 0 {
            ui.set_page(page);
        } else if let Some(num) = mac::own_window_number() {
            let _ = std::process::Command::new("/usr/sbin/screencapture")
                .args(["-x", "-o", &format!("-l{num}"), &format!("{dir}/page-{page}.png")])
                .status();
        }
    });
    timer
}

/// Must match `log_path` in the `focal` binary (src/logger.rs).
fn log_path() -> String {
    if cfg!(windows) {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        return format!("{local}\\Focal\\focal.log");
    }
    let home = std::env::var("HOME").unwrap_or_default();
    format!("{home}/Library/Logs/Focal/focal.log")
}

/// Shows `path` selected in Finder or File Explorer.
fn reveal(path: impl AsRef<std::ffi::OsStr>) {
    let path = path.as_ref();
    let _ = if cfg!(windows) {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path);
        std::process::Command::new("explorer").arg(arg).spawn()
    } else {
        std::process::Command::new("/usr/bin/open").arg("-R").arg(path).spawn()
    };
}
