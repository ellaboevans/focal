//! Fades and window-to-window transitions. Each display has two overlay
//! windows ("slots"). Turning the blur on or off fades the current slot.
//! When the window to keep sharp changes, the two crossfade: the spare slot
//! is ordered below the new window and fades in while the old slot fades
//! out where it is, so the window you left blurs gradually instead of in
//! one frame. The window you switched to is above both slots, so it is
//! sharp at once, which is the feedback you want from a click.
//!
//! Pure and clock-free: callers pass the time in seconds, and draw what
//! [`Fader::view`] returns.

use crate::geometry::WindowId;

/// What a display's overlay should end up as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Hidden,
    /// Directly below this window; `None` means behind every window.
    Below(Option<WindowId>),
}

/// How to draw one slot right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotView {
    /// 0 = hidden (order the window out); up to 1 = the full opacity.
    pub level: f64,
    pub below: Option<WindowId>,
    /// Keep it directly below `below` as the stack changes. Only the
    /// current slot does; a slot fading out stays where it is, since the
    /// window it was below may be gone.
    pub tracks: bool,
    /// A show or hide on its own, not a crossfade between windows: the
    /// other slot is hidden. Such a fade may be drawn as a reveal from
    /// the pointer instead.
    pub alone: bool,
    /// The level is going up (showing).
    pub rising: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Ramp {
    from: f64,
    to: f64,
    start: f64,
    duration: f64,
}

impl Ramp {
    const fn at_rest(level: f64) -> Self {
        Self { from: level, to: level, start: 0.0, duration: 0.0 }
    }

    fn progress(&self, now: f64) -> f64 {
        if self.duration <= 0.0 { 1.0 } else { ((now - self.start) / self.duration).clamp(0.0, 1.0) }
    }

    fn at(&self, now: f64) -> f64 {
        let p = self.progress(now);
        // Smoothstep: no jump in speed at either end.
        self.from + (self.to - self.from) * p * p * (3.0 - 2.0 * p)
    }

    fn done(&self, now: f64) -> bool {
        self.progress(now) >= 1.0
    }

    fn to(from: f64, to: f64, now: f64, duration: f64) -> Self {
        Self { from, to, start: now, duration }
    }
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    below: Option<WindowId>,
    ramp: Ramp,
}

#[derive(Clone, Debug)]
pub struct Fader {
    slots: [Slot; 2],
    current: usize,
    target: Target,
}

impl Default for Fader {
    fn default() -> Self {
        Self::new()
    }
}

impl Fader {
    pub fn new() -> Self {
        let hidden = Slot { below: None, ramp: Ramp::at_rest(0.0) };
        Self { slots: [hidden; 2], current: 0, target: Target::Hidden }
    }

    pub fn target(&self) -> Target {
        self.target
    }

    /// Move towards `target`, taking `duration` seconds for a full fade
    /// (0: at once). Calling it again with the same target changes nothing,
    /// so it is safe to call on every observation.
    pub fn set(&mut self, target: Target, now: f64, duration: f64) {
        if target == self.target {
            return;
        }
        let cur = self.current;
        let level = self.slots[cur].ramp.at(now);
        match (self.target, target) {
            (_, Target::Hidden) => {
                // A partial fade takes the matching part of the time.
                self.slots[cur].ramp = Ramp::to(level, 0.0, now, duration * level);
            }
            (Target::Hidden, Target::Below(b)) if level <= 0.0 || self.slots[cur].below == b => {
                // Nothing showing, or fading out from this same place:
                // fade (back) in where it is.
                self.slots[cur].below = b;
                self.slots[cur].ramp = Ramp::to(level, 1.0, now, duration * (1.0 - level));
            }
            (_, Target::Below(b)) => {
                let new = 1 - cur;
                let spare = self.slots[new].ramp.at(now);
                self.slots[cur].ramp = Ramp::to(level, 0.0, now, duration);
                self.slots[new].below = b;
                self.slots[new].ramp = Ramp::to(spare, 1.0, now, duration);
                self.current = new;
            }
        }
        self.target = target;
    }

    pub fn view(&self, now: f64) -> [SlotView; 2] {
        let tracking = self.target != Target::Hidden;
        [0, 1].map(|i| SlotView {
            level: self.slots[i].ramp.at(now),
            below: self.slots[i].below,
            tracks: tracking && i == self.current,
            alone: self.slots[1 - i].ramp.at(now) <= 0.0,
            rising: self.slots[i].ramp.to > self.slots[i].ramp.from,
        })
    }

    /// Jump to the end of any fade in progress.
    pub fn settle(&mut self) {
        for s in &mut self.slots {
            s.ramp = Ramp::at_rest(s.ramp.to);
        }
    }

    /// Whether any slot is still changing: keep drawing frames until not.
    pub fn animating(&self, now: f64) -> bool {
        self.slots.iter().any(|s| !s.ramp.done(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Binary-exact times, so levels compare exactly.
    const D: f64 = 0.25;

    fn levels(f: &Fader, now: f64) -> [f64; 2] {
        f.view(now).map(|v| v.level)
    }

    #[test]
    fn fades_in_and_out() {
        let mut f = Fader::new();
        assert!(!f.animating(0.0));
        f.set(Target::Below(Some(1)), 0.0, D);
        assert!(f.animating(0.125));
        assert_eq!(levels(&f, 0.125), [0.5, 0.0]);
        assert_eq!(levels(&f, 0.25), [1.0, 0.0]);
        assert!(!f.animating(0.25));
        let v = f.view(0.25)[0];
        assert_eq!((v.below, v.tracks), (Some(1), true));

        f.set(Target::Hidden, 1.0, D);
        assert!(!f.view(1.0)[0].tracks, "a slot fading out stays put");
        assert_eq!(levels(&f, 1.25), [0.0, 0.0]);
    }

    #[test]
    fn says_whether_a_fade_is_a_show_or_hide_on_its_own() {
        let mut f = Fader::new();
        f.set(Target::Below(Some(1)), 0.0, D);
        let v = f.view(0.125)[0];
        assert!(v.alone && v.rising, "turning on");
        f.set(Target::Below(Some(2)), 1.0, D);
        let [old, new] = f.view(1.125);
        assert!(!old.alone && !new.alone, "a crossfade");
        f.set(Target::Hidden, 2.0, D);
        let v = f.view(2.125)[1];
        assert!(v.alone && !v.rising, "turning off");
    }

    #[test]
    fn same_target_is_a_no_op() {
        let mut f = Fader::new();
        f.set(Target::Below(Some(1)), 0.0, D);
        f.set(Target::Below(Some(1)), 0.1875, D);
        assert_eq!(levels(&f, 0.25), [1.0, 0.0], "the first fade was not restarted");
    }

    #[test]
    fn crossfades_between_windows() {
        let mut f = Fader::new();
        f.set(Target::Below(Some(1)), 0.0, 0.0);
        f.set(Target::Below(Some(2)), 1.0, D);
        let [old, new] = f.view(1.125);
        assert_eq!((old.below, old.tracks, old.level), (Some(1), false, 0.5));
        assert_eq!((new.below, new.tracks, new.level), (Some(2), true, 0.5));
        assert_eq!(levels(&f, 1.25), [0.0, 1.0]);
    }

    #[test]
    fn switching_back_mid_crossfade_reverses_smoothly() {
        let mut f = Fader::new();
        f.set(Target::Below(Some(1)), 0.0, 0.0);
        f.set(Target::Below(Some(2)), 1.0, D);
        f.set(Target::Below(Some(1)), 1.125, D);
        // Slot 0 is still below window 1 at half strength: it picks up
        // from there rather than jumping.
        let [a, b] = f.view(1.125);
        assert_eq!((a.below, a.tracks, a.level), (Some(1), true, 0.5));
        assert_eq!((b.below, b.tracks, b.level), (Some(2), false, 0.5));
        assert_eq!(levels(&f, 1.375), [1.0, 0.0]);
    }

    #[test]
    fn turning_back_on_mid_fade_out_reverses_in_place() {
        let mut f = Fader::new();
        f.set(Target::Below(Some(1)), 0.0, 0.0);
        f.set(Target::Hidden, 1.0, D);
        f.set(Target::Below(Some(1)), 1.125, D);
        assert_eq!(levels(&f, 1.125), [0.5, 0.0], "no crossfade, no jump");
        // The way back is the half it had covered.
        assert_eq!(levels(&f, 1.25), [1.0, 0.0]);
    }

    #[test]
    fn a_new_window_mid_fade_out_crossfades() {
        let mut f = Fader::new();
        f.set(Target::Below(Some(1)), 0.0, 0.0);
        f.set(Target::Hidden, 1.0, D);
        f.set(Target::Below(Some(2)), 1.125, D);
        let [a, b] = f.view(1.125);
        assert_eq!((a.below, a.level), (Some(1), 0.5));
        assert_eq!((b.below, b.level, b.tracks), (Some(2), 0.0, true));
    }

    #[test]
    fn zero_duration_is_immediate() {
        let mut f = Fader::new();
        f.set(Target::Below(None), 0.0, 0.0);
        assert_eq!(levels(&f, 0.0), [1.0, 0.0]);
        f.set(Target::Below(Some(3)), 0.0, 0.0);
        assert_eq!(levels(&f, 0.0), [0.0, 1.0]);
        assert!(!f.animating(0.0));
    }

    #[test]
    fn settling_ends_a_fade() {
        let mut f = Fader::new();
        f.set(Target::Below(Some(1)), 0.0, 0.0);
        f.set(Target::Below(Some(2)), 1.0, D);
        f.settle();
        assert_eq!(levels(&f, 1.0), [0.0, 1.0]);
        assert!(!f.animating(1.0));
        assert_eq!(f.target(), Target::Below(Some(2)));
    }

    #[test]
    fn easing_is_symmetric_and_bounded() {
        let r = Ramp::to(0.0, 1.0, 0.0, 1.0);
        assert!((r.at(0.25) + r.at(0.75) - 1.0).abs() < 1e-12);
        assert_eq!((r.at(-1.0), r.at(2.0)), (0.0, 1.0));
    }
}
