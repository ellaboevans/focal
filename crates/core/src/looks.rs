//! Saved looks: named sets of the look settings, to switch between in one
//! click. A look holds `[effect]`, `[dark]` (if dark mode has a look of its
//! own), `[gradient]`, which screens to blur, app-wide focus and the app
//! strip. It never holds ignored apps, groups, pins, shortcuts or Guest
//! Lock's settings.
//!
//! Looks live in the settings file as `[[looks]]` tables, and a look's
//! optional shortcut as `looks = { "Name" = "ctrl+alt+shift+1" }` in
//! `[hotkeys]`. Versions of Focal from before looks ignore both, and keep
//! them when they save.
//!
//! Applying a look is a settings change like any other: the look's values
//! are copied into the settings, which are then applied and saved. Nothing
//! remembers which look was applied; the look "in use" is the one whose
//! values the settings match exactly.
//!
//! Besides the saved looks there are built-in ones ([`built_in`]): listed
//! first, never written to the file, and not to be updated, renamed or
//! deleted. There is one, "Presenting": switching to it turns Presenter
//! Mode on (`presenter`).

use serde::{Deserialize, Serialize};

use crate::hotkey::{Hotkey, parse_hotkey};
use crate::settings::{BlurOn, Effect, Gradient, Settings};

/// The longest name, in characters.
pub const MAX_NAME: usize = 40;
/// The most looks that can be saved from the panel, a command or a phone.
/// (A file with more is read as it is.)
pub const MAX_LOOKS: usize = 50;

/// A named set of the look settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub name: String,
    /// `[effect]`: the look in light mode, or always without `dark`.
    pub effect: Effect,
    /// `[dark]`, when dark mode has a look of its own
    /// (`general.dark_look`). `None`: light and dark mode share `effect`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<Effect>,
    pub gradient: Gradient,
    /// `displays.blur_on`, and with `Chosen` the screens (`displays.chosen`).
    pub blur_on: BlurOn,
    pub chosen: Vec<String>,
    /// `rules.app_wide`.
    pub app_wide: bool,
    /// `general.app_strip`.
    pub app_strip: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self::capture(String::new(), &Settings::default())
    }
}

impl Look {
    /// The look `s` has now, under `name`.
    pub fn capture(name: String, s: &Settings) -> Self {
        Self {
            name,
            effect: s.effect.clone(),
            dark: s.general.dark_look.then(|| s.dark.clone()),
            gradient: s.gradient.clone(),
            blur_on: s.displays.blur_on,
            // The list only counts with "Screens I choose".
            chosen: if s.displays.blur_on == BlurOn::Chosen { s.displays.chosen.clone() } else { Vec::new() },
            app_wide: s.rules.app_wide,
            app_strip: s.general.app_strip,
        }
    }

    /// Copy this look's values into `s` (the settings themselves, not an
    /// editing view), leaving everything else alone.
    pub fn apply_to(&self, s: &mut Settings) {
        s.effect = self.effect.clone();
        match &self.dark {
            Some(dark) => {
                s.general.dark_look = true;
                s.dark = dark.clone();
            }
            // The dark look's values stay for when it is turned on again.
            None => s.general.dark_look = false,
        }
        s.gradient = self.gradient.clone();
        s.displays.blur_on = self.blur_on;
        // Other choices keep the screens chosen before, for next time.
        if self.blur_on == BlurOn::Chosen {
            s.displays.chosen = self.chosen.clone();
        }
        s.rules.app_wide = self.app_wide;
        s.general.app_strip = self.app_strip;
    }

    /// Whether `s` has exactly this look.
    pub fn matches(&self, s: &Settings) -> bool {
        self.same_values(&Self::capture(String::new(), s))
    }

    /// Whether `other` holds the same values, whatever its name. The
    /// chosen screens are a set: their order doesn't count.
    fn same_values(&self, other: &Self) -> bool {
        let sorted = |l: &Self| {
            let mut c = if l.blur_on == BlurOn::Chosen { l.chosen.clone() } else { Vec::new() };
            c.sort();
            c
        };
        self.effect == other.effect
            && self.dark == other.dark
            && self.gradient == other.gradient
            && self.blur_on == other.blur_on
            && sorted(self) == sorted(other)
            && self.app_wide == other.app_wide
            && self.app_strip == other.app_strip
    }
}

/// The looks Focal comes with, for these settings: listed before the
/// saved ones and read-only (no Update, Rename or Delete). They are never
/// written to the settings file, and a saved look can't take one's name.
///
/// One so far: "Presenting" (`presenter::look`), which is made from the
/// settings in use (it keeps their tint and texture). Add a look here
/// and every list, menu and command has it.
pub fn built_in(s: &Settings) -> Vec<Look> {
    vec![crate::presenter::look(s)]
}

/// A look as the menus, the panel, a phone and `focal looks` list it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    /// One of Focal's own: it can be applied, not changed.
    pub built_in: bool,
    /// It is the look in use (see [`active`]).
    pub active: bool,
    /// Its shortcut in settings-file form, if it has one.
    pub shortcut: Option<String>,
}

/// Names are the same whatever their case.
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A name as it is kept: trimmed, with single spaces between words.
pub fn clean_name(name: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Give the look a name".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("That name is too long: use {MAX_NAME} characters or fewer"));
    }
    if name.chars().any(char::is_control) {
        return Err("That name has characters that can't be shown".into());
    }
    Ok(name)
}

/// The look in use, for `s` (the settings themselves, not an editing
/// view): "Presenting" while Presenter Mode is on (it stays the look in
/// use until the mode is turned off, whatever is changed meanwhile);
/// otherwise the first saved look whose values the settings match
/// exactly.
pub fn active(s: &Settings) -> Option<String> {
    if crate::presenter::on(s) {
        return Some(crate::presenter::NAME.to_string());
    }
    s.looks.iter().find(|l| l.matches(s)).map(|l| l.name.clone())
}

/// Every look, built-in ones first. `active`: the name of the one in use
/// ([`active`], which needs the settings themselves; `s` may be a view).
pub fn entries(s: &Settings, active: Option<&str>) -> Vec<Entry> {
    entries_with(&built_in(s), s, active)
}

fn entries_with(built_in: &[Look], s: &Settings, active: Option<&str>) -> Vec<Entry> {
    let entry = |l: &Look, built_in: bool| Entry {
        name: l.name.clone(),
        built_in,
        active: active == Some(l.name.as_str()),
        shortcut: shortcut_of(s, &l.name).map(str::to_string),
    };
    built_in.iter().map(|l| entry(l, true)).chain(s.looks.iter().map(|l| entry(l, false))).collect()
}

/// The shortcut written for the look `name`, if any.
pub fn shortcut_of<'a>(s: &'a Settings, name: &str) -> Option<&'a str> {
    s.hotkeys.looks.iter().find(|(n, spec)| same(n, name) && !spec.trim().is_empty()).map(|(_, spec)| spec.as_str())
}

/// Something to do with a look, from the panel, a menu, a hotkey, a URL,
/// the command line or a phone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// Switch to the look of this name.
    Apply(String),
    /// Save the settings in use as a new look of this name.
    Save(String),
    /// Save the settings in use into the look of this name.
    Update(String),
    /// Rename a look: from, to.
    Rename(String, String),
    Delete(String),
    /// Set a look's shortcut, in settings-file form; `""` or `none` clears it.
    Shortcut(String, String),
}

/// Carry out `op` on `s` (the settings themselves, not an editing view).
/// The caller then validates, applies and saves `s`, as for any change to
/// the settings. `Ok` says what was done.
///
/// Switching to "Presenting" turns Presenter Mode on (`presenter::start`),
/// so that turning it off goes back to what was there, wherever it was
/// asked from: here nobody knows whether the blur is on, so the engine
/// fills that in (`controller::look` does know, and says).
pub fn run(s: &mut Settings, op: &Op) -> Result<String, String> {
    run_with(&built_in(s), s, op)
}

fn run_with(built_in: &[Look], s: &mut Settings, op: &Op) -> Result<String, String> {
    let is_built_in = |name: &str| built_in.iter().find(|l| same(&l.name, name));
    let missing = |name: &str| format!("There is no look named \"{}\"", name.trim());
    let read_only = |l: &Look| format!("\"{}\" is built in, so it can't be changed", l.name);
    // A saved look by name. A built-in one can't be changed.
    let saved = |s: &Settings, name: &str| -> Result<usize, String> {
        match s.looks.iter().position(|l| same(&l.name, name.trim())) {
            Some(i) => Ok(i),
            None => Err(is_built_in(name.trim()).map_or_else(|| missing(name), read_only)),
        }
    };
    // A name no other look has. `except`: the look being renamed.
    let free = |s: &Settings, name: &str, except: Option<usize>| -> Result<(), String> {
        if let Some(l) = is_built_in(name) {
            return Err(format!("\"{}\" is a built-in look. Pick another name.", l.name));
        }
        match s.looks.iter().position(|l| same(&l.name, name)) {
            Some(i) if Some(i) != except => Err(format!("There is already a look named \"{}\"", s.looks[i].name)),
            _ => Ok(()),
        }
    };
    match op {
        Op::Apply(name) if crate::presenter::is_look(name) && is_built_in(name.trim()).is_some() => {
            crate::presenter::start(s, None);
            Ok(crate::presenter::ON_SAID.to_string())
        }
        Op::Apply(name) => {
            let name = name.trim();
            let look = built_in.iter().chain(&s.looks).find(|l| same(&l.name, name)).cloned().ok_or_else(|| missing(name))?;
            look.apply_to(s);
            Ok(format!("Switched to \"{}\"", look.name))
        }
        Op::Save(name) => {
            let name = clean_name(name)?;
            free(s, &name, None)?;
            if s.looks.len() >= MAX_LOOKS {
                return Err(format!("There are {MAX_LOOKS} looks already. Delete one first."));
            }
            s.looks.push(Look::capture(name.clone(), s));
            Ok(format!("Saved \"{name}\""))
        }
        Op::Update(name) => {
            let i = saved(s, name)?;
            let name = s.looks[i].name.clone();
            s.looks[i] = Look::capture(name.clone(), s);
            Ok(format!("Updated \"{name}\""))
        }
        Op::Rename(from, to) => {
            let i = saved(s, from)?;
            let to = clean_name(to)?;
            free(s, &to, Some(i))?;
            let from = std::mem::replace(&mut s.looks[i].name, to.clone());
            // Its shortcut goes with it.
            let keys: Vec<String> = s.hotkeys.looks.keys().filter(|k| same(k, &from)).cloned().collect();
            for k in keys {
                if let Some(spec) = s.hotkeys.looks.remove(&k) {
                    s.hotkeys.looks.insert(to.clone(), spec);
                }
            }
            Ok(format!("Renamed \"{from}\" to \"{to}\""))
        }
        Op::Delete(name) => {
            let i = saved(s, name)?;
            let look = s.looks.remove(i);
            s.hotkeys.looks.retain(|k, _| !same(k, &look.name));
            Ok(format!("Deleted \"{}\"", look.name))
        }
        Op::Shortcut(name, spec) => {
            let name = name.trim();
            let look = built_in.iter().chain(&s.looks).find(|l| same(&l.name, name)).ok_or_else(|| missing(name))?.name.clone();
            let hotkey = parse_hotkey(spec)?;
            s.hotkeys.looks.retain(|k, _| !same(k, &look));
            let Some(hk) = hotkey else { return Ok(format!("\"{look}\" has no shortcut now")) };
            if let Some(why) = shortcut_problem(s, &look, hk) {
                return Err(why);
            }
            s.hotkeys.looks.insert(look.clone(), hk.spec());
            Ok(format!("{hk} switches to \"{look}\""))
        }
    }
}

/// What Focal's own shortcuts do, in the order of
/// `ResolvedHotkeys::all`, then the fixed Guest Lock one.
const OWN: [&str; 7] = [
    "turns the blur on or off",
    "ignores the app in front",
    "opens Focal's settings",
    "pins the window in front",
    "hides everything",
    "turns Presenter Mode on or off",
    "starts and ends a Guest Lock",
];

/// Why `hk` can't be the shortcut of the look `name`: one of Focal's own
/// shortcuts or another look's has it, or the system uses it. `None`: it
/// is free, as far as Focal can tell (another app may still hold it; the
/// adapter finds that out when it registers).
pub fn shortcut_problem(s: &Settings, name: &str, hk: Hotkey) -> Option<String> {
    let key = |spec: &str| parse_hotkey(spec).ok().flatten();
    let h = &s.hotkeys;
    let own = [h.toggle.as_str(), h.ignore_app.as_str(), h.settings.as_str(), h.pin.as_str(), h.curtain.as_str(), h.present.as_str(), crate::platform::LOCK_HOTKEY];
    if let Some(i) = own.iter().position(|spec| key(spec) == Some(hk)) {
        return Some(format!("{hk} already {}", OWN[i]));
    }
    if let Some((other, _)) = h.looks.iter().find(|(n, spec)| !same(n, name) && key(spec) == Some(hk)) {
        return Some(format!("{hk} is already the shortcut for \"{other}\""));
    }
    crate::hotkey::reserved(&hk).map(|what| format!("{hk} is taken: {what}"))
}

/// Check the looks as read from the file, in place, with one warning per
/// repair. No look is ever dropped: one with no name, or with a name
/// another look (or a built-in one) has, is given a free name.
pub(crate) fn validate(s: &mut Settings, warnings: &mut Vec<String>) {
    validate_with(&built_in(s), s, warnings);
}

fn validate_with(built_in: &[Look], s: &mut Settings, warnings: &mut Vec<String>) {
    let mut taken: Vec<String> = built_in.iter().map(|l| l.name.to_lowercase()).collect();
    for (i, look) in s.looks.iter_mut().enumerate() {
        let wanted = match clean_name(&look.name) {
            Ok(name) => name,
            Err(_) if look.name.trim().is_empty() => {
                warnings.push(format!("looks: look {} has no name; calling it \"Look\"", i + 1));
                "Look".to_string()
            }
            Err(why) => {
                let name: String = look.name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
                warnings.push(format!("looks: \"{}\": {why}; calling it \"{name}\"", look.name.trim()));
                if name.is_empty() { "Look".to_string() } else { name }
            }
        };
        let mut name = wanted.clone();
        let mut n = 2;
        while taken.contains(&name.to_lowercase()) {
            name = format!("{wanted} {n}");
            n += 1;
        }
        if name != wanted {
            warnings.push(format!("looks: there is already a look named \"{wanted}\"; calling this one \"{name}\""));
        }
        taken.push(name.to_lowercase());
        look.name = name;
        let table = format!("looks.\"{}\"", look.name);
        look.effect.validate(&format!("{table}.effect"), warnings);
        if let Some(dark) = &mut look.dark {
            dark.validate(&format!("{table}.dark"), warnings);
        }
        look.gradient.validate(&format!("{table}.gradient"), warnings);
        let mut seen = std::collections::HashSet::new();
        look.chosen.retain(|k| !k.trim().is_empty() && seen.insert(k.clone()));
        if look.blur_on != BlurOn::Chosen {
            look.chosen.clear();
        }
    }
}

/// The looks' shortcuts as written in `[hotkeys]`, checked: each look's
/// name and hotkey. One that can't be read, names no look, or that Focal,
/// another look or the system already uses is taken out, with a warning:
/// Focal's own shortcuts come first.
pub(crate) fn resolve_shortcuts(s: &mut Settings, warnings: &mut Vec<String>) -> Vec<(String, Hotkey)> {
    resolve_shortcuts_with(&built_in(s), s, warnings)
}

fn resolve_shortcuts_with(built_in: &[Look], s: &mut Settings, warnings: &mut Vec<String>) -> Vec<(String, Hotkey)> {
    let written = std::mem::take(&mut s.hotkeys.looks);
    let mut resolved = Vec::new();
    for (key, spec) in written {
        let Some(name) = built_in.iter().chain(&s.looks).find(|l| same(&l.name, key.trim())).map(|l| l.name.clone()) else {
            warnings.push(format!("hotkeys.looks: there is no look named \"{key}\"; shortcut removed"));
            continue;
        };
        let hk = match parse_hotkey(&spec) {
            Ok(Some(hk)) => hk,
            // "" means no shortcut: nothing to keep.
            Ok(None) => continue,
            Err(err) => {
                warnings.push(format!("hotkeys.looks.\"{name}\": {err}; shortcut removed"));
                continue;
            }
        };
        if let Some(why) = shortcut_problem(s, &name, hk) {
            warnings.push(format!("hotkeys.looks.\"{name}\": {why}; shortcut removed"));
            continue;
        }
        s.hotkeys.looks.insert(name.clone(), hk.spec());
        resolved.push((name, hk));
    }
    resolved
}

/// The first `[[looks]]` table Focal writes says what looks are.
const FILE_NOTE: &str = "\n# Saved looks: named sets of the look settings, to switch between in one click\n# (More settings saves them). Each holds [effect], [gradient], which screens to\n# blur, app_wide and app_strip, and [dark] when dark mode has a look of its own.\n";

/// Write `looks` into the settings document as `[[looks]]` tables,
/// keeping the comments and layout of the tables already there: a look
/// keeps its table by name, and a renamed look the table it had.
pub(crate) fn write(doc: &mut toml_edit::DocumentMut, looks: &[Look]) {
    use toml_edit::{ArrayOfTables, Item, Table};
    // The tables there now, if they are `[[looks]]` tables. Written any
    // other way (`looks = [{ … }]`), they are written afresh.
    let mut old: Vec<Option<Table>> = Vec::new();
    let had_any = doc.contains_key("looks");
    if let Some(Item::ArrayOfTables(tables)) = doc.get_mut("looks") {
        while !tables.is_empty() {
            old.push(Some(tables.remove(0)));
        }
    }
    if looks.is_empty() {
        doc.remove("looks");
        return;
    }
    let name_of = |t: &Table| t.get("name").and_then(Item::as_str).map(str::to_string).unwrap_or_default();
    let old_names: Vec<String> = old.iter().map(|t| t.as_ref().map(&name_of).unwrap_or_default()).collect();
    // Each look's table: the one of its name. Else it may be a rename: it
    // takes a table no look has claimed, if there is one between its
    // neighbours' tables (a look keeps its place when renamed).
    let mut claim: Vec<Option<usize>> = looks.iter().map(|l| old_names.iter().position(|n| *n == l.name)).collect();
    let mut after = 0;
    for i in 0..claim.len() {
        if claim[i].is_none() {
            let before = claim[i + 1..].iter().flatten().copied().next().unwrap_or(old.len());
            claim[i] = (after..before).find(|j| !claim.contains(&Some(*j)));
        }
        if let Some(j) = claim[i] {
            after = j + 1;
        }
    }
    // Tables are written in the order they had in the file, so they can
    // only be kept while the looks are still in that order.
    let kept: Vec<usize> = claim.iter().flatten().copied().collect();
    if !kept.windows(2).all(|w| w[0] < w[1]) {
        claim.iter_mut().for_each(|c| *c = None);
    }
    let mut tables = ArrayOfTables::new();
    for (i, (look, claim)) in looks.iter().zip(claim).enumerate() {
        let mut table = claim.and_then(|c| old[c].take()).unwrap_or_else(|| {
            let mut t = Table::new();
            if i == 0 && !had_any {
                t.decor_mut().set_prefix(FILE_NOTE);
            }
            t
        });
        fill(&mut table, look);
        tables.push(table);
    }
    doc.insert("looks", Item::ArrayOfTables(tables));
}

/// Write `look`'s values into its table, keeping each value's comment.
fn fill(table: &mut toml_edit::Table, look: &Look) {
    use toml_edit::{Array, Item, Table, TableLike, Value};
    fn put(t: &mut dyn TableLike, key: &str, value: Value) {
        match t.get_mut(key).and_then(Item::as_value_mut) {
            Some(existing) => {
                let decor = existing.decor().clone();
                *existing = value;
                *existing.decor_mut() = decor;
            }
            None => {
                t.insert(key, Item::Value(value));
            }
        }
    }
    // A sub-table, as written (`[looks.effect]` or `effect = { … }`), or a
    // new `[looks.effect]`.
    fn sub<'a>(t: &'a mut Table, key: &str) -> &'a mut dyn TableLike {
        if t.get(key).is_none_or(|i| !i.is_table_like()) {
            t.insert(key, Item::Table(Table::new()));
        }
        t.get_mut(key).and_then(Item::as_table_like_mut).expect("just made a table")
    }
    put(table, "name", look.name.as_str().into());
    put(table, "blur_on", crate::settings::blur_on_name(look.blur_on).into());
    let mut chosen = Array::new();
    for k in &look.chosen {
        chosen.push(k.as_str());
    }
    put(table, "chosen", Value::Array(chosen));
    put(table, "app_wide", look.app_wide.into());
    put(table, "app_strip", look.app_strip.into());
    for (key, value) in crate::settings::effect_values(&look.effect) {
        put(sub(table, "effect"), key, value);
    }
    match &look.dark {
        Some(dark) => {
            for (key, value) in crate::settings::effect_values(dark) {
                put(sub(table, "dark"), key, value);
            }
        }
        None => {
            table.remove("dark");
        }
    }
    for (key, value) in crate::settings::gradient_values(&look.gradient) {
        put(sub(table, "gradient"), key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Edge, Texture, parse, set_all};

    /// Settings with a look of their own, to tell from the defaults.
    fn warm() -> Settings {
        let mut s = Settings::default();
        s.effect.blur = 80;
        s.effect.tint = "orange".into();
        s.effect.texture = Texture::Grain;
        s.gradient.edge = Edge::Top;
        s.rules.app_wide = true;
        s.general.app_strip = false;
        s
    }

    fn names(s: &Settings) -> Vec<&str> {
        s.looks.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn focal_ships_with_no_saved_looks_and_one_of_its_own() {
        assert!(Settings::default().looks.is_empty());
        let (s, _, w) = parse(crate::settings::DEFAULT_FILE).unwrap();
        assert!(s.looks.is_empty() && s.hotkeys.looks.is_empty() && w.is_empty());
        assert_eq!(active(&s), None);
        assert!(!crate::settings::DEFAULT_FILE.contains("looks"), "nothing about looks in the file until one is saved");
        // The one Focal comes with: listed, never saved.
        assert_eq!(built_in(&s).iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Presenting"]);
        assert_eq!(entries(&s, None), [Entry { name: "Presenting".into(), built_in: true, active: false, shortcut: None }]);
        assert!(!set_all(crate::settings::DEFAULT_FILE, &s).unwrap().contains("Presenting"));
    }

    #[test]
    fn the_presenting_look_is_read_only_and_in_use_while_presenting() {
        let mut s = warm();
        run(&mut s, &Op::Save("Warm".into())).unwrap();
        for op in [Op::Update("presenting".into()), Op::Rename("Presenting".into(), "Mine".into()), Op::Delete("PRESENTING".into())] {
            assert!(run(&mut s, &op).unwrap_err().contains("built in"), "{op:?}");
        }
        assert!(run(&mut s, &Op::Save(" presenting ".into())).unwrap_err().contains("built-in look"));
        assert!(run(&mut s, &Op::Rename("Warm".into(), "Presenting".into())).is_err());
        assert_eq!(names(&s), ["Warm"]);
        // Not in use because the settings happen to match it: only while
        // Presenter Mode is on, and then whatever is changed meanwhile.
        let mut safe = Settings::default();
        crate::presenter::look(&safe.clone()).apply_to(&mut safe);
        assert_eq!(active(&safe), None);
        assert_eq!(active(&s).as_deref(), Some("Warm"));
        crate::presenter::start(&mut s, Some(true));
        assert_eq!(active(&s).as_deref(), Some("Presenting"));
        s.effect.blur = 10;
        assert_eq!(active(&s).as_deref(), Some("Presenting"));
        crate::presenter::stop(&mut s);
        assert_eq!(active(&s).as_deref(), Some("Warm"));
        // Switching to it, from anywhere, is turning Presenter Mode on:
        // what was there is kept, to go back to.
        let before = s.clone();
        assert_eq!(run(&mut s, &Op::Apply(" presenting ".into())), Ok("Presenter Mode is on".into()));
        assert!(crate::presenter::on(&s) && s.effect.blur >= crate::presenter::MIN_BLUR);
        assert_eq!(s.presenter.before.as_ref().and_then(|b| b.enabled), None, "nobody here knows whether the blur is on");
        crate::presenter::stop(&mut s);
        assert_eq!(s, before);
        // A saved look of that name from an older file is kept, renamed.
        let (s, _, w) = parse("[[looks]]\nname = \"presenting\"\n").unwrap();
        assert_eq!(names(&s), ["presenting 2"]);
        assert_eq!(w.len(), 1, "{w:?}");
    }

    #[test]
    fn a_look_holds_the_look_and_nothing_else() {
        let mut s = warm();
        s.general.dark_look = true;
        s.dark.blur = 12;
        s.displays.blur_on = BlurOn::Chosen;
        s.displays.chosen = vec!["builtin".into()];
        let look = Look::capture("Warm".into(), &s);
        assert_eq!((look.effect.blur, look.dark.as_ref().map(|d| d.blur), look.gradient.edge), (80, Some(12), Edge::Top));
        assert_eq!((look.blur_on, look.chosen.as_slice(), look.app_wide, look.app_strip), (BlurOn::Chosen, &["builtin".to_string()][..], true, false));

        // Applied to other settings: the look comes over, the rest stays.
        let mut other = Settings::default();
        other.rules.ignored_apps = vec!["com.example.app".into()];
        other.rules.groups.push(crate::settings::Group { name: "Coding".into(), apps: vec!["a".into()] });
        other.hotkeys.pin = "ctrl+alt+cmd+k".into();
        other.guest_lock.strict = true;
        other.gestures.sensitivity = 9;
        other.displays.mode = crate::settings::DisplayMode::Global;
        other.general.start_enabled = false;
        let before = other.clone();
        look.apply_to(&mut other);
        assert!(look.matches(&other));
        assert_eq!((&other.effect, &other.dark, &other.gradient), (&s.effect, &s.dark, &s.gradient));
        assert!(other.general.dark_look && other.rules.app_wide && !other.general.app_strip);
        assert_eq!((other.displays.blur_on, other.displays.chosen.as_slice()), (BlurOn::Chosen, &["builtin".to_string()][..]));
        assert_eq!((&other.rules.ignored_apps, &other.rules.groups, &other.hotkeys, &other.guest_lock), (&before.rules.ignored_apps, &before.rules.groups, &before.hotkeys, &before.guest_lock));
        assert_eq!((&other.gestures, other.displays.mode, other.general.start_enabled), (&before.gestures, before.displays.mode, false));
    }

    #[test]
    fn the_look_in_use_is_the_one_the_settings_match_exactly() {
        let mut s = warm();
        run(&mut s, &Op::Save("Warm".into())).unwrap();
        assert_eq!(active(&s).as_deref(), Some("Warm"));
        // One step on a slider: no look is in use any more.
        s.effect.blur -= 1;
        assert_eq!(active(&s), None);
        s.effect.blur += 1;
        // What a look doesn't hold doesn't count.
        s.rules.ignored_apps.push("com.example.app".into());
        s.gestures.shake_peek = false;
        assert_eq!(active(&s).as_deref(), Some("Warm"));
        // The dark look counts once dark mode has one of its own.
        s.dark.blur = 3;
        assert_eq!(active(&s).as_deref(), Some("Warm"), "not in use: its values don't count");
        s.general.dark_look = true;
        assert_eq!(active(&s), None);
        s.general.dark_look = false;
        // The chosen screens count only with "Screens I choose", as a set.
        s.displays.chosen = vec!["a".into(), "b".into()];
        assert_eq!(active(&s).as_deref(), Some("Warm"));
        s.displays.blur_on = BlurOn::Chosen;
        run(&mut s, &Op::Save("Two screens".into())).unwrap();
        s.displays.chosen.reverse();
        assert_eq!(active(&s).as_deref(), Some("Two screens"));
        s.displays.chosen.pop();
        assert_eq!(active(&s), None);
        let listed = entries(&s, Some("Warm"));
        assert_eq!(
            listed.iter().map(|e| (e.name.as_str(), e.active, e.built_in)).collect::<Vec<_>>(),
            [("Presenting", false, true), ("Warm", true, false), ("Two screens", false, false)]
        );
    }

    #[test]
    fn applying_a_look_keeps_the_screens_chosen_before() {
        let mut s = Settings::default();
        run(&mut s, &Op::Save("Everywhere".into())).unwrap();
        s.displays.blur_on = BlurOn::Chosen;
        s.displays.chosen = vec!["builtin".into()];
        run(&mut s, &Op::Apply("everywhere".into())).unwrap();
        assert_eq!(s.displays.blur_on, BlurOn::All);
        assert_eq!(s.displays.chosen, ["builtin"], "kept for the next time screens are chosen");
        assert!(s.looks[0].chosen.is_empty(), "a look for all screens holds no list");
    }

    #[test]
    fn save_update_rename_and_delete() {
        let mut s = warm();
        assert_eq!(run(&mut s, &Op::Save("  Movie   night ".into())), Ok("Saved \"Movie night\"".into()));
        assert_eq!(names(&s), ["Movie night"], "trimmed, single spaces");
        // Names are unique, whatever their case.
        assert!(run(&mut s, &Op::Save("movie NIGHT".into())).unwrap_err().contains("already a look named \"Movie night\""));
        assert!(run(&mut s, &Op::Save("   ".into())).is_err());
        assert!(run(&mut s, &Op::Save("x".repeat(MAX_NAME + 1))).is_err());
        assert!(run(&mut s, &Op::Save("x".repeat(MAX_NAME))).is_ok());
        run(&mut s, &Op::Delete("X".repeat(MAX_NAME))).unwrap();

        // Change the settings, then switch back: by name, in any case.
        let saved = s.effect.clone();
        s.effect.blur = 5;
        s.effect.tint = "blue".into();
        assert_eq!(run(&mut s, &Op::Apply(" MOVIE NIGHT ".into())), Ok("Switched to \"Movie night\"".into()));
        assert_eq!(s.effect, saved);
        assert!(run(&mut s, &Op::Apply("Nope".into())).unwrap_err().contains("no look named \"Nope\""));

        // Update saves the settings in use into it.
        s.effect.blur = 33;
        assert_eq!(active(&s), None);
        run(&mut s, &Op::Update("movie night".into())).unwrap();
        assert_eq!((s.looks[0].name.as_str(), s.looks[0].effect.blur), ("Movie night", 33));
        assert_eq!(active(&s).as_deref(), Some("Movie night"));
        assert!(run(&mut s, &Op::Update("Nope".into())).is_err());

        // Rename: to a free name, or the same name in another case.
        run(&mut s, &Op::Save("Reading".into())).unwrap();
        assert!(run(&mut s, &Op::Rename("Reading".into(), "movie night".into())).is_err(), "taken");
        assert!(run(&mut s, &Op::Rename("Reading".into(), " ".into())).is_err());
        run(&mut s, &Op::Rename("reading".into(), "READING".into())).unwrap();
        run(&mut s, &Op::Rename("Movie night".into(), " Film ".into())).unwrap();
        assert_eq!(names(&s), ["Film", "READING"], "in place");
        assert!(run(&mut s, &Op::Rename("Movie night".into(), "Other".into())).is_err(), "gone");

        run(&mut s, &Op::Delete("film".into())).unwrap();
        assert_eq!(names(&s), ["READING"]);
        assert!(run(&mut s, &Op::Delete("film".into())).is_err());
        // The settings in use are never changed by saving, renaming or deleting.
        assert_eq!(s.effect.blur, 33);
    }

    #[test]
    fn only_so_many_looks() {
        let mut s = Settings::default();
        for i in 0..MAX_LOOKS {
            run(&mut s, &Op::Save(format!("Look {i}"))).unwrap();
        }
        assert!(run(&mut s, &Op::Save("One more".into())).unwrap_err().contains("Delete one first"));
    }

    #[test]
    fn a_built_in_look_is_listed_first_and_never_changed() {
        let mut presenter = Look::capture("Presenter".into(), &warm());
        presenter.effect.blur = 100;
        let built_in = [presenter.clone()];
        let mut s = Settings::default();
        run_with(&built_in, &mut s, &Op::Save("Mine".into())).unwrap();

        // Its values can be switched to; it is listed first, and marked.
        assert_eq!(run_with(&built_in, &mut s, &Op::Apply("presenter".into())), Ok("Switched to \"Presenter\"".into()));
        assert_eq!(s.effect.blur, 100);
        let listed = entries_with(&built_in, &s, Some("Presenter"));
        assert_eq!(listed.iter().map(|e| (e.name.as_str(), e.built_in, e.active)).collect::<Vec<_>>(), [("Presenter", true, true), ("Mine", false, false)]);

        // Read-only, and its name is taken.
        for op in [Op::Update("Presenter".into()), Op::Rename("presenter".into(), "Mine too".into()), Op::Delete("Presenter".into())] {
            assert!(run_with(&built_in, &mut s, &op).unwrap_err().contains("built in"), "{op:?}");
        }
        assert!(run_with(&built_in, &mut s, &Op::Save("PRESENTER".into())).unwrap_err().contains("built-in look"));
        assert!(run_with(&built_in, &mut s, &Op::Rename("Mine".into(), "Presenter".into())).is_err());
        assert_eq!(names(&s), ["Mine"], "never among the saved looks, so never in the file");

        // It can have a shortcut, kept with the others in [hotkeys].
        run_with(&built_in, &mut s, &Op::Shortcut("presenter".into(), "ctrl+alt+shift+9".into())).unwrap();
        assert_eq!(entries_with(&built_in, &s, None)[0].shortcut.as_deref(), Some("ctrl+alt+shift+9"));
        let mut w = Vec::new();
        assert_eq!(resolve_shortcuts_with(&built_in, &mut s, &mut w).len(), 1);
        assert!(w.is_empty(), "{w:?}");

        // A saved look from before that built-in keeps its values under a
        // new name.
        let mut s = Settings::default();
        s.looks.push(Look { name: "Presenter".into(), ..Look::default() });
        let mut w = Vec::new();
        validate_with(&built_in, &mut s, &mut w);
        assert_eq!(names(&s), ["Presenter 2"]);
        assert_eq!(w.len(), 1, "{w:?}");
    }

    /// The shortcuts these tests give looks are free on every platform,
    /// and Windows and Linux keep the Windows (Super) key for themselves:
    /// a test that passes on the Mac alone can't hide a clash.
    #[test]
    fn the_test_shortcuts_are_free_everywhere() {
        use crate::hotkey::{linux_reserved, mac_reserved, windows_reserved};
        let key = |spec: &str| parse_hotkey(spec).unwrap().unwrap();
        for spec in ["ctrl+alt+shift+1", "ctrl+alt+shift+2", "ctrl+alt+shift+3", "ctrl+alt+shift+9"] {
            let hk = key(spec);
            assert_eq!((mac_reserved(&hk), windows_reserved(&hk), linux_reserved(&hk)), (None, None, None), "{spec}");
        }
        assert!(windows_reserved(&key("ctrl+alt+cmd+1")).is_some() && linux_reserved(&key("ctrl+alt+cmd+1")).is_some());
        assert_eq!(mac_reserved(&key("ctrl+alt+cmd+1")), None, "⌃⌥⌘1 is free on the Mac");
    }

    #[test]
    fn a_shortcut_per_look_that_clashes_with_nothing() {
        let mut s = Settings::default();
        run(&mut s, &Op::Save("Reading".into())).unwrap();
        run(&mut s, &Op::Save("Film".into())).unwrap();
        assert!(entries(&s, None).iter().all(|e| e.shortcut.is_none()), "none by default");
        // Presenter Mode's own shortcut is one of Focal's.
        s.hotkeys.present = "ctrl+alt+shift+7".into();
        assert!(run(&mut s, &Op::Shortcut("Film".into(), "ctrl+alt+shift+7".into())).unwrap_err().contains("already turns Presenter Mode on or off"));
        let set = |s: &mut Settings, name: &str, spec: &str| run(s, &Op::Shortcut(name.into(), spec.into()));
        set(&mut s, "reading", "Ctrl+Alt+Shift+1").unwrap();
        assert_eq!(shortcut_of(&s, "Reading"), Some("ctrl+alt+shift+1"), "written the settings file's way");
        // Focal's own, the fixed lock shortcut, another look's.
        for taken in crate::platform::DEFAULT_HOTKEYS.iter().chain([&crate::platform::LOCK_HOTKEY]) {
            assert!(set(&mut s, "Film", taken).unwrap_err().contains("already"), "{taken}");
        }
        assert!(set(&mut s, "Film", "ctrl+alt+shift+1").unwrap_err().contains("shortcut for \"Reading\""));
        assert!(set(&mut s, "Film", "ctrl+alt+hyper+1").is_err(), "not a shortcut");
        assert!(set(&mut s, "Nope", "ctrl+alt+shift+2").is_err());
        assert_eq!(shortcut_of(&s, "Film"), None, "a refused shortcut leaves none");
        // Its own shortcut again is fine; "" clears it.
        set(&mut s, "Reading", "ctrl+alt+shift+1").unwrap();
        set(&mut s, "Film", "ctrl+alt+shift+2").unwrap();
        set(&mut s, "Film", "").unwrap();
        assert_eq!(shortcut_of(&s, "Film"), None);

        // A rename takes the shortcut along; a delete takes it away.
        run(&mut s, &Op::Rename("Reading".into(), "Books".into())).unwrap();
        assert!(shortcut_of(&s, "Books").is_some() && s.hotkeys.looks.len() == 1);
        let (_, r) = { let mut c = s.clone(); let (r, w) = c.validate(); assert!(w.is_empty(), "{w:?}"); (c, r) };
        assert_eq!(r.hotkeys.looks.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Books"]);
        run(&mut s, &Op::Delete("Books".into())).unwrap();
        assert!(s.hotkeys.looks.is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_look_cant_take_a_shortcut_macos_uses() {
        let mut s = Settings::default();
        run(&mut s, &Op::Save("Reading".into())).unwrap();
        for taken in ["cmd+space", "cmd+tab", "cmd+q", "cmd+h", "alt+cmd+h", "shift+cmd+4", "ctrl+left", "alt+cmd+escape", "ctrl+cmd+q", "cmd+c", "f11"] {
            let err = run(&mut s, &Op::Shortcut("Reading".into(), taken.into())).unwrap_err();
            assert!(err.contains("is taken"), "{taken}: {err}");
        }
        for free in ["ctrl+alt+cmd+1", "ctrl+alt+r", "shift+alt+cmd+h", "f13"] {
            assert!(run(&mut s, &Op::Shortcut("Reading".into(), free.into())).is_ok(), "{free}");
        }
    }

    #[test]
    fn shortcuts_in_the_file_are_checked_and_focals_own_come_first() {
        let text = "[hotkeys]\ntoggle = \"ctrl+alt+shift+1\"\nlooks = { reading = \"ctrl+alt+shift+1\", Film = \"ctrl+alt+shift+2\", \"Gone\" = \"ctrl+alt+shift+3\", Night = \"ctrl+alt+nope\" }\n\n[[looks]]\nname = \"Reading\"\n[[looks]]\nname = \"Film\"\n[[looks]]\nname = \"Night\"\n";
        let (s, r, w) = parse(text).unwrap();
        assert_eq!(r.hotkeys.looks.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Film"]);
        assert_eq!(s.hotkeys.looks.keys().collect::<Vec<_>>(), ["Film"], "the ones that can't work are taken out");
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w.iter().any(|m| m.contains("\"Reading\"") && m.contains("already turns the blur on or off")), "{w:?}");
        assert!(r.hotkeys.toggle.is_some(), "Focal's own stays");
        // `[hotkeys.looks]` reads the same.
        let (_, r, w) = parse("[hotkeys.looks]\nFilm = \"ctrl+alt+shift+2\"\n\n[[looks]]\nname = \"Film\"\n").unwrap();
        assert!(w.is_empty() && r.hotkeys.looks.len() == 1, "{w:?}");
    }

    #[test]
    fn looks_in_the_file_are_repaired_never_dropped() {
        let text = "[[looks]]\nname = \" Reading \"\n[looks.effect]\nblur = 300\ntint = \"teal\"\n[looks.gradient]\nreach = -4\n\n[[looks]]\nname = \"reading\"\nblur_on = \"all\"\nchosen = [\"a\", \"a\", \"\"]\n\n[[looks]]\n[looks.dark]\nopacity = 500\n";
        let (s, _, w) = parse(text).unwrap();
        assert_eq!(names(&s), ["Reading", "reading 2", "Look"]);
        let first = &s.looks[0];
        assert_eq!((first.effect.blur, first.effect.tint.as_str(), first.gradient.reach), (100, "teal", 0), "clamped like [effect]; a bad tint is warned about");
        assert_eq!(first.effect.tint_opacity, Settings::default().effect.tint_opacity, "a key left out is the default");
        assert!(s.looks[1].chosen.is_empty(), "no list without \"chosen\"");
        assert_eq!(s.looks[2].dark.as_ref().map(|d| d.opacity), Some(100));
        assert_eq!(w.len(), 6, "{w:?}");
        assert!(parse("[[looks]]\nname = \"x\"\nblur_on = \"some\"\n").is_err(), "a wrong value is a file error, as anywhere");
    }

    #[test]
    fn looks_are_written_as_tables_and_read_back() {
        let mut s = warm();
        s.general.dark_look = true;
        s.dark.blur = 12;
        run(&mut s, &Op::Save("Movie night".into())).unwrap();
        s.general.dark_look = false;
        s.displays.blur_on = BlurOn::Chosen;
        s.displays.chosen = vec!["builtin".into(), "10ac-a0c4-1#2".into()];
        run(&mut s, &Op::Save("Desk \"two\"".into())).unwrap();
        run(&mut s, &Op::Shortcut("Movie night".into(), "ctrl+alt+shift+1".into())).unwrap();
        let text = set_all(crate::settings::DEFAULT_FILE, &s).unwrap();
        // The looks come last: every table after the first is one of theirs.
        // (Not "after [guest_lock]": Linux has no Guest Lock, so no table.)
        let tail = &text[text.find("[[looks]]").expect("looks written")..];
        assert!(tail.lines().filter(|l| l.starts_with('[')).all(|l| l.starts_with("[[looks]]") || l.starts_with("[looks.")), "the looks come last:\n{text}");
        assert_eq!(text.matches("[[looks]]").count(), 2, "{text}");
        for part in ["# Saved looks", "name = \"Movie night\"", "[looks.effect]", "[looks.dark]", "[looks.gradient]", "edge = \"top\"", "looks = { \"Movie night\" = "] {
            assert!(text.contains(part), "{part} in:\n{text}");
        }
        assert_eq!(text.matches("[looks.dark]").count(), 1, "only the look with a dark look of its own");
        let (back, r, w) = parse(&text).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((&back.looks, &back.hotkeys.looks), (&s.looks, &s.hotkeys.looks));
        assert_eq!(r.hotkeys.looks.len(), 1);
        assert_eq!(set_all(&text, &back).unwrap(), text, "writing again changes nothing");

        // The last look deleted: no tables left, and the rest is untouched.
        let mut none = back.clone();
        run(&mut none, &Op::Delete("Movie night".into())).unwrap();
        run(&mut none, &Op::Delete("Desk \"two\"".into())).unwrap();
        let text = set_all(&text, &none).unwrap();
        assert_eq!(text, set_all(crate::settings::DEFAULT_FILE, &none).unwrap(), "as if there had never been a look");
        assert!(parse(&text).unwrap().0.looks.is_empty());
    }

    #[test]
    fn comments_in_look_tables_survive() {
        let text = "\
# My settings.
[effect]
blur = 40                   # the usual

# For films.
[[looks]]
name = \"Film\"               # keep this one
app_wide = true
[looks.effect]
# Nearly everything.
blur = 90                   # strong
[looks.gradient]
edge = \"top\"

[hotkeys]
toggle = \"ctrl+alt+cmd+b\"   # mine

# For books.
[[looks]]
name = \"Reading\"
[looks.effect]
blur = 20                   # light
";
        let (mut s, _, w) = parse(text).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(names(&s), ["Film", "Reading"]);

        // An unchanged write keeps every comment, and the tables in place.
        let same_again = set_all(text, &s).unwrap();
        for comment in ["# My settings.", "# the usual", "# For films.", "# keep this one", "# Nearly everything.", "# strong", "# mine", "# For books.", "# light"] {
            assert!(same_again.contains(comment), "{comment} in:\n{same_again}");
        }
        let at = |t: &str, part: &str| t.find(part).unwrap_or_else(|| panic!("{part} in:\n{t}"));
        assert!(at(&same_again, "name = \"Film\"") < at(&same_again, "[hotkeys]") && at(&same_again, "[hotkeys]") < at(&same_again, "name = \"Reading\""));
        assert_eq!(parse(&same_again).unwrap().0, s);

        // Update, rename, a new look and a new [looks.dark]: still there.
        s.effect.blur = 77;
        s.general.dark_look = true;
        run(&mut s, &Op::Update("Film".into())).unwrap();
        run(&mut s, &Op::Rename("Reading".into(), "Books".into())).unwrap();
        run(&mut s, &Op::Save("Third".into())).unwrap();
        let out = set_all(text, &s).unwrap();
        for part in ["# For films.", "# keep this one", "blur = 77                   # strong", "# For books.", "name = \"Books\"", "blur = 20                   # light", "name = \"Third\""] {
            assert!(out.contains(part), "{part} in:\n{out}");
        }
        assert!(!out.contains("# Saved looks"), "the note goes with the first look Focal writes, not into a file that has looks");
        // The new [looks.dark] sits with Film, before [hotkeys]; the new look last.
        assert!(at(&out, "[looks.dark]") < at(&out, "[hotkeys]"), "{out}");
        assert!(at(&out, "name = \"Books\"") < at(&out, "name = \"Third\""));
        let (back, _, w) = parse(&out).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back.looks, s.looks);
        assert_eq!(names(&back), ["Film", "Books", "Third"]);

        // Deleting one takes its table and comments, and no one else's.
        run(&mut s, &Op::Delete("Film".into())).unwrap();
        let out = set_all(&out, &s).unwrap();
        assert!(!out.contains("# keep this one") && out.contains("# For books.") && out.contains("# mine"), "{out}");
        assert_eq!(names(&parse(&out).unwrap().0), ["Books", "Third"]);
    }

    #[test]
    fn looks_written_inline_are_read_and_rewritten_as_tables() {
        let text = "looks = [{ name = \"Film\", effect = { blur = 90 } }]\n\n[effect]\nblur = 40\n";
        let (s, _, _) = parse(text).unwrap();
        assert_eq!((names(&s), s.looks[0].effect.blur), (vec!["Film"], 90));
        let out = set_all(text, &s).unwrap();
        assert!(out.contains("[[looks]]"), "{out}");
        assert_eq!(parse(&out).unwrap().0.looks, s.looks);
    }

    #[test]
    fn a_focal_from_before_looks_ignores_them() {
        // What an older version does with the file: read the keys it
        // knows, and write those back into the same text.
        #[derive(serde::Deserialize)]
        #[serde(default)]
        #[derive(Default)]
        struct OldHotkeys {
            toggle: String,
        }
        #[derive(serde::Deserialize, Default)]
        #[serde(default)]
        struct Old {
            version: i64,
            effect: Effect,
            hotkeys: OldHotkeys,
        }
        let mut s = warm();
        run(&mut s, &Op::Save("Film".into())).unwrap();
        run(&mut s, &Op::Shortcut("Film".into(), "ctrl+alt+shift+1".into())).unwrap();
        let text = set_all(crate::settings::DEFAULT_FILE, &s).unwrap();
        let old: Old = toml::from_str(&text).expect("an older Focal still reads the file");
        assert_eq!((old.version, old.effect.blur, old.hotkeys.toggle.as_str()), (crate::settings::VERSION, 80, crate::platform::DEFAULT_HOTKEYS[0]));
        // Saving from the older version (it writes its keys into the text)
        // leaves the looks where they are.
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        doc["effect"]["blur"] = toml_edit::value(10);
        let (back, _, w) = parse(&doc.to_string()).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((back.effect.blur, &back.looks, back.hotkeys.looks.len()), (10, &s.looks, 1));
    }
}
