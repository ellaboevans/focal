//! Hidden parts: boxes drawn over parts of an app's windows that stay
//! blurred whenever one of that app's windows shows, whether the blur is on
//! or off. A privacy setting, apart from the focus effect: the adapter
//! draws each box as a small patch of the look's blur directly above its
//! window in the window order (ADR-003's order-relative placement, the
//! other way up), so a window in front still covers it.
//!
//! Boxes live in the settings file as `[[hidden]]` tables, one per box.
//! Only the app's identifier and the box's geometry are stored: never a
//! window title, text or a picture of what is under it. Versions of Focal
//! from before hidden parts ignore the tables, and keep them when they
//! save.
//!
//! A box is tied to its window's edges, so it survives a resize. Each
//! axis has two of three keys (`left`, `right`, `width`; `top`, `bottom`,
//! `height`), each either points in from that edge (`left = 12`) or a
//! share of the window's size (`left = "35%"`). [`Hidden::anchor`] picks
//! them when a box is drawn: an edge of the box in an outer third of the
//! window is so many points in from the window edge nearest to it; an
//! edge in the middle third is a share of the window's size.
//!
//! Everything here is geometry: [`Hidden::resolve`] places a box in a
//! window's frame, [`patches`] says what to cover for one observation, and
//! [`Motion`] and [`lead`] place a moving window's box where the window
//! will be by the time the patch shows.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::geometry::{Display, DisplayId, Rect, Snapshot, WindowId};
use crate::plan::{EffectParams, Environment, blur_radius};
use crate::settings::Texture;

/// The most boxes one app can be given from the menu, the panel or a
/// command. (A file with more is read as it is.)
pub const MAX_PER_APP: usize = 24;
/// A drawn box smaller than this either way (points) is a slip of the
/// hand, not a box.
pub const MIN_DRAWN: f64 = 6.0;
/// A box that comes out thinner than this in a window (points) isn't shown.
const MIN_SHOWN: f64 = 1.0;
/// The least blur a hidden part gets, 0–100: text under it can't be read,
/// however light the look's own blur is.
pub const MIN_BLUR: i64 = 60;
/// A window that moved further than this between two looks (points)
/// jumped (a zoom, a tile): it is not being dragged, and nothing says
/// where it goes next.
const MAX_JUMP: f64 = 160.0;
/// How far ahead a moving window's boxes are placed, in seconds of its
/// own speed: from reading where the window is to the patch showing
/// there. The adapter reads the window once per display frame and moves
/// the patch at once (`macos::hidden::Patches::track`); measured on macOS,
/// the patch then shows about one frame at 60 Hz after the read.
pub const LEAD: f64 = 1.0 / 60.0;
/// The furthest a box is placed ahead of its window, in points: a fast
/// fling is not followed past this.
const MAX_LEAD: f64 = 60.0;
/// A window seen in the same place for this long (s) has stopped, and its
/// boxes go exactly where it is. Two frames at 60 Hz: the window list can
/// show the same place on two looks in a row while a drag goes on (the
/// looks come faster than the pointer moves it).
const STOP: f64 = 0.034;
/// A window that hadn't moved for this long (s) was at rest: its next
/// move starts a drag, and says nothing yet about its speed.
const RESTED: f64 = 0.1;
/// How much a new reading of the speed counts against the last (0–1).
/// Pointer events and display frames don't line up, so one reading can be
/// twice another during a steady drag; smoothing keeps the box from
/// jittering along with them.
const SMOOTHING: f64 = 0.5;

/// A distance along a window's width or height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// Points. In the file: a number.
    Points(f64),
    /// A share of the window's width or height, 0–1. In the file: `"35%"`.
    Fraction(f64),
}

impl Length {
    fn in_points(self, extent: f64) -> f64 {
        match self {
            Length::Points(p) => p,
            Length::Fraction(f) => f * extent,
        }
    }

    /// As the settings file and `focal hidden list` write a share: `35%`,
    /// `12.5%`. To four places, so a hand-written `33.333%` is kept.
    fn percent(fraction: f64) -> String {
        let text = format!("{:.4}", fraction * 100.0);
        format!("{}%", text.trim_end_matches('0').trim_end_matches('.'))
    }

    fn parse(text: &str) -> Result<Self, String> {
        let digits = text.trim().strip_suffix('%').ok_or_else(|| format!("\"{text}\" is not a number of points or a percentage like \"35%\""))?;
        match digits.trim().parse::<f64>() {
            Ok(v) if v.is_finite() => Ok(Length::Fraction(v / 100.0)),
            _ => Err(format!("\"{text}\" is not a percentage like \"35%\"")),
        }
    }

    /// In range: no less than nothing, and no more than the whole window.
    fn clean(self) -> Option<Self> {
        match self {
            Length::Points(p) if p.is_finite() => Some(Length::Points(p.max(0.0))),
            Length::Fraction(f) if f.is_finite() => Some(Length::Fraction(f.clamp(0.0, 1.0))),
            _ => None,
        }
    }

    fn to_toml(self) -> toml_edit::Value {
        match self {
            // Whole points read best as whole numbers.
            Length::Points(p) if p.fract() == 0.0 && p.abs() < 1e15 => (p as i64).into(),
            Length::Points(p) => p.into(),
            Length::Fraction(f) => Self::percent(f).into(),
        }
    }
}

impl Serialize for Length {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match *self {
            Length::Points(p) if p.fract() == 0.0 && p.abs() < 1e15 => s.serialize_i64(p as i64),
            Length::Points(p) => s.serialize_f64(p),
            Length::Fraction(f) => s.serialize_str(&Self::percent(f)),
        }
    }
}

impl<'de> Deserialize<'de> for Length {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = Length;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a number of points, or a percentage like \"35%\"")
            }
            fn visit_i64<E>(self, v: i64) -> Result<Length, E> {
                Ok(Length::Points(v as f64))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Length, E> {
                Ok(Length::Points(v as f64))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Length, E> {
                Ok(Length::Points(v))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Length, E> {
                Length::parse(v).map_err(E::custom)
            }
        }
        d.deserialize_any(Visitor)
    }
}

/// One hidden part: a `[[hidden]]` table. An app and a box, nothing else.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hidden {
    /// The app whose windows it covers (bundle ID on macOS: see
    /// `platform::APP_ID`).
    pub app: String,
    /// In from the window's left edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<Length>,
    /// In from the window's right edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<Length>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<Length>,
    /// Down from the window's top edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<Length>,
    /// Up from the window's bottom edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom: Option<Length>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<Length>,
}

/// One axis of a box in a window `extent` long: where it starts and ends,
/// measured from the window's left or top. `near` and `far` are insets
/// from that edge and the opposite one. Kept inside the window; `None` if
/// two of the three aren't given, or nothing is left of the box.
fn span(near: Option<Length>, far: Option<Length>, size: Option<Length>, extent: f64) -> Option<(f64, f64)> {
    let px = |l: Length| l.in_points(extent);
    let (start, end) = match (near, far, size) {
        (Some(n), Some(f), _) => (px(n), extent - px(f)),
        (Some(n), None, Some(s)) => (px(n), px(n) + px(s)),
        (None, Some(f), Some(s)) => (extent - px(f) - px(s), extent - px(f)),
        _ => return None,
    };
    let (start, end) = (start.clamp(0.0, extent), end.clamp(0.0, extent));
    (end - start >= MIN_SHOWN).then_some((start, end))
}

/// The keys for one axis of a box from `start` to `end` in a window
/// `extent` long: `(near, far, size)`. An edge in an outer third is points
/// from the window edge nearest to it; an edge in the middle third is a
/// share of the extent. Rounded outwards, so the box never shrinks.
fn anchor_axis(start: f64, end: f64, extent: f64) -> (Option<Length>, Option<Length>, Option<Length>) {
    let third = extent / 3.0;
    let points = |v: f64| Some(Length::Points(v.max(0.0)));
    // To a hundredth of a percent, towards the window's edge.
    let share = |v: f64| Some(Length::Fraction(((v / extent) * 10_000.0).floor().max(0.0) / 10_000.0));
    if end <= third {
        // Wholly by the left (top): it stays there, the size it is.
        return (points(start.floor()), None, points(end.ceil() - start.floor()));
    }
    if start >= extent - third {
        return (None, points((extent - end).floor()), points((extent - start).ceil() - (extent - end).floor()));
    }
    let near = if start <= third { points(start.floor()) } else { share(start) };
    let far = if end >= extent - third { points((extent - end).floor()) } else { share(extent - end) };
    (near, far, None)
}

impl Hidden {
    /// The box `drawn` over a window at `frame` (both in screen
    /// coordinates), for `app`: the part of it inside the window, tied to
    /// the window's edges. `None` if that is too small to be meant.
    pub fn anchor(app: &str, drawn: Rect, frame: Rect) -> Option<Self> {
        let inside = drawn.intersection(&frame)?;
        if inside.w < MIN_DRAWN || inside.h < MIN_DRAWN || app.trim().is_empty() {
            return None;
        }
        let (x, y) = (inside.x - frame.x, inside.y - frame.y);
        let (left, right, width) = anchor_axis(x, x + inside.w, frame.w);
        let (top, bottom, height) = anchor_axis(y, y + inside.h, frame.h);
        Some(Self { app: app.trim().to_string(), left, right, width, top, bottom, height })
    }

    /// Where the box is in a window at `frame`, in the frame's
    /// coordinates. `None` if the window is too small for any of it.
    pub fn resolve(&self, frame: Rect) -> Option<Rect> {
        let (x0, x1) = span(self.left, self.right, self.width, frame.w)?;
        let (y0, y1) = span(self.top, self.bottom, self.height, frame.h)?;
        Some(Rect::new(frame.x + x0, frame.y + y0, x1 - x0, y1 - y0))
    }

    /// Whether it covers windows of `app`. App identifiers match without
    /// regard to case, as the ignore list's do.
    pub fn covers(&self, app: &str) -> bool {
        self.app.eq_ignore_ascii_case(app)
    }
}

/// A box to cover on screen: over which window, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub window: WindowId,
    /// The box's place in the settings' list.
    pub entry: usize,
    pub rect: Rect,
}

/// What to cover for `snapshot`: every box of every window on screen whose
/// app has hidden parts, front window first.
pub fn patches(snapshot: &Snapshot, hidden: &[Hidden]) -> Vec<Patch> {
    if hidden.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for w in &snapshot.windows {
        let Some(app) = snapshot.app_id(w.pid) else { continue };
        for (entry, h) in hidden.iter().enumerate().filter(|(_, h)| h.covers(app)) {
            if let Some(rect) = h.resolve(w.frame) {
                out.push(Patch { window: w.id, entry, rect });
            }
        }
    }
    out
}

/// How a window with hidden parts is moving, from the looks at it. The
/// window list is read, not pushed, so by the time a patch shows, its
/// window has moved on; this says where it will be then ([`lead`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    /// Where the window was at the last look, and when that was.
    frame: Rect,
    seen: f64,
    /// Points a second, smoothed: left edge, top edge, width and height.
    velocity: [f64; 4],
    /// When it was last seen to have moved.
    changed: f64,
}

impl Motion {
    /// A window first seen at `frame`, at rest as far as is known.
    pub fn new(frame: Rect, now: f64) -> Self {
        Self { frame, seen: now, velocity: [0.0; 4], changed: f64::NEG_INFINITY }
    }

    /// The window is at `frame` at `now` (seconds, any steady clock).
    /// Returns whether it moved or changed size since the last look. A
    /// look older than the last one (`now` before it) is no news.
    pub fn look(&mut self, frame: Rect, now: f64) -> bool {
        if now < self.seen {
            return false;
        }
        let d = [frame.x - self.frame.x, frame.y - self.frame.y, frame.w - self.frame.w, frame.h - self.frame.h];
        let moved = d.iter().any(|v| *v != 0.0);
        if moved {
            // Over the time since it last moved, not since the last look:
            // looks can come faster than the window moves.
            let dt = now - self.changed;
            // A jump is not a drag: nothing says where it goes next. Nor is
            // a first move after a rest: its speed is over the whole rest.
            let steady = dt > 0.0 && dt <= RESTED && d.iter().all(|v| v.abs() <= MAX_JUMP);
            self.velocity = if steady {
                let mut v = self.velocity;
                for (v, d) in v.iter_mut().zip(d) {
                    *v += SMOOTHING * (d / dt - *v);
                }
                v
            } else {
                [0.0; 4]
            };
            self.changed = now;
        }
        self.frame = frame;
        self.seen = now;
        moved
    }

    /// Whether it is on the move: it moved within the last two frames.
    pub fn moving(&self, now: f64) -> bool {
        now - self.changed <= STOP
    }

    /// Where the window will be `LEAD` seconds on: where it is, if it has
    /// stopped. Its size is its own; only a resize in progress changes it.
    pub fn ahead(&self, now: f64) -> Rect {
        if !self.moving(now) {
            return self.frame;
        }
        let d = self.velocity.map(|v| (v * LEAD).clamp(-MAX_LEAD, MAX_LEAD));
        let f = self.frame;
        Rect::new(f.x + d[0], f.y + d[1], (f.w + d[2]).max(0.0), (f.h + d[3]).max(0.0))
    }

    /// Where the window was at the last look, and when that was.
    pub fn frame(&self) -> Rect {
        self.frame
    }

    pub fn seen(&self) -> f64 {
        self.seen
    }
}

/// Where to put a box of a window moving as `motion` says: where the
/// window will be by the time the patch shows. The patch keeps the box's
/// size, so it neither stretches along behind the window (a trace) nor
/// grows ahead of it; and the moment the window stops, it is exactly on
/// the box.
pub fn lead(hidden: &Hidden, motion: &Motion, now: f64) -> Option<Rect> {
    hidden.resolve(motion.ahead(now))
}

/// The part of `rect` on each of `displays` it reaches, with that
/// display's ID. A patch is drawn as one piece per display: a window of
/// the adapter's that straddles two displays is not placed reliably (on
/// macOS it jumps by the other display's origin for a frame), which is
/// why the blur itself is one window per display (ADR-013).
pub fn per_display(rect: Rect, displays: &[Display]) -> Vec<(DisplayId, Rect)> {
    displays
        .iter()
        .filter_map(|d| Some((d.id, rect.intersection(&d.frame)?)))
        .filter(|(_, piece)| piece.w >= MIN_SHOWN && piece.h >= MIN_SHOWN)
        .collect()
}

/// The look's effect as a hidden part draws it, under the display
/// preferences `env`: the same tint and texture, a blur strong enough to
/// hide text, and never see-through. The gradient and the overall
/// opacity are the focus effect's, not a patch's.
pub fn effect(look: &EffectParams, env: &Environment) -> EffectParams {
    let mut e = *look;
    e.gradient = None;
    e.opacity = 1.0;
    e.fade_ms = 0;
    e.blur_free = false;
    e.blur_radius = e.blur_radius.max(blur_radius(MIN_BLUR));
    if solid(env) {
        // No blur can be drawn: a flat fill, with nothing to texture.
        e.blur_free = true;
        e.tint_alpha = 1.0;
        e.texture = Texture::None;
        e.texture_alpha = 0.0;
    }
    e
}

/// Whether hidden parts are filled flat instead of blurred: the system
/// draws no blur (Reduce Transparency), and a see-through tint would hide
/// nothing.
pub fn solid(env: &Environment) -> bool {
    env.blur_unavailable()
}

/// The apps with hidden parts, in the order first given one, each with
/// how many it has.
pub fn apps(hidden: &[Hidden]) -> Vec<(String, usize)> {
    let mut apps: Vec<(String, usize)> = Vec::new();
    for h in hidden {
        match apps.iter_mut().find(|(app, _)| h.covers(app)) {
            Some((_, n)) => *n += 1,
            None => apps.push((h.app.clone(), 1)),
        }
    }
    apps
}

/// Add a box. Refused when the app has as many as it can.
pub fn add(hidden: &mut Vec<Hidden>, part: Hidden) -> Result<(), String> {
    if hidden.iter().filter(|h| h.covers(&part.app)).count() >= MAX_PER_APP {
        return Err(format!("This app already has {MAX_PER_APP} hidden parts. Remove one first."));
    }
    if !hidden.contains(&part) {
        hidden.push(part);
    }
    Ok(())
}

/// Remove `app`'s boxes; returns how many there were.
pub fn remove_app(hidden: &mut Vec<Hidden>, app: &str) -> usize {
    let before = hidden.len();
    hidden.retain(|h| !h.covers(app));
    before - hidden.len()
}

/// Remove the boxes of `app` that are under `point` in a window at
/// `frame` (screen coordinates); returns how many there were.
pub fn remove_at(hidden: &mut Vec<Hidden>, app: &str, frame: Rect, point: (f64, f64)) -> usize {
    let before = hidden.len();
    hidden.retain(|h| !(h.covers(app) && h.resolve(frame).is_some_and(|r| r.contains(point))));
    before - hidden.len()
}

/// What `focal hidden` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// List the hidden parts, as JSON; changes nothing.
    List,
    /// Remove every hidden part, or one app's.
    Clear(Option<String>),
}

/// The hidden parts as `focal hidden list` prints them: each box's app
/// and geometry, as the settings file has them.
pub fn list(hidden: &[Hidden]) -> serde_json::Value {
    serde_json::to_value(hidden).unwrap_or_default()
}

/// Carry out `Op::Clear` on `hidden`; says what was done.
pub fn clear(hidden: &mut Vec<Hidden>, app: Option<&str>) -> Result<String, String> {
    let said = |n: usize| if n == 1 { "1 hidden part removed".to_string() } else { format!("{n} hidden parts removed") };
    match app {
        None => Ok(said(std::mem::take(hidden).len())),
        Some(app) => match remove_app(hidden, app) {
            0 => Err(format!("\"{app}\" has no hidden parts; see \"focal hidden list\"")),
            n => Ok(said(n)),
        },
    }
}

/// Check the boxes as read from the file, in place, with one warning per
/// repair. A box that can't be placed (no app, or an axis without two of
/// its three keys) is dropped; a repeated one is kept once.
pub(crate) fn validate(hidden: &mut Vec<Hidden>, warnings: &mut Vec<String>) {
    let mut kept: Vec<Hidden> = Vec::with_capacity(hidden.len());
    for (i, mut h) in std::mem::take(hidden).into_iter().enumerate() {
        let n = i + 1;
        h.app = h.app.trim().to_string();
        if h.app.is_empty() {
            warnings.push(format!("hidden: part {n} names no app; ignoring it"));
            continue;
        }
        let mut bad = None;
        for (name, slot) in [
            ("left", &mut h.left),
            ("right", &mut h.right),
            ("width", &mut h.width),
            ("top", &mut h.top),
            ("bottom", &mut h.bottom),
            ("height", &mut h.height),
        ] {
            let Some(given) = *slot else { continue };
            match given.clean() {
                Some(clean) => {
                    if clean != given {
                        warnings.push(format!("hidden: part {n} ({}): {name} is out of range; using the nearest it can be", h.app));
                    }
                    *slot = Some(clean);
                }
                None => bad = Some(name),
            }
        }
        if let Some(name) = bad {
            warnings.push(format!("hidden: part {n} ({}): {name} is not a number; ignoring the part", h.app));
            continue;
        }
        let mut placed = true;
        for (axis, near, far, size) in [("left, right and width", h.left, h.right, &mut h.width), ("top, bottom and height", h.top, h.bottom, &mut h.height)] {
            match (near.is_some(), far.is_some(), size.is_some()) {
                // Both edges say it all: the size would only disagree.
                (true, true, true) => *size = None,
                (true, true, false) | (true, false, true) | (false, true, true) => {}
                _ => {
                    warnings.push(format!("hidden: part {n} ({}) needs two of {axis}; ignoring it", h.app));
                    placed = false;
                }
            }
        }
        if placed && !kept.contains(&h) {
            kept.push(h);
        }
    }
    *hidden = kept;
}

/// The first `[[hidden]]` table Focal writes says what hidden parts are.
const FILE_NOTE: &str = "\n# Hidden parts: boxes over parts of an app's windows that stay blurred whenever\n# the window shows, blur on or off (the menu's \"Hide Part of This Window\" draws\n# them). Each holds the app and a box tied to the window's edges: two of left,\n# right and width, and two of top, bottom and height, in points in from that\n# edge or as a share of the window's size (\"35%\"). Nothing else is stored.\n";

/// Write `hidden` into the settings document as `[[hidden]]` tables. A
/// box keeps the table it had, with its comments: tables are matched by
/// what they say, not by their place, so removing one box never moves
/// another's comment.
pub(crate) fn write(doc: &mut toml_edit::DocumentMut, hidden: &[Hidden]) {
    use toml_edit::{ArrayOfTables, Item, Table};
    let had_any = doc.contains_key("hidden");
    let mut old: Vec<Table> = Vec::new();
    if let Some(Item::ArrayOfTables(tables)) = doc.get_mut("hidden") {
        while !tables.is_empty() {
            old.push(tables.remove(0));
        }
    }
    if hidden.is_empty() {
        doc.remove("hidden");
        return;
    }
    // What each table there says, as a box (after the same repairs the
    // boxes have had).
    let said: Vec<Option<Hidden>> = old
        .iter()
        .map(|t| {
            let mut read: Vec<Hidden> = toml::from_str::<Hidden>(&t.to_string()).ok().into_iter().collect();
            validate(&mut read, &mut Vec::new());
            read.pop()
        })
        .collect();
    let mut old: Vec<Option<Table>> = old.into_iter().map(Some).collect();
    // The file's own note sits on the first table: it stays first.
    let note = old.first().and_then(|t| t.as_ref()).and_then(|t| t.decor().prefix().and_then(|p| p.as_str()).map(str::to_string)).filter(|p| p.contains(FILE_NOTE.trim()));
    let mut tables = ArrayOfTables::new();
    for (i, h) in hidden.iter().enumerate() {
        let kept = said.iter().enumerate().position(|(j, s)| s.as_ref() == Some(h) && old[j].is_some()).and_then(|j| old[j].take());
        let mut table = kept.unwrap_or_else(Table::new);
        if i == 0 {
            let has_note = table.decor().prefix().and_then(|p| p.as_str()).is_some_and(|p| p.contains(FILE_NOTE.trim()));
            if !had_any {
                table.decor_mut().set_prefix(FILE_NOTE);
            } else if note.is_some() && !has_note {
                // The table that had the note went: the note moves here,
                // ahead of this table's own comment.
                let own = table.decor().prefix().and_then(|p| p.as_str()).unwrap_or("").to_string();
                table.decor_mut().set_prefix(format!("{FILE_NOTE}{}", own.trim_start_matches('\n')));
            }
        }
        // Each value in place, keeping its own comment; a key the box no
        // longer has goes.
        let mut put = |key: &str, value: Option<toml_edit::Value>| match (table.get_mut(key).and_then(Item::as_value_mut), value) {
            (Some(existing), Some(value)) => {
                let decor = existing.decor().clone();
                *existing = value;
                *existing.decor_mut() = decor;
            }
            (None, Some(value)) => {
                table.insert(key, Item::Value(value));
            }
            (_, None) => {
                table.remove(key);
            }
        };
        put("app", Some(h.app.as_str().into()));
        for (key, length) in [("left", h.left), ("right", h.right), ("width", h.width), ("top", h.top), ("bottom", h.bottom), ("height", h.height)] {
            put(key, length.map(Length::to_toml));
        }
        tables.push(table);
    }
    doc.insert("hidden", Item::ArrayOfTables(tables));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{App, Display, Window};
    use crate::settings::{self, Settings};
    use Length::{Fraction, Points};

    const APP: &str = "com.example.chat";
    /// A window 1200 × 900 at (100, 50).
    const FRAME: Rect = Rect::new(100.0, 50.0, 1200.0, 900.0);

    fn drawn(x: f64, y: f64, w: f64, h: f64) -> Hidden {
        Hidden::anchor(APP, Rect::new(FRAME.x + x, FRAME.y + y, w, h), FRAME).expect("a box")
    }

    fn close(a: Rect, b: Rect, slack: f64) -> bool {
        (a.x - b.x).abs() <= slack && (a.y - b.y).abs() <= slack && (a.w - b.w).abs() <= 2.0 * slack && (a.h - b.h).abs() <= 2.0 * slack
    }

    #[test]
    fn a_box_by_the_top_left_is_tied_to_those_edges() {
        // A sidebar's header: 0–260 across, 52–112 down.
        let h = drawn(0.0, 52.0, 260.0, 60.0);
        assert_eq!((h.left, h.right, h.width), (Some(Points(0.0)), None, Some(Points(260.0))));
        assert_eq!((h.top, h.bottom, h.height), (Some(Points(52.0)), None, Some(Points(60.0))));
        assert_eq!(h.resolve(FRAME), Some(Rect::new(100.0, 102.0, 260.0, 60.0)));
        // Bigger, smaller, moved: the same box, the same way in.
        for frame in [Rect::new(0.0, 0.0, 1800.0, 1100.0), Rect::new(400.0, 300.0, 700.0, 500.0)] {
            assert_eq!(h.resolve(frame), Some(Rect::new(frame.x, frame.y + 52.0, 260.0, 60.0)));
        }
    }

    #[test]
    fn a_box_by_the_bottom_right_follows_that_corner() {
        // An account badge: 180 × 40, 20 in from the right, 30 up from the bottom.
        let h = drawn(1000.0, 830.0, 180.0, 40.0);
        assert_eq!((h.left, h.right, h.width), (None, Some(Points(20.0)), Some(Points(180.0))));
        assert_eq!((h.top, h.bottom, h.height), (None, Some(Points(30.0)), Some(Points(40.0))));
        let wide = Rect::new(0.0, 0.0, 2000.0, 1200.0);
        assert_eq!(h.resolve(wide), Some(Rect::new(1800.0, 1130.0, 180.0, 40.0)));
    }

    #[test]
    fn a_box_across_the_window_stretches_with_it() {
        // A header bar: 10 in from each side, under the title bar.
        let h = drawn(10.0, 40.0, 1180.0, 80.0);
        assert_eq!((h.left, h.right, h.width), (Some(Points(10.0)), Some(Points(10.0)), None));
        assert_eq!((h.top, h.height), (Some(Points(40.0)), Some(Points(80.0))));
        let narrow = Rect::new(0.0, 0.0, 600.0, 400.0);
        assert_eq!(h.resolve(narrow), Some(Rect::new(10.0, 40.0, 580.0, 80.0)));
    }

    #[test]
    fn a_box_in_the_middle_keeps_its_share_of_the_window() {
        // 450–750 across, 360–540 down: the middle third both ways.
        let h = drawn(450.0, 360.0, 300.0, 180.0);
        assert_eq!((h.left, h.right, h.width), (Some(Fraction(0.375)), Some(Fraction(0.375)), None));
        assert_eq!((h.top, h.bottom, h.height), (Some(Fraction(0.4)), Some(Fraction(0.4)), None));
        let half = Rect::new(0.0, 0.0, 600.0, 450.0);
        assert_eq!(h.resolve(half), Some(Rect::new(225.0, 180.0, 150.0, 90.0)));
    }

    #[test]
    fn each_edge_goes_its_own_way() {
        // From the left third into the middle: points on the left, a share
        // on the right. From the middle to the bottom third: the reverse.
        let h = drawn(60.0, 400.0, 600.0, 460.0);
        assert_eq!((h.left, h.right, h.width), (Some(Points(60.0)), Some(Fraction(0.45)), None));
        assert_eq!((h.top, h.bottom, h.height), (Some(Fraction(0.4444)), Some(Points(40.0)), None));
        let r = h.resolve(Rect::new(0.0, 0.0, 2000.0, 1000.0)).unwrap();
        assert!(close(r, Rect::new(60.0, 444.4, 1040.0, 515.6), 0.01), "{r:?}");
    }

    #[test]
    fn a_drawn_box_comes_back_where_it_was_drawn() {
        // Whatever the box, anchoring it and placing it in the same window
        // covers what was drawn, to within a point (rounded outwards).
        for (x, y, w, h) in [
            (0.0, 0.0, 1200.0, 900.0),
            (3.3, 7.7, 50.2, 20.9),
            (399.9, 299.9, 0.2 + 6.0, 0.2 + 6.0),
            (410.5, 10.0, 380.25, 870.0),
            (790.0, 590.0, 400.0, 300.0),
            (120.0, 620.0, 900.0, 100.0),
        ] {
            let want = Rect::new(FRAME.x + x, FRAME.y + y, w, h);
            let got = drawn(x, y, w, h).resolve(FRAME).unwrap();
            assert!(close(got, want, 1.0), "{want:?} came back as {got:?}");
            assert!(got.x <= want.x + 0.13 && got.y <= want.y + 0.1, "never shrinks: {want:?} → {got:?}");
            assert!(got.x + got.w >= want.x + want.w - 0.13 && got.y + got.h >= want.y + want.h - 0.1, "never shrinks: {want:?} → {got:?}");
        }
    }

    #[test]
    fn only_the_part_inside_the_window_is_kept() {
        // Dragged past the window's right and bottom edges.
        let h = Hidden::anchor(APP, Rect::new(1200.0, 900.0, 400.0, 400.0), FRAME).unwrap();
        assert_eq!(h.resolve(FRAME), Some(Rect::new(1200.0, 900.0, 100.0, 50.0)));
        // Off the window altogether, too small, or for no app: no box.
        assert_eq!(Hidden::anchor(APP, Rect::new(0.0, 0.0, 50.0, 40.0), FRAME), None);
        assert_eq!(Hidden::anchor(APP, Rect::new(300.0, 300.0, 5.0, 80.0), FRAME), None);
        assert_eq!(Hidden::anchor("  ", Rect::new(300.0, 300.0, 50.0, 80.0), FRAME), None);
    }

    #[test]
    fn a_window_too_small_for_a_box_shows_none_of_it() {
        // 400 in from the left, 200 wide: gone in a window 400 wide.
        let h = drawn(300.0, 100.0, 90.0, 60.0);
        assert_eq!(h.resolve(Rect::new(0.0, 0.0, 300.0, 400.0)), None);
        // Partly there: what fits.
        assert_eq!(h.resolve(Rect::new(0.0, 0.0, 340.0, 400.0)), Some(Rect::new(300.0, 100.0, 40.0, 60.0)));
        // Insets from both sides that cross: nothing between them.
        let stretch = drawn(350.0, 0.0, 500.0, 50.0);
        assert_eq!(stretch.resolve(Rect::new(0.0, 0.0, 500.0, 400.0)), None);
        // A box that isn't fully given is nowhere.
        assert_eq!(Hidden { app: APP.into(), left: Some(Points(10.0)), ..Default::default() }.resolve(FRAME), None);
    }

    fn snapshot() -> Snapshot {
        let mut s = Snapshot {
            displays: vec![Display::new(1, Rect::new(0.0, 0.0, 1710.0, 1112.0))],
            windows: vec![
                Window { id: 30, pid: 7, frame: Rect::new(900.0, 100.0, 600.0, 500.0) },
                Window { id: 20, pid: 5, frame: FRAME },
                Window { id: 21, pid: 5, frame: Rect::new(0.0, 0.0, 800.0, 600.0) },
                Window { id: 40, pid: 9, frame: Rect::new(50.0, 50.0, 400.0, 300.0) },
            ],
            frontmost: Some(App { pid: 7, id: Some("com.example.editor".into()), name: None }),
            ..Default::default()
        };
        s.app_ids.insert(5, "com.Example.Chat".into());
        s.app_ids.insert(7, "com.example.editor".into());
        s
    }

    #[test]
    fn every_window_of_the_app_is_covered_and_no_other() {
        let hidden = vec![drawn(0.0, 52.0, 260.0, 60.0), Hidden { app: "com.example.other".into(), ..drawn(0.0, 0.0, 100.0, 100.0) }, drawn(1000.0, 830.0, 180.0, 40.0)];
        let got = patches(&snapshot(), &hidden);
        // Both of the chat app's windows (whatever the case of its ID),
        // each with both of its boxes; nothing on the editor in front, on
        // the window whose app isn't known, or for the app not running.
        assert_eq!(
            got,
            vec![
                Patch { window: 20, entry: 0, rect: Rect::new(100.0, 102.0, 260.0, 60.0) },
                Patch { window: 20, entry: 2, rect: Rect::new(1100.0, 880.0, 180.0, 40.0) },
                Patch { window: 21, entry: 0, rect: Rect::new(0.0, 52.0, 260.0, 60.0) },
                Patch { window: 21, entry: 2, rect: Rect::new(600.0, 530.0, 180.0, 40.0) },
            ]
        );
        assert!(patches(&snapshot(), &[]).is_empty());
        // A window that has gone (minimised, another Space) has no patch.
        let mut later = snapshot();
        later.windows.retain(|w| w.id != 20);
        assert!(patches(&later, &hidden).iter().all(|p| p.window == 21));
    }

    /// Looks at a window moving `step` points right each `frame` seconds,
    /// from `x0`, `n` times starting at `t0`; returns the motion.
    fn dragged_window(x0: f64, step: f64, frame: f64, n: usize, t0: f64) -> Motion {
        let at = |i: usize| Rect::new(x0 + step * i as f64, FRAME.y, FRAME.w, FRAME.h);
        let mut m = Motion::new(at(0), t0);
        for i in 1..=n {
            m.look(at(i), t0 + frame * i as f64);
        }
        m
    }

    #[test]
    fn a_moving_window_s_box_goes_where_the_window_will_be() {
        let h = drawn(0.0, 52.0, 260.0, 60.0);
        let here = h.resolve(FRAME).unwrap();
        // Still: just the box.
        let mut m = Motion::new(FRAME, 10.0);
        assert!(!m.look(FRAME, 10.1));
        assert_eq!(lead(&h, &m, 10.1), Some(here));
        // Dragged right at 600 points a second, looked at 60 times a
        // second: one frame (10 points) ahead, and the box's own size,
        // so nothing trails behind it.
        let f = 1.0 / 60.0;
        let m = dragged_window(FRAME.x - 100.0, 10.0, f, 10, 20.0);
        assert_eq!(m.frame(), FRAME);
        let led = lead(&h, &m, m.seen()).unwrap();
        assert!(close(led, Rect::new(here.x + 10.0, here.y, here.w, here.h), 0.5), "{led:?}");
        assert_eq!((led.w, led.h), (here.w, here.h), "never stretched");
        // Looked at twice as often as the window moves (120 Hz looks, 60 Hz
        // moves): every other look sees no change, and the box stays put
        // ahead rather than jittering back and forth.
        let mut m = Motion::new(Rect::new(FRAME.x - 100.0, FRAME.y, FRAME.w, FRAME.h), 30.0);
        let mut leads = Vec::new();
        for i in 1..=20 {
            let x = FRAME.x - 100.0 + 10.0 * (i / 2) as f64;
            let t = 30.0 + i as f64 / 120.0;
            m.look(Rect::new(x, FRAME.y, FRAME.w, FRAME.h), t);
            leads.push(lead(&h, &m, t).unwrap().x - (x + h.resolve(FRAME).unwrap().x - FRAME.x));
        }
        assert!(leads[6..].iter().all(|ahead| (2.0..=16.0).contains(ahead)), "{leads:?}");
        // It stops: within two frames the box is exactly on it again.
        let mut m = dragged_window(FRAME.x - 100.0, 10.0, f, 10, 40.0);
        m.look(FRAME, m.seen() + f);
        assert_eq!(lead(&h, &m, m.seen() + 2.5 * f), Some(here));
        // Dragged up and left: ahead up and left.
        let mut m = Motion::new(Rect::new(FRAME.x + 30.0, FRAME.y + 12.0, FRAME.w, FRAME.h), 50.0);
        for i in 1..=6 {
            let k = 6 - i;
            m.look(Rect::new(FRAME.x + 5.0 * k as f64, FRAME.y + 2.0 * k as f64, FRAME.w, FRAME.h), 50.0 + f * i as f64);
        }
        let led = lead(&h, &m, m.seen()).unwrap();
        assert!(led.x < here.x && led.y < here.y && (led.w, led.h) == (here.w, here.h), "{led:?}");
        // Resized from the right: a box tied to the right edge goes ahead
        // with that edge.
        let badge = drawn(1000.0, 830.0, 180.0, 40.0);
        let mut m = Motion::new(Rect::new(FRAME.x, FRAME.y, FRAME.w - 60.0, FRAME.h), 60.0);
        for i in 1..=6 {
            m.look(Rect::new(FRAME.x, FRAME.y, FRAME.w - 60.0 + 10.0 * i as f64, FRAME.h), 60.0 + f * i as f64);
        }
        let was = badge.resolve(FRAME).unwrap();
        let led = lead(&badge, &m, m.seen()).unwrap();
        assert!(close(led, Rect::new(was.x + 10.0, was.y, was.w, was.h), 0.5), "{led:?}");
        // A first move after a rest, or a jump (a zoom, a tile), says
        // nothing about where it goes next: the box goes where it is.
        let mut m = Motion::new(Rect::new(FRAME.x - 30.0, FRAME.y, FRAME.w, FRAME.h), 70.0);
        m.look(FRAME, 71.0);
        assert_eq!(lead(&h, &m, 71.0), Some(here));
        let mut m = dragged_window(FRAME.x - 800.0, 10.0, f, 3, 80.0);
        m.look(FRAME, m.seen() + f);
        assert_eq!(lead(&h, &m, m.seen()), Some(here));
        // A fling is followed no further ahead than the cap.
        let m = dragged_window(FRAME.x - 1500.0, 150.0, f, 10, 90.0);
        assert!(lead(&h, &m, m.seen()).unwrap().x - here.x <= 60.0 + 1e-9);
        // An older look than the last is no news.
        let mut m = Motion::new(FRAME, 100.0);
        assert!(!m.look(Rect::new(0.0, 0.0, 10.0, 10.0), 99.0));
        assert_eq!(m.frame(), FRAME);
    }

    #[test]
    fn a_box_across_two_displays_is_a_piece_on_each() {
        let displays = [Display::new(1, Rect::new(0.0, 0.0, 1710.0, 1112.0)), Display::new(2, Rect::new(1710.0, -61.0, 1920.0, 1080.0))];
        // Wholly on one: itself.
        let r = Rect::new(100.0, 100.0, 200.0, 80.0);
        assert_eq!(per_display(r, &displays), vec![(1, r)]);
        // Across the edge between them: cut at the edge.
        let r = Rect::new(1645.0, 622.0, 142.0, 60.0);
        assert_eq!(per_display(r, &displays), vec![(1, Rect::new(1645.0, 622.0, 65.0, 60.0)), (2, Rect::new(1710.0, 622.0, 77.0, 60.0))]);
        // Below the second display's bottom edge: only what is on the first.
        let r = Rect::new(1700.0, 1030.0, 100.0, 40.0);
        assert_eq!(per_display(r, &displays), vec![(1, Rect::new(1700.0, 1030.0, 10.0, 40.0))]);
        // A sliver, or nothing, on a display: no piece there.
        assert_eq!(per_display(Rect::new(1709.5, 100.0, 50.0, 40.0), &displays), vec![(2, Rect::new(1710.0, 100.0, 49.5, 40.0))]);
        assert!(per_display(Rect::new(5000.0, 0.0, 50.0, 50.0), &displays).is_empty());
    }

    #[test]
    fn a_patch_hides_whatever_the_look_is() {
        let base = crate::plan::effect_params(&Settings::default(), &Settings::default().validate().0);
        let env = Environment::default();
        // A light, see-through, blur-free, graduated look: the patch still blurs.
        let mut weak = base;
        weak.blur_radius = blur_radius(5);
        weak.blur_free = true;
        weak.opacity = 0.3;
        weak.gradient = Some(crate::plan::GradientParams { edge: crate::settings::Edge::Top, reach: 0.5, softness: 0.5 });
        weak.texture = Texture::Frost;
        weak.texture_alpha = 0.6;
        let e = effect(&weak, &env);
        assert!(!e.blur_free && e.gradient.is_none());
        assert_eq!((e.blur_radius, e.opacity), (blur_radius(MIN_BLUR), 1.0));
        // The look's own tint and texture.
        assert_eq!((e.tint, e.tint_alpha, e.texture, e.texture_alpha), (weak.tint, weak.tint_alpha, Texture::Frost, 0.6));
        // A stronger blur of the look's is kept.
        let mut strong = base;
        strong.blur_radius = blur_radius(95);
        assert_eq!(effect(&strong, &env).blur_radius, blur_radius(95));
        // Reduce Transparency: no blur to draw, so a flat fill.
        let reduced = Environment { reduce_transparency: true, ..Default::default() };
        assert!(solid(&reduced) && !solid(&env));
        let e = effect(&reduced.adapt(weak), &reduced);
        assert_eq!((e.tint_alpha, e.texture), (1.0, Texture::None));
    }

    #[test]
    fn listing_and_removing() {
        let other = Hidden { app: "com.example.mail".into(), ..drawn(0.0, 0.0, 100.0, 100.0) };
        let mut hidden = vec![drawn(0.0, 52.0, 260.0, 60.0), other.clone(), drawn(200.0, 52.0, 300.0, 400.0)];
        assert_eq!(apps(&hidden), vec![(APP.to_string(), 2), ("com.example.mail".to_string(), 1)]);
        // Under the pointer: the second chat box only (the first ends at 260 across).
        assert_eq!(remove_at(&mut hidden, APP, FRAME, (FRAME.x + 300.0, FRAME.y + 100.0)), 1);
        assert_eq!(hidden.len(), 2);
        assert_eq!(remove_at(&mut hidden, APP, FRAME, (FRAME.x + 900.0, FRAME.y + 700.0)), 0, "nothing there");
        // The mail app's box is at the same place, but it is another app's.
        assert_eq!(remove_at(&mut hidden, APP, FRAME, (FRAME.x + 50.0, FRAME.y + 20.0)), 0);
        assert_eq!(remove_app(&mut hidden, "COM.EXAMPLE.CHAT"), 1);
        assert_eq!(hidden, vec![other]);
        assert!(clear(&mut hidden, Some("com.example.none")).is_err());
        assert_eq!(clear(&mut hidden, None).unwrap(), "1 hidden part removed");
        assert!(hidden.is_empty());
        assert_eq!(clear(&mut hidden, None).unwrap(), "0 hidden parts removed");
    }

    #[test]
    fn an_app_takes_only_so_many() {
        let mut hidden = Vec::new();
        for i in 0..MAX_PER_APP {
            add(&mut hidden, drawn(i as f64 * 10.0, 0.0, 8.0, 8.0)).unwrap();
        }
        assert!(add(&mut hidden, drawn(0.0, 100.0, 8.0, 8.0)).is_err());
        // The same box again changes nothing; another app still has room.
        assert_eq!(hidden.len(), MAX_PER_APP);
        add(&mut hidden, Hidden { app: "com.example.mail".into(), ..drawn(0.0, 0.0, 8.0, 8.0) }).unwrap();
        add(&mut hidden, Hidden { app: "com.example.mail".into(), ..drawn(0.0, 0.0, 8.0, 8.0) }).unwrap();
        assert_eq!(hidden.len(), MAX_PER_APP + 1);
    }

    #[test]
    fn the_list_is_json_with_only_the_app_and_the_box() {
        let hidden = vec![drawn(0.0, 52.0, 260.0, 60.5), drawn(450.0, 360.0, 300.0, 180.0)];
        assert_eq!(
            list(&hidden),
            serde_json::json!([
                { "app": APP, "left": 0, "width": 260, "top": 52, "height": 61 },
                { "app": APP, "left": "37.5%", "right": "37.5%", "top": "40%", "bottom": "40%" },
            ])
        );
        assert_eq!(list(&[]), serde_json::json!([]));
    }

    #[test]
    fn hidden_parts_are_read_from_the_file() {
        let text = r#"
[[hidden]]
app = "com.example.chat"
left = 0
width = 260.5
top = "10%"
bottom = "12.5 %"

[[hidden]]
app = "com.example.mail"
right = 20
width = 180
top = 30
height = 40
"#;
        let (s, _, w) = settings::parse(text).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.hidden.len(), 2);
        assert_eq!((s.hidden[0].left, s.hidden[0].width), (Some(Points(0.0)), Some(Points(260.5))));
        assert_eq!((s.hidden[0].top, s.hidden[0].bottom), (Some(Fraction(0.1)), Some(Fraction(0.125))));
        assert_eq!(s.hidden[1].resolve(Rect::new(0.0, 0.0, 1000.0, 800.0)), Some(Rect::new(800.0, 30.0, 180.0, 40.0)));
        // A file from before hidden parts has none, and no warning.
        let (s, _, w) = settings::parse("[effect]\nblur = 10\n").unwrap();
        assert!(s.hidden.is_empty() && w.is_empty());
        // A length that is neither a number nor a percentage is a file
        // error, like any other value of the wrong kind.
        assert!(settings::parse("[[hidden]]\napp = \"a.b\"\nleft = \"wide\"\nwidth = 10\ntop = 0\nheight = 10\n").is_err());
    }

    #[test]
    fn bad_parts_are_repaired_or_dropped_with_a_warning() {
        let text = r#"
[[hidden]]
app = ""
left = 0
width = 10
top = 0
height = 10

[[hidden]]
app = "a.b"
left = -5
right = "140%"
top = 0
height = 10

[[hidden]]
app = "a.b"
left = 0
top = 0
height = 10

[[hidden]]
app = " a.c "
left = 0
right = 0
width = 99
top = 0
height = 10

[[hidden]]
app = "a.c"
left = 0
right = 0
top = 0
height = 10
"#;
        let (s, _, w) = settings::parse(text).unwrap();
        assert_eq!(s.hidden.len(), 2, "{:?}", s.hidden);
        assert_eq!((s.hidden[0].left, s.hidden[0].right), (Some(Points(0.0)), Some(Fraction(1.0))), "clamped");
        assert_eq!((s.hidden[1].app.as_str(), s.hidden[1].width), ("a.c", None), "trimmed; the spare width goes; the repeat too");
        assert!(w.iter().any(|m| m.contains("names no app")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("out of range")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("needs two of left, right and width")), "{w:?}");
    }

    #[test]
    fn hidden_parts_are_written_and_round_trip() {
        let mut s = Settings::default();
        // None: the file gains nothing.
        assert_eq!(settings::set_all(settings::DEFAULT_FILE, &s).unwrap(), settings::DEFAULT_FILE);
        s.hidden = vec![drawn(0.0, 52.0, 260.0, 60.0), drawn(450.0, 360.0, 300.0, 180.0)];
        let text = settings::set_all(settings::DEFAULT_FILE, &s).unwrap();
        assert!(text.contains("# Hidden parts: boxes over parts of an app's windows"), "{text}");
        assert!(text.contains("[[hidden]]\napp = \"com.example.chat\"\nleft = 0\nwidth = 260\ntop = 52\nheight = 60\n"), "{text}");
        assert!(text.contains("left = \"37.5%\"\nright = \"37.5%\"\ntop = \"40%\"\nbottom = \"40%\"\n"), "{text}");
        assert!(text.contains("blur = 55                   # 0–100"), "the rest of the file is as it was");
        let (back, _, w) = settings::parse(&text).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back.hidden, s.hidden);
        // Saving again changes nothing; the note is written once.
        assert_eq!(settings::set_all(&text, &back).unwrap(), text);
        // One removed: its table goes, the note stays with the first.
        s.hidden.remove(0);
        let text = settings::set_all(&text, &s).unwrap();
        assert_eq!(text.matches("[[hidden]]").count(), 1);
        assert!(text.contains("# Hidden parts"), "{text}");
        assert_eq!(settings::parse(&text).unwrap().0.hidden, s.hidden);
        // All removed: no tables, and the file parses as before.
        s.hidden.clear();
        let text = settings::set_all(&text, &s).unwrap();
        assert!(!text.contains("[[hidden]]") && !text.contains("# Hidden parts"), "{text}");
        assert_eq!(settings::parse(&text).unwrap().0, s);
    }

    #[test]
    fn a_hand_written_comment_on_a_part_is_kept() {
        let text = format!("{}\n# The sidebar.\n[[hidden]]\napp = \"a.b\"\nleft = 0 # flush\nwidth = 240\ntop = 0\nbottom = 0\n", settings::DEFAULT_FILE);
        let (mut s, _, _) = settings::parse(&text).unwrap();
        s.hidden.push(drawn(450.0, 360.0, 300.0, 180.0));
        let out = settings::set_all(&text, &s).unwrap();
        assert!(out.contains("# The sidebar.\n[[hidden]]"), "{out}");
        assert_eq!(settings::parse(&out).unwrap().0.hidden, s.hidden);
        // The commented box removed: its comment goes with it, and doesn't
        // land on the box that is left.
        s.hidden.remove(0);
        let out = settings::set_all(&out, &s).unwrap();
        assert!(!out.contains("# The sidebar.") && !out.contains("# flush"), "{out}");
        assert_eq!(settings::parse(&out).unwrap().0.hidden, s.hidden);
        // The other way round: the comment stays on its own box.
        let (mut s, _, _) = settings::parse(&text).unwrap();
        s.hidden.insert(0, drawn(450.0, 360.0, 300.0, 180.0));
        let out = settings::set_all(&text, &s).unwrap();
        let sidebar = out.find("# The sidebar.\n[[hidden]]\napp = \"a.b\"\nleft = 0 # flush").unwrap_or_else(|| panic!("{out}"));
        assert!(out.find("37.5%").unwrap() < sidebar, "{out}");
        // A share written by hand to three places survives a save.
        let (s, _, _) = settings::parse("[[hidden]]\napp = \"a.b\"\nleft = \"33.333%\"\nwidth = 10\ntop = 0\nheight = 10\n").unwrap();
        assert!(settings::set_all("", &s).unwrap().contains("left = \"33.333%\""));
    }
}
