//! How the state is reported: the one-line description (menu, tooltip)
//! and the command line's `focal status` JSON. Every platform shows the
//! same text and the same JSON contract.

use serde_json::{Value, json};

use crate::engine::Status;
use crate::plan::{Bypass, Capture, Privacy};
use crate::platform;
use crate::settings::{Settings, corner_name, reveal_name};
use crate::command::Suspension;

/// Status text for the first menu line and the tooltip.
pub fn describe(status: &Status) -> String {
    if status.locked {
        return "Locked to a window".into();
    }
    if status.curtain_by_guard {
        return format!("Everything is hidden: {}", crate::onlooker::NOTE.to_lowercase());
    }
    if status.curtain {
        return "Everything is hidden".into();
    }
    // Presenter Mode says so, and what the blur is doing: paused while
    // sharing (an ignored app in front, say) is worth seeing.
    if status.presenting {
        return format!("Presenting · {}", blur_state(status));
    }
    // A focus session says how long is left, whatever the blur is doing
    // for the app in front (ADR-043).
    if let Some(f) = status.focus {
        return crate::focus::label(f.minutes_left);
    }
    blur_state(status)
}

/// What the blur is doing.
fn blur_state(status: &Status) -> String {
    if !status.enabled {
        return "Blur is off".into();
    }
    if let Some(s) = status.suspended.first() {
        return match s {
            Suspension::DisplayRebuild => "Paused: displays are changing",
            Suspension::Sleep => "Paused: asleep",
            Suspension::SessionInactive => "Paused: session inactive",
            Suspension::Peek => "Peeking behind the blur",
            Suspension::FileDrag => "Paused: dragging a file",
            Suspension::CornerPeek => "Peeking: move out of the corner to blur again",
            Suspension::MissionControl => "Paused: Mission Control is open",
        }
        .into();
    }
    match &status.bypass {
        None if status.blur_unavailable => format!("Tint is on: {} stops the blur", platform::NO_TRANSPARENCY_SETTING),
        None => "Blur is on".into(),
        Some(Bypass::IgnoredApp(_)) => format!("Paused: {} is ignored", app_name(status)),
        Some(Bypass::NoFocusedWindow) => format!("Paused: {} has no window", app_name(status)),
        Some(Bypass::NoFrontmostApp) => "Paused: no app in front".into(),
        Some(Bypass::Desktop) => "Paused: showing the desktop".into(),
        Some(Bypass::NoScreenChosen) => "Paused: no connected screen is chosen to blur".into(),
    }
}

fn app_name(status: &Status) -> String {
    status
        .frontmost
        .as_ref()
        .and_then(|a| a.name.clone().or_else(|| a.id.clone()))
        .unwrap_or_else(|| "this app".into())
}

/// The words of the menu-bar (tray) menu for this state. The adapter adds
/// the toggle's hotkey its own way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuText {
    /// "Turn Blur Off" or "Turn Blur On".
    pub toggle: String,
    /// Not while presenting: the blur stays on until Presenter Mode is off.
    pub toggle_enabled: bool,
    pub ignore: String,
    pub ignore_enabled: bool,
    pub pin: String,
    pub pin_enabled: bool,
    pub unpin_all: String,
    pub unpin_all_enabled: bool,
    /// "Hide Everything", or "Show Everything" while the curtain is up.
    pub curtain: String,
    /// Not during a guest lock: the lock covers what it should already.
    pub curtain_enabled: bool,
    /// "Presenter Mode", ticked while it is on.
    pub presenter: String,
    pub presenter_on: bool,
    /// Not during a guest lock, which holds every settings change.
    pub presenter_enabled: bool,
    /// "Hide Part of This Window": there is an app in front to draw over.
    /// Not during a guest lock (boxes are settings, which it holds), nor
    /// under the curtain (the window to draw over is covered).
    pub hide_part_enabled: bool,
    /// During a focus session: "Focusing · 18 min left", shown with End
    /// Session under it instead of "Focus for". `None`: no session.
    pub focusing: Option<String>,
    /// "Focus for": not during a guest lock or while presenting.
    pub focus_enabled: bool,
}

pub fn menu_text(status: &Status) -> MenuText {
    let front = status.frontmost.as_ref();
    // From the list, not from the blur: while presenting, an ignored app
    // in front is blurred around all the same.
    let ignored = status.front_ignored;
    let ignore = match front.and_then(|a| a.name.clone().or_else(|| a.id.clone())) {
        Some(name) if ignored => format!("Stop Ignoring “{name}”"),
        Some(name) => format!("Ignore “{name}”"),
        None => "Ignore App".into(),
    };
    // Pinned windows stay sharp whichever app is in front.
    let pin = match front.and_then(|a| a.name.clone()) {
        Some(name) if status.focused_pinned => format!("Unpin This “{name}” Window"),
        Some(name) => format!("Pin This “{name}” Window"),
        None if status.focused_pinned => "Unpin This Window".into(),
        None => "Pin This Window".into(),
    };
    let unpin_all = match status.pins {
        0 | 1 => "Unpin All Windows".to_string(),
        n => format!("Unpin All {n} Windows"),
    };
    MenuText {
        toggle: if status.enabled { "Turn Blur Off" } else { "Turn Blur On" }.into(),
        toggle_enabled: !status.presenting,
        ignore,
        ignore_enabled: front.is_some_and(|a| a.id.is_some()),
        pin,
        pin_enabled: front.is_some() && status.bypass.is_none(),
        unpin_all,
        unpin_all_enabled: status.pins > 0,
        curtain: if status.curtain { "Show Everything" } else { "Hide Everything" }.into(),
        curtain_enabled: !status.locked,
        presenter: "Presenter Mode".into(),
        presenter_on: status.presenting,
        presenter_enabled: !status.locked,
        hide_part_enabled: front.is_some_and(|a| a.id.is_some()) && !status.locked && !status.curtain,
        focusing: status.focus.map(|f| crate::focus::label(f.minutes_left)),
        focus_enabled: !status.locked && !status.presenting,
    }
}

/// The icon's tooltip: the state, and the hotkey that toggles it.
pub fn tooltip(status: &Status, toggle_hint: Option<&str>) -> String {
    if status.locked {
        return "Focal: Locked to a window. Click to unlock.".into();
    }
    if status.curtain {
        return format!("Focal: {}", describe(status));
    }
    let text = describe(status);
    match toggle_hint {
        Some(hk) => format!("Focal: {text} ({hk} to toggle)"),
        None => format!("Focal: {text}"),
    }
}

/// The state as `focal status` reports it, with the effect settings in use.
/// Screenshots, recordings and screen shares (ADR-027): the setting, what
/// they get now, and what keeps the blur in them against the setting.
fn captures(capture: Capture, settings: &Settings) -> Value {
    let kept_by = match capture {
        Capture::Kept(Privacy::GuestLock) => Some("guest-lock"),
        Capture::Kept(Privacy::Curtain) => Some("hide-everything"),
        Capture::Kept(Privacy::Presenting) => Some("presenter-mode"),
        Capture::Shown | Capture::Hidden => None,
    };
    json!({
        "show": settings.displays.show_in_captures,
        "blur": if capture.shown() { "shown" } else { "hidden" },
        "kept_by": kept_by,
    })
}

pub fn json(status: &Status, settings: &Settings) -> Value {
    let state = if status.locked {
        "locked"
    } else if !status.enabled {
        "off"
    } else if status.suspended.iter().any(|s| matches!(s, Suspension::Peek | Suspension::CornerPeek)) {
        "peeking"
    } else if !status.suspended.is_empty() || status.bypass.is_some() {
        "paused"
    } else {
        "on"
    };
    let bypass = status.bypass.as_ref().map(|b| match b {
        Bypass::IgnoredApp(_) => "ignored-app",
        Bypass::NoFocusedWindow => "no-focused-window",
        Bypass::NoFrontmostApp => "no-frontmost-app",
        Bypass::Desktop => "desktop",
        Bypass::NoScreenChosen => "no-screen-chosen",
    });
    let suspended: Vec<&str> = status
        .suspended
        .iter()
        .map(|s| match s {
            Suspension::DisplayRebuild => "display-rebuild",
            Suspension::Sleep => "sleep",
            Suspension::SessionInactive => "session-inactive",
            Suspension::Peek => "peek",
            Suspension::FileDrag => "file-drag",
            Suspension::CornerPeek => "corner-peek",
            Suspension::MissionControl => "mission-control",
        })
        .collect();
    let frontmost = status.frontmost.as_ref().map(|a| {
        json!({
            "name": a.name,
            "id": a.id,
            "pid": a.pid,
            "ignored": a.id.as_deref().is_some_and(|id| settings.is_ignored(id)),
        })
    });
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "state": state,
        "enabled": status.enabled,
        "description": describe(status),
        "suspended": suspended,
        "bypass": bypass,
        "blur_unavailable": status.blur_unavailable,
        "frontmost": frontmost,
        "effect": settings.effect,
        "gradient": settings.gradient,
        "ignored_apps": settings.rules.ignored_apps,
        "app_wide": settings.rules.app_wide,
        "groups": settings.rules.groups,
        "pinned_windows": status.pins,
        "locked": status.locked,
        "curtain": status.curtain,
        "presenting": status.presenting,
        "focused_pinned": status.focused_pinned,
        "corner_peek": corner_name(settings.gestures.corner_peek),
        "dark_look": settings.general.dark_look,
        "reveal": reveal_name(settings.general.reveal),
        "app_strip": settings.general.app_strip,
        "check_for_updates": settings.general.check_for_updates,
        "phone_remote": settings.general.phone_remote,
        "blur_on": crate::settings::blur_on_name(settings.displays.blur_on),
        "captures": captures(status.capture, settings),
        // The onlooker guard (ADR-044, experimental): whether it is on, and
        // what it is doing. Never how many faces it sees.
        "onlooker_guard": json!({
            "on": settings.experimental.onlooker_guard,
            "state": status.onlooker.name(),
            "paused_seconds": match status.onlooker { crate::onlooker::State::Paused(s) => Some(s.ceil() as u64), _ => None },
            "curtain": status.curtain_by_guard,
        }),
        // A focus session (ADR-043), or null.
        "focus": status.focus.map(|f| json!({
            "minutes": f.minutes,
            "minutes_left": f.minutes_left,
            "seconds_left": f.seconds_left,
        })),
        // The look in use (its values match the settings exactly), and
        // every look, built-in ones first, as `focal looks` lists them.
        "look": status.look,
        "looks": crate::looks::entries(settings, status.look.as_deref()),
        "screens": screens(status, settings),
    })
}

/// The connected screens in reading order, numbered from 1 as `focal
/// screen <n>` counts them, and whether Focal blurs each.
pub fn screens(status: &Status, settings: &Settings) -> Vec<Value> {
    crate::geometry::in_reading_order(&status.displays)
        .into_iter()
        .enumerate()
        .map(|(i, d)| {
            json!({
                "number": i + 1,
                "name": screen_name(d, i),
                "key": d.key,
                "in_use": status.active_display == Some(d.id),
                "blurred": settings.displays.blurs(d, status.active_display),
            })
        })
        .collect()
}

/// What to call screen `i` (from 0, in reading order): its own name, or
/// "Screen 2" when the system gives none.
pub fn screen_name(d: &crate::geometry::Display, i: usize) -> String {
    if d.name.trim().is_empty() { format!("Screen {}", i + 1) } else { d.name.trim().to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::App;

    fn status() -> Status {
        Status {
            enabled: true,
            suspended: Vec::new(),
            bypass: None,
            frontmost: Some(App { id: Some("org.example.Editor".into()), name: Some("Editor".into()), pid: 42 }),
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
            capture: Capture::Shown,
            focus: None,
            onlooker: crate::onlooker::State::Off,
            curtain_by_guard: false,
        }
    }

    #[test]
    fn captures_are_reported_with_the_setting_and_what_keeps_the_blur_in_them() {
        let mut settings = Settings::default();
        let json_of = |capture: Capture, s: &Settings| {
            let mut st = status();
            st.capture = capture;
            json(&st, s)["captures"].clone()
        };
        assert_eq!(json_of(Capture::Shown, &settings), json!({ "show": true, "blur": "shown", "kept_by": null }));
        settings.displays.show_in_captures = false;
        assert_eq!(json_of(Capture::Hidden, &settings), json!({ "show": false, "blur": "hidden", "kept_by": null }));
        for (privacy, name) in [(Privacy::Presenting, "presenter-mode"), (Privacy::Curtain, "hide-everything"), (Privacy::GuestLock, "guest-lock")] {
            assert_eq!(json_of(Capture::Kept(privacy), &settings), json!({ "show": false, "blur": "shown", "kept_by": name }));
        }
    }

    #[test]
    fn describes_each_state() {
        let mut s = status();
        assert_eq!(describe(&s), "Blur is on");
        s.bypass = Some(Bypass::IgnoredApp("org.example.Editor".into()));
        assert_eq!(describe(&s), "Paused: Editor is ignored");
        s.suspended = vec![Suspension::Peek];
        assert_eq!(describe(&s), "Peeking behind the blur", "a suspension comes before a bypass");
        s.enabled = false;
        assert_eq!(describe(&s), "Blur is off");
        let mut s = status();
        s.blur_unavailable = true;
        assert_eq!(describe(&s), format!("Tint is on: {} stops the blur", platform::NO_TRANSPARENCY_SETTING));
        s.frontmost = None;
        s.bypass = Some(Bypass::NoFocusedWindow);
        assert_eq!(describe(&s), "Paused: this app has no window");
    }

    #[test]
    fn menu_names_the_app_in_front() {
        let mut s = status();
        let m = menu_text(&s);
        assert_eq!((m.toggle.as_str(), m.ignore.as_str(), m.pin.as_str()), ("Turn Blur Off", "Ignore “Editor”", "Pin This “Editor” Window"));
        assert!(m.ignore_enabled && m.pin_enabled && !m.unpin_all_enabled);
        s.bypass = Some(Bypass::IgnoredApp("org.example.Editor".into()));
        s.front_ignored = true;
        s.pins = 3;
        s.enabled = false;
        let m = menu_text(&s);
        assert_eq!((m.toggle.as_str(), m.ignore.as_str(), m.unpin_all.as_str()), ("Turn Blur On", "Stop Ignoring “Editor”", "Unpin All 3 Windows"));
        assert!(!m.pin_enabled && m.unpin_all_enabled);
        // Hiding part of the window in front has nothing to do with the
        // blur: an ignored app in front, the blur off, it is still there.
        assert!(m.hide_part_enabled && menu_text(&status()).hide_part_enabled);
        // Not in a guest lock (it holds the settings), under the curtain
        // (the window is covered) or with no app in front.
        for change in [|s: &mut Status| s.locked = true, |s: &mut Status| s.curtain = true, |s: &mut Status| s.frontmost = None] {
            let mut s = status();
            change(&mut s);
            assert!(!menu_text(&s).hide_part_enabled);
        }
        assert_eq!(tooltip(&status(), Some("⌃⌥⌘F")), "Focal: Blur is on (⌃⌥⌘F to toggle)");
    }

    #[test]
    fn json_reports_state_and_settings() {
        let mut settings = Settings::default();
        settings.rules.ignored_apps = vec!["org.example.Editor".into()];
        let mut s = status();
        let v = json(&s, &settings);
        assert_eq!(v["state"], "on");
        assert_eq!(v["description"], "Blur is on");
        assert_eq!(v["frontmost"]["ignored"], true);
        assert_eq!(v["frontmost"]["pid"], 42);
        assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
        assert!(v["effect"]["blur"].is_number());
        s.suspended = vec![Suspension::CornerPeek];
        assert_eq!(json(&s, &settings)["state"], "peeking");
        assert_eq!(json(&s, &settings)["suspended"][0], "corner-peek");
        s.suspended.clear();
        s.bypass = Some(Bypass::Desktop);
        assert_eq!(json(&s, &settings)["state"], "paused");
        assert_eq!(json(&s, &settings)["bypass"], "desktop");
        s.enabled = false;
        assert_eq!(json(&s, &settings)["state"], "off");
        assert_eq!(json(&s, &settings)["locked"], false);
        s.locked = true;
        assert_eq!(json(&s, &settings)["locked"], true);
        assert_eq!(json(&s, &settings)["state"], "locked");
        assert_eq!(describe(&s), "Locked to a window", "said first, whatever the blur is doing");
        assert_eq!(tooltip(&s, Some("⌃⌥⌘F")), "Focal: Locked to a window. Click to unlock.");
    }

    #[test]
    fn looks_are_listed_with_the_one_in_use() {
        let mut settings = Settings::default();
        let mut s = status();
        let v = json(&s, &settings);
        assert_eq!(v["look"], Value::Null);
        assert_eq!(v["looks"], json!([{ "name": "Presenting", "built_in": true, "active": false, "shortcut": null }]), "no saved looks to start with");
        crate::looks::run(&mut settings, &crate::looks::Op::Save("Reading".into())).unwrap();
        crate::looks::run(&mut settings, &crate::looks::Op::Save("Film".into())).unwrap();
        crate::looks::run(&mut settings, &crate::looks::Op::Shortcut("Film".into(), "ctrl+alt+shift+1".into())).unwrap();
        s.look = Some("Film".into());
        let v = json(&s, &settings);
        assert_eq!(v["look"], "Film");
        assert_eq!(v["looks"][1], json!({ "name": "Reading", "built_in": false, "active": false, "shortcut": null }));
        assert_eq!((v["looks"][2]["active"].clone(), v["looks"][2]["shortcut"].is_string()), (true.into(), true));
    }

    #[test]
    fn presenter_mode_is_reported_with_what_the_blur_is_doing() {
        let settings = Settings::default();
        let mut s = status();
        assert_eq!(json(&s, &settings)["presenting"], false);
        let m = menu_text(&s);
        assert_eq!((m.presenter.as_str(), m.presenter_on, m.presenter_enabled), ("Presenter Mode", false, true));
        s.presenting = true;
        let v = json(&s, &settings);
        assert_eq!((v["presenting"].clone(), v["state"].clone()), (true.into(), "on".into()));
        assert_eq!(v["description"], "Presenting · Blur is on");
        assert_eq!(tooltip(&s, Some("⌃⌥⌘F")), "Focal: Presenting · Blur is on (⌃⌥⌘F to toggle)");
        assert!(menu_text(&s).presenter_on);
        assert!(!menu_text(&s).toggle_enabled, "the blur stays on while presenting");
        assert!(menu_text(&status()).toggle_enabled);
        // An ignored app in front is still named as ignored in the menu,
        // though it is blurred around.
        s.front_ignored = true;
        assert_eq!(menu_text(&s).ignore, "Stop Ignoring “Editor”");
        // Paused while presenting is said: the screen isn't covered.
        s.bypass = Some(Bypass::IgnoredApp("org.example.Editor".into()));
        assert_eq!(describe(&s), "Presenting · Paused: Editor is ignored");
        s.curtain = true;
        assert_eq!(describe(&s), "Everything is hidden", "the curtain covers more");
        s.curtain = false;
        s.locked = true;
        assert!(!menu_text(&s).presenter_enabled, "not during a guest lock");
    }

    #[test]
    fn the_curtain_is_reported_and_never_a_lock() {
        let settings = Settings::default();
        let mut s = status();
        assert_eq!(json(&s, &settings)["curtain"], false);
        assert_eq!(menu_text(&s).curtain, "Hide Everything");
        s.curtain = true;
        // The blur's own state is reported as it is, off here.
        s.enabled = false;
        let v = json(&s, &settings);
        assert_eq!((v["curtain"].clone(), v["locked"].clone(), v["state"].clone()), (true.into(), false.into(), "off".into()));
        assert_eq!(v["description"], "Everything is hidden");
        assert_eq!(tooltip(&s, Some("⌃⌥⌘F")), "Focal: Everything is hidden");
        let m = menu_text(&s);
        assert_eq!(m.curtain, "Show Everything");
        assert!(m.curtain_enabled);
        s.locked = true;
        assert!(!menu_text(&s).curtain_enabled, "not offered during a guest lock");
    }
}
