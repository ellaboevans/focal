//! Q3: with Accessibility granted, which keys and gestures does an active
//! event tap actually stop, and what happens under Secure Input?
//!
//! Privacy, as the feature would have it: the tap looks at key codes only
//! when Command, Control or Option is held or the key is a function key.
//! Plain typing is counted and passed on, never looked at or printed.
//!
//! Ctrl-C in the terminal still ends the run (it is not on the list), and
//! Ctrl-Cmd-Q (lock the Mac) is always let through: it is the fallback
//! way to end a lock.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSNumber;

type Callback = unsafe extern "C" fn(proxy: *mut c_void, kind: u32, event: *mut c_void, user: *mut c_void) -> *mut c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, callback: Callback, user: *mut c_void) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventTapIsEnabled(tap: *mut c_void) -> bool;
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
    fn CGEventGetFlags(event: *mut c_void) -> u64;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    static kAXTrustedCheckOptionPrompt: *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFMachPortCreateRunLoopSource(allocator: *const c_void, port: *mut c_void, order: isize) -> *mut c_void;
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopRun();
    static kCFRunLoopCommonModes: *const c_void;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

const KEY_DOWN: u32 = 10;
const FLAGS_CHANGED: u32 = 12;
/// Media and brightness keys. Counted, never dropped: a guest watching a
/// film needs the volume keys.
const SYSTEM_DEFINED: u32 = 14;
/// Trackpad gestures arrive as these private event types (alt-tab-macos).
const GESTURES: [u32; 4] = [29, 30, 31, 32];
const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
const KEYCODE_FIELD: u32 = 9;

const SHIFT: u64 = 0x2_0000;
const CTRL: u64 = 0x4_0000;
const ALT: u64 = 0x8_0000;
const CMD: u64 = 0x10_0000;

static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static SWALLOW: AtomicBool = AtomicBool::new(true);
static SWALLOW_GESTURES: AtomicBool = AtomicBool::new(true);
static SECURE: AtomicBool = AtomicBool::new(false);
static PLAIN_KEYS: AtomicU32 = AtomicU32::new(0);
static UNDER_SECURE: AtomicU32 = AtomicU32::new(0);
static DISABLED: AtomicU32 = AtomicU32::new(0);
/// What was seen: name → (times seen, times dropped).
static SEEN: Mutex<BTreeMap<String, (u32, u32)>> = Mutex::new(BTreeMap::new());

/// A shortcut the lock cares about: its name, and whether to drop it.
fn classify(key: i64, flags: u64) -> Option<(String, bool)> {
    let (cmd, ctrl, alt, shift) = (flags & CMD != 0, flags & CTRL != 0, flags & ALT != 0, flags & SHIFT != 0);
    let named = |name: &str, drop: bool| Some((name.to_string(), drop));
    match key {
        // Function-row keys act with no modifier held.
        99 => named("F3", true),
        160 => named("Mission Control key", true),
        131 => named("Launchpad key", true),
        177 => named("Spotlight key", true),
        179 => named("Globe key (as a key event)", true),
        103 => named("F11 (show desktop)", true),
        118 => named("F4", true),
        _ if !(cmd || ctrl || alt) => None,
        // The fallback way out of a lock: never dropped.
        12 if cmd && ctrl => named("Ctrl-Cmd-Q (lock the Mac)", false),
        12 if cmd && shift => named("Cmd-Shift-Q (log out)", true),
        48 if cmd => named("Cmd-Tab", true),
        50 if cmd => named("Cmd-` (next window)", true),
        49 if cmd && alt => named("Cmd-Opt-Space (Finder search)", true),
        49 if cmd => named("Cmd-Space (Spotlight)", true),
        53 if cmd && alt => named("Cmd-Opt-Esc (Force Quit)", true),
        20 if cmd && shift => named("Cmd-Shift-3 (screenshot)", true),
        21 if cmd && shift => named("Cmd-Shift-4 (screenshot)", true),
        23 if cmd && shift => named("Cmd-Shift-5 (screenshot)", true),
        126 if ctrl => named("Ctrl-Up (Mission Control)", true),
        125 if ctrl => named("Ctrl-Down (App Exposé)", true),
        123 if ctrl => named("Ctrl-Left (Space)", true),
        124 if ctrl => named("Ctrl-Right (Space)", true),
        2 if cmd && alt => named("Cmd-Opt-D (Dock)", true),
        12 if cmd => named("Cmd-Q", true),
        13 if cmd => named("Cmd-W", true),
        45 if cmd => named("Cmd-N", true),
        17 if cmd => named("Cmd-T", true),
        31 if cmd => named("Cmd-O", true),
        4 if cmd => named("Cmd-H", true),
        46 if cmd => named("Cmd-M", true),
        43 if cmd => named("Cmd-comma", true),
        // Other shortcuts pass. The code is printed to find keys this list
        // doesn't know yet; these are shortcuts, not typing.
        _ if cmd || ctrl => Some((format!("other shortcut, key code {key}"), false)),
        _ => None,
    }
}

fn note(name: String, dropped: bool) {
    let mut seen = SEEN.lock().unwrap();
    let entry = seen.entry(name.clone()).or_default();
    entry.0 += 1;
    entry.1 += dropped as u32;
    if entry.0 == 1 {
        println!("seen: {name}{}", if dropped { " (dropped)" } else { "" });
    }
}

unsafe extern "C" fn callback(_proxy: *mut c_void, kind: u32, event: *mut c_void, _user: *mut c_void) -> *mut c_void {
    if kind == DISABLED_BY_TIMEOUT || kind == DISABLED_BY_USER_INPUT {
        DISABLED.fetch_add(1, Ordering::Relaxed);
        println!("the system turned the tap off ({}); turning it back on", if kind == DISABLED_BY_TIMEOUT { "timeout" } else { "user input" });
        unsafe { CGEventTapEnable(TAP.load(Ordering::Relaxed), true) };
        return event;
    }
    if SECURE.load(Ordering::Relaxed) {
        // Not expected: Secure Input should keep events from the tap.
        UNDER_SECURE.fetch_add(1, Ordering::Relaxed);
    }
    let swallow = SWALLOW.load(Ordering::Relaxed);
    let verdict = match kind {
        KEY_DOWN => {
            let (key, flags) = unsafe { (CGEventGetIntegerValueField(event, KEYCODE_FIELD), CGEventGetFlags(event)) };
            classify(key, flags).or_else(|| {
                PLAIN_KEYS.fetch_add(1, Ordering::Relaxed);
                None
            })
        }
        // The Globe (fn) key is a modifier: key code 63.
        FLAGS_CHANGED => (unsafe { CGEventGetIntegerValueField(event, KEYCODE_FIELD) } == 63).then(|| ("Globe key (as a modifier)".to_string(), true)),
        SYSTEM_DEFINED => Some(("media or brightness key (system-defined event)".to_string(), false)),
        k if GESTURES.contains(&k) => Some((format!("trackpad gesture event, type {k}"), SWALLOW_GESTURES.load(Ordering::Relaxed))),
        _ => None,
    };
    match verdict {
        Some((name, drop)) => {
            let dropped = drop && swallow;
            note(name, dropped);
            if dropped { std::ptr::null_mut() } else { event }
        }
        None => event,
    }
}

fn trusted() -> bool {
    // Shows the system's "allow in Accessibility" prompt the first time.
    let yes = NSNumber::new_bool(true);
    let options: Retained<AnyObject> =
        unsafe { msg_send![class!(NSDictionary), dictionaryWithObject: &*yes, forKey: kAXTrustedCheckOptionPrompt as *const AnyObject] };
    unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) != 0 }
}

pub fn run(seconds: u64) {
    if !trusted() {
        println!("Accessibility is not granted. Allow the app this runs under (your terminal) in");
        println!("System Settings > Privacy & Security > Accessibility, then run this again.");
        std::process::exit(1);
    }
    SWALLOW.store(std::env::var("GL_SWALLOW").as_deref() != Ok("0"), Ordering::Relaxed);
    SWALLOW_GESTURES.store(std::env::var("GL_GESTURES").as_deref() != Ok("0"), Ordering::Relaxed);
    let keys = (1u64 << KEY_DOWN) | (1 << FLAGS_CHANGED) | (1 << SYSTEM_DEFINED);
    let gestures = GESTURES.iter().fold(0u64, |m, k| m | (1 << k));
    // Session tap, inserted at the head, active (it may drop events).
    let mut tap = unsafe { CGEventTapCreate(1, 0, 0, keys | gestures, callback, std::ptr::null_mut()) };
    if tap.is_null() {
        println!("no tap with gesture events; trying keys only");
        tap = unsafe { CGEventTapCreate(1, 0, 0, keys, callback, std::ptr::null_mut()) };
    }
    if tap.is_null() {
        println!("the system refused the tap even though Accessibility says trusted");
        std::process::exit(1);
    }
    TAP.store(tap, Ordering::Relaxed);
    unsafe {
        let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
        CGEventTapEnable(tap, true);
    }
    println!(
        "tap on for {seconds}s, {}. Try: Cmd-Tab, Cmd-Space, Cmd-Shift-3/4/5, Cmd-Opt-Esc, Ctrl-arrows,",
        if SWALLOW.load(Ordering::Relaxed) { "dropping the lock's shortcuts" } else { "watching only" }
    );
    println!("the Mission Control and Globe keys, three- and four-finger swipes, the app's Cmd-N/T/O/Q/W.");
    println!("Then click into a password field (Secure Input) and try them again.");

    std::thread::spawn(move || {
        let started = Instant::now();
        let mut secure_periods = 0;
        while started.elapsed() < Duration::from_secs(seconds) {
            let secure = unsafe { IsSecureEventInputEnabled() } != 0;
            if secure != SECURE.swap(secure, Ordering::Relaxed) {
                secure_periods += secure as u32;
                println!("[{:6.1}s] Secure Input {}", started.elapsed().as_secs_f64(), if secure { "ON: the tap should now see nothing" } else { "off" });
            }
            if !unsafe { CGEventTapIsEnabled(TAP.load(Ordering::Relaxed)) } {
                println!("[{:6.1}s] the tap reads as disabled", started.elapsed().as_secs_f64());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        println!("--- S11 tap report ---");
        println!("{:<48} {:>5} {:>8}", "what", "seen", "dropped");
        for (name, (seen, dropped)) in SEEN.lock().unwrap().iter() {
            println!("{name:<48} {seen:>5} {dropped:>8}");
        }
        println!("plain key presses passed on without a look: {}", PLAIN_KEYS.load(Ordering::Relaxed));
        println!("Secure Input periods: {secure_periods}; events the tap got during them: {}", UNDER_SECURE.load(Ordering::Relaxed));
        println!("times the system turned the tap off: {}", DISABLED.load(Ordering::Relaxed));
        std::process::exit(0);
    });
    unsafe { CFRunLoopRun() };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_typing_is_never_classified() {
        for key in 0..=50 {
            assert_eq!(classify(key, 0), None);
            assert_eq!(classify(key, SHIFT), None);
        }
    }

    #[test]
    fn the_way_out_is_never_dropped() {
        assert_eq!(classify(12, CMD | CTRL), Some(("Ctrl-Cmd-Q (lock the Mac)".into(), false)));
        assert_eq!(classify(12, CMD).map(|v| v.1), Some(true));
        assert_eq!(classify(48, CMD).map(|v| v.1), Some(true));
        // Ctrl-C in the terminal ends the spike.
        assert_eq!(classify(8, CTRL).map(|v| v.1), Some(false));
    }
}
