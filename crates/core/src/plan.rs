//! The render planner: a pure function from settings and an observation of
//! the screen to what each display's overlay should do. Placement follows
//! ADR-003 (order directly below a window) and ADR-013 (per-screen/global).

use crate::color::TintColor;
use crate::geometry::{DisplayId, Snapshot, WindowId};
use crate::settings::{DisplayMode, Resolved, Settings};

/// Why there is no overlay even though Focal is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bypass {
    /// The frontmost app is on the ignore list.
    IgnoredApp(String),
    /// The frontmost app has no window on screen (e.g. the desktop).
    NoFocusedWindow,
    /// No frontmost app is known yet.
    NoFrontmostApp,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayPlan {
    pub display: DisplayId,
    pub visible: bool,
    /// Order the overlay directly below this window. `None`: behind every
    /// window (the display has none), so only the desktop is covered.
    pub below: Option<WindowId>,
}

/// Engine-level effect values (ADR-014). The same numbers drive every platform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectParams {
    pub blur_free: bool,
    /// Blur radius in points, 0.5–80 (never 0, ADR-004).
    pub blur_radius: f64,
    /// 0 = keep colour, 1 = greyscale.
    pub desaturate: f64,
    pub tint: TintColor,
    /// Alpha of the tint layer, 0–0.6.
    pub tint_alpha: f64,
    /// Overall overlay opacity, 0–1.
    pub opacity: f64,
    pub fade_ms: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub overlays: Vec<OverlayPlan>,
    pub effect: EffectParams,
    pub bypass: Option<Bypass>,
}

pub const MIN_RADIUS: f64 = 0.5;
pub const MAX_RADIUS: f64 = 80.0;
const MAX_TINT_ALPHA: f64 = 0.6;

/// Blur 0–100 → radius, quadratic so low values get fine control.
pub fn blur_radius(blur: i64) -> f64 {
    let t = blur.clamp(0, 100) as f64 / 100.0;
    MIN_RADIUS + (MAX_RADIUS - MIN_RADIUS) * t * t
}

pub fn effect_params(settings: &Settings, resolved: &Resolved) -> EffectParams {
    let e = &settings.effect;
    EffectParams {
        blur_free: e.blur_free,
        blur_radius: blur_radius(e.blur),
        desaturate: e.monochrome.clamp(0, 100) as f64 / 100.0,
        tint: resolved.tint,
        tint_alpha: e.tint_opacity.clamp(0, 100) as f64 / 100.0 * MAX_TINT_ALPHA,
        opacity: e.opacity.clamp(0, 100) as f64 / 100.0,
        fade_ms: e.fade_ms.clamp(0, 1000) as u32,
    }
}

/// `active`: Focal is on and not suspended.
pub fn plan(settings: &Settings, resolved: &Resolved, snapshot: &Snapshot, active: bool) -> Plan {
    let effect = effect_params(settings, resolved);
    let hidden = |bypass: Option<Bypass>| Plan {
        overlays: snapshot.displays.iter().map(|d| OverlayPlan { display: d.id, visible: false, below: None }).collect(),
        effect,
        bypass,
    };
    if !active {
        return hidden(None);
    }
    let Some(front) = &snapshot.frontmost else { return hidden(Some(Bypass::NoFrontmostApp)) };
    if let Some(id) = &front.id
        && settings.is_ignored(id)
    {
        return hidden(Some(Bypass::IgnoredApp(id.clone())));
    }
    let Some(focused) = snapshot.focused_window() else { return hidden(Some(Bypass::NoFocusedWindow)) };
    let focused_display = snapshot.display_of(focused);

    let overlays = snapshot
        .displays
        .iter()
        .map(|d| {
            let below = match settings.displays.mode {
                DisplayMode::Global => Some(focused.id),
                DisplayMode::PerScreen if focused_display == Some(d.id) => Some(focused.id),
                // Another display: its own front window stays sharp.
                DisplayMode::PerScreen => {
                    snapshot.windows.iter().find(|w| snapshot.display_of(w) == Some(d.id)).map(|w| w.id)
                }
            };
            OverlayPlan { display: d.id, visible: true, below }
        })
        .collect();
    Plan { overlays, effect, bypass: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{App, Display, Rect, Window};

    fn resolved(s: &mut Settings) -> Resolved {
        s.validate().0
    }

    /// Two displays side by side; windows front to back.
    fn snapshot(front_pid: i32, front_id: &str) -> Snapshot {
        Snapshot {
            displays: vec![
                Display { id: 1, frame: Rect::new(0.0, 0.0, 1710.0, 1112.0) },
                Display { id: 2, frame: Rect::new(1710.0, 0.0, 1920.0, 1080.0) },
            ],
            windows: vec![
                Window { id: 10, pid: 100, frame: Rect::new(100.0, 100.0, 800.0, 600.0) },   // editor, display 1
                Window { id: 20, pid: 200, frame: Rect::new(1800.0, 100.0, 900.0, 700.0) },  // browser, display 2
                Window { id: 11, pid: 100, frame: Rect::new(1900.0, 200.0, 500.0, 400.0) },  // editor's 2nd window, display 2
                Window { id: 30, pid: 300, frame: Rect::new(200.0, 300.0, 600.0, 500.0) },   // terminal, display 1
            ],
            frontmost: Some(App { pid: front_pid, id: Some(front_id.into()), name: None }),
        }
    }

    #[test]
    fn per_screen_keeps_each_displays_front_window() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(100, "com.example.editor"), true);
        assert_eq!(p.bypass, None);
        assert_eq!(p.overlays, vec![
            OverlayPlan { display: 1, visible: true, below: Some(10) },
            OverlayPlan { display: 2, visible: true, below: Some(20) },
        ]);
    }

    #[test]
    fn global_orders_every_display_below_the_focused_window() {
        let mut s = Settings::default();
        s.displays.mode = DisplayMode::Global;
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(200, "com.example.browser"), true);
        assert!(p.overlays.iter().all(|o| o.visible && o.below == Some(20)));
    }

    #[test]
    fn focused_window_on_second_display() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(200, "com.example.browser"), true);
        assert_eq!(p.overlays[1].below, Some(20));
        assert_eq!(p.overlays[0].below, Some(10), "display 1 keeps its own front window");
    }

    #[test]
    fn display_without_windows_covers_only_the_desktop() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let mut snap = snapshot(100, "com.example.editor");
        snap.windows.retain(|w| w.id == 10 || w.id == 30);
        let p = plan(&s, &r, &snap, true);
        assert_eq!(p.overlays[1], OverlayPlan { display: 2, visible: true, below: None });
    }

    #[test]
    fn ignored_app_hides_everything() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(300, "com.apple.finder"), true);
        assert_eq!(p.bypass, Some(Bypass::IgnoredApp("com.apple.finder".into())));
        assert!(p.overlays.iter().all(|o| !o.visible));
    }

    #[test]
    fn app_without_windows_hides_everything() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(999, "com.example.windowless"), true);
        assert_eq!(p.bypass, Some(Bypass::NoFocusedWindow));
        assert!(p.overlays.iter().all(|o| !o.visible));
    }

    #[test]
    fn inactive_hides_without_a_bypass_reason() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(100, "com.example.editor"), false);
        assert_eq!(p.bypass, None);
        assert!(p.overlays.iter().all(|o| !o.visible));
    }

    #[test]
    fn effect_mapping() {
        assert_eq!(blur_radius(0), MIN_RADIUS);
        assert_eq!(blur_radius(100), MAX_RADIUS);
        assert!((blur_radius(50) - (0.5 + 79.5 * 0.25)).abs() < 1e-9);
        let mut s = Settings::default();
        s.effect.tint_opacity = 50;
        s.effect.monochrome = 100;
        let r = resolved(&mut s);
        let e = effect_params(&s, &r);
        assert!((e.tint_alpha - 0.3).abs() < 1e-9);
        assert_eq!(e.desaturate, 1.0);
    }
}
