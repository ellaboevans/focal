//! Guest Lock: lock the computer to chosen windows until the owner unlocks
//! it (docs/guest-lock-research.md). A privacy lock for people you trust,
//! not a security boundary.
//!
//! The parts that are the same on every platform: the lock's state, what
//! the barrier covers, which commands a lock refuses, and which keyboard
//! shortcuts the Strict filter drops. The adapter draws the barrier, runs
//! the filter and shows the system's own unlock prompt; a password never
//! reaches Focal.
//!
//! Nothing here is saved: a restart ends the lock, onto the login screen.

use crate::command::{Command, Source};
use crate::geometry::{DisplayId, Rect, Snapshot, Window, WindowId};
use crate::hotkey::{Hotkey, Key};
use crate::plan::EffectParams;
use crate::remote::Request;

/// How much the lock stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    /// The barrier only: sight and mouse. Needs no permission.
    Basic,
    /// The barrier and the keyboard filter. On macOS the filter needs
    /// Accessibility, so Strict is opt-in (ADR-009).
    Strict,
}

/// What the system's unlock prompt said. Focal learns nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    Verified,
    Failed,
    /// The prompt was dismissed, or could not be shown.
    Cancelled,
}

/// What the owner may be told after a lock: the only record it leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    pub failed_attempts: u32,
}

/// Said to any command a lock refuses.
pub const REFUSAL: &str = "Focal is locked to a window; unlock it first";

#[derive(Clone, Debug, PartialEq)]
struct Active {
    /// The windows chosen at the start, with their processes. A window the
    /// locked app opens later is not one of them.
    windows: Vec<(WindowId, i32)>,
    strength: Strength,
    /// When the time limit runs out (seconds, the adapter's clock).
    deadline: Option<f64>,
    /// The time limit ran out: the locked windows are covered too.
    expired: bool,
    /// The system's unlock prompt is up.
    asking: bool,
    failed: u32,
    /// The system's lock screen has come up since the lock started.
    system_locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuestLock {
    active: Option<Active>,
}

impl GuestLock {
    /// Lock to `windows`. `limit`: cover them too after this many seconds.
    /// Starting needs no proof; only ending does.
    pub fn start(
        &mut self,
        windows: &[(WindowId, i32)],
        strength: Strength,
        limit: Option<f64>,
        now: f64,
    ) -> Result<(), String> {
        if self.active.is_some() {
            return Err("already locked".into());
        }
        let mut chosen: Vec<(WindowId, i32)> = Vec::new();
        for w in windows {
            if !chosen.iter().any(|(id, _)| *id == w.0) {
                chosen.push(*w);
            }
        }
        if chosen.is_empty() {
            return Err("no window to lock to".into());
        }
        if limit.is_some_and(|l| l.is_nan() || l <= 0.0) {
            return Err("the time limit must be more than zero".into());
        }
        self.active = Some(Active {
            windows: chosen,
            strength,
            deadline: limit.map(|l| now + l),
            expired: false,
            asking: false,
            failed: 0,
            system_locked: false,
        });
        log::info!("guest lock started");
        Ok(())
    }

    pub fn locked(&self) -> bool {
        self.active.is_some()
    }

    pub fn strength(&self) -> Option<Strength> {
        self.active.as_ref().map(|a| a.strength)
    }

    /// The time limit ran out: everything is covered until the owner unlocks.
    pub fn expired(&self) -> bool {
        self.active.as_ref().is_some_and(|a| a.expired)
    }

    /// The windows the guest can use now. None once the time limit runs out.
    pub fn windows(&self) -> &[(WindowId, i32)] {
        match &self.active {
            Some(a) if !a.expired => &a.windows,
            _ => &[],
        }
    }

    /// Call as time passes. `true`: the time limit just ran out, so draw
    /// again. Time running out locks more, never less.
    pub fn tick(&mut self, now: f64) -> bool {
        match &mut self.active {
            Some(a) if !a.expired && a.deadline.is_some_and(|d| now >= d) => {
                a.expired = true;
                true
            }
            _ => false,
        }
    }

    /// A locked window closed. The lock stays on with what is left, or
    /// with everything covered: it never ends by itself.
    pub fn window_closed(&mut self, id: WindowId) {
        if let Some(a) = &mut self.active {
            a.windows.retain(|(w, _)| *w != id);
        }
    }

    /// "Unlock" was asked for. `true`: show the system's prompt now.
    /// `false`: not locked, or the prompt is already up.
    pub fn ask(&mut self) -> bool {
        match &mut self.active {
            Some(a) if !a.asking => {
                a.asking = true;
                true
            }
            _ => false,
        }
    }

    /// The prompt's answer. `Some`: the lock has ended.
    pub fn answer(&mut self, proof: Proof) -> Option<Summary> {
        let a = self.active.as_mut()?;
        if !a.asking {
            // An answer nobody asked for proves nothing.
            return None;
        }
        a.asking = false;
        match proof {
            Proof::Verified => self.end(),
            Proof::Failed => {
                a.failed += 1;
                None
            }
            Proof::Cancelled => None,
        }
    }

    /// The system's own lock screen came up (the owner or a guest locked
    /// the computer, or it locked itself).
    pub fn system_locked(&mut self) {
        if let Some(a) = &mut self.active {
            a.system_locked = true;
        }
    }

    /// Someone got past the system's lock screen: the fallback way to end
    /// a lock, which needs nothing from Focal. It counts only after the
    /// lock screen was seen to come up: a screen saver that ends with no
    /// password asked proves nothing.
    pub fn owner_signed_in(&mut self) -> Option<Summary> {
        if !self.active.as_ref()?.system_locked {
            return None;
        }
        self.end()
    }

    fn end(&mut self) -> Option<Summary> {
        let a = self.active.take()?;
        // The log says a lock started and ended and how many attempts
        // failed; nothing about the guest.
        log::info!("guest lock ended, {} failed attempts", a.failed);
        Some(Summary {
            failed_attempts: a.failed,
        })
    }

    /// Whether a request from a URL, the command line or a phone may run.
    /// During a lock only reads may: `focal://quit` typed in the locked
    /// browser must do nothing.
    pub fn check_request(&self, request: &Request) -> Result<(), String> {
        match request {
            _ if !self.locked() => Ok(()),
            Request::Status | Request::Looks => Ok(()),
            _ => Err(REFUSAL.into()),
        }
    }

    /// Whether a command may run. During a lock only the system's own
    /// (sleep, displays changing, the session) may, and "Unlock" from the
    /// keyboard or Focal's own button, which only asks the system to
    /// verify the owner. Everything else can reach the guest's hands.
    pub fn check_command(&self, command: &Command, source: Source) -> Result<(), String> {
        // What the system reports can't be sent by anyone else.
        let report = matches!(command, Command::OwnerAnswered(_) | Command::SystemLocked | Command::OwnerSignedIn);
        if report && source != Source::System {
            return Err("only the system can report that".into());
        }
        if !self.locked() || source == Source::System {
            return Ok(());
        }
        match (command, source) {
            (Command::Unlock, Source::Hotkey | Source::Menu) => Ok(()),
            _ => Err(REFUSAL.into()),
        }
    }

    /// Whether a change to the settings file waits until the lock ends.
    pub fn defers_settings(&self) -> bool {
        self.locked()
    }

    /// Whether paired phones are shut out (ADR-037): a phone can't prove
    /// it is the owner's hand.
    pub fn pauses_phone(&self) -> bool {
        self.locked()
    }

    /// The process to send away: `front`, the app in front, when it owns
    /// none of the locked windows. It got there by the keyboard or
    /// Mission Control, which the blur can't stop. The adapter asks for the
    /// owner then, and sends it away if the owner isn't verified. `None`
    /// when no locked window is left to come back to.
    ///
    /// Also while the system's unlock prompt is up: a guest can raise the
    /// prompt and then switch apps. The prompt comes to the front itself;
    /// the adapter leaves the system's own processes alone.
    pub fn intruder(&self, front: Option<i32>) -> Option<i32> {
        let a = self.active.as_ref()?;
        if a.windows.is_empty() {
            return None;
        }
        let front = front?;
        (!a.windows.iter().any(|(_, pid)| *pid == front)).then_some(front)
    }

    /// Whether none of the locked windows is on screen: the guest went to
    /// another desktop (Space). The adapter asks for the owner when this
    /// becomes true. Never with nothing left to come back to.
    pub fn away(&self, snapshot: &Snapshot) -> bool {
        let windows = self.windows();
        !windows.is_empty() && !windows.iter().any(|(id, _)| snapshot.windows.iter().any(|w| w.id == *id))
    }

    /// What catches clicks on each display: everything but the parts of
    /// the locked windows that show, and never `obstacles` (the Dock's
    /// strip, see [`obstacles_on`]). Empty when not locked.
    pub fn cover(&self, snapshot: &Snapshot, obstacles: &[Rect]) -> Vec<Cover> {
        self.cover_with(snapshot, obstacles, &[])
    }

    /// [`cover`](Self::cover), and `controls` caught too: the parts of a
    /// locked window that aren't to be used, each with its window (a
    /// browser's tabs and toolbar, see [`browser_controls`]). They are
    /// still painted sharp. Only that window's hole loses them: a window in
    /// front of it, pinned or locked, stays usable.
    pub fn cover_with(&self, snapshot: &Snapshot, obstacles: &[Rect], controls: &[(WindowId, Rect)]) -> Vec<Cover> {
        if !self.locked() {
            return Vec::new();
        }
        let locked: Vec<WindowId> = self.windows().iter().map(|(id, _)| *id).collect();
        snapshot
            .displays
            .iter()
            .map(|d| Cover {
                display: d.id,
                rects: cover_rects(snapshot, d.frame, &locked, &obstacles_on(snapshot, d.frame, &locked, obstacles), controls),
            })
            .collect()
    }
}

/// The parts of `obstacles` on `display` that stay locked even inside a
/// locked window's hole: the Dock's strip, where the Dock draws over
/// windows and would be clickable through the hole. None on a display
/// where a locked window is full screen: there the Dock only shows when
/// the pointer is pushed against the edge, and blurring a strip of a film
/// all the time would be worse.
pub fn obstacles_on(snapshot: &Snapshot, display: Rect, locked: &[WindowId], obstacles: &[Rect]) -> Vec<Rect> {
    let full_screen = snapshot.windows.iter().any(|w| locked.contains(&w.id) && w.frame.fills(&display));
    if full_screen {
        return Vec::new();
    }
    obstacles.iter().filter_map(|o| intersection(o, &display)).collect()
}

/// What catches clicks in a locked browser `window`: everything in it
/// outside the page, so a guest gets the page that is showing and nothing
/// else in the browser (no new tab, no address bar, no other tab, no
/// menu). `page` is where the page is, if the adapter could tell (macOS:
/// Accessibility); its edges can leave a band on any side (tabs and
/// toolbar on top, a sidebar or side panel). Without it, a band of
/// `fallback` points along the top, where the browser has its controls.
/// Nothing when the page fills the window, or when the window fills its
/// display (full screen: the page fills it, or the controls only show on
/// hover).
pub fn browser_controls(snapshot: &Snapshot, window: &Window, page: Option<Rect>, fallback: Option<f64>) -> Vec<Rect> {
    let f = window.frame;
    if let Some(page) = page {
        return subtract(&f, &page);
    }
    let full_screen = snapshot.displays.iter().any(|d| f.fills(&d.frame));
    match fallback {
        Some(h) if !full_screen && h > 0.0 => vec![Rect::new(f.x, f.y, f.w, h.min(f.h))],
        _ => Vec::new(),
    }
}

/// A browser, as Guest Lock warns about it: locking a window doesn't lock
/// what is inside it, and in the owner's own profile a guest can open a
/// new tab and reach every site the owner is signed in to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Browser {
    pub name: &'static str,
    /// Focal can open a Guest window of it (`--guest`, Chromium's blank
    /// profile that is deleted when closed).
    pub guest: bool,
}

/// The browser an app ID (a bundle ID, or a program file name on
/// Windows) belongs to, if it is one.
pub fn browser(app_id: &str) -> Option<Browser> {
    const BROWSERS: [(&str, &str, bool); 16] = [
        ("com.google.chrome", "Chrome", true),
        ("com.google.chrome.beta", "Chrome", true),
        ("com.google.chrome.dev", "Chrome", true),
        ("com.google.chrome.canary", "Chrome", true),
        ("com.microsoft.edgemac", "Edge", true),
        ("com.microsoft.edgemac.beta", "Edge", true),
        ("com.brave.browser", "Brave", true),
        ("com.apple.safari", "Safari", false),
        ("com.apple.safaritechnologypreview", "Safari", false),
        ("org.mozilla.firefox", "Firefox", false),
        ("company.thebrowser.browser", "Arc", false),
        ("com.operasoftware.opera", "Opera", false),
        ("com.vivaldi.vivaldi", "Vivaldi", false),
        ("chrome.exe", "Chrome", true),
        ("msedge.exe", "Edge", true),
        ("brave.exe", "Brave", true),
    ];
    let id = app_id.to_ascii_lowercase();
    BROWSERS.iter().find(|(known, _, _)| *known == id).map(|&(_, name, guest)| Browser { name, guest })
}

/// How the blur looks during a lock: the look in use, but over the whole
/// screen (no gradient), fully opaque, and at least this strong, so what
/// is behind it can't be read. The tint, texture and monochrome stay.
const MIN_BLUR_RADIUS: f64 = 12.0;

/// `effect` as a lock draws it (see [`MIN_BLUR_RADIUS`]).
pub fn effect(mut effect: EffectParams) -> EffectParams {
    effect.gradient = None;
    effect.opacity = 1.0;
    effect.blur_free = false;
    effect.blur_radius = effect.blur_radius.max(MIN_BLUR_RADIUS);
    effect
}

/// The barrier on one display, as rectangles that don't overlap (global
/// coordinates). Each takes clicks; what they leave open is the holes.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    pub display: DisplayId,
    pub rects: Vec<Rect>,
}

/// Slivers thinner than this (points) are dropped.
const SLIVER: f64 = 0.5;

/// `display` minus the visible parts of the `locked` windows. A window in
/// front of a locked one takes its part out of the hole, so a sheet, a new
/// window or another app's window over the locked window is covered and
/// can't be clicked; so do `obstacles`.
fn cover_rects(snapshot: &Snapshot, display: Rect, locked: &[WindowId], obstacles: &[Rect], controls: &[(WindowId, Rect)]) -> Vec<Rect> {
    let mut cover = vec![display];
    // Front to back: each locked window's hole is what the windows in
    // front of it leave showing.
    for (i, w) in snapshot.windows.iter().enumerate() {
        if !locked.contains(&w.id) {
            continue;
        }
        let Some(on_display) = intersection(&w.frame, &display) else {
            continue;
        };
        let mut hole = vec![on_display];
        let own = controls.iter().filter(|(id, _)| *id == w.id).map(|(_, r)| r);
        for above in snapshot.windows[..i].iter().map(|w| &w.frame).chain(obstacles).chain(own) {
            hole = hole
                .iter()
                .flat_map(|r| subtract(r, above))
                .collect();
        }
        for h in &hole {
            cover = cover.iter().flat_map(|r| subtract(r, h)).collect();
        }
    }
    cover
}

fn intersection(a: &Rect, b: &Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let w = (a.x + a.w).min(b.x + b.w) - x;
    let h = (a.y + a.h).min(b.y + b.h) - y;
    (w > 0.0 && h > 0.0).then(|| Rect::new(x, y, w, h))
}

/// `a` minus `b`: up to four rectangles (above, below, left, right).
fn subtract(a: &Rect, b: &Rect) -> Vec<Rect> {
    let Some(cut) = intersection(a, b) else {
        return vec![*a];
    };
    [
        Rect::new(a.x, a.y, a.w, cut.y - a.y),
        Rect::new(a.x, cut.y + cut.h, a.w, a.y + a.h - (cut.y + cut.h)),
        Rect::new(a.x, cut.y, cut.x - a.x, cut.h),
        Rect::new(cut.x + cut.w, cut.y, a.x + a.w - (cut.x + cut.w), cut.h),
    ]
    .into_iter()
    .filter(|r| r.w >= SLIVER && r.h >= SLIVER)
    .collect()
}

/// Whether the Strict filter drops this shortcut on this platform. The
/// adapter adds the keys a [`Hotkey`] can't name (the Mission Control and
/// Globe keys, a bare Windows key, trackpad gestures).
///
/// The filter decides by key and modifiers alone. Keys with no Command,
/// Control or Option (Windows: no Win, Ctrl or Alt) are never looked at.
pub fn drops(shortcut: &Hotkey) -> bool {
    #[cfg(target_os = "macos")]
    return mac_drops(shortcut);
    #[cfg(windows)]
    return windows_drops(shortcut);
    // Linux: later, in the desktop's own extension (docs/linux-research).
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = shortcut;
        false
    }
}

/// macOS: app switching, Mission Control and Spaces, Spotlight, Force
/// Quit, screenshots, and the locked app's own ways to open something new
/// or leave.
pub fn mac_drops(s: &Hotkey) -> bool {
    match s.key {
        // Lock the Mac: the fallback way to end a lock. Never dropped.
        Key::Char('q') if s.cmd && s.ctrl => false,
        Key::Tab | Key::Space | Key::Char('`') => s.cmd,
        Key::Escape => s.cmd && s.alt,
        // Cmd-3 alone picks a browser tab; with Shift it is a screenshot.
        Key::Char('3' | '4' | '5' | '6') => s.cmd && s.shift,
        Key::Up | Key::Down | Key::Left | Key::Right => s.ctrl,
        // New window, new tab, open, quit, close, hide, minimise, settings,
        // with or without Shift or Option (Cmd-Shift-N, Cmd-Opt-H).
        Key::Char('n' | 't' | 'o' | 'q' | 'w' | 'h' | 'm' | ',') => s.cmd,
        // Hide or show the Dock.
        Key::Char('d') => s.cmd && s.alt,
        // Mission Control and Show Desktop, with function keys as standard keys.
        Key::F(3 | 11) => true,
        _ => false,
    }
}

/// macOS, with a browser in front: the shortcuts that leave the page the
/// guest was given (see [`browser_controls`]): the address bar and search,
/// other tabs, back and forward, history, downloads, bookmarks, sidebars,
/// saving, printing, the page's source and the developer tools. Find,
/// zoom, reload, copy and paste and full screen stay. New tabs and windows
/// are in [`mac_drops`] already.
pub fn mac_browser_drops(s: &Hotkey) -> bool {
    let cmd = s.cmd && !s.ctrl;
    match s.key {
        // Other tabs.
        Key::Tab => s.ctrl,
        // Cmd-1 to Cmd-9 pick a tab, whatever Cmd-Shift-3 does; Ctrl-Cmd-1
        // to 3 open Safari's sidebars.
        Key::Char('1'..='9') => s.cmd && !s.shift && !s.alt,
        // Back and forward (Cmd-[ and ]), other tabs (with Shift).
        Key::Char('[' | ']') => cmd && !s.alt,
        Key::Left | Key::Right => cmd && s.alt,
        // Safari's tab overview.
        Key::Char('\\') => cmd && s.shift,
        // Address bar, history, bookmark, save, print.
        Key::Char('l' | 'y' | 'd' | 's' | 'p') => cmd,
        // Downloads and developer tools; the bookmarks bar and bookmarks.
        Key::Char('j' | 'b') => cmd && (s.shift || s.alt),
        // Tab search.
        Key::Char('a') => cmd && s.shift,
        // Search, source, developer tools.
        Key::Char('f' | 'u' | 'i' | 'c') => cmd && s.alt,
        _ => false,
    }
}

/// Windows: everything on the Windows key but Win+L, task switching, Task
/// Manager's shortcut, closing the window, and the app's own new window,
/// new tab and open. Ctrl+Alt+Del can't be dropped by anyone.
pub fn windows_drops(s: &Hotkey) -> bool {
    match s.key {
        // Lock the PC: the fallback way to end a lock. Never dropped.
        Key::Char('l') if s.cmd => false,
        _ if s.cmd => true,
        Key::Tab => s.alt,
        Key::Escape => s.alt || s.ctrl,
        Key::F(4) => s.alt,
        Key::Char('n' | 't' | 'o' | 'w') => s.ctrl,
        _ => false,
    }
}

/// Windows, with a browser in front: the shortcuts that leave the page
/// the guest was given (ADR-038: a lock holds a browser to its page, as on
/// the Mac). The address bar, other tabs, the menu, history, downloads,
/// bookmarks, saving, printing, the page's source and the developer tools.
/// Find, zoom, reload and full screen stay.
pub fn windows_browser_drops(s: &Hotkey) -> bool {
    let ctrl = s.ctrl && !s.alt;
    let alt = s.alt && !s.ctrl;
    match s.key {
        // Other tabs.
        Key::Tab => s.ctrl,
        Key::Char('1'..='9') => (s.ctrl || s.alt) && !s.shift,
        // Back and forward.
        Key::Left | Key::Right => alt,
        // Address bar, search, history, downloads, bookmark, save, print, source.
        Key::Char('l' | 'k' | 'e' | 'h' | 'j' | 'd' | 's' | 'p' | 'u') if ctrl => true,
        // Bookmarks bar and manager, developer tools, tab search.
        Key::Char('b' | 'o' | 'i' | 'c' | 'a') if ctrl => s.shift,
        // The address bar, and the menu (Alt+F, Alt+E).
        Key::Char('d' | 'f' | 'e') => alt,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{App, Display, Window};
    use crate::hotkey::parse_hotkey;

    const DISPLAY: Rect = Rect::new(0.0, 0.0, 1000.0, 800.0);
    const MOVIE: (WindowId, i32) = (7, 42);
    const CHAT: (WindowId, i32) = (8, 43);

    fn locked() -> GuestLock {
        let mut l = GuestLock::default();
        l.start(&[MOVIE], Strength::Basic, None, 0.0).unwrap();
        l
    }

    /// One display; windows front to back.
    fn snapshot(windows: &[(WindowId, i32, Rect)]) -> Snapshot {
        Snapshot {
            displays: vec![Display::new(1, DISPLAY)],
            windows: windows
                .iter()
                .map(|&(id, pid, frame)| Window { id, pid, frame })
                .collect(),
            frontmost: Some(App {
                pid: 42,
                id: None,
                name: None,
            }),
            desktop_focus: None,
            app_ids: Default::default(),
        }
    }

    fn covered(covers: &[Cover], x: f64, y: f64) -> bool {
        covers
            .iter()
            .flat_map(|c| &c.rects)
            .any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
    }

    fn area(covers: &[Cover]) -> f64 {
        covers
            .iter()
            .flat_map(|c| &c.rects)
            .map(|r| r.w * r.h)
            .sum()
    }

    #[test]
    fn starting_needs_a_window_and_no_lock_already() {
        let mut l = GuestLock::default();
        assert!(!l.locked());
        assert!(l.start(&[], Strength::Basic, None, 0.0).is_err());
        assert!(l.start(&[MOVIE], Strength::Basic, Some(0.0), 0.0).is_err());
        assert!(
            l.start(&[MOVIE], Strength::Basic, Some(f64::NAN), 0.0)
                .is_err()
        );
        assert!(!l.locked());
        l.start(&[MOVIE, CHAT, MOVIE], Strength::Strict, None, 0.0)
            .unwrap();
        assert_eq!(
            l.windows(),
            &[MOVIE, CHAT],
            "each window once, in the order chosen"
        );
        assert_eq!(l.strength(), Some(Strength::Strict));
        assert!(
            l.start(&[CHAT], Strength::Basic, None, 1.0).is_err(),
            "a guest can't start another lock over this one"
        );
        assert_eq!(l.windows(), &[MOVIE, CHAT]);
    }

    #[test]
    fn only_a_verified_owner_ends_it() {
        let mut l = locked();
        assert_eq!(
            l.answer(Proof::Verified),
            None,
            "an answer nobody asked for"
        );
        assert!(l.locked());
        assert!(l.ask());
        assert!(!l.ask(), "one prompt at a time");
        assert_eq!(l.answer(Proof::Failed), None);
        assert!(l.ask());
        assert_eq!(l.answer(Proof::Cancelled), None);
        assert!(l.ask());
        assert_eq!(l.answer(Proof::Failed), None);
        assert!(l.locked());
        assert!(l.ask());
        assert_eq!(
            l.answer(Proof::Verified),
            Some(Summary { failed_attempts: 2 })
        );
        assert!(!l.locked() && l.windows().is_empty());
        assert!(!l.ask(), "nothing to unlock");
        assert_eq!(l.answer(Proof::Verified), None);
    }

    #[test]
    fn signing_back_in_ends_it() {
        let mut l = locked();
        l.ask();
        l.answer(Proof::Failed);
        // The prompt may still be up when the owner locks the computer instead.
        l.ask();
        assert_eq!(l.owner_signed_in(), None, "the lock screen was never up: a screen saver ended");
        assert!(l.locked());
        l.system_locked();
        assert_eq!(l.owner_signed_in(), Some(Summary { failed_attempts: 1 }));
        assert_eq!(l.owner_signed_in(), None);
        // A new lock starts clean.
        l.start(&[CHAT], Strength::Basic, None, 9.0).unwrap();
        assert!(l.ask(), "no prompt left over");
        assert_eq!(
            l.answer(Proof::Verified),
            Some(Summary { failed_attempts: 0 })
        );
    }

    #[test]
    fn the_time_limit_covers_everything_and_still_needs_the_owner() {
        let mut l = GuestLock::default();
        l.start(&[MOVIE], Strength::Basic, Some(7200.0), 100.0)
            .unwrap();
        let snap = snapshot(&[(7, 42, Rect::new(100.0, 100.0, 400.0, 300.0))]);
        assert!(!l.tick(7299.0));
        assert!(!covered(&l.cover(&snap, &[]), 200.0, 200.0));
        assert!(l.tick(7300.0), "just ran out: draw again");
        assert!(!l.tick(7301.0), "reported once");
        assert!(l.locked() && l.expired());
        assert!(l.windows().is_empty());
        assert_eq!(
            l.cover(&snap, &[]),
            vec![Cover {
                display: 1,
                rects: vec![DISPLAY]
            }]
        );
        assert!(l.ask());
        assert_eq!(
            l.answer(Proof::Verified),
            Some(Summary { failed_attempts: 0 })
        );
        // No limit: time never ends or changes a lock.
        let mut l = locked();
        assert!(!l.tick(1e12));
        assert!(!l.expired());
    }

    #[test]
    fn closing_the_locked_window_leaves_it_locked() {
        let mut l = GuestLock::default();
        l.start(&[MOVIE, CHAT], Strength::Basic, None, 0.0).unwrap();
        l.window_closed(7);
        assert_eq!(l.windows(), &[CHAT]);
        l.window_closed(8);
        l.window_closed(8);
        assert!(l.locked() && l.windows().is_empty());
        assert_eq!(
            l.cover(&snapshot(&[]), &[]),
            vec![Cover {
                display: 1,
                rects: vec![DISPLAY]
            }]
        );
    }

    #[test]
    fn the_docks_strip_stays_locked_unless_the_window_is_full_screen() {
        let l = locked();
        // The movie runs under where the Dock is (the bottom 70 points).
        let dock = Rect::new(0.0, 730.0, 1000.0, 70.0);
        let movie = Rect::new(100.0, 400.0, 400.0, 400.0);
        let covers = l.cover(&snapshot(&[(7, 42, movie)]), &[dock]);
        assert!(!covered(&covers, 200.0, 500.0), "the movie above the Dock is open");
        assert!(covered(&covers, 200.0, 750.0), "the Dock over the movie is not");
        assert_eq!(area(&covers), 1000.0 * 800.0 - 400.0 * 330.0);
        // Full screen: the Dock only shows when pushed for, and the whole
        // film stays open.
        let covers = l.cover(&snapshot(&[(7, 42, DISPLAY)]), &[dock]);
        assert!(covers.iter().all(|c| c.rects.is_empty()), "{covers:?}");
        // An obstacle on another display changes nothing here.
        let elsewhere = Rect::new(2000.0, 730.0, 1000.0, 70.0);
        let covers = l.cover(&snapshot(&[(7, 42, movie)]), &[elsewhere]);
        assert_eq!(area(&covers), 1000.0 * 800.0 - 400.0 * 400.0);
    }

    #[test]
    fn away_when_no_locked_window_is_on_screen() {
        let mut l = GuestLock::default();
        assert!(!l.away(&snapshot(&[])), "no lock");
        l.start(&[MOVIE, CHAT], Strength::Basic, None, 0.0).unwrap();
        assert!(!l.away(&snapshot(&[(8, 43, DISPLAY)])), "one of them shows");
        assert!(l.away(&snapshot(&[(9, 50, DISPLAY)])), "another desktop");
        assert!(l.away(&snapshot(&[])));
        l.window_closed(7);
        l.window_closed(8);
        assert!(!l.away(&snapshot(&[])), "nothing to come back to");
    }

    #[test]
    fn another_app_in_front_is_an_intruder() {
        let mut l = GuestLock::default();
        l.start(&[MOVIE, CHAT], Strength::Basic, None, 0.0).unwrap();
        assert_eq!(GuestLock::default().intruder(Some(50)), None, "no lock");
        assert_eq!(l.intruder(Some(42)), None, "the movie's app is in front");
        assert_eq!(l.intruder(Some(43)), None, "the chat's app: the other locked window");
        assert_eq!(l.intruder(Some(50)), Some(50));
        assert_eq!(l.intruder(None), None);
        // A guest can raise the unlock prompt and then switch apps: the
        // prompt being up changes nothing.
        l.ask();
        assert_eq!(l.intruder(Some(50)), Some(50));
        l.answer(Proof::Cancelled);
        // Both locked windows closed: nothing to come back to.
        l.window_closed(7);
        l.window_closed(8);
        assert_eq!(l.intruder(Some(50)), None);
    }

    #[test]
    fn a_browser_in_front_keeps_the_guest_on_the_page() {
        let drops = |text: &str| windows_browser_drops(&parse_hotkey(text).unwrap().unwrap());
        for left in ["ctrl+l", "alt+d", "ctrl+k", "ctrl+tab", "ctrl+shift+tab", "ctrl+3", "alt+f", "alt+left", "ctrl+h", "ctrl+j", "ctrl+s", "ctrl+shift+i", "ctrl+shift+o"] {
            assert!(drops(left), "{left}");
        }
        for kept in ["ctrl+f", "ctrl+=", "ctrl+-", "ctrl+r", "ctrl+c", "ctrl+v", "ctrl+a", "ctrl+z", "alt+shift+3"] {
            assert!(!drops(kept), "{kept}");
        }
    }

    #[test]
    fn browsers_are_known_by_app_id() {
        assert_eq!(browser("com.google.Chrome"), Some(Browser { name: "Chrome", guest: true }));
        assert_eq!(browser("com.apple.Safari"), Some(Browser { name: "Safari", guest: false }));
        assert_eq!(browser("MSEDGE.EXE").map(|b| b.guest), Some(true));
        assert_eq!(browser("com.apple.Notes"), None);
        assert_eq!(browser(""), None);
    }

    #[test]
    fn a_lock_blurs_everything_strongly_in_the_look_in_use() {
        let mut s = crate::settings::Settings::default();
        s.effect.blur = 0;
        s.effect.blur_free = true;
        s.effect.opacity = 40;
        s.effect.tint = "red".into();
        s.gradient.edge = crate::settings::Edge::Top;
        let (r, _) = s.validate();
        let base = crate::plan::effect_params(&s, &r);
        let e = effect(base);
        assert!(e.gradient.is_none() && e.opacity == 1.0 && !e.blur_free);
        assert_eq!(e.blur_radius, MIN_BLUR_RADIUS);
        assert_eq!((e.tint, e.tint_alpha, e.texture), (base.tint, base.tint_alpha, base.texture), "the look stays");
        s.effect.blur = 100;
        let (r, _) = s.validate();
        assert!(effect(crate::plan::effect_params(&s, &r)).blur_radius > MIN_BLUR_RADIUS, "a stronger blur is kept");
    }

    #[test]
    fn a_lock_refuses_everything_but_reads_and_the_system() {
        use crate::command::Suspension;
        use crate::remote::parse;
        let open = GuestLock::default();
        let l = locked();
        for path in [
            "quit",
            "off",
            "toggle",
            "unpin/all",
            "blur/0",
            "peek/60",
            "phone/on",
            "ignore",
            "settings",
            "pin",
            // Hidden parts are settings, and say which apps hold something
            // private: not for a guest to draw, list or remove.
            "hide-part",
            "hidden/list",
            "hidden/clear",
        ] {
            let request = parse(path).unwrap();
            assert_eq!(
                l.check_request(&request),
                Err(REFUSAL.to_string()),
                "{path}"
            );
            assert_eq!(open.check_request(&request), Ok(()), "{path} with no lock");
        }
        assert_eq!(l.check_request(&parse("focal://status").unwrap()), Ok(()));
        for source in [
            Source::Hotkey,
            Source::Menu,
            Source::Url,
            Source::Cli,
            Source::Gesture,
            Source::SettingsFile,
            Source::Phone,
        ] {
            assert!(
                l.check_command(&Command::Quit, source).is_err(),
                "{source:?}"
            );
            assert!(
                l.check_command(&Command::Suspend(Suspension::Peek), source)
                    .is_err(),
                "{source:?}"
            );
            assert_eq!(open.check_command(&Command::Quit, source), Ok(()));
        }
        assert_eq!(
            l.check_command(&Command::Suspend(Suspension::Sleep), Source::System),
            Ok(())
        );
        // Unlock only asks the system to verify the owner, and only from
        // the keyboard or Focal's own button.
        assert_eq!(l.check_command(&Command::Unlock, Source::Hotkey), Ok(()));
        assert_eq!(l.check_command(&Command::Unlock, Source::Menu), Ok(()));
        assert!(l.check_command(&Command::Unlock, Source::Url).is_err());
        assert!(l.check_command(&Command::Lock, Source::Hotkey).is_err());
        // Nobody but the system can say the owner was verified, locked or not.
        for l in [&l, &open] {
            for forged in [Command::OwnerAnswered(Proof::Verified), Command::OwnerSignedIn, Command::SystemLocked] {
                assert!(l.check_command(&forged, Source::Url).is_err());
                assert!(l.check_command(&forged, Source::Phone).is_err());
                assert_eq!(l.check_command(&forged, Source::System), Ok(()));
            }
        }
        assert!(l.defers_settings() && l.pauses_phone());
        assert!(!open.defers_settings() && !open.pauses_phone());
    }

    #[test]
    fn the_barrier_covers_all_but_the_locked_window() {
        let l = locked();
        assert!(
            GuestLock::default().cover(&snapshot(&[]), &[]).is_empty(),
            "no lock, no barrier"
        );
        let movie = Rect::new(100.0, 100.0, 400.0, 300.0);
        // Another app's window behind the movie, partly under it.
        let covers = l.cover(
            &snapshot(&[(7, 42, movie), (9, 50, Rect::new(300.0, 200.0, 500.0, 500.0))]),
            &[],
        );
        assert!(
            !covered(&covers, 100.0, 100.0) && !covered(&covers, 499.0, 399.0),
            "the whole movie window is open"
        );
        assert!(
            covered(&covers, 99.0, 100.0) && covered(&covers, 500.0, 399.0),
            "its edges are exact"
        );
        assert!(covered(&covers, 600.0, 500.0), "the other window");
        assert!(
            covered(&covers, 0.0, 0.0) && covered(&covers, 999.0, 799.0),
            "the menu bar and Dock corners"
        );
        assert_eq!(
            area(&covers),
            1000.0 * 800.0 - 400.0 * 300.0,
            "the rectangles don't overlap"
        );
    }

    #[test]
    fn a_window_over_the_locked_one_is_covered() {
        let l = locked();
        let movie = Rect::new(100.0, 100.0, 400.0, 300.0);
        // A sheet of the same app, and another app's window, in front.
        let sheet = Rect::new(200.0, 100.0, 200.0, 150.0);
        let intruder = Rect::new(450.0, 350.0, 300.0, 300.0);
        let covers = l.cover(&snapshot(&[(11, 42, sheet), (9, 50, intruder), (7, 42, movie)]), &[]);
        assert!(
            covered(&covers, 300.0, 150.0),
            "the sheet, though it is the locked app's"
        );
        assert!(
            covered(&covers, 460.0, 360.0),
            "where the intruder overlaps the movie"
        );
        assert!(covered(&covers, 700.0, 600.0), "the rest of the intruder");
        assert!(!covered(&covers, 150.0, 300.0), "the movie beside them");
        let showing = 400.0 * 300.0 - 200.0 * 150.0 - 50.0 * 50.0;
        assert_eq!(area(&covers), 1000.0 * 800.0 - showing);
    }

    #[test]
    fn a_browsers_controls_are_caught_but_not_a_window_in_front_of_them() {
        let browser = Window { id: 7, pid: 42, frame: Rect::new(100.0, 100.0, 600.0, 400.0) };
        // A pinned window over the toolbar's right end, in front.
        let pinned = Rect::new(600.0, 50.0, 300.0, 200.0);
        let snap = snapshot(&[(9, 50, pinned), (7, 42, browser.frame)]);
        // The page starts 80 points down and 50 in (a side panel).
        let page = Rect::new(150.0, 180.0, 550.0, 320.0);
        let controls: Vec<(WindowId, Rect)> = browser_controls(&snap, &browser, Some(page), None).into_iter().map(|r| (7, r)).collect();
        let covers = locked().cover_with(&snap, &[], &controls);
        assert!(covered(&covers, 300.0, 120.0), "the tabs");
        assert!(covered(&covers, 120.0, 300.0), "the side panel");
        assert!(!covered(&covers, 400.0, 300.0), "the page");
        // The pinned window isn't locked: it is covered anyway, as before.
        // With it locked too, its part over the toolbar is usable.
        let mut both = GuestLock::default();
        both.start(&[MOVIE, (9, 50)], Strength::Basic, None, 0.0).unwrap();
        let covers = both.cover_with(&snap, &[], &controls);
        assert!(!covered(&covers, 650.0, 120.0), "the window in front of the toolbar");
        assert!(covered(&covers, 300.0, 120.0), "the toolbar beside it");
    }

    #[test]
    fn without_the_page_a_band_along_the_top_unless_full_screen() {
        let snap = snapshot(&[]);
        let w = Window { id: 7, pid: 42, frame: Rect::new(100.0, 100.0, 600.0, 400.0) };
        assert_eq!(browser_controls(&snap, &w, None, Some(90.0)), vec![Rect::new(100.0, 100.0, 600.0, 90.0)]);
        assert_eq!(browser_controls(&snap, &w, None, None), vec![]);
        // The page fills the window: nothing.
        assert_eq!(browser_controls(&snap, &w, Some(w.frame), Some(90.0)), vec![]);
        // Full screen, page unknown: nothing.
        let full = Window { id: 7, pid: 42, frame: DISPLAY };
        assert_eq!(browser_controls(&snap, &full, None, Some(90.0)), vec![]);
    }

    #[test]
    fn a_browser_in_front_on_the_mac_keeps_the_guest_on_the_page() {
        let drops = |text: &str| mac_browser_drops(&crate::hotkey::parse_hotkey(text).unwrap().unwrap());
        for left in [
            "cmd+l", "cmd+alt+f", "ctrl+tab", "ctrl+shift+tab", "cmd+shift+[", "cmd+shift+]", "cmd+alt+left", "cmd+alt+right",
            "cmd+1", "cmd+3", "cmd+9", "cmd+[", "cmd+]", "cmd+y", "cmd+shift+j", "cmd+d", "cmd+shift+b", "cmd+alt+b", "cmd+s",
            "cmd+p", "cmd+alt+u", "cmd+alt+i", "cmd+alt+j", "cmd+alt+c", "ctrl+cmd+1", "cmd+shift+\\",
        ] {
            assert!(drops(left), "{left}");
        }
        for kept in ["cmd+f", "cmd+g", "cmd+shift+g", "cmd+=", "cmd+-", "cmd+0", "cmd+r", "cmd+shift+r", "cmd+c", "cmd+v", "cmd+x", "cmd+a", "cmd+z", "ctrl+cmd+f", "cmd+shift+3", "cmd+e"] {
            assert!(!drops(kept), "{kept}");
        }
    }

    #[test]
    fn several_windows_and_displays() {
        let mut l = GuestLock::default();
        l.start(&[MOVIE, CHAT], Strength::Basic, None, 0.0).unwrap();
        let mut snap = snapshot(&[
            // The chat overlaps the movie and is in front; it also runs onto display 2.
            (8, 43, Rect::new(400.0, 300.0, 700.0, 200.0)),
            (7, 42, Rect::new(100.0, 100.0, 400.0, 300.0)),
        ]);
        snap.displays.push(Display::new(2, Rect::new(1000.0, 0.0, 800.0, 600.0)));
        let covers = l.cover(&snap, &[]);
        assert_eq!(covers.iter().map(|c| c.display).collect::<Vec<_>>(), [1, 2]);
        for (x, y) in [
            (150.0, 150.0),
            (450.0, 350.0),
            (900.0, 400.0),
            (1050.0, 400.0),
        ] {
            assert!(!covered(&covers, x, y), "({x}, {y}) is in a locked window");
        }
        assert!(covered(&covers, 1200.0, 400.0) && covered(&covers, 1050.0, 100.0));
        // Both holes, counted once where they overlap.
        let showing = 400.0 * 300.0 + 700.0 * 200.0 - 100.0 * 100.0;
        assert_eq!(area(&covers), 1000.0 * 800.0 + 800.0 * 600.0 - showing);
        // A locked window that is off screen or closed leaves no hole.
        let covers = l.cover(&snapshot(&[(7, 42, Rect::new(2000.0, 0.0, 300.0, 300.0))]), &[]);
        assert_eq!(
            covers,
            vec![Cover {
                display: 1,
                rects: vec![DISPLAY]
            }]
        );
    }

    fn key(spec: &str) -> Hotkey {
        parse_hotkey(spec).unwrap().unwrap()
    }

    #[test]
    fn the_mac_filter() {
        for dropped in [
            "cmd+tab",
            "cmd+shift+tab",
            "cmd+`",
            "cmd+space",
            "cmd+alt+space",
            "cmd+alt+esc",
            "cmd+shift+3",
            "cmd+shift+4",
            "cmd+shift+5",
            "ctrl+up",
            "ctrl+left",
            "cmd+q",
            "cmd+shift+q",
            "cmd+w",
            "cmd+n",
            "cmd+shift+n",
            "cmd+t",
            "cmd+o",
            "cmd+h",
            "cmd+alt+h",
            "cmd+m",
            "cmd+comma",
            "cmd+alt+d",
            "f3",
            "f11",
        ] {
            assert!(mac_drops(&key(dropped)), "{dropped} should be dropped");
        }
        // Lock the Mac, Focal's own hotkeys, and what a guest needs in the
        // window: copy, paste, find, reload, full screen, a tab by number.
        for kept in [
            "ctrl+cmd+q",
            "ctrl+alt+cmd+l",
            "cmd+c",
            "cmd+v",
            "cmd+f",
            "cmd+r",
            "ctrl+cmd+f",
            "cmd+3",
            "cmd+left",
            "alt+left",
            "f5",
        ] {
            assert!(!mac_drops(&key(kept)), "{kept} should pass");
        }
    }

    #[test]
    fn the_windows_filter() {
        for dropped in [
            "win+d",
            "win+tab",
            "win+r",
            "win+shift+s",
            "alt+tab",
            "alt+esc",
            "ctrl+esc",
            "ctrl+shift+esc",
            "alt+f4",
            "ctrl+n",
            "ctrl+shift+n",
            "ctrl+t",
            "ctrl+o",
            "ctrl+w",
        ] {
            assert!(windows_drops(&key(dropped)), "{dropped} should be dropped");
        }
        for kept in [
            "win+l",
            "ctrl+alt+shift+l",
            "ctrl+c",
            "ctrl+v",
            "ctrl+f",
            "ctrl+r",
            "f11",
            "alt+left",
            "ctrl+tab",
        ] {
            assert!(!windows_drops(&key(kept)), "{kept} should pass");
        }
    }
}
