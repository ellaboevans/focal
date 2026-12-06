//! Pointer-shake gestures (ADR-010, ADR-022). The detector from spike S8
//! (spikes/shake-detector, with its thresholds and tests) counts quick
//! direction reversals along one axis inside a time window; [`Gestures`]
//! turns a detection into a command: a plain shake toggles the blur, a
//! Shift-shake peeks behind it. Pure: feed it pointer samples.
//!
//! A "stroke" runs from one turning point to the next. A turning point is
//! found when the pointer retreats from its furthest point by more than a
//! small hysteresis, so jitter does not count. A stroke is *valid* when it
//! is long enough, fast enough, short enough in time and mostly along the
//! axis. A shake is a chain of consecutive valid strokes, all inside the
//! time window, with at least `min_reversals` reversals (strokes - 1).

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Milliseconds since the start of the trace.
    pub t: f64,
    /// Pointer position in points (logical pixels).
    pub x: f64,
    pub y: f64,
    /// A mouse button is held (dragging): never a shake.
    pub buttons: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub min_reversals: usize,
    pub min_stroke: f64,
    pub min_peak_speed: f64,
    pub max_stroke_ms: f64,
    pub window_ms: f64,
    pub max_drift: f64,
    pub cooldown_ms: f64,
    pub hysteresis: f64,
    /// After a detection, the pointer must stop shaking (no valid stroke on
    /// either axis) for this long before another shake can fire. A long
    /// shake therefore toggles once, not on-off-on.
    pub rearm_quiet_ms: f64,
    /// Fast path for crisp shakes: if the last `fast_reversals + 1` strokes
    /// are all short in time and long in distance, fewer reversals suffice.
    /// Real shakes are a steady rhythm of quick strokes; normal mouse use that
    /// happens to reverse mixes in slower strokes.
    pub fast_reversals: usize,
    pub fast_max_stroke_ms: f64,
    pub fast_min_stroke: f64,
}

impl Config {
    /// Sensitivity 1 (hardest to trigger) to 10 (easiest).
    pub fn for_sensitivity(s: u8) -> Self {
        let s = s.clamp(1, 10);
        let k = (s - 1) as f64 / 9.0;
        let lerp = |a: f64, b: f64| a + (b - a) * k;
        Self {
            min_reversals: match s {
                1..=3 => 4,
                4..=7 => 3,
                _ => 2,
            },
            min_stroke: lerp(90.0, 25.0),
            min_peak_speed: lerp(2000.0, 600.0),
            max_stroke_ms: lerp(250.0, 450.0),
            window_ms: lerp(600.0, 1000.0),
            max_drift: 0.6,
            cooldown_ms: 700.0,
            hysteresis: 4.0,
            rearm_quiet_ms: 800.0,
            fast_reversals: 2,
            fast_max_stroke_ms: 200.0,
            fast_min_stroke: 150.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detection {
    pub t: f64,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug)]
struct Stroke {
    start_t: f64,
    duration: f64,
    length: f64,
    valid: bool,
}

/// Tracks strokes along one axis.
#[derive(Clone, Debug, Default)]
struct Axis {
    /// Turning point the current stroke started from.
    origin: Option<(f64, f64)>, // (t, pos)
    /// Furthest point reached in the current direction.
    extreme: Option<(f64, f64)>,
    dir: f64, // +1, -1 or 0 (undecided)
    peak_speed: f64,
    drift: f64,
    chain: Vec<Stroke>,
}

impl Axis {
    /// Feed one step; returns a finished stroke when the pointer turns.
    fn step(&mut self, cfg: &Config, t: f64, pos: f64, speed: f64, off_axis: f64) -> Option<Stroke> {
        let (Some(origin), Some(extreme)) = (self.origin, self.extreme) else {
            self.origin = Some((t, pos));
            self.extreme = Some((t, pos));
            return None;
        };
        self.drift += off_axis;
        if self.dir == 0.0 {
            let d = pos - origin.1;
            if d.abs() > cfg.hysteresis {
                self.dir = d.signum();
                self.extreme = Some((t, pos));
                self.peak_speed = speed;
            }
            return None;
        }
        if (pos - extreme.1) * self.dir >= 0.0 {
            // Still moving the same way: extend.
            self.extreme = Some((t, pos));
            self.peak_speed = self.peak_speed.max(speed);
            return None;
        }
        if (extreme.1 - pos).abs() <= cfg.hysteresis {
            return None; // jitter
        }
        // Turned: the stroke ran from origin to extreme.
        let length = (extreme.1 - origin.1).abs();
        let duration = extreme.0 - origin.0;
        let stroke = Stroke {
            start_t: origin.0,
            duration,
            length,
            valid: length >= cfg.min_stroke
                && self.peak_speed >= cfg.min_peak_speed
                && duration <= cfg.max_stroke_ms
                && self.drift <= cfg.max_drift * length,
        };
        self.origin = Some(extreme);
        self.extreme = Some((t, pos));
        self.dir = -self.dir;
        self.peak_speed = speed;
        self.drift = 0.0;
        Some(stroke)
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

pub struct Detector {
    cfg: Config,
    last: Option<Sample>,
    x: Axis,
    y: Axis,
    cooldown_until: f64,
    armed: bool,
    last_valid_stroke: f64,
}

impl Detector {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            last: None,
            x: Axis::default(),
            y: Axis::default(),
            cooldown_until: f64::MIN,
            armed: true,
            last_valid_stroke: f64::MIN,
        }
    }

    pub fn push(&mut self, s: Sample) -> Option<Detection> {
        let prev = self.last.replace(s)?;
        if s.buttons {
            self.x.reset();
            self.y.reset();
            return None;
        }
        let dt = (s.t - prev.t).max(1e-3);
        let (dx, dy) = (s.x - prev.x, s.y - prev.y);
        let (vx, vy) = (dx.abs() / dt * 1000.0, dy.abs() / dt * 1000.0);
        let cfg = self.cfg;
        let mut fired = false;
        for (axis, pos, speed, off) in [(&mut self.x, s.x, vx, dy.abs()), (&mut self.y, s.y, vy, dx.abs())] {
            if let Some(stroke) = axis.step(&cfg, s.t, pos, speed, off) {
                if stroke.valid {
                    axis.chain.push(stroke);
                    self.last_valid_stroke = s.t;
                } else {
                    axis.chain.clear();
                }
                // Keep only strokes inside the window.
                axis.chain.retain(|k| s.t - k.start_t <= cfg.window_ms);
                let n = axis.chain.len();
                let crisp = n > cfg.fast_reversals
                    && axis.chain[n - cfg.fast_reversals - 1..]
                        .iter()
                        .all(|k| k.duration <= cfg.fast_max_stroke_ms && k.length >= cfg.fast_min_stroke);
                if (n > cfg.min_reversals || crisp) && s.t >= self.cooldown_until && self.armed {
                    fired = true;
                }
            }
            // A stroke that has run too long without turning breaks the chain.
            if let Some(origin) = axis.origin
                && axis.dir != 0.0
                && s.t - origin.0 > cfg.max_stroke_ms * 2.0
            {
                axis.chain.clear();
            }
        }
        if !self.armed && s.t - self.last_valid_stroke >= cfg.rearm_quiet_ms {
            self.armed = true;
        }
        if fired {
            self.armed = false;
            self.cooldown_until = s.t + cfg.cooldown_ms;
            self.x.chain.clear();
            self.y.chain.clear();
            return Some(Detection { t: s.t, shift: s.shift });
        }
        None
    }
}

/// Run a detector over a whole trace.
pub fn detect(cfg: Config, samples: &[Sample]) -> Vec<Detection> {
    let mut d = Detector::new(cfg);
    samples.iter().filter_map(|s| d.push(*s)).collect()
}

/// A peek lasts at least this long, and for as long as Shift stays held
/// (ADR-022).
pub const PEEK_MIN_MS: f64 = 2000.0;

/// Shake detection plus what each shake does.
pub struct Gestures {
    settings: crate::settings::Gestures,
    detector: Detector,
    /// When the current peek started (ms), if one is running.
    peek_since: Option<f64>,
}

impl Gestures {
    pub fn new(settings: &crate::settings::Gestures) -> Self {
        Self {
            settings: settings.clone(),
            detector: Detector::new(Config::for_sensitivity(settings.sensitivity as u8)),
            peek_since: None,
        }
    }

    /// Apply new settings. A new sensitivity starts a fresh detector.
    pub fn configure(&mut self, settings: &crate::settings::Gestures) {
        if settings.sensitivity != self.settings.sensitivity {
            self.detector = Detector::new(Config::for_sensitivity(settings.sensitivity as u8));
        }
        self.settings = settings.clone();
    }

    /// Whether the pointer needs sampling at all.
    pub fn enabled(&self) -> bool {
        self.settings.shake_toggle
            || self.settings.shake_peek
            || self.peek_since.is_some()
            || self.settings.corner_peek != crate::settings::ScreenCorner::Off
    }

    pub fn peeking(&self) -> bool {
        self.peek_since.is_some()
    }

    /// Feed one pointer sample; returns a command to run, if any.
    pub fn push(&mut self, s: Sample) -> Option<crate::Command> {
        use crate::{Command, Suspension};
        if let Some(since) = self.peek_since
            && s.t - since >= PEEK_MIN_MS
            && !s.shift
        {
            self.peek_since = None;
            return Some(Command::Resume(Suspension::Peek));
        }
        let detection = self.detector.push(s)?;
        if detection.shift {
            if self.settings.shake_peek && self.peek_since.is_none() {
                self.peek_since = Some(detection.t);
                return Some(Command::Suspend(Suspension::Peek));
            }
            None
        } else if self.settings.shake_toggle {
            // Toggling also ends a peek (the engine clears it).
            self.peek_since = None;
            Some(Command::Toggle)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 120 Hz samples of a path given as a function of time in ms.
    fn trace(ms: f64, f: impl Fn(f64) -> (f64, f64)) -> Vec<Sample> {
        (0..=(ms / 8.333) as usize)
            .map(|i| {
                let t = i as f64 * 8.333;
                let (x, y) = f(t);
                Sample { t, x, y, buttons: false, shift: false }
            })
            .collect()
    }

    fn shake(amplitude: f64, hz: f64) -> impl Fn(f64) -> (f64, f64) {
        move |t| (500.0 + amplitude * (t / 1000.0 * hz * std::f64::consts::TAU).sin(), 400.0)
    }

    #[test]
    fn a_brisk_side_to_side_shake_fires_at_default_sensitivity() {
        let d = detect(Config::for_sensitivity(5), &trace(1200.0, shake(120.0, 4.0)));
        assert!(!d.is_empty(), "no detection");
        assert!(d[0].t < 800.0, "too slow: {}", d[0].t);
    }

    #[test]
    fn a_vertical_shake_fires_too() {
        let d = detect(Config::for_sensitivity(5), &trace(1200.0, |t| {
            let (x, _) = shake(120.0, 4.0)(t);
            (400.0, x)
        }));
        assert!(!d.is_empty());
    }

    #[test]
    fn a_fast_straight_fling_does_not_fire() {
        let d = detect(Config::for_sensitivity(10), &trace(600.0, |t| (t * 3.0, 300.0)));
        assert!(d.is_empty());
    }

    #[test]
    fn a_slow_wobble_does_not_fire() {
        let d = detect(Config::for_sensitivity(5), &trace(4000.0, shake(120.0, 0.6)));
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn tiny_jitter_does_not_fire() {
        let d = detect(Config::for_sensitivity(10), &trace(2000.0, shake(3.0, 8.0)));
        assert!(d.is_empty());
    }

    #[test]
    fn nothing_fires_while_a_button_is_held() {
        let mut s = trace(1200.0, shake(120.0, 4.0));
        s.iter_mut().for_each(|s| s.buttons = true);
        assert!(detect(Config::for_sensitivity(10), &s).is_empty());
    }

    #[test]
    fn cooldown_limits_a_long_shake_to_one_detection_per_window() {
        let d = detect(Config::for_sensitivity(5), &trace(1500.0, shake(120.0, 4.0)));
        for w in d.windows(2) {
            assert!(w[1].t - w[0].t >= 700.0);
        }
    }

    #[test]
    fn a_long_continuous_shake_fires_once() {
        let d = detect(Config::for_sensitivity(5), &trace(3000.0, shake(300.0, 5.0)));
        assert_eq!(d.len(), 1, "{d:?}");
    }

    #[test]
    fn two_shakes_with_a_pause_fire_twice() {
        let mut s = trace(1200.0, shake(300.0, 5.0));
        let pause_end = 1200.0 + 1200.0;
        s.extend(trace(1200.0, shake(300.0, 5.0)).into_iter().map(|mut k| {
            k.t += pause_end;
            k
        }));
        // Pause: pointer still for 1.2 s between them (re-arm needs 0.8 s).
        s.sort_by(|a, b| a.t.total_cmp(&b.t));
        assert_eq!(detect(Config::for_sensitivity(5), &s).len(), 2);
    }

    #[test]
    fn crisp_shakes_fire_after_three_strokes() {
        // 5 Hz, 300 pt amplitude: 100 ms strokes of 600 pt.
        let d = detect(Config::for_sensitivity(5), &trace(1200.0, shake(300.0, 5.0)));
        assert!(d[0].t < 400.0, "{d:?}");
    }

    #[test]
    fn shift_is_reported() {
        let mut s = trace(1200.0, shake(120.0, 4.0));
        s.iter_mut().for_each(|s| s.shift = true);
        assert!(detect(Config::for_sensitivity(5), &s)[0].shift);
    }

    #[test]
    fn lower_sensitivity_is_stricter() {
        // A gentle shake (80 pt strokes, peak about 750 pt/s): fires when
        // sensitive, not when strict.
        let gentle = trace(1500.0, shake(40.0, 3.0));
        assert!(!detect(Config::for_sensitivity(10), &gentle).is_empty());
        assert!(detect(Config::for_sensitivity(1), &gentle).is_empty());
    }
}

#[cfg(test)]
mod gesture_tests {
    use super::*;
    use crate::{Command, Suspension};

    fn samples(from: f64, ms: f64, shift: bool, shaking: bool) -> Vec<Sample> {
        (0..=(ms / 8.333) as usize)
            .map(|i| {
                let t = from + i as f64 * 8.333;
                let x = if shaking { 500.0 + 300.0 * (t / 1000.0 * 5.0 * std::f64::consts::TAU).sin() } else { 500.0 };
                Sample { t, x, y: 400.0, buttons: false, shift }
            })
            .collect()
    }

    fn run(g: &mut Gestures, s: Vec<Sample>) -> Vec<Command> {
        s.into_iter().filter_map(|s| g.push(s)).collect()
    }

    #[test]
    fn a_shake_toggles() {
        let mut g = Gestures::new(&crate::settings::Gestures::default());
        assert_eq!(run(&mut g, samples(0.0, 1200.0, false, true)), vec![Command::Toggle]);
    }

    #[test]
    fn a_shift_shake_peeks_for_at_least_two_seconds_then_while_shift_is_held() {
        let mut g = Gestures::new(&crate::settings::Gestures::default());
        let start = run(&mut g, samples(0.0, 1200.0, true, true));
        assert_eq!(start, vec![Command::Suspend(Suspension::Peek)]);
        assert!(g.peeking());
        // Shift still held at 3 s: still peeking.
        assert!(run(&mut g, samples(1300.0, 2000.0, true, false)).is_empty());
        // Released: the peek ends.
        assert_eq!(run(&mut g, samples(3400.0, 100.0, false, false)), vec![Command::Resume(Suspension::Peek)]);
        assert!(!g.peeking());
    }

    #[test]
    fn a_quick_shift_release_still_peeks_for_two_seconds() {
        let mut g = Gestures::new(&crate::settings::Gestures::default());
        let mut cmds = run(&mut g, samples(0.0, 600.0, true, true));
        cmds.extend(run(&mut g, samples(700.0, 1000.0, false, false)));
        assert_eq!(cmds, vec![Command::Suspend(Suspension::Peek)], "not over before 2 s");
        let end = run(&mut g, samples(1800.0, 1000.0, false, false));
        assert_eq!(end, vec![Command::Resume(Suspension::Peek)]);
    }

    #[test]
    fn actions_can_be_turned_off() {
        let off = crate::settings::Gestures { shake_toggle: false, shake_peek: false, ..Default::default() };
        let mut g = Gestures::new(&off);
        assert!(!g.enabled());
        assert!(run(&mut g, samples(0.0, 1200.0, false, true)).is_empty());
        assert!(run(&mut g, samples(3000.0, 1200.0, true, true)).is_empty());
    }
}
