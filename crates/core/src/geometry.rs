//! What the platform adapter observes, normalised: displays, windows and
//! the frontmost app. Coordinates are global points with a top-left origin
//! (CoreGraphics convention on macOS, virtual-screen coordinates on Windows).

pub type DisplayId = u32;
pub type WindowId = u64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn intersection_area(&self, other: &Rect) -> f64 {
        let w = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let h = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
    }

    /// The part of this rectangle inside `other`, if they overlap.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let w = (self.x + self.w).min(other.x + other.w) - x;
        let h = (self.y + self.h).min(other.y + other.h) - y;
        (w > 0.0 && h > 0.0).then(|| Rect::new(x, y, w, h))
    }

    /// The smallest rectangle holding this one and `other`.
    pub fn union(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(x, y, (self.x + self.w).max(other.x + other.w) - x, (self.y + self.h).max(other.y + other.h) - y)
    }

    /// Whether `point` is in this rectangle.
    pub fn contains(&self, point: (f64, f64)) -> bool {
        point.0 >= self.x && point.0 < self.x + self.w && point.1 >= self.y && point.1 < self.y + self.h
    }

    /// Whether this window fills `display` on its own. See [`stack_fills`].
    pub fn fills(&self, display: &Rect) -> bool {
        stack_fills([self], display)
    }
}

/// Whether `frames` together fill `display` (top-left origin, y down): each
/// counted frame spans the display's full width, and stacked they cover its
/// height, except perhaps a strip at the top up to the menu bar's height.
///
/// A full-screen window on a Mac with a camera notch leaves that strip out
/// (1710×1074 on a 1710×1112 display). A browser in full screen splits the
/// screen into a toolbar window (1710×149) and the page below it. Requiring
/// full width keeps side-by-side windows from counting: with those, the one
/// you are not using should still be blurred.
pub fn stack_fills<'a>(frames: impl IntoIterator<Item = &'a Rect>, display: &Rect) -> bool {
    const SLACK: f64 = 1.0;
    const TOP_STRIP: f64 = 60.0;
    let mut spans: Vec<(f64, f64)> = frames
        .into_iter()
        .filter(|r| r.x <= display.x + SLACK && r.x + r.w >= display.x + display.w - SLACK)
        .map(|r| (r.y, r.y + r.h))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Covered from the top (allowing the strip) down to `reach`.
    let mut reach = display.y + TOP_STRIP;
    for (top, bottom) in spans {
        if top > reach + SLACK {
            break;
        }
        reach = reach.max(bottom);
    }
    reach >= display.y + display.h - SLACK
}

/// Whether a Space is sliding on some display, from the desktop-level
/// windows (`desktop`, wallpapers among them). At rest, every
/// display-wide one sits at a display's origin. While Spaces slide, macOS
/// lists both Spaces' wallpapers, moving sideways. Until the slide ends,
/// the window list mixes the two Spaces' windows and still reports the
/// old Space as the active one.
pub fn space_sliding(desktop: &[Rect], displays: &[Rect]) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= 1.0;
    desktop.iter().any(|w| {
        displays.iter().any(|d| near(w.w, d.w) && near(w.y, d.y))
            && !displays.iter().any(|d| near(w.x, d.x) && near(w.y, d.y))
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Display {
    /// The system's number for it now; it can change when displays come
    /// and go, so settings never store it.
    pub id: DisplayId,
    pub frame: Rect,
    /// Stays the same for the same screen across reconnects and restarts,
    /// so "Screens I choose" can remember it. Empty if the system has none.
    pub key: String,
    /// What the system calls it, e.g. "Built-in Retina Display".
    pub name: String,
}

impl Display {
    pub fn new(id: DisplayId, frame: Rect) -> Self {
        Self { id, frame, key: String::new(), name: String::new() }
    }
}

/// `displays` in reading order (left to right, then top to bottom), the
/// order the panel lists them and `focal screen <n>` counts them from 1.
pub fn in_reading_order(displays: &[Display]) -> Vec<&Display> {
    let mut v: Vec<&Display> = displays.iter().collect();
    v.sort_by(|a, b| a.frame.x.total_cmp(&b.frame.x).then(a.frame.y.total_cmp(&b.frame.y)));
    v
}

/// An on-screen, normal-level window of another process.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: WindowId,
    pub pid: i32,
    pub frame: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub pid: i32,
    /// Bundle identifier (macOS) or program file name, e.g. `chrome.exe`
    /// (Windows), when known.
    pub id: Option<String>,
    pub name: Option<String>,
}

/// One observation of the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub displays: Vec<Display>,
    /// Normal-level on-screen windows, **front to back**, our own excluded.
    pub windows: Vec<Window>,
    pub frontmost: Option<App>,
    /// The desktop was clicked and may still have focus (F24).
    pub desktop_focus: Option<crate::desktop::DesktopFocus>,
    /// App identifiers (bundle IDs on macOS) of the processes owning
    /// `windows`, where known. App groups match windows by these.
    pub app_ids: std::collections::BTreeMap<i32, String>,
}

impl Snapshot {
    /// The display a window is mostly on.
    pub fn display_of(&self, window: &Window) -> Option<DisplayId> {
        self.displays
            .iter()
            .map(|d| (d.id, d.frame.intersection_area(&window.frame)))
            .filter(|(_, area)| *area > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// Whether the desktop has focus: it was clicked, and no window has
    /// taken focus since.
    pub fn desktop_focused(&self) -> bool {
        self.desktop_focus.as_ref().is_some_and(|f| f.holds(self))
    }

    /// The app identifier of process `pid`, if known.
    pub fn app_id(&self, pid: i32) -> Option<&str> {
        self.app_ids
            .get(&pid)
            .map(String::as_str)
            .or_else(|| self.frontmost.as_ref().filter(|a| a.pid == pid).and_then(|a| a.id.as_deref()))
    }

    /// The frontmost app's front window: the window that has focus.
    pub fn focused_window(&self) -> Option<&Window> {
        let pid = self.frontmost.as_ref()?.pid;
        self.windows.iter().find(|w| w.pid == pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sliding_wallpaper_means_a_space_is_changing() {
        let displays = [Rect::new(0.0, 0.0, 1710.0, 1112.0), Rect::new(1710.0, -61.0, 1920.0, 1080.0)];
        let at_rest = [
            Rect::new(0.0, 0.0, 1710.0, 1112.0),
            Rect::new(1710.0, -61.0, 1920.0, 1080.0),
            Rect::new(8.0, 46.0, 180.0, 180.0),
        ];
        assert!(!space_sliding(&at_rest, &displays));
        let mid_slide = [Rect::new(-1205.0, 0.0, 1710.0, 1112.0), Rect::new(569.0, 0.0, 1710.0, 1112.0)];
        assert!(space_sliding(&mid_slide, &displays));
        // A small desktop window off a display's origin is not a wallpaper.
        assert!(!space_sliding(&[Rect::new(577.0, 226.0, 360.0, 360.0)], &displays));
    }

    #[test]
    fn same_sized_displays_side_by_side_are_at_rest() {
        let displays = [Rect::new(0.0, 0.0, 1920.0, 1080.0), Rect::new(1920.0, 0.0, 1920.0, 1080.0)];
        assert!(!space_sliding(&displays, &displays));
        assert!(space_sliding(&[Rect::new(960.0, 0.0, 1920.0, 1080.0)], &displays));
    }
}
