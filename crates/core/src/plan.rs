//! The render planner: a pure function from settings and an observation of
//! the screen to what each display's overlay should do. Placement follows
//! ADR-003 (order directly below a window) and ADR-013 (per-screen/global).

use crate::color::TintColor;
use std::collections::BTreeSet;

use crate::geometry::{DisplayId, Rect, Snapshot, Window, WindowId};
use crate::settings::{DisplayMode, Edge, Resolved, Settings, Texture};

/// Why there is no overlay even though Focal is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bypass {
    /// The frontmost app is on the ignore list.
    IgnoredApp(String),
    /// The frontmost app has no window on screen (e.g. the desktop).
    NoFocusedWindow,
    /// No frontmost app is known yet.
    NoFrontmostApp,
    /// The desktop was clicked and has focus (F24).
    Desktop,
    /// Blur on "Screens I choose", and none of the connected screens is
    /// chosen.
    NoScreenChosen,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayPlan {
    pub display: DisplayId,
    pub visible: bool,
    /// Order the overlay directly below this window. `None`: behind every
    /// window (the display has none), so only the desktop is covered.
    pub below: Option<WindowId>,
    /// Holes for windows under the overlay that stay sharp (app-wide
    /// focus, app groups, pinned windows), as steps to paint bottom to
    /// top. Empty: no holes.
    pub mask: Vec<MaskStep>,
}

/// One step of an overlay's hole mask, painted bottom to top: a window's
/// frame (CoreGraphics coordinates) either cut out of the overlay
/// (`clear`, a window that stays sharp) or filled back in (another app's
/// window above it, which stays blurred). Painting in stacking order gets
/// overlapping windows right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskStep {
    pub frame: Rect,
    pub clear: bool,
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
    /// `None`: blur the whole screen.
    pub gradient: Option<GradientParams>,
    pub texture: Texture,
    /// Opacity of the texture layer, 0–1.
    pub texture_alpha: f64,
}

/// The blur is deepest at `edge` and fades out by `reach` (fractions of
/// the screen measured from that edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientParams {
    /// Never `Edge::None`.
    pub edge: Edge,
    /// 0–1.
    pub reach: f64,
    /// 0–1, a share of `reach`.
    pub softness: f64,
}

impl GradientParams {
    /// Mask stops as (distance from the edge 0–1, alpha 0–1), increasing in
    /// distance. Full strength up to where the soft part starts, then an
    /// eased fall to 0 at `reach`: a straight ramp shows a visible band
    /// where it starts.
    pub fn stops(&self) -> Vec<(f64, f64)> {
        const STEPS: usize = 12;
        let reach = self.reach.clamp(0.0, 1.0);
        let solid = reach * (1.0 - self.softness.clamp(0.0, 1.0));
        let mut stops = vec![(0.0, 1.0), (solid, 1.0)];
        if reach > solid {
            for i in 1..STEPS {
                let t = i as f64 / STEPS as f64;
                stops.push((solid + (reach - solid) * t, 1.0 - t * t * (3.0 - 2.0 * t)));
            }
        }
        stops.push((reach, 0.0));
        stops.push((1.0, 0.0));
        stops
    }

    /// The mask's alpha at distance `d` (0–1) from the edge.
    pub fn alpha_at(&self, d: f64) -> f64 {
        let stops = self.stops();
        let d = d.clamp(0.0, 1.0);
        for w in stops.windows(2) {
            let ((d0, a0), (d1, a1)) = (w[0], w[1]);
            if d <= d1 {
                return if d1 > d0 { a0 + (a1 - a0) * (d - d0) / (d1 - d0) } else { a1 };
            }
        }
        0.0
    }

    /// The share of the full blur radius at distance `d` from the edge, for
    /// a graduated blur (spike S10). Cubic in the mask, because a small
    /// radius already hides detail: with a linear ramp the screen looks
    /// fully blurred a third of the way in.
    pub fn radius_at(&self, d: f64) -> f64 {
        self.alpha_at(d).powi(3)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub overlays: Vec<OverlayPlan>,
    pub effect: EffectParams,
    pub bypass: Option<Bypass>,
    /// The privacy curtain is up (`plan_curtain`): every overlay goes in
    /// front of every window (`below` is `None`), with no holes, and shows
    /// at once, with no fade and no sweep from the pointer.
    pub curtain: bool,
    /// Overlays with no window to go below (`below` is `None`) go in front
    /// of every window, not behind them all: under the curtain, and while
    /// presenting with no window in use (`plan_presenting`).
    pub on_top: bool,
    /// The app in front has no window on screen, which is often a moment
    /// while it launches or switches: the adapter keeps what is on screen
    /// for `controller::NO_WINDOW_GRACE` before drawing this plan.
    pub no_window: bool,
    /// Mission Control is open while presenting or under the curtain: the
    /// adapter covers every display above it, since Mission Control draws
    /// every window, sharp, over the blur. Nothing else changes: the blur
    /// stays as it was underneath, ready for when it closes.
    pub cover_mission_control: bool,
    /// Whether screenshots, recordings and screen shares show the blur
    /// (ADR-027; [`capture`]). The engine sets it; the plans built here
    /// leave it [`Capture::Shown`].
    pub capture: Capture,
}

/// Whether the blur shows in screenshots, recordings and screen shares
/// (ADR-027), and why.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Capture {
    /// They show it, as the setting says: the default, and how Focal
    /// always was. They see what the person at the screen sees.
    #[default]
    Shown,
    /// They see the screen without it, as the setting says.
    Hidden,
    /// The setting says to leave it out, but the blur is keeping the
    /// screen private now, so they show it.
    Kept(Privacy),
}

/// What keeps the blur in captures whatever the setting says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Privacy {
    GuestLock,
    Curtain,
    Presenting,
}

impl Capture {
    /// Whether captures show the blur: the one thing the adapter acts on.
    pub fn shown(self) -> bool {
        self != Capture::Hidden
    }
}

/// The rule for [`Capture`] (ADR-027). `show` is the setting
/// (`displays.show_in_captures`); it decides, except while the blur keeps
/// the screen private, when captures always show it:
/// - **Presenter Mode** is for sharing the screen. Leaving its blur out of
///   the share would show the viewers everything it is there to hide.
/// - **The curtain** (Hide Everything) is for when someone can see the
///   screen. Someone can see a shared screen too.
/// - **A guest lock** covers everything but the locked windows. A guest in
///   a video call in a locked browser can share the screen, and the call
///   shows its own preview of the share: leaving the blur out of it would
///   show the guest, and the call, what the lock covers.
///
/// When more than one is on, the strongest is named: the lock, the
/// curtain, Presenter Mode.
pub fn capture(show: bool, locked: bool, curtain: bool, presenting: bool) -> Capture {
    match (show, locked, curtain, presenting) {
        (true, ..) => Capture::Shown,
        (false, true, ..) => Capture::Kept(Privacy::GuestLock),
        (false, false, true, _) => Capture::Kept(Privacy::Curtain),
        (false, false, false, true) => Capture::Kept(Privacy::Presenting),
        (false, false, false, false) => Capture::Hidden,
    }
}

/// System display preferences that change how the effect can be drawn
/// (ADR-032). The adapter reads them and keeps them current.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Environment {
    /// The system is in dark mode: the dark look applies, if there is one.
    pub dark: bool,
    /// macOS Reduce Transparency (Windows: transparency effects off). The
    /// system then draws blur materials as flat grey, so there is no blur.
    pub reduce_transparency: bool,
    /// Increase Contrast (Windows: a high-contrast theme).
    pub increase_contrast: bool,
}

/// With no blur, a tint at least this strong still sets the focused window
/// apart (about half the strongest tint).
const NO_BLUR_TINT_FLOOR: f64 = 0.3;
/// Increase Contrast: a little tint always, so the focused window's edges
/// stay clear against the blur.
const CONTRAST_TINT_FLOOR: f64 = 0.12;

impl Environment {
    /// Whether the user's blur can't be drawn now (and blur-free stands in).
    pub fn blur_unavailable(&self) -> bool {
        self.reduce_transparency
    }

    /// `effect` as it can be drawn under these preferences.
    pub fn adapt(&self, mut effect: EffectParams) -> EffectParams {
        if self.reduce_transparency {
            effect.blur_free = true;
            effect.tint_alpha = effect.tint_alpha.max(NO_BLUR_TINT_FLOOR);
        }
        if self.increase_contrast {
            effect.tint_alpha = effect.tint_alpha.max(CONTRAST_TINT_FLOOR);
            // Grain and frost blur the line between window and background.
            effect.texture = Texture::None;
            effect.texture_alpha = 0.0;
        }
        effect
    }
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
        gradient: (settings.gradient.edge != Edge::None).then(|| GradientParams {
            edge: settings.gradient.edge,
            reach: settings.gradient.reach.clamp(0, 100) as f64 / 100.0,
            softness: settings.gradient.softness.clamp(0, 100) as f64 / 100.0,
        }),
        texture: e.texture,
        texture_alpha: e.texture_strength.clamp(0, 100) as f64 / 100.0,
    }
}

/// `active`: Focal is on and not suspended. No pinned windows.
pub fn plan(settings: &Settings, resolved: &Resolved, snapshot: &Snapshot, active: bool) -> Plan {
    plan_with_pins(settings, resolved, snapshot, &[], active)
}

/// The plan, with `pins` (windows the user pinned) kept sharp as well.
pub fn plan_with_pins(settings: &Settings, resolved: &Resolved, snapshot: &Snapshot, pins: &[WindowId], active: bool) -> Plan {
    let effect = effect_params(settings, resolved);
    let hidden = |bypass: Option<Bypass>| Plan {
        overlays: snapshot
            .displays
            .iter()
            .map(|d| OverlayPlan { display: d.id, visible: false, below: None, mask: Vec::new() })
            .collect(),
        no_window: bypass == Some(Bypass::NoFocusedWindow),
        effect,
        bypass,
        curtain: false,
        on_top: false,
        cover_mission_control: false,
        capture: Capture::Shown,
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
    if settings.gestures.reveal_desktop && snapshot.desktop_focused() {
        return hidden(Some(Bypass::Desktop));
    }
    let Some(focused) = snapshot.focused_window() else { return hidden(Some(Bypass::NoFocusedWindow)) };
    let focused_display = snapshot.display_of(focused);
    // Which screens to blur ("Blur on"): the others are left alone.
    let screens = &settings.displays;
    if !snapshot.displays.is_empty() && !snapshot.displays.iter().any(|d| screens.blurs(d, focused_display)) {
        return hidden(Some(Bypass::NoScreenChosen));
    }
    // App groups (ADR-015): the apps that share focus with the one in front.
    let mates = snapshot.app_id(focused.pid).map(|id| settings.group_mates(id)).unwrap_or_default();
    let is_mate = |w: &Window| snapshot.app_id(w.pid).is_some_and(|id| mates.iter().any(|m| m.eq_ignore_ascii_case(id)));

    let overlays = snapshot
        .displays
        .iter()
        .map(|d| {
            if !screens.blurs(d, focused_display) {
                return OverlayPlan { display: d.id, visible: false, below: None, mask: Vec::new() };
            }
            let below = match settings.displays.mode {
                DisplayMode::Global => Some(focused.id),
                DisplayMode::PerScreen if focused_display == Some(d.id) => Some(focused.id),
                // Another display: its own front window stays sharp.
                DisplayMode::PerScreen => {
                    snapshot.windows.iter().find(|w| snapshot.display_of(w) == Some(d.id)).map(|w| w.id)
                }
            };
            let filled = below.is_some_and(|id| app_fills_display(snapshot, d, id));
            // Each group mate's front window on this display stays sharp.
            let mut seen = BTreeSet::new();
            let mates_front: BTreeSet<WindowId> = snapshot
                .windows
                .iter()
                .filter(|w| snapshot.display_of(w) == Some(d.id) && is_mate(w) && seen.insert(w.pid))
                .map(|w| w.id)
                .collect();
            let app_wide = settings.rules.app_wide;
            let keep = |w: &Window| {
                pins.contains(&w.id) || mates_front.contains(&w.id) || (app_wide && (w.pid == focused.pid || is_mate(w)))
            };
            let mask = hole_mask(snapshot, d, below, keep);
            OverlayPlan { display: d.id, visible: !filled, below, mask }
        })
        .collect();
    Plan { overlays, effect, bypass: None, curtain: false, on_top: false, no_window: false, cover_mission_control: false, capture: Capture::Shown }
}

/// The plan during a guest lock (ADR-038): the blur on every display,
/// in front of every other window (the adapter keeps it there), with
/// holes at the `locked` windows that show. A window in front of a locked
/// one is filled back in, so a sheet, a new window or another app's
/// window over it is blurred too. With nothing locked (the time limit ran
/// out) everything is blurred. `obstacles` are blurred even inside a hole
/// (the Dock's strip, see `lock::obstacles_on`). `active`: the displays can
/// be drawn on.
pub fn plan_locked(settings: &Settings, resolved: &Resolved, snapshot: &Snapshot, locked: &[WindowId], obstacles: &[Rect], active: bool) -> Plan {
    let effect = effect_params(settings, resolved);
    let overlays = snapshot
        .displays
        .iter()
        .map(|d| {
            let mut mask = if active { hole_mask(snapshot, d, None, |w| locked.contains(&w.id)) } else { Vec::new() };
            // Painted last, on top: filled back in over any hole.
            if !mask.is_empty() {
                let filled = crate::lock::obstacles_on(snapshot, d.frame, locked, obstacles);
                mask.extend(filled.into_iter().map(|frame| MaskStep { frame, clear: false }));
            }
            OverlayPlan { display: d.id, visible: active, below: None, mask }
        })
        .collect();
    Plan { overlays, effect, bypass: None, curtain: false, on_top: false, no_window: false, cover_mission_control: false, capture: Capture::Shown }
}

/// The plan while the privacy curtain is up: the blur on every display,
/// whatever "Blur on" says, in front of every window (the adapter keeps it
/// there), with no holes. The window in front, pinned windows and group
/// mates are covered too, and an ignored app or a clicked desktop changes
/// nothing: it is what a guest lock whose time ran out shows
/// (`plan_locked` with nothing locked). It looks as a lock does
/// (`lock::effect`), strong enough that nothing behind it can be read,
/// and it comes up at once: `fade_ms` is 0. Taking it down is the plan
/// that follows, at its own fade. `active`: the displays can be drawn on.
pub fn plan_curtain(settings: &Settings, resolved: &Resolved, snapshot: &Snapshot, active: bool) -> Plan {
    let mut p = plan_locked(settings, resolved, snapshot, &[], &[], active);
    p.effect = crate::lock::effect(p.effect);
    p.effect.fade_ms = 0;
    p.curtain = true;
    p.on_top = true;
    p
}

/// The plan while Presenter Mode is on (`presenter`): as `plan_with_pins`,
/// but nothing lets the screen behind the blur show.
///
/// - An ignored app in front doesn't pause the blur.
/// - A click on the desktop doesn't clear it.
/// - With no window in use (the app in front has none, or no app is in
///   front: clicking the desktop brings Finder forward, often with no
///   window), every display is covered, in front of every window, where
///   normally the blur would go. `no_window` still says so, so the adapter
///   waits out an app that is only launching or switching.
///
/// "Blur on" and the rest are as the settings say: they are the person's
/// choice, made while presenting.
pub fn plan_presenting(settings: &Settings, resolved: &Resolved, snapshot: &Snapshot, pins: &[WindowId], active: bool) -> Plan {
    let mut safe = settings.clone();
    safe.rules.ignored_apps.clear();
    safe.gestures.reveal_desktop = false;
    let p = plan_with_pins(&safe, resolved, snapshot, pins, active);
    if !active || !matches!(p.bypass, Some(Bypass::NoFocusedWindow | Bypass::NoFrontmostApp)) {
        return p;
    }
    let overlays = snapshot.displays.iter().map(|d| OverlayPlan { display: d.id, visible: true, below: None, mask: Vec::new() }).collect();
    Plan { overlays, effect: p.effect, bypass: None, curtain: false, on_top: true, no_window: p.no_window, cover_mission_control: false, capture: Capture::Shown }
}

/// The plan during a guest lock where the blur sits **under** the locked
/// windows, as the overlay always sits under the window in front (Windows,
/// spike S12): every display's overlay goes directly below the frontmost
/// locked window, with holes for locked windows further down. A window in
/// front of the locked ones is then whole and sharp, as it would be
/// unlocked, and goes wholly under the blur when they come forward again;
/// a dragged locked window needs no hole to follow it.
///
/// `below` is `None` when no locked window is on screen (minimised, on
/// another desktop, or the time limit ran out): the adapter then puts the
/// blur in front of every ordinary window, so everything is covered.
pub fn plan_locked_under(settings: &Settings, resolved: &Resolved, snapshot: &Snapshot, locked: &[WindowId], active: bool) -> Plan {
    let effect = effect_params(settings, resolved);
    let top = snapshot.windows.iter().find(|w| locked.contains(&w.id)).map(|w| w.id);
    let overlays = snapshot
        .displays
        .iter()
        .map(|d| {
            let mask = match top {
                Some(top) if active => hole_mask(snapshot, d, Some(top), |w| locked.contains(&w.id)),
                _ => Vec::new(),
            };
            OverlayPlan { display: d.id, visible: active, below: top, mask }
        })
        .collect();
    Plan { overlays, effect, bypass: None, curtain: false, on_top: false, no_window: false, cover_mission_control: false, capture: Capture::Shown }
}

/// Holes in display `d`'s overlay (which sits below window `below`) for
/// the windows under it that `keep` says stay sharp. From the lowest such
/// window up to the overlay, each window on the display is a step: cut out
/// if it is kept, filled back in if not.
fn hole_mask(snapshot: &Snapshot, d: &crate::geometry::Display, below: Option<WindowId>, keep: impl Fn(&Window) -> bool) -> Vec<MaskStep> {
    // Windows under the overlay, front to back.
    let under = match below {
        Some(id) => match snapshot.windows.iter().position(|w| w.id == id) {
            Some(i) => &snapshot.windows[i + 1..],
            None => return Vec::new(),
        },
        None => &snapshot.windows[..],
    };
    let on_display: Vec<_> = under.iter().filter(|w| w.frame.intersection_area(&d.frame) > 0.0).collect();
    let Some(lowest) = on_display.iter().rposition(|w| keep(w)) else { return Vec::new() };
    on_display[..=lowest].iter().rev().map(|w| MaskStep { frame: w.frame, clear: keep(w) }).collect()
}

/// Whether the app owning window `target` fills display `d`, i.e. is full
/// screen there: going down the display's windows from the front, the app's
/// windows fill the display (together, see `stack_fills`) before any other
/// app's window shows.
/// Then nothing behind it shows, so there is nothing to blur. On macOS a
/// full-screen window also has its own Space, where the overlay cannot go
/// below it: it would end up on top and blur the window itself.
///
/// Not just `target`: a full-screen app can split the screen between
/// windows of its own. Chrome keeps its toolbar as a separate window above
/// the page, and that front one is what Focal keeps sharp.
fn app_fills_display(snapshot: &Snapshot, d: &crate::geometry::Display, target: WindowId) -> bool {
    let Some(pid) = snapshot.windows.iter().find(|w| w.id == target).map(|w| w.pid) else { return false };
    let mut frames = Vec::new();
    for w in snapshot.windows.iter().filter(|w| snapshot.display_of(w) == Some(d.id)) {
        if w.pid != pid {
            return false;
        }
        frames.push(&w.frame);
        if crate::geometry::stack_fills(frames.iter().copied(), &d.frame) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The precedence rule (ADR-027), every case: the setting decides,
    /// except that Presenter Mode, the curtain and a guest lock always keep
    /// the blur in captures, and the strongest of them is named.
    #[test]
    fn captures_follow_the_setting_unless_the_blur_keeps_the_screen_private() {
        use Privacy::{Curtain, GuestLock, Presenting};
        for show in [true, false] {
            for locked in [true, false] {
                for curtain in [true, false] {
                    for presenting in [true, false] {
                        let want = match (show, locked, curtain, presenting) {
                            (true, ..) => Capture::Shown,
                            (false, true, ..) => Capture::Kept(GuestLock),
                            (false, false, true, _) => Capture::Kept(Curtain),
                            (false, false, false, true) => Capture::Kept(Presenting),
                            (false, false, false, false) => Capture::Hidden,
                        };
                        let got = capture(show, locked, curtain, presenting);
                        assert_eq!(got, want, "show {show} locked {locked} curtain {curtain} presenting {presenting}");
                        // Left out only when the setting says so and nothing
                        // keeps the screen private.
                        assert_eq!(got.shown(), show || locked || curtain || presenting);
                    }
                }
            }
        }
        assert_eq!(Capture::default(), Capture::Shown, "captures show the blur unless told otherwise, as before");
    }
    use crate::geometry::{App, Display, Rect, Window};

    fn resolved(s: &mut Settings) -> Resolved {
        s.validate().0
    }

    /// Two displays side by side; windows front to back.
    fn snapshot(front_pid: i32, front_id: &str) -> Snapshot {
        Snapshot {
            displays: vec![
                Display::new(1, Rect::new(0.0, 0.0, 1710.0, 1112.0)),
                Display::new(2, Rect::new(1710.0, 0.0, 1920.0, 1080.0)),
            ],
            windows: vec![
                Window { id: 10, pid: 100, frame: Rect::new(100.0, 100.0, 800.0, 600.0) },   // editor, display 1
                Window { id: 20, pid: 200, frame: Rect::new(1800.0, 100.0, 900.0, 700.0) },  // browser, display 2
                Window { id: 11, pid: 100, frame: Rect::new(1900.0, 200.0, 500.0, 400.0) },  // editor's 2nd window, display 2
                Window { id: 30, pid: 300, frame: Rect::new(200.0, 300.0, 600.0, 500.0) },   // terminal, display 1
            ],
            frontmost: Some(App { pid: front_pid, id: Some(front_id.into()), name: None }),
            desktop_focus: None,
            app_ids: Default::default(),
        }
    }

    #[test]
    fn gradient_stops() {
        let g = |reach, softness| GradientParams { edge: Edge::Bottom, reach, softness }.stops();
        // Hard edge: solid to the reach, then nothing.
        assert_eq!(g(0.5, 0.0), vec![(0.0, 1.0), (0.5, 1.0), (0.5, 0.0), (1.0, 0.0)]);
        let soft = g(0.6, 0.5);
        assert_eq!(soft[1], (0.3, 1.0), "solid for the first half of the reach");
        assert_eq!(soft[soft.len() - 2], (0.6, 0.0));
        assert!(soft.windows(2).all(|w| w[0].0 <= w[1].0 && w[0].1 >= w[1].1), "monotonic: {soft:?}");
        // Gradient off: no params at all.
        let mut s = Settings::default();
        let r = resolved(&mut s);
        assert!(effect_params(&s, &r).gradient.is_none());
        s.gradient.edge = Edge::Top;
        assert_eq!(effect_params(&s, &r).gradient.map(|g| g.edge), Some(Edge::Top));
    }

    #[test]
    fn graduated_radius_follows_the_mask() {
        let g = GradientParams { edge: Edge::Bottom, reach: 0.8, softness: 1.0 };
        assert_eq!((g.alpha_at(0.0), g.radius_at(0.0)), (1.0, 1.0));
        assert_eq!((g.alpha_at(0.8), g.radius_at(0.9)), (0.0, 0.0));
        let mid = g.alpha_at(0.4);
        assert!((mid - 0.5).abs() < 0.02, "eased midpoint {mid}");
        assert!((g.radius_at(0.4) - mid.powi(3)).abs() < 1e-12);
        let samples: Vec<f64> = (0..=20).map(|i| g.radius_at(i as f64 / 20.0)).collect();
        assert!(samples.windows(2).all(|w| w[0] >= w[1]), "never increases away from the edge");
    }

    #[test]
    fn a_full_screen_window_hides_its_displays_overlay() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let mut snap = snapshot(100, "editor");
        // The editor goes full screen on display 1, leaving the notch strip.
        snap.windows[0].frame = Rect::new(0.0, 38.0, 1710.0, 1074.0);
        let p = plan(&s, &r, &snap, true);
        assert_eq!(p.overlays[0], OverlayPlan { display: 1, visible: false, below: Some(10), mask: vec![] });
        assert!(p.overlays[1].visible, "the other display still blurs");
        // A large window that does not fill the display keeps the overlay.
        snap.windows[0].frame = Rect::new(0.0, 38.0, 1710.0, 1000.0);
        assert!(plan(&s, &r, &snap, true).overlays[0].visible);
        // A full-screen browser keeps its toolbar as a separate window above
        // the page: that small window is the front one, and the app still
        // fills the display.
        let mut snap = snapshot(100, "editor");
        snap.windows.insert(0, Window { id: 9, pid: 100, frame: Rect::new(0.0, 38.0, 1710.0, 90.0) });
        snap.windows[1].frame = Rect::new(0.0, 38.0, 1710.0, 1074.0);
        let p = plan(&s, &r, &snap, true);
        assert_eq!(p.overlays[0], OverlayPlan { display: 1, visible: false, below: Some(9), mask: vec![] });
        // Chrome as logged: the toolbar window (1710×149 below the notch
        // strip) and the page below it; neither fills the display alone.
        snap.windows[0].frame = Rect::new(0.0, 38.0, 1710.0, 149.0);
        snap.windows[1].frame = Rect::new(0.0, 187.0, 1710.0, 925.0);
        assert!(!plan(&s, &r, &snap, true).overlays[0].visible, "toolbar + page fill the display");
        // Side by side, the app's two windows cover the display too, but the
        // one not in use must still be blurred.
        snap.windows[0].frame = Rect::new(0.0, 38.0, 855.0, 1074.0);
        snap.windows[1].frame = Rect::new(855.0, 38.0, 855.0, 1074.0);
        assert!(plan(&s, &r, &snap, true).overlays[0].visible, "side by side is not full screen");
        snap.windows[1].frame = Rect::new(0.0, 38.0, 1710.0, 1074.0);
        // But another app's window in between means it is not full screen.
        snap.windows.insert(1, Window { id: 40, pid: 400, frame: Rect::new(100.0, 300.0, 300.0, 300.0) });
        assert!(plan(&s, &r, &snap, true).overlays[0].visible);
        // Global mode: a full-screen window on another display is not the
        // focused one, so it still gets blurred.
        s.displays.mode = DisplayMode::Global;
        let mut snap = snapshot(200, "browser");
        snap.windows[0].frame = Rect::new(0.0, 0.0, 1710.0, 1112.0);
        let p = plan(&s, &r, &snap, true);
        assert!(p.overlays.iter().all(|o| o.visible));
    }

    #[test]
    fn per_screen_keeps_each_displays_front_window() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(100, "com.example.editor"), true);
        assert_eq!(p.bypass, None);
        assert_eq!(p.overlays, vec![
            OverlayPlan { display: 1, visible: true, below: Some(10), mask: vec![] },
            OverlayPlan { display: 2, visible: true, below: Some(20), mask: vec![] },
        ]);
    }

    /// `snapshot`, with keys on its two screens.
    fn keyed(front_pid: i32, front_id: &str) -> Snapshot {
        let mut snap = snapshot(front_pid, front_id);
        snap.displays[0].key = "builtin".into();
        snap.displays[1].key = "10ac-a0c4-1".into();
        snap
    }

    #[test]
    fn blur_on_all_screens_is_the_default() {
        assert_eq!(Settings::default().displays.blur_on, crate::settings::BlurOn::All);
        let mut s = Settings::default();
        let r = resolved(&mut s);
        assert!(plan(&s, &r, &keyed(100, "com.example.editor"), true).overlays.iter().all(|o| o.visible));
    }

    #[test]
    fn blur_on_the_screen_in_use_leaves_the_others_alone() {
        let mut s = Settings::default();
        s.displays.blur_on = crate::settings::BlurOn::Active;
        let r = resolved(&mut s);
        // The editor is in front on screen 1.
        let p = plan(&s, &r, &keyed(100, "com.example.editor"), true);
        assert_eq!(p.bypass, None);
        assert_eq!(p.overlays.iter().map(|o| o.visible).collect::<Vec<_>>(), [true, false]);
        // The browser is in front on screen 2: the blur follows it.
        let p = plan(&s, &r, &keyed(200, "com.example.browser"), true);
        assert_eq!(p.overlays.iter().map(|o| o.visible).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn blur_on_chosen_screens_only() {
        let mut s = Settings::default();
        s.displays.blur_on = crate::settings::BlurOn::Chosen;
        s.displays.chosen = vec!["10ac-a0c4-1".into(), "unplugged".into()];
        let r = resolved(&mut s);
        let p = plan(&s, &r, &keyed(100, "com.example.editor"), true);
        assert_eq!(p.bypass, None, "screen 2 is chosen, though the window in use is on 1");
        assert_eq!(p.overlays.iter().map(|o| o.visible).collect::<Vec<_>>(), [false, true]);
        assert_eq!(p.overlays[1].below, Some(20), "screen 2 keeps its own front window sharp");
        // None of the connected screens chosen: paused, and it says why.
        s.displays.chosen = vec!["unplugged".into()];
        let p = plan(&s, &r, &keyed(100, "com.example.editor"), true);
        assert_eq!(p.bypass, Some(Bypass::NoScreenChosen));
        assert!(p.overlays.iter().all(|o| !o.visible));
        // A screen with no key can't be chosen.
        s.displays.chosen = vec![String::new()];
        let p = plan(&s, &r, &snapshot(100, "com.example.editor"), true);
        assert_eq!(p.bypass, Some(Bypass::NoScreenChosen));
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
    fn app_wide_focus_cuts_holes_for_the_apps_other_windows() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let mut snap = snapshot(100, "com.example.editor");
        // The editor's third window, on display 1 under the terminal.
        snap.windows.push(Window { id: 12, pid: 100, frame: Rect::new(300.0, 400.0, 700.0, 500.0) });
        let p = plan(&s, &r, &snap, true);
        assert!(p.overlays.iter().all(|o| o.mask.is_empty()), "off by default");

        s.rules.app_wide = true;
        let p = plan(&s, &r, &snap, true);
        let d1 = &p.overlays[0];
        assert_eq!(d1.below, Some(10));
        // Bottom to top: the editor's window 12 cut out, then the terminal
        // (window 30) above it filled back in.
        assert_eq!(
            d1.mask,
            vec![
                MaskStep { frame: Rect::new(300.0, 400.0, 700.0, 500.0), clear: true },
                MaskStep { frame: Rect::new(200.0, 300.0, 600.0, 500.0), clear: false },
            ]
        );
        // Display 2 keeps its own front window (the browser) sharp, and the
        // editor's window under it gets a hole too.
        let d2 = &p.overlays[1];
        assert_eq!(d2.below, Some(20));
        assert_eq!(d2.mask, vec![MaskStep { frame: Rect::new(1900.0, 200.0, 500.0, 400.0), clear: true }]);
    }

    #[test]
    fn app_wide_focus_needs_no_holes_when_the_app_has_one_window() {
        let mut s = Settings::default();
        s.rules.app_wide = true;
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(300, "com.example.terminal"), true);
        assert!(p.overlays.iter().all(|o| o.mask.is_empty()));
    }

    /// The snapshot with each pid's bundle ID known, as the adapter fills it.
    fn with_ids(mut snap: Snapshot) -> Snapshot {
        snap.app_ids = [(100, "com.example.editor"), (200, "com.example.browser"), (300, "com.example.terminal")]
            .into_iter()
            .map(|(pid, id)| (pid, id.to_string()))
            .collect();
        snap
    }

    fn group(apps: &[&str]) -> crate::settings::Group {
        crate::settings::Group { name: "Coding".into(), apps: apps.iter().map(|a| a.to_string()).collect() }
    }

    #[test]
    fn a_group_keeps_its_members_front_windows_sharp() {
        let mut s = Settings::default();
        s.rules.groups.push(group(&["com.example.editor", "com.example.terminal"]));
        let r = resolved(&mut s);
        // The editor in front: the terminal (window 30, under it on
        // display 1) gets a hole.
        let p = plan(&s, &r, &with_ids(snapshot(100, "com.example.editor")), true);
        assert_eq!(p.overlays[0].below, Some(10));
        assert_eq!(p.overlays[0].mask, vec![MaskStep { frame: Rect::new(200.0, 300.0, 600.0, 500.0), clear: true }]);
        // The editor's own other window (11, display 2) stays blurred
        // without app-wide focus.
        assert!(p.overlays[1].mask.is_empty());

        // The browser is in no group: nothing extra stays sharp.
        let p = plan(&s, &r, &with_ids(snapshot(200, "com.example.browser")), true);
        assert!(p.overlays.iter().all(|o| o.mask.is_empty()));

        // Without bundle IDs for other apps' windows, groups can't match them.
        let p = plan(&s, &r, &snapshot(100, "com.example.editor"), true);
        assert!(p.overlays.iter().all(|o| o.mask.is_empty()));
    }

    #[test]
    fn only_each_members_front_window_unless_app_wide() {
        let mut s = Settings::default();
        s.rules.groups.push(group(&["com.example.terminal", "com.example.editor"]));
        let r = resolved(&mut s);
        let mut snap = with_ids(snapshot(300, "com.example.terminal"));
        // Terminal in front on display 1, then the editor's windows 10 and
        // 12 under it.
        snap.windows = vec![
            Window { id: 30, pid: 300, frame: Rect::new(200.0, 300.0, 600.0, 500.0) },
            Window { id: 10, pid: 100, frame: Rect::new(900.0, 100.0, 700.0, 600.0) },
            Window { id: 12, pid: 100, frame: Rect::new(100.0, 100.0, 300.0, 300.0) },
        ];
        let p = plan(&s, &r, &snap, true);
        assert_eq!(p.overlays[0].mask, vec![
            MaskStep { frame: Rect::new(900.0, 100.0, 700.0, 600.0), clear: true },
        ]);
        s.rules.app_wide = true;
        let p = plan(&s, &r, &snap, true);
        assert_eq!(p.overlays[0].mask, vec![
            MaskStep { frame: Rect::new(100.0, 100.0, 300.0, 300.0), clear: true },
            MaskStep { frame: Rect::new(900.0, 100.0, 700.0, 600.0), clear: true },
        ]);
    }

    #[test]
    fn pinned_windows_stay_sharp_whatever_is_in_front() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let snap = snapshot(100, "com.example.editor");
        // Pin the terminal's window 30 (display 1, under the editor) and the
        // editor's second window 11 (display 2, under the browser).
        let p = plan_with_pins(&s, &r, &snap, &[30, 11], true);
        assert_eq!(p.overlays[0].mask, vec![MaskStep { frame: Rect::new(200.0, 300.0, 600.0, 500.0), clear: true }]);
        assert_eq!(p.overlays[1].mask, vec![MaskStep { frame: Rect::new(1900.0, 200.0, 500.0, 400.0), clear: true }]);
        // A pinned window in front needs no hole: it is above the overlay.
        assert!(plan_with_pins(&s, &r, &snap, &[10], true).overlays.iter().all(|o| o.mask.is_empty()));
    }

    #[test]
    fn a_clicked_desktop_clears_the_blur_until_a_window_has_focus() {
        let mut s = Settings::default();
        s.rules.ignored_apps.clear();
        let r = resolved(&mut s);
        // The terminal (pid 300) owns the desktop here; its window 30 was
        // its front window when the desktop was clicked.
        let mut snap = snapshot(300, "com.apple.finder");
        snap.desktop_focus = Some(crate::desktop::DesktopFocus::new(300, Some(30), 0.0));
        let p = plan(&s, &r, &snap, true);
        assert_eq!(p.bypass, Some(Bypass::Desktop));
        assert!(p.overlays.iter().all(|o| !o.visible));
        // Turned off in settings: the front window stays sharp as usual.
        s.gestures.reveal_desktop = false;
        assert_eq!(plan(&s, &r, &snap, true).bypass, None);
        // Another app in front: the desktop no longer has focus.
        s.gestures.reveal_desktop = true;
        snap.frontmost = Some(App { pid: 100, id: Some("com.example.editor".into()), name: None });
        assert_eq!(plan(&s, &r, &snap, true).bypass, None);
    }

    #[test]
    fn display_without_windows_covers_only_the_desktop() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let mut snap = snapshot(100, "com.example.editor");
        snap.windows.retain(|w| w.id == 10 || w.id == 30);
        let p = plan(&s, &r, &snap, true);
        assert_eq!(p.overlays[1], OverlayPlan { display: 2, visible: true, below: None, mask: vec![] });
    }

    #[test]
    fn ignored_app_hides_everything() {
        let mut s = Settings::default();
        // An ignored app of the user's: Linux ignores none by default.
        let ignored = "com.example.ignored";
        s.rules.ignored_apps.push(ignored.into());
        let r = resolved(&mut s);
        let p = plan(&s, &r, &snapshot(300, ignored), true);
        assert_eq!(p.bypass, Some(Bypass::IgnoredApp(ignored.into())));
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
    fn the_curtain_covers_every_display_and_every_window() {
        let mut s = Settings::default();
        // Everything that normally leaves something sharp or unblurred.
        s.rules.app_wide = true;
        s.rules.groups.push(group(&["com.example.editor", "com.example.terminal"]));
        s.displays.blur_on = crate::settings::BlurOn::Chosen;
        s.displays.chosen = vec!["unplugged".into()];
        s.gradient.edge = Edge::Top;
        s.effect.opacity = 30;
        s.effect.blur_free = true;
        s.effect.fade_ms = 500;
        let r = resolved(&mut s);
        let mut snap = with_ids(keyed(100, "com.example.editor"));
        snap.desktop_focus = Some(crate::desktop::DesktopFocus::new(100, Some(10), 0.0));
        // The editor fills display 1: normally there is nothing to blur there.
        snap.windows[0].frame = Rect::new(0.0, 0.0, 1710.0, 1112.0);
        let p = plan_curtain(&s, &r, &snap, true);
        assert!(p.curtain);
        assert_eq!(p.bypass, None);
        assert_eq!(p.overlays, vec![
            OverlayPlan { display: 1, visible: true, below: None, mask: vec![] },
            OverlayPlan { display: 2, visible: true, below: None, mask: vec![] },
        ], "every display, in front of everything, no holes");
        let e = p.effect;
        assert!(e.gradient.is_none() && e.opacity == 1.0 && !e.blur_free, "nothing behind it can be read");
        assert_eq!(e.fade_ms, 0, "up at once");
        // An ignored app in front changes nothing.
        s.rules.ignored_apps.push("com.example.editor".into());
        assert!(plan_curtain(&s, &r, &snap, true).overlays.iter().all(|o| o.visible));
        // Asleep: nothing to draw on.
        assert!(plan_curtain(&s, &r, &snap, false).overlays.iter().all(|o| !o.visible));
        assert!(!plan(&s, &r, &snap, true).curtain, "only the curtain's plan says so");
    }

    #[test]
    fn presenting_never_lets_the_screen_behind_the_blur_show() {
        let mut s = Settings::default();
        s.rules.ignored_apps.push("com.example.editor".into());
        let r = resolved(&mut s);
        let snap = snapshot(100, "com.example.editor");
        // Normally the ignored editor in front pauses the blur.
        assert_eq!(plan(&s, &r, &snap, true).bypass, Some(Bypass::IgnoredApp("com.example.editor".into())));
        let p = plan_presenting(&s, &r, &snap, &[], true);
        assert_eq!(p.bypass, None);
        assert_eq!(p.overlays, plan(&Settings::default(), &r, &snap, true).overlays, "blurred as if it weren't ignored");
        assert!(!p.on_top && !p.no_window);
        assert_eq!(s.rules.ignored_apps.last().map(String::as_str), Some("com.example.editor"), "the list itself is left alone");

        // The desktop clicked, with Finder (pid 300) in front: no window in use.
        let mut desk = snapshot(300, "com.apple.finder");
        desk.windows.retain(|w| w.pid != 300);
        desk.desktop_focus = Some(crate::desktop::DesktopFocus::new(300, None, 0.0));
        // Normally the blur clears: Finder is ignored (on the Mac, by
        // default), or the desktop click clears it.
        assert!(plan(&s, &r, &desk, true).overlays.iter().all(|o| !o.visible), "normally: the blur clears");
        let mut no_desk_click = s.clone();
        no_desk_click.gestures.reveal_desktop = false;
        assert!(plan(&no_desk_click, &r, &desk, true).overlays.iter().all(|o| !o.visible), "and even without the desktop click: no window, no blur");
        let p = plan_presenting(&s, &r, &desk, &[], true);
        assert_eq!(p.bypass, None);
        assert!(p.on_top && p.no_window, "in front of everything, after the usual wait for a window");
        assert_eq!(p.overlays, vec![
            OverlayPlan { display: 1, visible: true, below: None, mask: vec![] },
            OverlayPlan { display: 2, visible: true, below: None, mask: vec![] },
        ]);

        // No app in front at all: covered at once.
        let mut nobody = snap.clone();
        nobody.frontmost = None;
        let p = plan_presenting(&s, &r, &nobody, &[], true);
        assert!(p.on_top && !p.no_window && p.overlays.iter().all(|o| o.visible && o.below.is_none()));

        // Asleep or displays changing: nothing to draw on, as always.
        assert!(plan_presenting(&s, &r, &desk, &[], false).overlays.iter().all(|o| !o.visible));
        // What the person chose while presenting still counts.
        let mut chosen = s.clone();
        chosen.displays.blur_on = crate::settings::BlurOn::Chosen;
        chosen.displays.chosen = vec!["unplugged".into()];
        assert_eq!(plan_presenting(&chosen, &r, &keyed(100, "x"), &[], true).bypass, Some(Bypass::NoScreenChosen));
    }

    #[test]
    fn only_the_curtain_and_a_window_less_present_go_on_top() {
        let mut s = Settings::default();
        let r = resolved(&mut s);
        let snap = snapshot(100, "com.example.editor");
        assert!(!plan(&s, &r, &snap, true).on_top);
        assert!(plan_curtain(&s, &r, &snap, true).on_top);
        assert!(!plan_locked(&s, &r, &snap, &[10], &[], true).on_top, "a lock keeps its own placement");
        assert!(plan(&s, &r, &snapshot(999, "com.example.windowless"), true).no_window);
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

    #[test]
    fn environment_adapts_the_effect() {
        let mut s = Settings::default();
        s.effect.texture = Texture::Grain;
        s.effect.tint_opacity = 0;
        let r = resolved(&mut s);
        let base = effect_params(&s, &r);
        assert_eq!(Environment::default().adapt(base), base, "no preferences, no change");

        let reduced = Environment { reduce_transparency: true, ..Default::default() };
        let e = reduced.adapt(base);
        assert!(e.blur_free, "no blur can be drawn");
        assert!(e.tint_alpha >= NO_BLUR_TINT_FLOOR, "a tint still marks the focused window");
        assert!(reduced.blur_unavailable());

        let contrast = Environment { increase_contrast: true, ..Default::default() };
        let e = contrast.adapt(base);
        assert!(!e.blur_free);
        assert!(e.tint_alpha >= CONTRAST_TINT_FLOOR);
        assert_eq!((e.texture, e.texture_alpha), (Texture::None, 0.0));
        assert!(!contrast.blur_unavailable());
    }
}
