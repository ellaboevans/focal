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

    /// Whether this window fills `display` (top-left origin, y down), except
    /// perhaps a strip at the top up to the menu bar's height. A full-screen
    /// window on a Mac with a camera notch leaves that strip out (1710×1074
    /// on a 1710×1112 display), and a zoomed window with the Dock hidden
    /// looks the same; with either, nothing behind it shows.
    pub fn fills(&self, display: &Rect) -> bool {
        const SLACK: f64 = 1.0;
        const TOP_STRIP: f64 = 60.0;
        self.x <= display.x + SLACK
            && self.x + self.w >= display.x + display.w - SLACK
            && self.y <= display.y + TOP_STRIP
            && self.y + self.h >= display.y + display.h - SLACK
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub id: DisplayId,
    pub frame: Rect,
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
    /// Bundle identifier (macOS) or executable path (Windows), when known.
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

    /// The frontmost app's front window: the window that has focus.
    pub fn focused_window(&self) -> Option<&Window> {
        let pid = self.frontmost.as_ref()?.pid;
        self.windows.iter().find(|w| w.pid == pid)
    }
}
