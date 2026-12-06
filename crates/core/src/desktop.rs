//! Click the desktop to see it (F24, ADR-015 "desktop focus"). A click on
//! bare desktop, where no window is, gives the desktop focus. The blur then
//! clears until a window has focus again: a click on a window, another app
//! in front, or a new front window in the desktop's own app (Finder).
//!
//! The adapter hit-tests clicks; this decides how long the focus lasts.

use crate::geometry::{Snapshot, WindowId};

/// How long the desktop's app may take to come to the front after the click.
const ACTIVATION_WAIT: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct DesktopFocus {
    /// The process that owns the desktop (Finder).
    owner: i32,
    /// Its front window when the desktop was clicked, if it had one. The
    /// focus moves on when another window comes to the front.
    front: Option<WindowId>,
    /// When the desktop was clicked (seconds, the adapter's clock).
    since: f64,
    /// Whether the owner has been seen in front since.
    seen: bool,
}

impl DesktopFocus {
    pub fn new(owner: i32, front: Option<WindowId>, now: f64) -> Self {
        Self { owner, front, since: now, seen: false }
    }

    /// Whether the desktop has focus in `snapshot`.
    pub fn holds(&self, snapshot: &Snapshot) -> bool {
        snapshot.frontmost.as_ref().is_some_and(|a| a.pid == self.owner)
            && snapshot.focused_window().map(|w| w.id) == self.front
    }

    /// After a new observation: whether to keep this focus. It is kept
    /// while it holds, and briefly before the owner first comes to the
    /// front (activation is not instant); after that, never again.
    pub fn keep(&mut self, snapshot: &Snapshot, now: f64) -> bool {
        if self.holds(snapshot) {
            self.seen = true;
            return true;
        }
        !self.seen && now - self.since < ACTIVATION_WAIT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{App, Rect, Window};

    fn snapshot(front_pid: i32, windows: &[(u64, i32)]) -> Snapshot {
        Snapshot {
            displays: vec![],
            windows: windows.iter().map(|&(id, pid)| Window { id, pid, frame: Rect::new(0.0, 0.0, 500.0, 500.0) }).collect(),
            frontmost: Some(App { pid: front_pid, id: None, name: None }),
            desktop_focus: None,
            app_ids: Default::default(),
        }
    }

    const FINDER: i32 = 10;
    const SAFARI: i32 = 20;

    #[test]
    fn lasts_until_a_window_has_focus() {
        // Finder window 2 sits behind Safari's window 1 when the desktop is clicked.
        let mut f = DesktopFocus::new(FINDER, Some(2), 0.0);
        // Finder is not in front yet: wait for it.
        assert!(f.keep(&snapshot(SAFARI, &[(1, SAFARI), (2, FINDER)]), 0.1));
        assert!(!f.holds(&snapshot(SAFARI, &[(1, SAFARI), (2, FINDER)])));
        // Finder in front, same front window: the desktop has focus.
        assert!(f.keep(&snapshot(FINDER, &[(1, SAFARI), (2, FINDER)]), 0.2));
        // Cmd-N: a new Finder window in front ends it.
        assert!(!f.keep(&snapshot(FINDER, &[(3, FINDER), (2, FINDER)]), 0.3));
    }

    #[test]
    fn another_app_ends_it_for_good() {
        let mut f = DesktopFocus::new(FINDER, None, 0.0);
        assert!(f.keep(&snapshot(FINDER, &[(1, SAFARI)]), 0.1), "Finder with no windows");
        assert!(!f.keep(&snapshot(SAFARI, &[(1, SAFARI)]), 0.2));
    }

    #[test]
    fn gives_up_if_the_owner_never_comes_forward() {
        let mut f = DesktopFocus::new(FINDER, None, 0.0);
        assert!(f.keep(&snapshot(SAFARI, &[(1, SAFARI)]), 1.0));
        assert!(!f.keep(&snapshot(SAFARI, &[(1, SAFARI)]), 2.5));
    }
}
