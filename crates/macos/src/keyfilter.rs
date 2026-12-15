//! Guest Lock's Strict mode (ADR-038): an event tap that drops the
//! keyboard shortcuts and trackpad gestures that switch apps, open
//! Mission Control or Spotlight, or open something new in the locked app.
//! Spike S11 saw a tap drop every shortcut on the list.
//!
//! It needs Accessibility (ADR-009: opt-in, asked for where Strict is
//! turned on), and runs only while a Strict lock is on. It decides by key
//! code and modifiers alone; it never stores or logs a key. While any
//! password field has focus, macOS turns every tap off (Secure Input);
//! that is a stated limit, and the barrier still holds the mouse.
//!
//! The callback runs on the main thread's run loop and must be quick: it
//! reads two atomics and the key, and touches nothing else of Focal's.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

use focal_core::hotkey::{Hotkey, Key};

use crate::keycodes::key_for_code;

type Callback = unsafe extern "C" fn(proxy: *mut c_void, kind: u32, event: *mut c_void, user: *mut c_void) -> *mut c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, callback: Callback, user: *mut c_void) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
    fn CGEventGetFlags(event: *mut c_void) -> u64;
    fn CGEventKeyboardGetUnicodeString(event: *mut c_void, max: usize, actual: *mut usize, chars: *mut u16);
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    static kAXTrustedCheckOptionPrompt: *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFMachPortCreateRunLoopSource(allocator: *const c_void, port: *mut c_void, order: isize) -> *mut c_void;
    fn CFMachPortInvalidate(port: *mut c_void);
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopRemoveSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRelease(cf: *const c_void);
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
    static kCFRunLoopCommonModes: *const c_void;
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
}

// Event types (CGEventType).
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
/// Trackpad gesture events (alt-tab-macos). S11 dropped these with
/// scrolling and pinch still working, but in the app the swipes between
/// desktops still went through with them dropped.
const DOCK_GESTURE: u32 = 29;
/// The Dock's own gesture events, which drive Mission Control, App Exposé,
/// the swipes between desktops, Launchpad and Show Desktop (a private
/// type, `kCGSEventDockControl`). Dropped too; whether a session tap sees
/// them is what the per-type counts in the log are for.
const DOCK_CONTROL: u32 = 30;
const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
const KEYCODE_FIELD: u32 = 9;

// Modifier flags (CGEventFlags).
const SHIFT: u64 = 0x2_0000;
const CTRL: u64 = 0x4_0000;
const ALT: u64 = 0x8_0000;
const CMD: u64 = 0x10_0000;

/// Keys no hotkey can name, dropped on their own: the Mission Control,
/// Launchpad and Spotlight keys of the function row. The Globe key and
/// its shortcuts (Control Center, Notification Center) pass: those stay
/// usable during a lock, as the menu bar does.
const SPECIAL_KEYS: [i64; 3] = [160, 131, 177];

static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static SOURCE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
/// How many events were dropped and how often the system turned the tap
/// off, for the log when the lock ends. Counts only, never keys.
/// A browser is in front: its own ways off the page go too
/// (`focal_core::lock::mac_browser_drops`). Set by the app as the front
/// app changes.
static BROWSER_IN_FRONT: AtomicBool = AtomicBool::new(false);
static DROPPED_KEYS: AtomicU32 = AtomicU32::new(0);
static DROPPED_GESTURES: AtomicU32 = AtomicU32::new(0);
static DROPPED_DOCK: AtomicU32 = AtomicU32::new(0);
static TURNED_OFF: AtomicU32 = AtomicU32::new(0);

/// Whether Focal (or, run from a terminal, the terminal) has Accessibility.
pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Show the system's "allow Focal in Accessibility" prompt, if it hasn't
/// got it. The prompt opens System Settings; nothing changes until the
/// person allows it there.
pub fn ask() -> bool {
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let options = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        let trusted = AXIsProcessTrustedWithOptions(options) != 0;
        if !options.is_null() {
            CFRelease(options);
        }
        trusted
    }
}

/// The key as shortcuts see it. Command shortcuts go by the character the
/// keyboard layout types, not by where the key is: on AZERTY, Cmd-Q is
/// the key in the A position. So a letter key counts as the letter it
/// typed (`typed`, from the event), and other keys by position.
fn shortcut_key(code: i64, typed: Option<char>) -> Option<Key> {
    let by_position = u32::try_from(code).ok().and_then(key_for_code)?;
    let layout_letter = |c: char| c.is_ascii_lowercase() || c == ',';
    match (by_position, typed.map(|c| c.to_ascii_lowercase())) {
        // Option can make it type something else (Cmd-Opt-H types "˙"):
        // then the position is the best guess.
        (Key::Char(p), Some(c)) if layout_letter(p) && layout_letter(c) => Some(Key::Char(c)),
        (key, _) => Some(key),
    }
}

/// Whether a browser is in front (see `BROWSER_IN_FRONT`).
pub fn set_browser_in_front(browser: bool) {
    BROWSER_IN_FRONT.store(browser, Ordering::Relaxed);
}

/// Whether a key press is dropped: the core's list for the Mac, and the
/// keys a hotkey can't name.
fn drops_key(code: i64, flags: u64, typed: Option<char>) -> bool {
    drops_key_in(code, flags, typed, BROWSER_IN_FRONT.load(Ordering::Relaxed))
}

/// [`drops_key`], with or without a browser in front.
fn drops_key_in(code: i64, flags: u64, typed: Option<char>, browser: bool) -> bool {
    if SPECIAL_KEYS.contains(&code) {
        return true;
    }
    let Some(key) = shortcut_key(code, typed) else { return false };
    let shortcut = Hotkey { ctrl: flags & CTRL != 0, alt: flags & ALT != 0, shift: flags & SHIFT != 0, cmd: flags & CMD != 0, key };
    // Only keys with a modifier, or function keys, can be on the list.
    if !(shortcut.ctrl || shortcut.alt || shortcut.cmd || matches!(key, Key::F(_))) {
        return false;
    }
    focal_core::lock::mac_drops(&shortcut) || (browser && focal_core::lock::mac_browser_drops(&shortcut))
}

/// What the tap does with one event.
fn verdict(kind: u32, code: i64, flags: u64, typed: Option<char>) -> bool {
    match kind {
        KEY_DOWN | KEY_UP => drops_key(code, flags, typed),
        DOCK_GESTURE | DOCK_CONTROL => true,
        _ => false,
    }
}

unsafe extern "C" fn callback(_proxy: *mut c_void, kind: u32, event: *mut c_void, _user: *mut c_void) -> *mut c_void {
    if kind == DISABLED_BY_TIMEOUT || kind == DISABLED_BY_USER_INPUT {
        // Turned off for being slow, or by Secure Input ending: back on.
        TURNED_OFF.fetch_add(1, Ordering::Relaxed);
        let tap = TAP.load(Ordering::Relaxed);
        if !tap.is_null() {
            unsafe { CGEventTapEnable(tap, true) };
        }
        return event;
    }
    let (code, flags) = match kind {
        KEY_DOWN | KEY_UP => unsafe { (CGEventGetIntegerValueField(event, KEYCODE_FIELD), CGEventGetFlags(event)) },
        _ => (0, 0),
    };
    // What the key types, asked only for shortcuts: plain typing is never
    // looked at. One UTF-16 unit is enough for a letter.
    let typed = if matches!(kind, KEY_DOWN | KEY_UP) && flags & (CMD | CTRL | ALT) != 0 {
        let (mut unit, mut len) = (0u16, 0usize);
        unsafe { CGEventKeyboardGetUnicodeString(event, 1, &mut len, &mut unit) };
        (len == 1).then(|| char::from_u32(u32::from(unit))).flatten()
    } else {
        None
    };
    if verdict(kind, code, flags, typed) {
        let count = match kind {
            DOCK_GESTURE => &DROPPED_GESTURES,
            DOCK_CONTROL => &DROPPED_DOCK,
            _ => &DROPPED_KEYS,
        };
        count.fetch_add(1, Ordering::Relaxed);
        return std::ptr::null_mut();
    }
    event
}

/// Start dropping. `false`: the system refused the tap (no Accessibility).
pub fn start() -> bool {
    if !TAP.load(Ordering::Relaxed).is_null() {
        return true;
    }
    for count in [&DROPPED_KEYS, &DROPPED_GESTURES, &DROPPED_DOCK, &TURNED_OFF] {
        count.store(0, Ordering::Relaxed);
    }
    let mask = [KEY_DOWN, KEY_UP, DOCK_GESTURE, DOCK_CONTROL].iter().fold(0u64, |m, k| m | (1 << k));
    // A session tap at the head, active (it may drop events).
    let tap = unsafe { CGEventTapCreate(1, 0, 0, mask, callback, std::ptr::null_mut()) };
    if tap.is_null() {
        log::warn!("guest lock: the system refused the keyboard filter (Accessibility is off?)");
        return false;
    }
    unsafe {
        let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
        if source.is_null() {
            CFMachPortInvalidate(tap);
            CFRelease(tap);
            return false;
        }
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
        SOURCE.store(source, Ordering::Relaxed);
        TAP.store(tap, Ordering::Relaxed);
        CGEventTapEnable(tap, true);
    }
    log::info!("guest lock: keyboard filter on");
    true
}

/// Stop dropping. Safe to call when it isn't running.
pub fn stop() {
    BROWSER_IN_FRONT.store(false, Ordering::Relaxed);
    let tap = TAP.swap(std::ptr::null_mut(), Ordering::Relaxed);
    let source = SOURCE.swap(std::ptr::null_mut(), Ordering::Relaxed);
    if tap.is_null() {
        return;
    }
    unsafe {
        CGEventTapEnable(tap, false);
        if !source.is_null() {
            CFRunLoopRemoveSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            CFRelease(source);
        }
        CFMachPortInvalidate(tap);
        CFRelease(tap);
    }
    log::info!(
        "guest lock: keyboard filter off; dropped {} shortcut key events, {} gesture events, {} Dock gesture events; turned off by the system {} times",
        DROPPED_KEYS.load(Ordering::Relaxed),
        DROPPED_GESTURES.load(Ordering::Relaxed),
        DROPPED_DOCK.load(Ordering::Relaxed),
        TURNED_OFF.load(Ordering::Relaxed)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_typing_always_passes() {
        for code in 0..=0x7F {
            // F-keys are the only keys that act with no modifier.
            let fkey = key_for_code(code as u32).is_some_and(|k| matches!(k, Key::F(_)));
            if !fkey && !SPECIAL_KEYS.contains(&code) {
                assert!(!verdict(KEY_DOWN, code, 0, None), "key code {code}");
                assert!(!verdict(KEY_DOWN, code, SHIFT, None), "key code {code} with Shift");
            }
        }
    }

    #[test]
    fn the_lock_shortcuts_are_dropped_and_the_ways_out_pass() {
        let tab = 0x30;
        let q = 0x0C;
        let l = 0x25;
        let space = 0x31;
        assert!(verdict(KEY_DOWN, tab, CMD, None), "Cmd-Tab");
        assert!(verdict(KEY_UP, tab, CMD, None), "and its key-up, so the switcher never opens");
        assert!(verdict(KEY_DOWN, space, CMD, None), "Spotlight");
        assert!(verdict(KEY_DOWN, q, CMD, None), "Cmd-Q on the locked app");
        assert!(!verdict(KEY_DOWN, q, CMD | CTRL, None), "Ctrl-Cmd-Q locks the Mac: the way out");
        assert!(!verdict(KEY_DOWN, l, CMD | CTRL | ALT, None), "Focal's lock hotkey: the way to unlock");
        assert!(!verdict(KEY_DOWN, 0x08, CMD, None), "Cmd-C");
        assert!(verdict(KEY_DOWN, 160, 0, None), "the Mission Control key");
        assert!(!verdict(12, 63, 0, None), "the Globe key (a modifier change): Control Center stays usable");
        assert!(verdict(DOCK_GESTURE, 0, 0, None), "a trackpad gesture");
        assert!(verdict(DOCK_CONTROL, 0, 0, None), "the Dock's own: a swipe to another desktop");
        assert!(!verdict(22, 0, 0, None), "scrolling");
    }

    #[test]
    fn shortcuts_go_by_what_the_layout_types() {
        let (a, q, w) = (0x00, 0x0C, 0x0D);
        // AZERTY: the A position types "q", the Q position types "a".
        assert!(verdict(KEY_DOWN, a, CMD, Some('q')), "Cmd-Q, wherever Q is");
        assert!(!verdict(KEY_DOWN, q, CMD, Some('a')), "Cmd-A (select all) in the Q position");
        // Dvorak: the W position types ",": Cmd-comma (settings) goes.
        assert!(verdict(KEY_DOWN, w, CMD, Some(',')));
        // Shift types a capital: still Cmd-Shift-N.
        assert!(verdict(KEY_DOWN, 0x2D, CMD | SHIFT, Some('N')));
        // Option types a symbol: the position decides (US Cmd-Opt-H).
        assert!(verdict(KEY_DOWN, 0x04, CMD | ALT, Some('˙')));
        // Unknown: the position decides.
        assert!(verdict(KEY_DOWN, q, CMD, None));
    }

    #[test]
    fn control_center_and_the_menu_bar_stay_reachable() {
        const FN: u64 = 0x80_0000;
        assert!(!verdict(KEY_DOWN, 0x08, FN, None), "Globe-C: Control Center");
        assert!(!verdict(KEY_DOWN, 0x2D, FN, None), "Globe-N: Notification Center");
        assert!(!verdict(KEY_DOWN, 0x78, CTRL, None), "Ctrl-F2: the menu bar");
    }

    #[test]
    fn a_browser_in_front_loses_its_ways_off_the_page() {
        let (l, three, left_bracket, f, c) = (0x25, 0x14, 0x21, 0x03, 0x08);
        let browser = |code, flags, typed| drops_key_in(code, flags, typed, true);
        assert!(browser(l, CMD, Some('l')), "Cmd-L: the address bar");
        assert!(!drops_key_in(l, CMD, Some('l'), false), "only with a browser in front");
        assert!(browser(three, CMD, Some('3')), "Cmd-3 picks a tab");
        assert!(browser(left_bracket, CMD | SHIFT, Some('{')), "Cmd-Shift-[: the tab before, typed as a brace");
        assert!(browser(left_bracket, CMD, Some('[')), "Cmd-[: back");
        assert!(browser(0x30, CTRL, None), "Ctrl-Tab");
        assert!(!browser(f, CMD, Some('f')), "find stays");
        assert!(!browser(f, CMD | CTRL, Some('f')), "full screen stays");
        assert!(!browser(c, CMD, Some('c')), "copy stays");
        assert!(!browser(0x0F, CMD, Some('r')), "reload stays");
    }

    #[test]
    fn the_lock_hotkey_is_never_dropped() {
        let hk = focal_core::hotkey::parse_hotkey(focal_core::platform::LOCK_HOTKEY).unwrap().unwrap();
        assert!(!focal_core::lock::mac_drops(&hk));
    }
}
