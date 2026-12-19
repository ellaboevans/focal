//! Focus sessions on the Mac (ADR-043): the clock the engine runs on and
//! the sound when a session's time is up. "Focus session done" is a card
//! of Focal's (`panel::FocusCard`). The timer and its rules are
//! `focal_core::focus`.

use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_app_kit::NSSound;
use objc2_foundation::{NSString, NSTimer};

/// Seconds on a clock that keeps counting while the Mac sleeps:
/// `CLOCK_MONOTONIC`, not `Instant`'s `CLOCK_UPTIME_RAW`, which stops. A
/// session (and a guest lock's time limit) ends at its time whether the
/// Mac was awake or not.
pub fn clock() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // Can't fail for this clock; a zero would only start the count at 0.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

/// The system sound the chime is made of: a glass bell.
const CHIME: &str = "/System/Library/Sounds/Glass.aiff";
/// The bell, then its echo this much later (s), softer: one strike that
/// rings on, rather than an alert. Loud enough to hear over music at an
/// ordinary volume; the system's own volume still scales it.
const ECHO_AFTER: f64 = 0.42;
const STRIKE: f32 = 0.9;
const ECHO: f32 = 0.4;

thread_local! {
    /// The sounds playing, kept until the next chime.
    static PLAYING: RefCell<Vec<Retained<NSSound>>> = const { RefCell::new(Vec::new()) };
}

fn strike(volume: f32) {
    let Some(sound) = NSSound::initWithContentsOfFile_byReference(NSSound::alloc(), &NSString::from_str(CHIME), true) else {
        log::warn!("focus: no {CHIME} to play");
        return;
    };
    sound.setVolume(volume);
    sound.play();
    PLAYING.with_borrow_mut(|p| p.push(sound));
}

/// The soft sound at the end of a session.
pub fn chime() {
    PLAYING.with_borrow_mut(Vec::clear);
    strike(STRIKE);
    let echo = RcBlock::new(|_t: NonNull<NSTimer>| strike(ECHO));
    let _ = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(ECHO_AFTER, false, &echo) };
}
