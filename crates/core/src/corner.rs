//! Corner Peek (F22, ADR-022): push the pointer into a chosen screen
//! corner, quickly or by resting there, to see behind the blur. It ends
//! when the pointer has been out of the corner for a moment. Pure: the
//! adapter says where the pointer is and whether that is in the corner.

use crate::geometry::Rect;
use crate::settings::ScreenCorner;
use crate::{Command, Suspension};

/// The corner's hot zone, in points from each edge (ADR-022: 4×4).
pub const ZONE: f64 = 4.0;
/// Resting this long in the zone peeks.
const DWELL_MS: f64 = 300.0;
/// Arriving at least this fast peeks at once: a flick (points per second).
const FLICK_SPEED: f64 = 1500.0;
/// The peek ends once the pointer has been out of the zone this long.
const LINGER_MS: f64 = 500.0;

/// Whether `p` (CoreGraphics coordinates: y runs down) is in the hot zone
/// of `corner` on some display. Only a corner the pointer stops at counts:
/// where displays meet, the pointer just passes on to the next one.
pub fn in_corner(p: (f64, f64), displays: &[Rect], corner: ScreenCorner) -> bool {
    let on_any = |x: f64, y: f64| displays.iter().any(|d| x >= d.x && x < d.x + d.w && y >= d.y && y < d.y + d.h);
    let (left, top) = match corner {
        ScreenCorner::Off => return false,
        ScreenCorner::TopLeft => (true, true),
        ScreenCorner::TopRight => (false, true),
        ScreenCorner::BottomLeft => (true, false),
        ScreenCorner::BottomRight => (false, false),
    };
    displays.iter().any(|d| {
        let (x, y) = p;
        if !(x >= d.x && x < d.x + d.w && y >= d.y && y < d.y + d.h) {
            return false;
        }
        // The edges the corner is made of, and one point beyond each.
        let (edge_x, out_x) = if left { (d.x, d.x - 1.0) } else { (d.x + d.w, d.x + d.w) };
        let (edge_y, out_y) = if top { (d.y, d.y - 1.0) } else { (d.y + d.h, d.y + d.h) };
        let near = (x - edge_x).abs() <= ZONE && (y - edge_y).abs() <= ZONE;
        near && !on_any(out_x, y) && !on_any(x, out_y)
    })
}

#[derive(Clone, Debug, Default)]
pub struct CornerPeek {
    last: Option<(f64, f64, f64)>,
    /// When the pointer came into the zone, and how fast it arrived.
    entered: Option<(f64, f64)>,
    peeking: bool,
    /// When the pointer left the zone during a peek.
    left: Option<f64>,
}

impl CornerPeek {
    pub fn peeking(&self) -> bool {
        self.peeking
    }

    /// One pointer sample: time (ms), position (points, any coordinates),
    /// whether it is in the hot zone, and whether a button is held (a drag
    /// into a corner is not a peek). Returns a command to run, if any.
    pub fn push(&mut self, t: f64, x: f64, y: f64, in_zone: bool, buttons: bool) -> Option<Command> {
        let speed = self.last.map_or(0.0, |(lt, lx, ly)| {
            let dt = (t - lt).max(1.0);
            (x - lx).hypot(y - ly) / dt * 1000.0
        });
        self.last = Some((t, x, y));
        if self.peeking {
            if in_zone {
                self.left = None;
            } else if t - *self.left.get_or_insert(t) >= LINGER_MS {
                return self.stop();
            }
            return None;
        }
        if !in_zone || buttons {
            self.entered = None;
            return None;
        }
        let (since, arrival) = *self.entered.get_or_insert((t, speed));
        if arrival >= FLICK_SPEED || t - since >= DWELL_MS {
            self.peeking = true;
            self.entered = None;
            self.left = None;
            return Some(Command::Suspend(Suspension::CornerPeek));
        }
        None
    }

    /// End a peek now (the setting was turned off, or Focal was).
    pub fn stop(&mut self) -> Option<Command> {
        if !self.peeking {
            return None;
        }
        self.peeking = false;
        self.left = None;
        Some(Command::Resume(Suspension::CornerPeek))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The two displays seen on the author's desk: the built-in one, and a
    // taller one to its right whose top is 61 points higher.
    const DISPLAYS: [Rect; 2] = [Rect::new(0.0, 0.0, 1710.0, 1112.0), Rect::new(1710.0, -61.0, 1920.0, 1080.0)];

    #[test]
    fn only_corners_the_pointer_stops_at_count() {
        assert!(in_corner((0.0, 0.0), &DISPLAYS, ScreenCorner::TopLeft));
        assert!(in_corner((3.0, 2.0), &DISPLAYS, ScreenCorner::TopLeft));
        assert!(!in_corner((10.0, 0.0), &DISPLAYS, ScreenCorner::TopLeft), "outside the 4-point zone");
        assert!(!in_corner((0.0, 0.0), &DISPLAYS, ScreenCorner::TopRight), "another corner");
        // The built-in display's top right runs on into the other display.
        assert!(!in_corner((1709.0, 0.0), &DISPLAYS, ScreenCorner::TopRight));
        // Its bottom right does not: the other display ends higher up.
        assert!(in_corner((1709.0, 1111.0), &DISPLAYS, ScreenCorner::BottomRight));
        // The outer display's corners.
        assert!(in_corner((3629.0, -61.0), &DISPLAYS, ScreenCorner::TopRight));
        assert!(in_corner((1712.0, -60.0), &DISPLAYS, ScreenCorner::TopLeft), "above the built-in display");
        assert!(!in_corner((0.0, 0.0), &DISPLAYS, ScreenCorner::Off));
    }

    #[test]
    fn resting_in_the_corner_peeks_and_leaving_ends_it() {
        let mut c = CornerPeek::default();
        assert_eq!(c.push(0.0, 100.0, 100.0, false, false), None);
        // Arrives slowly (100 points in a second): no flick.
        assert_eq!(c.push(1000.0, 0.0, 0.0, true, false), None);
        assert_eq!(c.push(1200.0, 0.0, 0.0, true, false), None);
        assert_eq!(c.push(1300.0, 0.0, 0.0, true, false), Some(Command::Suspend(Suspension::CornerPeek)));
        // Brief exits don't end it.
        assert_eq!(c.push(1400.0, 50.0, 50.0, false, false), None);
        assert_eq!(c.push(1500.0, 0.0, 0.0, true, false), None);
        assert_eq!(c.push(1600.0, 80.0, 80.0, false, false), None);
        assert_eq!(c.push(2000.0, 90.0, 90.0, false, false), None);
        assert_eq!(c.push(2100.0, 90.0, 90.0, false, false), Some(Command::Resume(Suspension::CornerPeek)));
        assert!(!c.peeking());
    }

    #[test]
    fn a_flick_peeks_at_once() {
        let mut c = CornerPeek::default();
        c.push(0.0, 600.0, 400.0, false, false);
        // 720 points in 100 ms: 7200 points a second.
        assert_eq!(c.push(100.0, 0.0, 0.0, true, false), Some(Command::Suspend(Suspension::CornerPeek)));
    }

    #[test]
    fn dragging_into_the_corner_does_not_peek() {
        let mut c = CornerPeek::default();
        c.push(0.0, 600.0, 400.0, false, true);
        assert_eq!(c.push(100.0, 0.0, 0.0, true, true), None);
        assert_eq!(c.push(600.0, 0.0, 0.0, true, true), None);
        assert_eq!(c.stop(), None);
    }
}
