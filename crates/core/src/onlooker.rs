//! The onlooker guard (ADR-044; experimental, ADR-030; macOS only so far).
//! With the owner's permission, Focal watches the built-in camera and puts
//! the privacy curtain up when a second face appears, and takes it down
//! again a few seconds after only one is left.
//!
//! This module is the decision: face counts over time in, "raise" or
//! "lift" out. It sees only what Vision reports for each frame (each
//! face's box, confidence and yaw), never a picture. The engine decides
//! whose curtain it is and when the camera may run; the adapter runs the
//! camera and Vision (spike S13, `spikes/onlooker-guard`).
//!
//! How a frame is counted:
//! - Faces Vision is unsure of ([`MIN_CONFIDENCE`]) or that are tiny
//!   ([`MIN_WIDTH`], someone far across the room) don't count.
//! - A face that doesn't move at all for [`FIXTURE_AFTER`] seconds is a
//!   picture (a poster, a photo on the wall) and stops counting until it
//!   moves. People are never still that long: in S13 a seated person's
//!   face stayed under [`STILL`] for 4.5 s at the most (and under twice
//!   that, 0.006, for 9 s, which is why the threshold is this tight).
//! - The largest face is the owner's, and never a picture. Any other face
//!   counts, if it is
//!   turned towards the screen (|yaw| ≤ [`LOOKING_YAW`]) when
//!   `only_looking` is on: someone walking past shows a profile.
//!
//! A second face in `frames` frames in a row raises the curtain; one face
//! or none for `clear_after` seconds lifts it.

use serde::{Deserialize, Serialize};

/// Frames analysed a second. The built-in camera can't run slower than 15
/// (S13): the connection delivers this many.
pub const FPS: f64 = 3.0;
/// Below this, Vision's face isn't counted (0–1).
pub const MIN_CONFIDENCE: f32 = 0.5;
/// A face narrower than this part of the frame isn't counted: about 30
/// pixels at 640×480, someone at the far side of a room.
pub const MIN_WIDTH: f64 = 0.045;
/// Faces turned further than this from the camera (degrees, either way)
/// aren't looking at the screen.
pub const LOOKING_YAW: f64 = 40.0;
/// A face whose centre moves less than this part of the frame between
/// frames, and whose width changes less than [`STILL_SIZE`], is still.
/// S13: a seated face moved less than this for 4.5 s at the most.
pub const STILL: f64 = 0.003;
pub const STILL_SIZE: f64 = 0.05;
/// A face still for this long is a picture, not a person (s).
pub const FIXTURE_AFTER: f64 = 8.0;
/// A face is the same as one in the last frame if its centre is this
/// close (part of the frame) and its width within a factor of this.
const MATCH_DISTANCE: f64 = 0.08;
const MATCH_SIZE: f64 = 1.5;
/// A face not seen for this long is forgotten (s); a picture after
/// [`FORGET_FIXTURE`], so someone walking in front of it doesn't make it
/// count again.
const FORGET: f64 = 2.0;
const FORGET_FIXTURE: f64 = 120.0;
/// After the owner takes the guard's curtain down, the guard rests this
/// long (s).
pub const PAUSE_AFTER_OWNER: f64 = 60.0;

/// What the curtain says when the guard put it up.
pub const NOTE: &str = "Someone else is looking";
pub const NOTE_DETAIL: &str = "Focal's onlooker guard hid the screen. It shows again a few seconds after they've gone, or press Hide Everything's shortcut.";
/// Said when a link or a phone asks to turn the guard on.
#[cfg(not(windows))]
pub const NOT_FROM_AFAR: &str = "the onlooker guard turns the camera on, so it's turned on at the Mac: More settings › Experimental, or \"focal guard on\"";
#[cfg(windows)]
pub const NOT_FROM_AFAR: &str = "the onlooker guard turns the camera on, so it's turned on at the PC: Settings › Experimental, or \"focal guard on\"";
/// Said where the guard isn't built yet.
pub const NOT_HERE: &str = "the onlooker guard is only on the Mac and Windows so far";

/// Why `request` from `source` is refused, if it is: turning the guard on
/// (or switching it) from a `focal://` link, which any web page can open,
/// or from a phone. Turning the camera on is done at the Mac. Turning it
/// off is fine from anywhere but a phone, which doesn't touch the guard.
pub fn refusal(request: &crate::remote::Request, source: crate::command::Source) -> Option<&'static str> {
    use crate::command::Source;
    use crate::remote::{Edit, Request, Switch};
    match (request, source) {
        (Request::Edit(Edit::OnlookerGuard(_)), Source::Phone) => Some(NOT_FROM_AFAR),
        (Request::Edit(Edit::OnlookerGuard(Switch::On | Switch::Toggle)), Source::Url) => Some(NOT_FROM_AFAR),
        _ => None,
    }
}

/// `[onlooker_guard]` in the settings file. Whether it is on is
/// `[experimental] onlooker_guard`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardSettings {
    /// A second face in this many frames in a row raises the curtain.
    pub frames: i64,
    /// Seconds with one face or none before it comes down.
    pub clear_after: i64,
    /// Count only faces turned towards the screen.
    pub only_looking: bool,
    /// Watch only while on battery power.
    pub battery_only: bool,
}

impl Default for GuardSettings {
    fn default() -> Self {
        Self { frames: 2, clear_after: 3, only_looking: true, battery_only: false }
    }
}

impl GuardSettings {
    pub(crate) fn validate(&mut self, warnings: &mut Vec<String>) {
        for (name, value, lo, hi) in [("onlooker_guard.frames", &mut self.frames, 1, 10), ("onlooker_guard.clear_after", &mut self.clear_after, 1, 60)] {
            let clamped = (*value).clamp(lo, hi);
            if clamped != *value {
                warnings.push(format!("{name} = {value} is outside {lo}–{hi}; using {clamped}"));
                *value = clamped;
            }
        }
    }
}

/// One face in a frame, as Vision reports it. The box is in parts of the
/// frame (0–1); yaw in degrees, `None` if Vision didn't say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub confidence: f32,
    pub yaw: Option<f64>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Face {
    fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// What the guard decided from a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Raise,
    Lift,
}

/// A face followed from frame to frame, to tell pictures from people.
#[derive(Clone, Debug)]
struct Track {
    centre: (f64, f64),
    w: f64,
    /// Still since then (s).
    still_since: f64,
    last_seen: f64,
}

impl Track {
    fn fixture(&self, now: f64) -> bool {
        now - self.still_since >= FIXTURE_AFTER
    }
}

/// The guard's state from frame to frame. Never saved.
#[derive(Clone, Debug, Default)]
pub struct Guard {
    /// Frames in a row with a second face.
    seen: u32,
    /// The guard's curtain is up.
    raised: bool,
    /// While raised: when one face or none was first seen again.
    clear_since: Option<f64>,
    /// Resting until then (s).
    paused_until: f64,
    tracks: Vec<Track>,
}

impl Guard {
    /// Whether the guard's curtain is up.
    pub fn raised(&self) -> bool {
        self.raised
    }

    /// Seconds left of a pause, if resting.
    pub fn paused(&self, now: f64) -> Option<f64> {
        (now < self.paused_until).then_some(self.paused_until - now)
    }

    /// The owner took the guard's curtain down: rest for
    /// [`PAUSE_AFTER_OWNER`], then start counting afresh.
    pub fn owner_lifted(&mut self, now: f64) {
        self.raised = false;
        self.seen = 0;
        self.clear_since = None;
        self.paused_until = now + PAUSE_AFTER_OWNER;
    }

    /// The curtain couldn't go up after all (a guest lock started, say).
    pub fn not_raised(&mut self) {
        self.raised = false;
        self.clear_since = None;
    }

    /// The guard was turned off: forget everything, pictures included.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The camera stopped (asleep, the lid closed): the count starts again
    /// when it is back. A curtain up stays up until frames say otherwise.
    pub fn camera_stopped(&mut self) {
        self.seen = 0;
        self.clear_since = None;
    }

    /// How many faces besides the owner's count in this frame, following
    /// each face to learn which are pictures.
    pub fn others(&mut self, faces: &[Face], now: f64, only_looking: bool) -> usize {
        let faces: Vec<&Face> = faces.iter().filter(|f| f.confidence >= MIN_CONFIDENCE && f.w >= MIN_WIDTH).collect();
        // Forget faces gone a while before matching: one back in the same
        // place after the camera was off hasn't been still all that time.
        self.tracks.retain(|t| now - t.last_seen <= if t.fixture(t.last_seen) { FORGET_FIXTURE } else { FORGET });
        // The owner: the largest face, closest to the camera. Never taken
        // for a picture however still they sit (S13: a seated face often
        // moves less than `STILL` between frames), so an onlooker can never
        // become "the owner" because the owner sat still.
        let owner = faces.iter().enumerate().max_by(|a, b| a.1.w.total_cmp(&b.1.w)).map(|(i, _)| i);
        let mut used = vec![false; self.tracks.len()];
        let mut fixture = Vec::with_capacity(faces.len());
        for (n, f) in faces.iter().enumerate() {
            let c = f.centre();
            let best = self
                .tracks
                .iter()
                .enumerate()
                .filter(|(i, t)| !used[*i] && (f.w / t.w).max(t.w / f.w) <= MATCH_SIZE)
                .map(|(i, t)| (i, ((c.0 - t.centre.0).powi(2) + (c.1 - t.centre.1).powi(2)).sqrt()))
                .filter(|(_, d)| *d <= MATCH_DISTANCE)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((i, moved)) => {
                    used[i] = true;
                    let t = &mut self.tracks[i];
                    let resized = (f.w - t.w).abs() / t.w;
                    if moved >= STILL || resized >= STILL_SIZE || Some(n) == owner {
                        t.still_since = now;
                    }
                    t.centre = c;
                    t.w = f.w;
                    t.last_seen = now;
                    fixture.push(t.fixture(now));
                }
                None => {
                    self.tracks.push(Track { centre: c, w: f.w, still_since: now, last_seen: now });
                    used.push(true);
                    fixture.push(false);
                }
            }
        }
        // Everyone but the owner, and but pictures.
        faces
            .iter()
            .zip(&fixture)
            .enumerate()
            .filter(|(n, (f, fixed))| Some(*n) != owner && !**fixed && (!only_looking || f.yaw.is_none_or(|y| y.abs() <= LOOKING_YAW)))
            .count()
    }

    /// A frame at `now` (s): raise the curtain, lift it, or nothing.
    pub fn frame(&mut self, faces: &[Face], now: f64, s: &GuardSettings) -> Option<Decision> {
        let others = self.others(faces, now, s.only_looking);
        if self.paused(now).is_some() {
            self.seen = 0;
            return None;
        }
        if others > 0 {
            self.seen = self.seen.saturating_add(1);
            self.clear_since = None;
            if !self.raised && i64::from(self.seen) >= s.frames {
                self.raised = true;
                return Some(Decision::Raise);
            }
            return None;
        }
        self.seen = 0;
        if self.raised {
            let since = *self.clear_since.get_or_insert(now);
            if now - since >= s.clear_after as f64 {
                self.raised = false;
                self.clear_since = None;
                return Some(Decision::Lift);
            }
        }
        None
    }
}

/// Why the guard isn't watching, or what it is doing, for `focal status`,
/// the menu and More settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// Turned off (the default).
    Off,
    /// Not on this platform.
    Unavailable,
    /// Camera access hasn't been answered yet.
    Asking,
    /// Camera access was refused (System Settings › Privacy & Security ›
    /// Camera).
    NoAccess,
    /// The displays are asleep, the session is switched out or the lid is
    /// closed: the camera is off.
    Asleep,
    /// "Only on battery" and the Mac is on power: the camera is off.
    OnPower,
    /// A guest lock or the owner's own curtain covers the screen already:
    /// the camera is off.
    Covered,
    /// The owner took the guard's curtain down: resting this many seconds,
    /// with the camera off.
    Paused(f64),
    /// The camera is on.
    Watching,
    /// The guard's curtain is up.
    Raised,
}

impl State {
    /// The name `focal status` uses.
    pub fn name(self) -> &'static str {
        match self {
            State::Off => "off",
            State::Unavailable => "unavailable",
            State::Asking => "asking-for-camera",
            State::NoAccess => "no-camera-access",
            State::Asleep => "asleep",
            State::OnPower => "on-power",
            State::Covered => "covered",
            State::Paused(_) => "paused",
            State::Watching => "watching",
            State::Raised => "raised",
        }
    }

    /// Whether the camera runs in this state.
    pub fn camera(self) -> bool {
        matches!(self, State::Watching | State::Raised)
    }

    /// A short line for the menu and More settings (fits a caption).
    pub fn describe(self) -> String {
        match self {
            State::Off => "Off".into(),
            State::Unavailable => "Only on the Mac and Windows so far".into(),
            State::Asking => "Waiting for camera access".into(),
            State::NoAccess => "No camera access: see Privacy settings".into(),
            State::Asleep => "Camera off: screen asleep or locked".into(),
            State::OnPower => "Camera off: on power, not battery".into(),
            State::Covered => "Camera off: the screen is covered".into(),
            State::Paused(s) => format!("Resting {} s after you showed it", s.ceil() as u64),
            State::Watching => "Watching · the camera light is on".into(),
            State::Raised => NOTE.into(),
        }
    }

    /// What to do about it, where there is something: for the tooltip
    /// and VoiceOver.
    pub fn help(self) -> Option<&'static str> {
        match self {
            State::NoAccess => Some(if cfg!(windows) {
                "Turn on \"Let desktop apps access your camera\" in Settings › Privacy & security › Camera."
            } else {
                "Allow Focal in System Settings › Privacy & Security › Camera, then turn the guard off and on."
            }),
            State::OnPower => Some(if cfg!(windows) { "\"Only on battery\" is on, and the PC is on power." } else { "\"Only on battery\" is on, and the Mac is on power." }),
            State::Paused(_) => Some("You showed the screen while the guard had it hidden, so it rests a minute."),
            _ => None,
        }
    }
}

/// Camera access, as the adapter last knew it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    /// Not asked yet: asked when the guard is turned on.
    #[default]
    NotAsked,
    Granted,
    Denied,
}

/// What the adapter knows about the Mac that decides whether the camera
/// may run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditions {
    pub access: Access,
    /// `None`: no battery (a desktop Mac), or not known.
    pub on_battery: Option<bool>,
    /// The lid is open, or there is no lid. Closed, the built-in camera is
    /// off even with a display attached.
    pub lid_open: bool,
}

impl Default for Conditions {
    fn default() -> Self {
        Self { access: Access::NotAsked, on_battery: None, lid_open: true }
    }
}

/// Write `[experimental]` and `[onlooker_guard]` into the settings
/// document (macOS only: other files don't gain them). A file without them
/// gets them the first time anything is saved, with a note.
pub(crate) fn write(doc: &mut toml_edit::DocumentMut, on: bool, g: &GuardSettings) {
    if !crate::platform::ONLOOKER_GUARD {
        return;
    }
    set(doc, "experimental", EXPERIMENTAL_NOTE, &[("onlooker_guard", toml_edit::value(on))]);
    set(
        doc,
        "onlooker_guard",
        GUARD_NOTE,
        &[
            ("frames", toml_edit::value(g.frames)),
            ("clear_after", toml_edit::value(g.clear_after)),
            ("only_looking", toml_edit::value(g.only_looking)),
            ("battery_only", toml_edit::value(g.battery_only)),
        ],
    );
}

fn set(doc: &mut toml_edit::DocumentMut, table: &str, note: &str, values: &[(&str, toml_edit::Item)]) {
    use toml_edit::{Item, Table};
    if !doc.contains_key(table) {
        let mut t = Table::new();
        t.decor_mut().set_prefix(note);
        doc.insert(table, Item::Table(t));
    }
    let Some(t) = doc.get_mut(table).and_then(Item::as_table_like_mut) else { return };
    for (key, v) in values {
        match (t.get_mut(key), v) {
            (Some(Item::Value(old)), Item::Value(new)) => {
                let decor = old.decor().clone();
                *old = new.clone();
                *old.decor_mut() = decor;
            }
            _ => {
                t.insert(key, v.clone());
            }
        }
    }
}

const EXPERIMENTAL_NOTE: &str = "\n# Features still being tried out (ADR-030). Each is off until you turn it on.\n";
const GUARD_NOTE: &str = "\n# The onlooker guard: with [experimental] onlooker_guard on, Focal watches the\n# built-in camera and hides everything while a second face is in view.\n# Frames are looked at in memory and never stored, sent or logged.\n";

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / FPS;

    fn face(x: f64, w: f64, yaw: f64) -> Face {
        Face { confidence: 0.9, yaw: Some(yaw), x, y: 0.3, w, h: w * 1.3 }
    }

    /// The owner, close and in the middle, moving a little each frame as
    /// people do (S13: about 1% of the frame between frames).
    fn owner(i: usize) -> Face {
        face(0.40 + if i.is_multiple_of(2) { 0.012 } else { 0.0 }, 0.20, 3.0)
    }

    /// Someone over the shoulder, smaller, looking at the screen, and
    /// moving a little every other frame.
    fn onlooker(i: usize) -> Face {
        face(0.72 + if (i / 2).is_multiple_of(2) { 0.01 } else { 0.0 }, 0.11, 18.0)
    }

    /// Run `frames` frames from `start`, each frame's faces from `faces`;
    /// returns each decision and its frame number.
    fn run(g: &mut Guard, s: &GuardSettings, start: usize, frames: usize, faces: impl Fn(usize) -> Vec<Face>) -> Vec<(usize, Decision)> {
        (start..start + frames).filter_map(|i| g.frame(&faces(i), i as f64 * DT, s).map(|d| (i, d))).collect()
    }

    #[test]
    fn a_second_face_in_two_frames_in_a_row_raises_and_one_face_for_three_seconds_lifts() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        assert!(run(&mut g, &s, 0, 30, |i| vec![owner(i)]).is_empty(), "the owner alone: nothing");
        // Someone arrives at frame 30: raised on their second frame.
        assert_eq!(run(&mut g, &s, 30, 1, |i| vec![owner(i), onlooker(i)]), vec![]);
        assert_eq!(run(&mut g, &s, 31, 1, |i| vec![owner(i), onlooker(i)]), vec![(31, Decision::Raise)]);
        assert!(g.raised());
        assert!(run(&mut g, &s, 32, 20, |i| vec![owner(i), onlooker(i)]).is_empty(), "raised once");
        // They leave at frame 52: lifted 3 s (9 frames) later, not before.
        let d = run(&mut g, &s, 52, 20, |i| vec![owner(i)]);
        assert_eq!(d, vec![(61, Decision::Lift)]);
        assert!(!g.raised());
    }

    #[test]
    fn one_stray_frame_doesnt_raise_and_a_glimpse_back_restarts_the_wait() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        // A second face in every other frame never makes two in a row.
        assert!(run(&mut g, &s, 0, 30, |i| if i % 2 == 0 { vec![owner(i), onlooker(i)] } else { vec![owner(i)] }).is_empty());
        // Raised; then gone for 2 s, back for a frame, gone again: the 3 s
        // start again from the last time they were seen.
        run(&mut g, &s, 30, 2, |i| vec![owner(i), onlooker(i)]);
        assert!(g.raised());
        assert!(run(&mut g, &s, 32, 6, |i| vec![owner(i)]).is_empty());
        assert!(run(&mut g, &s, 38, 1, |i| vec![owner(i), onlooker(i)]).is_empty());
        assert_eq!(run(&mut g, &s, 39, 12, |i| vec![owner(i)]), vec![(48, Decision::Lift)]);
    }

    #[test]
    fn the_frames_and_the_wait_are_settings() {
        let s = GuardSettings { frames: 4, clear_after: 1, ..Default::default() };
        let mut g = Guard::default();
        assert_eq!(run(&mut g, &s, 0, 6, |i| vec![owner(i), onlooker(i)]), vec![(3, Decision::Raise)]);
        assert_eq!(run(&mut g, &s, 6, 6, |i| vec![owner(i)]), vec![(9, Decision::Lift)]);
        let s = GuardSettings { frames: 1, ..Default::default() };
        let mut g = Guard::default();
        assert_eq!(run(&mut g, &s, 0, 1, |i| vec![owner(i), onlooker(i)]), vec![(0, Decision::Raise)]);
    }

    #[test]
    fn nobody_at_all_lifts_too_and_never_raises() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        run(&mut g, &s, 0, 2, |i| vec![owner(i), onlooker(i)]);
        assert_eq!(run(&mut g, &s, 2, 12, |_| vec![]), vec![(11, Decision::Lift)], "the owner stepped away as well");
        assert!(run(&mut g, &s, 14, 30, |_| vec![]).is_empty());
    }

    #[test]
    fn someone_walking_past_in_profile_doesnt_count_unless_asked() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        // Walking across the frame behind, turned 70° away.
        let walker = |i: usize| face(0.1 + 0.08 * (i % 10) as f64, 0.09, 70.0);
        assert!(run(&mut g, &s, 0, 20, |i| vec![owner(i), walker(i)]).is_empty());
        // With "only faces looking" off, they count.
        let all = GuardSettings { only_looking: false, ..Default::default() };
        assert_eq!(run(&mut g, &all, 20, 2, |i| vec![owner(i), walker(i)]), vec![(21, Decision::Raise)]);
        // A face whose yaw Vision didn't report counts: better to hide.
        let mut g = Guard::default();
        let no_yaw = |i: usize| Face { yaw: None, ..onlooker(i) };
        assert_eq!(run(&mut g, &s, 0, 2, |i| vec![owner(i), no_yaw(i)]), vec![(1, Decision::Raise)]);
    }

    #[test]
    fn the_owner_looking_away_still_leaves_the_onlooker_counted() {
        // The largest face is the owner's whatever its yaw: an owner turned
        // to the window doesn't make the onlooker the "owner".
        let s = GuardSettings::default();
        let mut g = Guard::default();
        let turned = |i: usize| Face { yaw: Some(60.0), ..owner(i) };
        assert_eq!(run(&mut g, &s, 0, 2, |i| vec![turned(i), onlooker(i)]), vec![(1, Decision::Raise)]);
    }

    #[test]
    fn unsure_and_tiny_faces_dont_count() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        let unsure = |i: usize| Face { confidence: 0.3, ..onlooker(i) };
        let tiny = |i: usize| Face { w: 0.03, h: 0.04, ..onlooker(i) };
        assert!(run(&mut g, &s, 0, 10, |i| vec![owner(i), unsure(i)]).is_empty());
        assert!(run(&mut g, &s, 10, 10, |i| vec![owner(i), tiny(i)]).is_empty());
    }

    #[test]
    fn a_picture_on_the_wall_is_learned_and_stops_counting() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        // A poster's face: exactly still, frame after frame (as still as
        // Vision's box gets: a hair of jitter).
        let poster = |i: usize| face(0.75 + if i.is_multiple_of(3) { 0.001 } else { 0.0 }, 0.08, 0.0);
        // At first it counts like anyone: raised on frame 1.
        let d = run(&mut g, &s, 0, 60, |i| vec![owner(i), poster(i)]);
        // Still for 8 s (24 frames): a picture. 3 s later the curtain lifts,
        // and it stays down.
        assert_eq!(d, vec![(1, Decision::Raise), (33, Decision::Lift)]);
        assert!(run(&mut g, &s, 60, 300, |i| vec![owner(i), poster(i)]).is_empty());
        // Someone walks in front of it for a few frames: it is still known
        // when it shows again.
        assert!(run(&mut g, &s, 360, 9, |i| vec![owner(i)]).is_empty());
        assert!(run(&mut g, &s, 369, 30, |i| vec![owner(i), poster(i)]).is_empty());
        // A real person who arrives next to it is counted.
        assert_eq!(run(&mut g, &s, 399, 2, |i| vec![owner(i), poster(i), onlooker(i)]), vec![(400, Decision::Raise)]);
    }

    #[test]
    fn a_person_standing_quite_still_is_never_taken_for_a_picture() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        // Someone watching, barely moving: 1% of the frame every few frames
        // (S13's seated owner moved 1% between frames on median).
        let watcher = |i: usize| face(0.70 + if i.is_multiple_of(4) { 0.01 } else { 0.0 }, 0.11, 10.0);
        let d = run(&mut g, &s, 0, 3 * 60, |i| vec![owner(i), watcher(i)]);
        assert_eq!(d, vec![(1, Decision::Raise)], "up for the whole minute");
    }

    #[test]
    fn an_owner_sitting_perfectly_still_is_never_taken_for_a_picture() {
        // S13: a seated face often moves less than `STILL` between frames.
        // If the owner were learned as a picture, an onlooker who then
        // arrived would be taken for the owner, and nothing would happen.
        let s = GuardSettings::default();
        let mut g = Guard::default();
        let statue = |_: usize| face(0.40, 0.20, 0.0);
        assert!(run(&mut g, &s, 0, 3 * 60, |i| vec![statue(i)]).is_empty());
        assert_eq!(run(&mut g, &s, 180, 2, |i| vec![statue(i), onlooker(i)]), vec![(181, Decision::Raise)]);
    }

    #[test]
    fn a_picture_that_moves_counts_again() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        let still = |_: usize| face(0.75, 0.08, 0.0);
        run(&mut g, &s, 0, 40, |i| vec![owner(i), still(i)]);
        assert!(!g.raised(), "learned as a picture");
        // It turns out to be someone, who moves.
        let moving = |i: usize| face(0.75 + 0.02 * (i % 2) as f64, 0.08, 0.0);
        // Frame 40 is where it was; 41 and 42 move: two frames, raised.
        assert_eq!(run(&mut g, &s, 40, 3, |i| vec![owner(i), moving(i)]), vec![(42, Decision::Raise)]);
    }

    #[test]
    fn after_the_owner_lifts_it_the_guard_rests_a_minute() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        run(&mut g, &s, 0, 2, |i| vec![owner(i), onlooker(i)]);
        assert!(g.raised());
        g.owner_lifted(2.0 * DT);
        assert!(!g.raised());
        // Still there, but resting: nothing for 60 s.
        let rest = (PAUSE_AFTER_OWNER * FPS) as usize;
        assert!(run(&mut g, &s, 2, rest - 2, |i| vec![owner(i), onlooker(i)]).is_empty());
        assert!(g.paused((rest as f64 - 1.0) * DT).is_some());
        // Then it counts afresh: two frames.
        assert_eq!(run(&mut g, &s, rest + 2, 2, |i| vec![owner(i), onlooker(i)]), vec![(rest + 3, Decision::Raise)]);
    }

    #[test]
    fn the_camera_stopping_starts_the_count_again() {
        let s = GuardSettings::default();
        let mut g = Guard::default();
        run(&mut g, &s, 0, 1, |i| vec![owner(i), onlooker(i)]);
        g.camera_stopped();
        assert!(run(&mut g, &s, 100, 1, |i| vec![owner(i), onlooker(i)]).is_empty(), "one frame since waking");
        assert_eq!(run(&mut g, &s, 101, 1, |i| vec![owner(i), onlooker(i)]), vec![(101, Decision::Raise)]);
        // Raised when the camera stops: it stays up, and lifts by frames.
        g.camera_stopped();
        assert!(g.raised());
        assert_eq!(run(&mut g, &s, 500, 12, |i| vec![owner(i)]), vec![(509, Decision::Lift)]);
    }

    #[test]
    fn only_the_mac_itself_turns_the_camera_on() {
        use crate::command::Source;
        use crate::remote::{Edit, Request, Switch, parse};
        let on = parse("guard/on").unwrap();
        assert_eq!(on, Request::Edit(Edit::OnlookerGuard(Switch::On)));
        assert_eq!(parse("focal://guard"), Ok(Request::Edit(Edit::OnlookerGuard(Switch::Toggle))));
        assert!(parse("guard/maybe").is_err());
        assert_eq!(refusal(&on, Source::Url), Some(NOT_FROM_AFAR), "any web page can open a link");
        assert_eq!(refusal(&parse("guard").unwrap(), Source::Url), Some(NOT_FROM_AFAR));
        assert_eq!(refusal(&on, Source::Phone), Some(NOT_FROM_AFAR));
        let off = parse("guard/off").unwrap();
        assert_eq!(refusal(&off, Source::Url), None, "off is safe from a link");
        assert_eq!(refusal(&off, Source::Phone), Some(NOT_FROM_AFAR), "phones don't touch it");
        for s in [Source::Cli, Source::Menu, Source::Hotkey] {
            assert_eq!(refusal(&on, s), None);
        }
        assert!(!crate::phone::ops::allowed(&on) && !crate::phone::ops::allowed(&off));
    }

    #[test]
    fn settings_are_kept_in_range() {
        let mut g = GuardSettings { frames: 0, clear_after: 600, ..Default::default() };
        let mut w = Vec::new();
        g.validate(&mut w);
        assert_eq!((g.frames, g.clear_after, w.len()), (1, 60, 2));
    }

    #[test]
    fn states_say_whether_the_camera_runs() {
        assert!(State::Watching.camera() && State::Raised.camera());
        for s in [State::Off, State::Asking, State::NoAccess, State::Asleep, State::OnPower, State::Covered, State::Paused(5.0), State::Unavailable] {
            assert!(!s.camera(), "{s:?}");
        }
        assert_eq!(State::Paused(41.2).describe(), "Resting 42 s after you showed it");
        // Every line fits a caption in More settings.
        for s in [State::Off, State::Asking, State::NoAccess, State::Asleep, State::OnPower, State::Covered, State::Paused(60.0), State::Watching, State::Raised] {
            assert!(s.describe().chars().count() <= 38, "{s:?}: {}", s.describe());
        }
        assert_eq!(State::NoAccess.name(), "no-camera-access");
    }
}
