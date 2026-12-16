//! Guest Lock's Strict keyboard filter (ADR-038): a low-level keyboard
//! hook (`WH_KEYBOARD_LL`) on a thread of its own, on only while a Strict
//! lock is. It drops the shortcuts `focal_core::lock::windows_drops` names
//! (task switching, Task Manager's shortcut, closing the window, the app's
//! own new window, and everything on the Windows key but Win+L).
//!
//! As spike S12 found (`spikes/guest-lock-windows/RESULT.md`, finding 4):
//! - all 19 shortcuts tried held; Ctrl+Alt+Del can't be stopped by anyone;
//! - the bare Windows key is masked, not dropped: it goes through, and
//!   when it goes up a key that means nothing is sent first, so Start
//!   doesn't open. Win+L still locks the PC, the way out (and signing in
//!   ends the lock);
//! - the slowest call took 3.7 ms; Windows removes a hook that takes
//!   about a second, without a word, so the hook only looks at the key.
//!
//! While presenting or under the privacy curtain it runs too, for one
//! shortcut only: Win+Tab, since Task View shows every window sharp above
//! the blur, and the shell draws it above windows that stay on top, so no
//! overlay can cover it (`set_task_view`).
//!
//! Plain typing (no Ctrl, Alt or Win) is never looked at, and no key is
//! ever logged. A window running as administrator, in front, gets its keys
//! without the hook seeing them (UIPI): a lock never starts on one.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc;

use focal_core::hotkey::{Hotkey, Key};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::guest;

const CTRL: u8 = 1;
const ALT: u8 = 2;
const SHIFT: u8 = 4;
const WIN: u8 = 8;

/// The modifiers held now, as the hook has seen them go down and up.
static MODS: AtomicU8 = AtomicU8::new(0);
/// The filter's thread, while it runs (0: off).
static THREAD: AtomicU32 = AtomicU32::new(0);
/// A Strict lock is on: every shortcut `windows_drops` names goes.
static STRICT: AtomicBool = AtomicBool::new(false);
/// Presenting or under the curtain: Win+Tab goes (`set_task_view`).
static TASK_VIEW: AtomicBool = AtomicBool::new(false);
/// Win+Tab was dropped while the Windows key was down: it goes up after
/// the mask, or Windows would take it as a press of it alone and open Start.
static MASK_WIN: AtomicBool = AtomicBool::new(false);
/// A locked browser is in front: its ways off the page go too
/// (`focal_core::lock::windows_browser_drops`). Set by the watchdog.
static BROWSER: AtomicBool = AtomicBool::new(false);

/// Keys with nothing held that leave a browser's page: help (a new tab),
/// the address bar and toolbar (F6, F10), the developer tools (F12).
const BROWSER_KEYS: [VIRTUAL_KEY; 4] = [VK_F1, VK_F6, VK_F10, VK_F12];

/// A key that means nothing (VK 0xE8 is unassigned): sent before the
/// Windows key goes up, so Windows doesn't take the Windows key alone as a
/// press of it, and Start stays shut.
const MASK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

/// Start filtering for a Strict lock. False if Windows refused the hook
/// (the lock is then Basic: the watchdog still sends back what the keys
/// bring forward).
pub fn start() -> bool {
    let on = run();
    STRICT.store(on, Relaxed);
    if on {
        log::info!("guest lock: keyboard filter on");
    }
    on
}

/// Drop Win+Tab, or stop, as presenting or the curtain starts or ends
/// (nothing if it already is). Task View can still open from the taskbar
/// or a touchpad swipe: the app closes it as it comes to the front.
pub fn set_task_view(on: bool) {
    if TASK_VIEW.load(Relaxed) == on {
        return;
    }
    if on {
        // Set even if the hook can't start (said in the log): it is tried
        // again as the mode next starts, and Task View is closed either way.
        TASK_VIEW.store(true, Relaxed);
        if run() {
            log::info!("Win+Tab is blocked while presenting or under the curtain");
        }
    } else {
        TASK_VIEW.store(false, Relaxed);
        log::info!("Win+Tab works again");
        stop_unless_needed();
    }
}

/// Start the hook's thread, if it isn't running. False if it can't.
fn run() -> bool {
    if THREAD.load(Relaxed) != 0 {
        return true;
    }
    MODS.store(held(), Relaxed);
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("focal-keyfilter".into()).spawn(move || unsafe {
        let module = GetModuleHandleW(None).ok().map(Into::into);
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0);
        let _ = tx.send(hook.as_ref().map(|_| GetCurrentThreadId()).map_err(Clone::clone));
        let Ok(hook) = hook else { return };
        // A low-level hook is called on the thread that set it, through
        // its message loop.
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(hook);
    });
    if let Err(e) = spawned {
        log::warn!("the keyboard filter's thread could not start ({e})");
        return false;
    }
    match rx.recv() {
        Ok(Ok(thread)) => {
            THREAD.store(thread, Relaxed);
            true
        }
        Ok(Err(e)) => {
            log::warn!("Windows refused the keyboard filter ({e})");
            false
        }
        Err(_) => false,
    }
}

/// Whether a locked browser is in front (the watchdog says, each look).
pub fn set_browser(on: bool) {
    BROWSER.store(on, Relaxed);
}

/// Stop filtering for the lock (nothing if it isn't on). Win+Tab stays
/// blocked if presenting or the curtain still wants it.
pub fn stop() {
    BROWSER.store(false, Relaxed);
    if STRICT.swap(false, Relaxed) {
        log::info!("guest lock: keyboard filter off");
    }
    stop_unless_needed();
}

/// End the hook's thread if neither a lock nor Win+Tab needs it.
fn stop_unless_needed() {
    if STRICT.load(Relaxed) || TASK_VIEW.load(Relaxed) {
        return;
    }
    MASK_WIN.store(false, Relaxed);
    let thread = THREAD.swap(0, Relaxed);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// The modifiers held as the filter starts (the lock's own hotkey is
/// still down then), so their key-ups aren't missed.
fn held() -> u8 {
    let down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000 != 0;
    let mut mods = 0;
    for (keys, bit) in [([VK_LCONTROL, VK_RCONTROL], CTRL), ([VK_LMENU, VK_RMENU], ALT), ([VK_LSHIFT, VK_RSHIFT], SHIFT), ([VK_LWIN, VK_RWIN], WIN)] {
        if keys.into_iter().any(down) {
            mods |= bit;
        }
    }
    mods
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if drop_key(k, w.0 as u32) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Whether to drop this key event.
fn drop_key(k: &KBDLLHOOKSTRUCT, msg: u32) -> bool {
    // Focal's own keys (bringing a window back, closing Task View, the mask).
    if k.dwExtraInfo == guest::OURS {
        return false;
    }
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let vk = VIRTUAL_KEY(k.vkCode as u16);
    let bit = modifier(vk);
    if bit != 0 {
        if down {
            MODS.fetch_or(bit, Relaxed);
        } else {
            MODS.fetch_and(!bit, Relaxed);
        }
    }
    if !STRICT.load(Relaxed) {
        return drop_win_tab(vk, bit, down);
    }
    let browser = BROWSER.load(Relaxed);
    // The Windows key alone opens Start; Alt alone, in a browser, takes
    // the keyboard to its menu. Each goes up after the mask instead.
    if bit == WIN || (bit == ALT && browser) {
        if down {
            return false;
        }
        send(&[(MASK, true), (MASK, false), (vk, false)]);
        return true;
    }
    if bit != 0 {
        return false;
    }
    let mods = MODS.load(Relaxed);
    if mods & (CTRL | ALT | WIN) == 0 {
        return browser && BROWSER_KEYS.contains(&vk);
    }
    let (ctrl, alt) = (mods & CTRL != 0, mods & ALT != 0);
    match key_of(vk) {
        Some(key) => {
            let hk = Hotkey { ctrl, alt, shift: mods & SHIFT != 0, cmd: mods & WIN != 0, key };
            focal_core::lock::windows_drops(&hk) || (browser && focal_core::lock::windows_browser_drops(&hk))
        }
        // Keys a Hotkey can't name: dropped with Win, passed otherwise; in
        // a browser, the tab keys (Ctrl+PgUp/PgDn), home page (Alt+Home)
        // and clearing its data (Ctrl+Shift+Del) too.
        None => {
            mods & WIN != 0
                || (browser
                    && ((ctrl && matches!(vk, VK_PRIOR | VK_NEXT)) || (alt && vk == VK_HOME) || (ctrl && mods & SHIFT != 0 && vk == VK_DELETE)))
        }
    }
}

/// Outside a Strict lock (presenting, or the curtain): only Win+Tab goes.
/// The Windows key it was pressed with goes up after the mask, so Start
/// doesn't open in its place.
fn drop_win_tab(vk: VIRTUAL_KEY, bit: u8, down: bool) -> bool {
    if bit == WIN {
        if down || !MASK_WIN.swap(false, Relaxed) {
            return false;
        }
        send(&[(MASK, true), (MASK, false), (vk, false)]);
        return true;
    }
    if vk == VK_TAB && TASK_VIEW.load(Relaxed) && MODS.load(Relaxed) & WIN != 0 {
        MASK_WIN.store(true, Relaxed);
        return true;
    }
    false
}

fn modifier(vk: VIRTUAL_KEY) -> u8 {
    match vk {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => CTRL,
        VK_MENU | VK_LMENU | VK_RMENU => ALT,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => SHIFT,
        VK_LWIN | VK_RWIN => WIN,
        _ => 0,
    }
}

fn key_of(vk: VIRTUAL_KEY) -> Option<Key> {
    let v = vk.0;
    Some(match vk {
        _ if (0x41..=0x5A).contains(&v) => Key::Char((v as u8 as char).to_ascii_lowercase()),
        _ if (0x30..=0x39).contains(&v) => Key::Char(v as u8 as char),
        _ if (VK_F1.0..=VK_F24.0).contains(&v) => Key::F((v - VK_F1.0 + 1) as u8),
        VK_TAB => Key::Tab,
        VK_ESCAPE => Key::Escape,
        VK_SPACE => Key::Space,
        VK_RETURN => Key::Return,
        VK_BACK => Key::Delete,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_OEM_COMMA => Key::Char(','),
        VK_OEM_PERIOD => Key::Char('.'),
        VK_OEM_MINUS => Key::Char('-'),
        VK_OEM_PLUS => Key::Char('='),
        VK_OEM_1 => Key::Char(';'),
        VK_OEM_2 => Key::Char('/'),
        VK_OEM_3 => Key::Char('`'),
        VK_OEM_4 => Key::Char('['),
        VK_OEM_5 => Key::Char('\\'),
        VK_OEM_6 => Key::Char(']'),
        VK_OEM_7 => Key::Char('\''),
        _ => return None,
    })
}

/// Send key events marked as Focal's, so the filter lets them through.
fn send(keys: &[(VIRTUAL_KEY, bool)]) {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&(vk, down)| {
            let mut flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
            if matches!(vk, VK_LWIN | VK_RWIN) {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: guest::OURS } },
            }
        })
        .collect();
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}
