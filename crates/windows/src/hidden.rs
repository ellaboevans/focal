//! Hidden parts on Windows (`focal_core::hidden`): a patch of the look's
//! blur over each box of each window on screen whose app has hidden parts,
//! whether the blur is on or off.
//!
//! Each patch is a click-through overlay window of its own, ordered
//! directly **above** its window (the browser catchers' way, #71): not
//! topmost, so a window in front still covers it. A box crossing two
//! displays is one patch per display, as the blur is one overlay per
//! display (ADR-013).
//!
//! Boxes are stored in points, as on the Mac. Here a point is a
//! device-independent pixel of the display the window is on (1 px at
//! 100%, 1.5 px at 150%), so a box keeps its place over an app's sidebar
//! when the window moves to a display with another scale and the app
//! redraws itself at that scale.
//!
//! A window being dragged or resized is followed through its own location
//! events (`EVENT_OBJECT_LOCATIONCHANGE`, hooked only in the processes
//! with a covered window on screen), each placing the patch where the
//! window will be a frame on (`focal_core::hidden::lead`). A look at the
//! windows ten times a second, while a patch shows, puts patches back
//! above a window that came forward over them.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use focal_core::color::Rgb;
use focal_core::geometry::{Rect, Snapshot};
use focal_core::hidden::{Hidden, Motion};
use focal_core::EffectParams;
use windows::UI::Composition::Compositor;
use windows::Win32::Foundation::{HINSTANCE, HWND, RECT};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::displays::Screen;
use crate::overlay::Overlay;
use crate::windowlist;

/// A box at `frame` (screen pixels) on a display at `scale`: the frame as
/// the box's points see it. Its top-left stays where it is; its size is in
/// points.
fn in_points(frame: Rect, scale: f64) -> Rect {
    Rect::new(frame.x, frame.y, frame.w / scale, frame.h / scale)
}

/// A rectangle placed against `in_points(frame, scale)`, back in pixels.
fn in_pixels(r: Rect, frame: Rect, scale: f64) -> Rect {
    Rect::new(frame.x + (r.x - frame.x) * scale, frame.y + (r.y - frame.y) * scale, r.w * scale, r.h * scale)
}

/// Where box `h` is over a window at `frame` (screen pixels) on a display
/// at `scale`, in screen pixels.
pub fn place(h: &Hidden, frame: Rect, scale: f64) -> Option<Rect> {
    h.resolve(in_points(frame, scale)).map(|r| in_pixels(r, frame, scale))
}

/// The box drawn at `drawn` over a window at `frame` (both screen pixels)
/// on a display at `scale`, as a hidden part of `app`.
pub fn anchor(app: &str, drawn: Rect, frame: Rect, scale: f64) -> Option<Hidden> {
    let d = Rect::new(frame.x + (drawn.x - frame.x) / scale, frame.y + (drawn.y - frame.y) / scale, drawn.w / scale, drawn.h / scale);
    Hidden::anchor(app, d, in_points(frame, scale))
}

/// Remove `app`'s boxes under `point` (screen pixels) in a window at
/// `frame`; returns how many there were.
pub fn remove_at(hidden: &mut Vec<Hidden>, app: &str, frame: Rect, scale: f64, point: (f64, f64)) -> usize {
    let p = (frame.x + (point.0 - frame.x) / scale, frame.y + (point.1 - frame.y) / scale);
    focal_core::hidden::remove_at(hidden, app, in_points(frame, scale), p)
}

/// The scale of the display a window is mostly on (1.0 if none).
pub fn scale_of(snapshot: &Snapshot, window: &focal_core::geometry::Window, screens: &[Screen]) -> f64 {
    snapshot.display_of(window).and_then(|d| screens.iter().find(|s| s.id == d)).map_or(1.0, |s| s.scale)
}

/// One patch: a box's part on one display, over one window.
struct Piece {
    window: u64,
    entry: usize,
    display: u32,
    overlay: Overlay,
    /// Where it is now (screen pixels).
    at: RECT,
}

/// What a covered window's boxes are: their entries in the settings, and
/// the scale of its display, so a drag can be followed without a look.
struct Covered {
    pid: i32,
    entries: Vec<usize>,
    scale: f64,
    motion: Motion,
}

thread_local! {
    /// The covered windows, for the location hook: it is called for every
    /// window of the hooked processes, and acts on these only.
    static COVERED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
}

pub struct Patches {
    compositor: Compositor,
    instance: HINSTANCE,
    pieces: Vec<Piece>,
    covered: HashMap<u64, Covered>,
    /// The location hooks, by process.
    hooks: HashMap<i32, HWINEVENTHOOK>,
    outlines: bool,
    /// The effect and colours the patches have.
    effect: Option<(EffectParams, Rgb)>,
}

impl Patches {
    pub fn new(compositor: &Compositor, instance: HINSTANCE) -> Self {
        Self {
            compositor: compositor.clone(),
            instance,
            pieces: Vec::new(),
            covered: HashMap::new(),
            hooks: HashMap::new(),
            outlines: false,
            effect: None,
        }
    }

    /// Whether any patch is on screen.
    pub fn showing(&self) -> bool {
        !self.pieces.is_empty()
    }

    pub fn hwnds(&self) -> Vec<HWND> {
        self.pieces.iter().map(|p| p.overlay.hwnd).collect()
    }

    pub fn set_outlines(&mut self, on: bool, accent: Rgb) {
        self.outlines = on;
        for p in &self.pieces {
            p.overlay.set_outline(on.then_some(accent));
        }
    }

    /// Put a patch over each box of each window on screen in `snapshot`,
    /// directly above its window, drawn with `effect` (already
    /// `focal_core::hidden::effect`). Called after each look.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, screens: &[Screen], snapshot: &Snapshot, hidden: &[Hidden], effect: &EffectParams, accent: Rgb, main: HWND, now: f64) {
        let mut covered: HashMap<u64, Covered> = HashMap::new();
        let mut wanted: Vec<(u64, usize, u32, Rect)> = Vec::new();
        if !hidden.is_empty() {
            for w in &snapshot.windows {
                let Some(app) = snapshot.app_id(w.pid) else { continue };
                let entries: Vec<usize> = hidden.iter().enumerate().filter(|(_, h)| h.covers(app)).map(|(i, _)| i).collect();
                if entries.is_empty() {
                    continue;
                }
                let scale = scale_of(snapshot, w, screens);
                let mut motion = self.covered.remove(&w.id).map_or_else(|| Motion::new(w.frame, now), |c| c.motion);
                motion.look(w.frame, now);
                for &entry in &entries {
                    if let Some(r) = place(&hidden[entry], w.frame, scale) {
                        for (display, piece) in focal_core::hidden::per_display(r, &snapshot.displays) {
                            wanted.push((w.id, entry, display, piece));
                        }
                    }
                }
                covered.insert(w.id, Covered { pid: w.pid, entries, scale, motion });
            }
        }
        self.covered = covered;
        // Patches no longer wanted go; the rest are kept, moved and put
        // back above their window.
        let mut kept = Vec::with_capacity(wanted.len());
        for piece in std::mem::take(&mut self.pieces) {
            if wanted.iter().any(|(w, e, d, _)| (*w, *e, *d) == (piece.window, piece.entry, piece.display)) {
                kept.push(piece);
            } else {
                piece.overlay.close();
            }
        }
        self.pieces = kept;
        let changed = self.effect != Some((*effect, accent));
        self.effect = Some((*effect, accent));
        for (window, entry, display, rect) in wanted {
            let i = match self.pieces.iter().position(|p| (p.window, p.entry, p.display) == (window, entry, display)) {
                Some(i) => i,
                None => {
                    let Some(screen) = screens.iter().find(|s| s.id == display) else { continue };
                    let r = rect_of(rect);
                    let shape = Screen { rect: r, work: r, ..screen.clone() };
                    let overlay = match Overlay::new(&self.compositor, self.instance, &shape) {
                        Ok(o) => o,
                        Err(e) => {
                            log::warn!("hidden parts: a patch could not be made: {e}");
                            continue;
                        }
                    };
                    overlay.set_effect(effect, accent);
                    overlay.set_alpha(1.0);
                    overlay.set_outline(self.outlines.then_some(accent));
                    self.pieces.push(Piece { window, entry, display, overlay, at: RECT::default() });
                    self.pieces.len() - 1
                }
            };
            if changed {
                self.pieces[i].overlay.set_effect(effect, accent);
            }
            self.put(i, rect_of(rect), true);
        }
        self.hook(main);
    }

    /// A covered window moved (its location event): move its patches to
    /// where it will be a frame on, keeping each box's size. Returns
    /// whether `hwnd` is one of them.
    pub fn track(&mut self, hwnd: HWND, snapshot: &Snapshot, hidden: &[Hidden], now: f64) -> bool {
        let id = hwnd.0 as u64;
        let Some(c) = self.covered.get_mut(&id) else { return false };
        if unsafe { IsIconic(hwnd) }.as_bool() {
            // Minimised: the next look takes the patches away.
            return true;
        }
        let frame = windowlist::frame(hwnd);
        let frame = Rect::new(f64::from(frame.left), f64::from(frame.top), f64::from(frame.right - frame.left), f64::from(frame.bottom - frame.top));
        c.motion.look(frame, now);
        let ahead = c.motion.ahead(now);
        let scale = c.scale;
        let mut places = Vec::new();
        for &entry in &c.entries {
            let Some(h) = hidden.get(entry) else { continue };
            // Where the window will be, at the box's own size.
            let Some(r) = place(h, ahead, scale) else { continue };
            for (display, piece) in focal_core::hidden::per_display(r, &snapshot.displays) {
                places.push((entry, display, piece));
            }
        }
        for (entry, display, rect) in places {
            if let Some(i) = self.pieces.iter().position(|p| (p.window, p.entry, p.display) == (id, entry, display)) {
                self.put(i, rect_of(rect), false);
            }
        }
        true
    }

    /// Move piece `i` to `at`, and with `order`, put it directly above its
    /// window if it isn't.
    fn put(&mut self, i: usize, at: RECT, order: bool) {
        let p = &mut self.pieces[i];
        let target = HWND(p.window as *mut _);
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let mut flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let mut after = None;
        if order && !directly_above(p.overlay.hwnd, target) {
            after = Some(unsafe { GetWindow(target, GW_HWNDPREV) }.ok().filter(|h| !h.is_invalid() && *h != p.overlay.hwnd).unwrap_or(HWND_TOP));
        } else {
            flags |= SWP_NOZORDER;
            if p.at == at && unsafe { IsWindowVisible(p.overlay.hwnd) }.as_bool() {
                return;
            }
        }
        if let Err(e) = unsafe { SetWindowPos(p.overlay.hwnd, after, at.left, at.top, w, h, flags) } {
            log::debug!("hidden parts: a patch could not be placed: {e}");
        }
        p.at = at;
    }

    /// Hook the location events of the processes with a covered window,
    /// and only those.
    fn hook(&mut self, _main: HWND) {
        let pids: HashSet<i32> = self.covered.values().map(|c| c.pid).collect();
        self.hooks.retain(|pid, hook| {
            let keep = pids.contains(pid);
            if !keep {
                unsafe {
                    let _ = UnhookWinEvent(*hook);
                }
            }
            keep
        });
        for pid in pids {
            if self.hooks.contains_key(&pid) {
                continue;
            }
            let hook = unsafe { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_location), pid as u32, 0, WINEVENT_OUTOFCONTEXT) };
            if hook.is_invalid() {
                log::debug!("hidden parts: a window's moves can't be followed closely; the looks follow it");
            } else {
                self.hooks.insert(pid, hook);
            }
        }
        COVERED.with_borrow_mut(|c| *c = self.covered.keys().map(|id| *id as isize).collect());
    }

    pub fn close(&mut self) {
        for p in self.pieces.drain(..) {
            p.overlay.close();
        }
        self.covered.clear();
        for (_, hook) in self.hooks.drain() {
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
        COVERED.with_borrow_mut(HashSet::clear);
    }
}

/// Whether `patch` shows directly above `target`: only windows that don't
/// show, or other patches, between them.
fn directly_above(patch: HWND, target: HWND) -> bool {
    let mut w = patch;
    for _ in 0..64 {
        let Ok(next) = (unsafe { GetWindow(w, GW_HWNDNEXT) }) else { return false };
        if next.is_invalid() {
            return false;
        }
        if next == target {
            return true;
        }
        let shows = unsafe { IsWindowVisible(next) }.as_bool() && !windowlist::cloaked(next);
        if shows && !is_patch(next) {
            return false;
        }
        w = next;
    }
    false
}

/// Whether `hwnd` is one of Focal's overlay windows (a patch, here).
fn is_patch(hwnd: HWND) -> bool {
    windowlist::class_name(hwnd) == "FocalOverlay" && windowlist::pid_of(hwnd) as u32 == std::process::id()
}

pub fn rect_of(r: Rect) -> RECT {
    RECT { left: r.x.round() as i32, top: r.y.round() as i32, right: (r.x + r.w).round() as i32, bottom: (r.y + r.h).round() as i32 }
}

/// A covered window moved: follow it now (`Patches::track`), through the
/// app's main window.
pub const WM_HIDDEN_MOVED: u32 = WM_APP + 51;

unsafe extern "system" fn on_location(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, id_object: i32, id_child: i32, _: u32, _: u32) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
        return;
    }
    if !COVERED.with_borrow(|c| c.contains(&(hwnd.0 as isize))) {
        return;
    }
    crate::app::hidden_moved(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;
    use focal_core::hidden::Length;

    fn sidebar() -> Hidden {
        Hidden { app: "olk.exe".into(), left: Some(Length::Points(0.0)), width: Some(Length::Points(200.0)), top: Some(Length::Points(40.0)), bottom: Some(Length::Points(0.0)), ..Default::default() }
    }

    #[test]
    fn a_box_is_in_points_of_its_display() {
        let frame = Rect::new(100.0, 50.0, 1500.0, 900.0);
        assert_eq!(place(&sidebar(), frame, 1.0), Some(Rect::new(100.0, 90.0, 200.0, 860.0)));
        // At 150% the app draws its sidebar half as wide again.
        assert_eq!(place(&sidebar(), frame, 1.5), Some(Rect::new(100.0, 110.0, 300.0, 840.0)));
    }

    #[test]
    fn a_drawn_box_comes_back_where_it_was_drawn() {
        let frame = Rect::new(-1200.0, 30.0, 1200.0, 800.0);
        let drawn = Rect::new(-1170.0, 90.0, 300.0, 600.0);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let h = anchor("ms-teams.exe", drawn, frame, scale).expect("a box");
            let back = place(&h, frame, scale).expect("placed");
            assert!((back.x - drawn.x).abs() <= scale && (back.y - drawn.y).abs() <= scale, "{scale}: {back:?}");
            assert!((back.w - drawn.w).abs() <= 2.0 * scale && (back.h - drawn.h).abs() <= 2.0 * scale, "{scale}: {back:?}");
        }
    }

    #[test]
    fn delete_finds_the_box_under_the_pointer_at_any_scale() {
        let frame = Rect::new(0.0, 0.0, 1500.0, 900.0);
        let mut hidden = vec![sidebar()];
        assert_eq!(remove_at(&mut hidden, "OLK.EXE", frame, 1.5, (400.0, 500.0)), 0, "outside the box at 150%");
        assert_eq!(remove_at(&mut hidden, "olk.exe", frame, 1.5, (250.0, 500.0)), 1);
        assert!(hidden.is_empty());
    }
}
