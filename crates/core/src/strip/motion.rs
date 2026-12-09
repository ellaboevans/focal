//! How the app strip moves (ADR-035): the glass grows from a dot and
//! shrinks back to one, chips glide to new places, new ones rise in and
//! old ones float off. A [`Timeline`] is one such change, and gives the
//! [`Frame`] to draw at any moment of it. It is a pure function of the
//! frame on screen when it began and the layout wanted, so a change that
//! interrupts another starts from wherever that one had got to.
//!
//! Lengths are in points (DIPs on Windows). The Windows strip draws from
//! this; the macOS strip has the same motion written against AppKit views
//! (`crates/macos/src/panel/strip.rs`).

/// The glass bar's height; its width follows its chips.
pub const HEIGHT: f64 = 36.0;
/// Between the glass's edge and the chips, and between chips.
pub const PAD: f64 = 4.0;
pub const GAP: f64 = 3.0;
pub const CHIP: f64 = HEIGHT - 2.0 * PAD;
/// The glass when it is as small as it gets: a dot it grows from and
/// shrinks back to.
pub const DOT: f64 = 10.0;
/// How far new chips rise into place, and leaving ones float off (down
/// is positive).
const RISE: f64 = 7.0;
const FLOAT: f64 = -6.0;

/// The motion curves, as `t` (0 to 1) to progress.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    /// Glides and settles: cubic-bezier(0.4, 0, 0.2, 1).
    Smooth,
    /// Settles a little past the end, then back: about 4% of the way.
    Spring,
    /// Gathers speed as it goes.
    Away,
}

impl Curve {
    fn at(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Curve::Smooth => {
                let (x1, y1, x2, y2) = (0.4, 0.0, 0.2, 1.0);
                let bez = |a: f64, b: f64, u: f64| 3.0 * a * u * (1.0 - u).powi(2) + 3.0 * b * u * u * (1.0 - u) + u.powi(3);
                // x(u) rises with u, so halve the interval until it finds t.
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..30 {
                    let mid = (lo + hi) / 2.0;
                    if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
                }
                bez(y1, y2, (lo + hi) / 2.0)
            }
            // An ease-out with overshoot: 1 + 2u³ + u², u = t − 1.
            Curve::Spring => {
                let u = t - 1.0;
                1.0 + 2.0 * u * u * u + u * u
            }
            Curve::Away => t * t,
        }
    }
}

/// One change of a value, from `t0` to `t1` seconds into a timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seg {
    t0: f64,
    t1: f64,
    from: f64,
    to: f64,
    curve: Curve,
}

/// How far along `t0..t1` the time `s` is, through `curve`.
fn progress(s: f64, t0: f64, t1: f64, curve: Curve) -> f64 {
    if s >= t1 {
        1.0
    } else if s <= t0 {
        0.0
    } else {
        curve.at((s - t0) / (t1 - t0))
    }
}

/// A value made of segments one after another: before the first it is the
/// first's start, and after one ends it is that one's end.
fn value(segs: &[Seg], s: f64) -> f64 {
    let mut v = segs.first().map_or(0.0, |g| g.from);
    for g in segs {
        if s >= g.t1 {
            // Exactly, not to within rounding: frames at rest compare equal.
            v = g.to;
        } else if s >= g.t0 {
            v = g.from + (g.to - g.from) * progress(s, g.t0, g.t1, g.curve);
        }
    }
    v
}

/// Where a chip is within the glass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Its left edge, from the glass's centre: chips stay centred while
    /// the glass grows or shrinks.
    pub x: f64,
    /// Its offset from the middle line (down is positive).
    pub y: f64,
    /// 0 to 1.
    pub alpha: f64,
}

/// What the strip looks like at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The glass's place on screen, in the adapter's own coordinates: it
    /// is only ever passed through.
    pub place: (f64, f64),
    /// The glass's size.
    pub width: f64,
    pub height: f64,
    /// Each chip on the glass, by the adapter's ID for it, leaving ones
    /// included until they are gone.
    pub chips: Vec<(u64, Pose)>,
}

/// The layout wanted: chips left to right, and where the glass goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub place: (f64, f64),
    /// Each chip's ID and width.
    pub chips: Vec<(u64, f64)>,
}

/// The glass's width for chips of these widths.
pub fn glass_width(chips: impl IntoIterator<Item = f64>) -> f64 {
    let (n, sum) = chips.into_iter().fold((0usize, 0.0), |(n, sum), w| (n + 1, sum + w));
    PAD + sum + GAP * n.saturating_sub(1) as f64 + PAD
}

impl Goal {
    pub fn width(&self) -> f64 {
        glass_width(self.chips.iter().map(|(_, w)| *w))
    }

    /// Each chip's left edge, from the glass's centre.
    fn xs(&self) -> Vec<f64> {
        let mut x = -self.width() / 2.0 + PAD;
        self.chips
            .iter()
            .map(|(_, w)| {
                let at = x;
                x += w + GAP;
                at
            })
            .collect()
    }

    /// The strip at rest in this layout.
    pub fn frame(&self) -> Frame {
        let chips = self.chips.iter().zip(self.xs()).map(|((id, _), x)| (*id, Pose { x, y: 0.0, alpha: 1.0 })).collect();
        Frame { place: self.place, width: self.width(), height: HEIGHT, chips }
    }
}

/// A chip moving from one pose to another.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Track {
    id: u64,
    from: Pose,
    to: Pose,
    t0: f64,
    t1: f64,
    curve: Curve,
}

/// One change of the strip, start to finish.
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    duration: f64,
    width: Vec<Seg>,
    height: Vec<Seg>,
    /// In order: a chip's later track takes it over when that one starts.
    tracks: Vec<Track>,
    place: (f64, f64),
    /// Move the glass here this many seconds in: it shrinks away at one
    /// place and grows at the other.
    relocate: Option<(f64, (f64, f64))>,
    /// The chips that stay once it is over.
    kept: Vec<u64>,
    hides: bool,
}

/// Whether two places are the same, give or take rounding.
fn near(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() <= 1.0 && (a.1 - b.1).abs() <= 1.0
}

impl Timeline {
    /// Show `goal`, from what is on screen now (`None`: nothing). Hidden,
    /// the strip grows from a dot. At the same place, chips glide to their
    /// new places while new ones rise in and old ones float off. At
    /// another place, it shrinks away here and grows there.
    pub fn show(now: Option<&Frame>, goal: &Goal) -> Timeline {
        let mut t = Timeline {
            duration: 0.0,
            width: Vec::new(),
            height: Vec::new(),
            tracks: Vec::new(),
            place: goal.place,
            relocate: None,
            kept: goal.chips.iter().map(|(id, _)| *id).collect(),
            hides: false,
        };
        match now {
            None => t.duration = t.appear(0.0, goal),
            Some(now) if near(now.place, goal.place) => t.in_place(now, goal),
            Some(now) => {
                t.place = now.place;
                let away = t.vanish(0.0, now);
                t.relocate = Some((away, goal.place));
                t.duration = t.appear(away, goal);
            }
        }
        t
    }

    /// Shrink what is on screen to a dot, and hide.
    pub fn hide(now: &Frame) -> Timeline {
        let mut t = Timeline {
            duration: 0.0,
            width: Vec::new(),
            height: Vec::new(),
            tracks: Vec::new(),
            place: now.place,
            relocate: None,
            kept: Vec::new(),
            hides: true,
        };
        t.duration = t.vanish(0.0, now);
        t
    }

    /// Grow from a dot at `t0`: it rounds into a circle, then stretches to
    /// its width with a little spring, and the chips fade in from the
    /// middle out as the glass reaches them. Returns when it ends.
    fn appear(&mut self, t0: f64, goal: &Goal) -> f64 {
        let width = goal.width();
        self.height.push(Seg { t0, t1: t0 + 0.18, from: DOT, to: HEIGHT, curve: Curve::Smooth });
        self.width.push(Seg { t0, t1: t0 + 0.14, from: DOT, to: HEIGHT, curve: Curve::Smooth });
        self.width.push(Seg { t0: t0 + 0.14, t1: t0 + 0.52, from: HEIGHT, to: width, curve: Curve::Spring });
        let mut end = t0 + 0.52;
        for (n, ((id, w), x)) in goal.chips.iter().zip(goal.xs()).enumerate() {
            let from_middle = (x + w / 2.0).abs() / (width / 2.0).max(1.0);
            let start = t0 + 0.14 + 0.2 * from_middle + 0.01 * n as f64;
            self.tracks.push(Track {
                id: *id,
                from: Pose { x, y: RISE, alpha: 0.0 },
                to: Pose { x, y: 0.0, alpha: 1.0 },
                t0: start,
                t1: start + 0.3,
                curve: Curve::Spring,
            });
            end = end.max(start + 0.3);
        }
        end
    }

    /// Shrink `now` to a dot from `t0`, its chips fading as it goes.
    /// Returns when it ends.
    fn vanish(&mut self, t0: f64, now: &Frame) -> f64 {
        self.width.push(Seg { t0, t1: t0 + 0.22, from: now.width, to: DOT, curve: Curve::Smooth });
        self.height.push(Seg { t0, t1: t0 + 0.08, from: now.height, to: now.height, curve: Curve::Smooth });
        self.height.push(Seg { t0: t0 + 0.08, t1: t0 + 0.22, from: now.height, to: DOT, curve: Curve::Away });
        for (id, pose) in &now.chips {
            self.tracks.push(Track {
                id: *id,
                from: *pose,
                to: Pose { x: pose.x, y: FLOAT / 2.0, alpha: 0.0 },
                t0,
                t1: t0 + 0.12,
                curve: Curve::Away,
            });
        }
        t0 + 0.22
    }

    fn in_place(&mut self, now: &Frame, goal: &Goal) {
        self.duration = 0.44;
        self.width.push(Seg { t0: 0.0, t1: 0.44, from: now.width, to: goal.width(), curve: Curve::Spring });
        self.height.push(Seg { t0: 0.0, t1: 0.22, from: now.height, to: HEIGHT, curve: Curve::Smooth });
        for ((id, _), x) in goal.chips.iter().zip(goal.xs()) {
            let to = Pose { x, y: 0.0, alpha: 1.0 };
            let track = match now.chips.iter().find(|(shown, _)| shown == id) {
                Some((_, from)) => Track { id: *id, from: *from, to, t0: 0.0, t1: 0.42, curve: Curve::Spring },
                None => Track { id: *id, from: Pose { x, y: RISE, alpha: 0.0 }, to, t0: 0.08, t1: 0.4, curve: Curve::Spring },
            };
            self.tracks.push(track);
        }
        for (id, pose) in now.chips.iter().filter(|(id, _)| !self.kept.contains(id)) {
            self.tracks.push(Track {
                id: *id,
                from: *pose,
                to: Pose { x: pose.x, y: FLOAT, alpha: 0.0 },
                t0: 0.0,
                t1: 0.2,
                curve: Curve::Away,
            });
        }
    }

    /// How long it takes, in seconds.
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// Whether the strip is hidden once it is over.
    pub fn hides(&self) -> bool {
        self.hides
    }

    /// The frame `s` seconds in. At the end (and after) only the chips
    /// that stay are in it.
    pub fn at(&self, s: f64) -> Frame {
        let over = s >= self.duration;
        let s = s.clamp(0.0, self.duration);
        let place = match self.relocate {
            Some((at, to)) if s >= at => to,
            _ => self.place,
        };
        let mut chips: Vec<(u64, Pose)> = Vec::new();
        for tr in &self.tracks {
            let known = chips.iter().position(|(id, _)| *id == tr.id);
            // Not started: the chip stays with its earlier track, or
            // waits at this one's start.
            if s < tr.t0 && known.is_some() {
                continue;
            }
            let pose = if s >= tr.t1 {
                tr.to
            } else {
                let p = progress(s, tr.t0, tr.t1, tr.curve);
                let mix = |a: f64, b: f64| a + (b - a) * p;
                Pose { x: mix(tr.from.x, tr.to.x), y: mix(tr.from.y, tr.to.y), alpha: mix(tr.from.alpha, tr.to.alpha).clamp(0.0, 1.0) }
            };
            match known {
                Some(i) => chips[i].1 = pose,
                None => chips.push((tr.id, pose)),
            }
        }
        if over {
            // Only the chips that stay, in their order on the glass.
            chips = self.kept.iter().filter_map(|id| chips.iter().find(|(c, _)| c == id).copied()).collect();
        }
        Frame { place, width: value(&self.width, s).max(0.0), height: value(&self.height, s).max(0.0), chips }
    }

    /// The widest the glass gets: the room its window needs.
    pub fn widest(&self) -> f64 {
        // The spring passes its end by under 4% of the change.
        self.width.iter().map(|g| g.from.max(g.to) + if g.curve == Curve::Spring { (g.to - g.from).abs() * 0.04 } else { 0.0 }).fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(place: (f64, f64), chips: &[(u64, f64)]) -> Goal {
        Goal { place, chips: chips.to_vec() }
    }

    fn pose(f: &Frame, id: u64) -> Option<Pose> {
        f.chips.iter().find(|(i, _)| *i == id).map(|(_, p)| *p)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// Sampled at 120 Hz, nothing jumps: chips move at most `step` between
    /// frames, and the glass (which is quick as it springs open) at most
    /// 30 points.
    fn smooth(t: &Timeline, step: f64) {
        let n = (t.duration() * 120.0).ceil() as usize;
        let mut last = t.at(0.0);
        for i in 1..=n {
            let f = t.at(t.duration() * i as f64 / n as f64);
            if f.place == last.place {
                assert!((f.width - last.width).abs() <= 30.0, "width jumps at frame {i}: {} → {}", last.width, f.width);
                assert!((f.height - last.height).abs() <= step, "height jumps at frame {i}");
                for (id, p) in &f.chips {
                    if let Some(q) = pose(&last, *id) {
                        assert!((p.x - q.x).abs() <= step && (p.y - q.y).abs() <= step, "chip {id} jumps at frame {i}");
                        assert!((p.alpha - q.alpha).abs() <= 0.2, "chip {id} flashes at frame {i}");
                    }
                }
            }
            last = f;
        }
    }

    #[test]
    fn curves_start_at_nought_and_end_at_one() {
        for c in [Curve::Smooth, Curve::Spring, Curve::Away] {
            assert!(close(c.at(0.0), 0.0) && close(c.at(1.0), 1.0), "{c:?}");
        }
        let peak = (0..=100).map(|i| Curve::Spring.at(i as f64 / 100.0)).fold(0.0, f64::max);
        assert!(peak > 1.02 && peak < 1.04, "the spring passes the end a little: {peak}");
    }

    #[test]
    fn layout_centres_the_chips() {
        let g = goal((500.0, 40.0), &[(1, 100.0), (2, 60.0)]);
        assert_eq!(g.width(), PAD + 100.0 + GAP + 60.0 + PAD);
        let f = g.frame();
        assert_eq!((f.width, f.height), (171.0, HEIGHT));
        assert_eq!(pose(&f, 1).map(|p| p.x), Some(-81.5));
        assert_eq!(pose(&f, 2).map(|p| p.x), Some(21.5));
        assert_eq!(glass_width([]), 2.0 * PAD);
    }

    #[test]
    fn grows_from_a_dot() {
        let g = goal((500.0, 40.0), &[(1, 100.0), (2, 60.0), (3, 80.0)]);
        let t = Timeline::show(None, &g);
        let first = t.at(0.0);
        assert_eq!((first.width, first.height, first.place), (DOT, DOT, g.place));
        assert!(first.chips.iter().all(|(_, p)| p.alpha == 0.0), "chips start unseen");
        // A circle before it stretches.
        let round = t.at(0.14);
        assert!(close(round.width, HEIGHT) && round.height > 30.0);
        assert_eq!(t.at(t.duration()), g.frame());
        assert_eq!(t.at(t.duration() + 1.0), g.frame());
        assert!(!t.hides());
        assert!(t.duration() < 0.7, "quick: {}", t.duration());
        // The middle chip shows before the outer ones.
        let mid = t.at(0.3);
        assert!(pose(&mid, 2).unwrap().alpha > pose(&mid, 1).unwrap().alpha);
        smooth(&t, 12.0);
        assert!(t.widest() >= g.width() && t.widest() < g.width() * 1.05);
    }

    #[test]
    fn chips_glide_when_an_app_leaves_and_another_joins() {
        let before = goal((500.0, 40.0), &[(1, 100.0), (2, 60.0), (3, 80.0)]).frame();
        // 2 comes forward and leaves the list; 4 (the app left) joins in front.
        let g = goal((500.0, 40.0), &[(4, 90.0), (1, 100.0), (3, 80.0)]);
        let t = Timeline::show(Some(&before), &g);
        assert_eq!(t.at(0.0).width, before.width);
        let first = t.at(0.0);
        for id in [1, 2, 3] {
            assert_eq!(pose(&first, id), pose(&before, id), "chip {id} starts where it was");
        }
        assert_eq!(pose(&first, 4).map(|p| p.alpha), Some(0.0));
        let mid = t.at(0.1);
        let leaving = pose(&mid, 2).unwrap();
        assert!(leaving.alpha < 1.0 && leaving.y < 0.0, "the old chip floats up and fades");
        assert_eq!(leaving.x, pose(&before, 2).unwrap().x);
        let end = t.at(t.duration());
        assert_eq!(end, g.frame());
        assert_eq!(pose(&end, 2), None, "gone at the end");
        smooth(&t, 12.0);
    }

    #[test]
    fn a_new_change_starts_from_where_the_last_had_got_to() {
        let a = goal((500.0, 40.0), &[(1, 100.0), (2, 60.0)]);
        let b = goal((500.0, 40.0), &[(2, 60.0), (3, 80.0)]);
        let c = goal((500.0, 40.0), &[(3, 80.0), (1, 100.0)]);
        let first = Timeline::show(Some(&a.frame()), &b);
        let mid = first.at(0.15);
        let second = Timeline::show(Some(&mid), &c);
        let start = second.at(0.0);
        assert!(close(start.width, mid.width) && close(start.height, mid.height));
        for (id, p) in &mid.chips {
            assert_eq!(pose(&start, *id), Some(*p), "chip {id} carries on from mid-way");
        }
        assert_eq!(second.at(second.duration()), c.frame());
        // Interrupted while growing from a dot, too.
        let growing = Timeline::show(None, &a).at(0.2);
        let next = Timeline::show(Some(&growing), &b);
        assert!(close(next.at(0.0).width, growing.width));
        assert_eq!(next.at(next.duration()), b.frame());
    }

    #[test]
    fn moves_by_shrinking_away_and_growing_at_the_new_place() {
        let top = goal((500.0, 40.0), &[(1, 100.0), (2, 60.0)]);
        let bottom = goal((500.0, 900.0), &[(1, 100.0), (2, 60.0)]);
        let t = Timeline::show(Some(&top.frame()), &bottom);
        assert_eq!(t.at(0.0), top.frame());
        let before = t.at(0.2199);
        assert_eq!(before.place, top.place);
        assert!(before.width < DOT + 1.0 && before.chips.iter().all(|(_, p)| p.alpha == 0.0), "a dot, chips gone, before it jumps");
        let after = t.at(0.2201);
        assert_eq!(after.place, bottom.place);
        assert!(after.width < DOT + 1.0 && after.chips.iter().all(|(_, p)| p.alpha == 0.0));
        assert_eq!(t.at(t.duration()), bottom.frame());
        // Moved and changed at once: at rest it is the new layout exactly.
        let other = goal((500.0, 900.0), &[(2, 60.5), (3, 80.25), (1, 100.0)]);
        let t2 = Timeline::show(Some(&top.frame()), &other);
        assert_eq!(t2.at(t2.duration()), other.frame());
        smooth(&t, 12.0);
    }

    #[test]
    fn shrinks_to_a_dot_to_hide() {
        let shown = goal((500.0, 40.0), &[(1, 100.0), (2, 60.0)]).frame();
        let t = Timeline::hide(&shown);
        assert!(t.hides());
        assert_eq!(t.at(0.0), shown);
        let end = t.at(t.duration());
        assert_eq!((end.width, end.height), (DOT, DOT));
        assert!(end.chips.is_empty());
        assert!(t.duration() < 0.3);
        smooth(&t, 12.0);
        // Shown again while going: it grows back from where it was.
        let going = t.at(0.1);
        let back = Timeline::show(Some(&going), &goal((500.0, 40.0), &[(7, 100.0)]));
        assert!(close(back.at(0.0).width, going.width));
        assert_eq!(back.at(back.duration()).chips.len(), 1);
    }
}
