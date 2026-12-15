//! The app strip (ADR-035): which apps have windows behind the blur, and
//! where on the blur a strip listing them fits. Both are pure functions of
//! the snapshot and the plan, so the adapter only draws.
//!
//! The strip lists apps, not windows. On macOS, telling an app's windows
//! apart needs their titles or pictures (Screen Recording), and raising
//! one of them needs Accessibility; Focal asks for neither (ADR-009).
//! Windows needs no permission to raise a window, so there a click raises
//! the app's front window behind the blur (`StripApp::window`).

use crate::geometry::{DisplayId, Rect, Snapshot, WindowId};
use crate::plan::Plan;

/// Smaller windows are parts of a window (a full-screen browser lists its
/// toolbar as its own strip), not windows to switch to.
const MIN_SIDE: f64 = 120.0;

/// The gap kept between the strip and the display's edges (the menu bar,
/// the Dock), and between the strip and the windows that stay sharp. Small,
/// so the strip fits in the band a large window leaves above or below it.
const EDGE: f64 = 6.0;
const GAP: f64 = 4.0;

/// An app with windows behind the blur.
#[derive(Clone, Debug, PartialEq)]
pub struct StripApp {
    pub pid: i32,
    /// How many of its windows are behind the blur.
    pub windows: usize,
    /// The nearest of them to the front: what a click raises on Windows.
    pub window: WindowId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    /// The display whose overlay the strip goes on: the one in use, or
    /// another if that one has no blur (its app is full screen).
    pub display: DisplayId,
    /// The window that overlay is below. The strip sits directly below it
    /// too, on top of the overlay, so it never covers that window.
    pub below: WindowId,
    /// Front to back: the app used last comes first.
    pub apps: Vec<StripApp>,
    /// Sharp windows on `display` (the one above the overlay, and any
    /// holes): the strip must not lie under or over them.
    pub clear: Vec<Rect>,
}

/// The apps behind the blur, on every display, for one strip: on the
/// display in use, or the first other one with a blur if that one has
/// none. `None` when there is no blur, or nothing behind it.
///
/// The app in front is left out even if some of its windows are blurred:
/// it is already in front, and on macOS Focal cannot raise one window of
/// an app.
pub fn behind(snapshot: &Snapshot, plan: &Plan) -> Option<Strip> {
    // Under the privacy curtain nothing shows, the strip neither.
    if plan.bypass.is_some() || plan.curtain {
        return None;
    }
    let focused = snapshot.focused_window()?;
    let display = snapshot.display_of(focused)?;
    let overlay = |d: DisplayId| plan.overlays.iter().find(|o| o.display == d && o.visible);
    let here = overlay(display).or_else(|| plan.overlays.iter().find(|o| o.visible && o.below.is_some()))?;
    let (display, below) = (here.display, here.below?);
    let place = |id: WindowId| snapshot.windows.iter().position(|w| w.id == id);

    let mut apps: Vec<StripApp> = Vec::new();
    for (i, w) in snapshot.windows.iter().enumerate() {
        if w.pid == focused.pid || w.frame.w < MIN_SIDE || w.frame.h < MIN_SIDE {
            continue;
        }
        let Some(o) = snapshot.display_of(w).and_then(overlay) else { continue };
        // Under its display's overlay, and not in one of the overlay's holes.
        let under = match o.below {
            Some(id) => place(id).is_some_and(|b| i > b),
            None => true,
        };
        let sharp = o.mask.iter().any(|m| m.clear && m.frame == w.frame);
        if !under || sharp {
            continue;
        }
        match apps.iter_mut().find(|a| a.pid == w.pid) {
            Some(a) => a.windows += 1,
            None => apps.push(StripApp { pid: w.pid, windows: 1, window: w.id }),
        }
    }
    if apps.is_empty() {
        return None;
    }
    let on_display = |r: &Rect| snapshot.displays.iter().find(|d| d.id == display).is_some_and(|d| d.frame.intersection_area(r) > 0.0);
    let clear = snapshot
        .windows
        .iter()
        .filter(|w| w.id == below)
        .map(|w| w.frame)
        .chain(here.mask.iter().filter(|m| m.clear).map(|m| m.frame))
        .filter(on_display)
        .collect();
    Some(Strip { display, below, apps, clear })
}

/// Where a strip `w` by `h` goes in `area` (the display without its menu
/// bar and Dock): centred along the top, or along the bottom if a sharp
/// window (`clear`) is in the way at the top. `None` if both are taken:
/// the strip is then left out rather than laid over the window in use.
///
/// `bottom_first`: the strip is at the bottom now. It stays there while
/// it can, so switching between windows of different shapes doesn't make
/// it jump up and down.
pub fn place(area: Rect, w: f64, h: f64, clear: &[Rect], bottom_first: bool) -> Option<Rect> {
    if w + 2.0 * EDGE > area.w || h + 2.0 * EDGE > area.h {
        return None;
    }
    let x = area.x + (area.w - w) / 2.0;
    let free = |r: &Rect| {
        let padded = Rect::new(r.x - GAP, r.y - GAP, r.w + 2.0 * GAP, r.h + 2.0 * GAP);
        clear.iter().all(|c| c.intersection_area(&padded) == 0.0)
    };
    let (top, bottom) = (area.y + EDGE, area.y + area.h - EDGE - h);
    let order = if bottom_first { [bottom, top] } else { [top, bottom] };
    order.into_iter().map(|y| Rect::new(x, y, w, h)).find(free)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{App, Display, Window};
    use crate::plan::{plan, plan_with_pins};
    use crate::settings::{DisplayMode, Settings};

    /// Two displays side by side; windows front to back.
    fn snapshot() -> Snapshot {
        Snapshot {
            displays: vec![
                Display::new(1, Rect::new(0.0, 0.0, 1710.0, 1112.0)),
                Display::new(2, Rect::new(1710.0, 0.0, 1920.0, 1080.0)),
            ],
            windows: vec![
                Window { id: 10, pid: 100, frame: Rect::new(100.0, 100.0, 800.0, 600.0) },  // editor, display 1
                Window { id: 20, pid: 200, frame: Rect::new(1800.0, 100.0, 900.0, 700.0) }, // browser, display 2
                Window { id: 30, pid: 300, frame: Rect::new(200.0, 300.0, 600.0, 500.0) },  // terminal, display 1
                Window { id: 21, pid: 200, frame: Rect::new(300.0, 200.0, 700.0, 500.0) },  // browser's 2nd, display 1
                Window { id: 31, pid: 300, frame: Rect::new(900.0, 400.0, 600.0, 90.0) },   // a sliver of the terminal
                Window { id: 11, pid: 100, frame: Rect::new(400.0, 400.0, 500.0, 400.0) },  // editor's 2nd, display 1
            ],
            frontmost: Some(App { pid: 100, id: Some("editor".into()), name: None }),
            desktop_focus: None,
            app_ids: Default::default(),
        }
    }

    fn apps(s: &Strip) -> Vec<(i32, usize)> {
        s.apps.iter().map(|a| (a.pid, a.windows)).collect()
    }

    fn fronts(s: &Strip) -> Vec<WindowId> {
        s.apps.iter().map(|a| a.window).collect()
    }

    #[test]
    fn lists_the_apps_behind_the_blur_front_to_back() {
        let mut s = Settings::default();
        let r = s.validate().0;
        let snap = snapshot();
        let strip = behind(&snap, &plan(&s, &r, &snap, true)).expect("a strip");
        assert_eq!((strip.display, strip.below), (1, 10));
        // Per screen, the browser's front window is sharp on display 2, so
        // only its second window counts. The terminal's sliver and the
        // editor's own second window (the app in front) are left out.
        assert_eq!(apps(&strip), vec![(300, 1), (200, 1)]);
        assert_eq!(strip.clear, vec![snap.windows[0].frame]);

        // Focused only: display 2 is blurred all over, the browser's front
        // window with it, and that window is nearer the front.
        s.displays.mode = DisplayMode::Global;
        let strip = behind(&snap, &plan(&s, &r, &snap, true)).expect("a strip");
        assert_eq!(apps(&strip), vec![(200, 2), (300, 1)]);
        // Each app's nearest window to the front is the one a click raises.
        assert_eq!(fronts(&strip), vec![20, 30]);
    }

    #[test]
    fn sharp_windows_are_not_behind_the_blur() {
        let mut s = Settings::default();
        let r = s.validate().0;
        let snap = snapshot();
        // The terminal's window is pinned: a hole in the overlay.
        let strip = behind(&snap, &plan_with_pins(&s, &r, &snap, &[30], true)).expect("a strip");
        assert_eq!(apps(&strip), vec![(200, 1)]);
        assert_eq!(strip.clear, vec![snap.windows[0].frame, snap.windows[2].frame]);
    }

    #[test]
    fn no_strip_without_a_blur_or_anything_behind_it() {
        let mut s = Settings::default();
        let r = s.validate().0;
        let snap = snapshot();
        // Off or suspended.
        assert_eq!(behind(&snap, &plan(&s, &r, &snap, false)), None);
        // An ignored app in front.
        s.rules.ignored_apps.push("editor".into());
        assert_eq!(behind(&snap, &plan(&s, &r, &snap, true)), None);
        s.rules.ignored_apps.clear();
        // Full screen: the display in use has no overlay, and nothing is
        // behind the other display's.
        let mut full = snapshot();
        full.windows[0].frame = Rect::new(0.0, 38.0, 1710.0, 1074.0);
        assert_eq!(behind(&full, &plan(&s, &r, &full, true)), None);
        // Only the app in front has windows.
        let mut alone = snapshot();
        alone.windows.retain(|w| w.pid == 100);
        assert_eq!(behind(&alone, &plan(&s, &r, &alone, true)), None);
        // Under the privacy curtain.
        assert!(behind(&snap, &plan(&s, &r, &snap, true)).is_some());
        assert_eq!(behind(&snap, &crate::plan::plan_curtain(&s, &r, &snap, true)), None);
    }

    #[test]
    fn a_full_screen_app_leaves_the_strip_to_another_display() {
        let mut s = Settings::default();
        let r = s.validate().0;
        let mut snap = snapshot();
        snap.windows[0].frame = Rect::new(0.0, 38.0, 1710.0, 1074.0);
        // The terminal moves to display 2, behind the browser's window.
        snap.windows[2].frame = Rect::new(2000.0, 300.0, 600.0, 500.0);
        let strip = behind(&snap, &plan(&s, &r, &snap, true)).expect("a strip");
        assert_eq!((strip.display, strip.below), (2, 20));
        assert_eq!(apps(&strip), vec![(300, 1)]);
        assert_eq!(strip.clear, vec![snap.windows[1].frame]);
        // Focused only: display 2's overlay is below the window in use,
        // which is on display 1, so nothing on display 2 is in the way.
        s.displays.mode = DisplayMode::Global;
        let strip = behind(&snap, &plan(&s, &r, &snap, true)).expect("a strip");
        assert_eq!((strip.display, strip.below), (2, 10));
        assert_eq!(apps(&strip), vec![(200, 1), (300, 1)]);
        assert_eq!(strip.clear, vec![]);
    }

    #[test]
    fn goes_along_the_top_or_else_the_bottom() {
        let area = Rect::new(0.0, 38.0, 1710.0, 1000.0);
        let (w, h) = (400.0, 44.0);
        let top = Rect::new(655.0, 44.0, w, h);
        let bottom = Rect::new(655.0, 988.0, w, h);
        assert_eq!(place(area, w, h, &[], false), Some(top));
        // A window lower down leaves the top free.
        assert_eq!(place(area, w, h, &[Rect::new(100.0, 110.0, 1500.0, 700.0)], false), Some(top));
        // So does one that leaves just the strip's height and the gaps.
        assert_eq!(place(area, w, h, &[Rect::new(100.0, 92.0, 1500.0, 700.0)], false), Some(top));
        // One reaching the top (or within the gap of the strip) moves it down.
        assert_eq!(place(area, w, h, &[Rect::new(100.0, 38.0, 1500.0, 700.0)], false), Some(bottom));
        assert_eq!(place(area, w, h, &[Rect::new(100.0, 90.0, 1500.0, 700.0)], false), Some(bottom));
        // A window beside the strip is not in its way.
        assert_eq!(place(area, w, h, &[Rect::new(0.0, 38.0, 600.0, 1000.0)], false), Some(top));
        // Top and bottom both taken, or a display too small: no strip.
        assert_eq!(place(area, w, h, &[Rect::new(0.0, 38.0, 1710.0, 1000.0)], false), None);
        assert_eq!(place(Rect::new(0.0, 0.0, 380.0, 600.0), w, h, &[], false), None);
        // At the bottom already, it stays there while it is free...
        assert_eq!(place(area, w, h, &[], true), Some(bottom));
        assert_eq!(place(area, w, h, &[Rect::new(100.0, 110.0, 1500.0, 700.0)], true), Some(bottom));
        // ...and goes up when a window reaches the bottom.
        assert_eq!(place(area, w, h, &[Rect::new(100.0, 400.0, 1500.0, 638.0)], true), Some(top));
    }
}
