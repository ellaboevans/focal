//! Global hotkeys (ADR-011) with `RegisterHotKey`, delivered as
//! `WM_HOTKEY` to the main window.

use focal_core::Command;
use focal_core::hotkey::{Hotkey, Key};
use focal_core::settings::ResolvedHotkeys;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Hotkey IDs: toggle, ignore app, settings, pin, the curtain, Presenter
/// Mode, hiding part of a window, and the lock.
const IDS: [i32; 8] = [1, 2, 3, 4, 6, PRESENT_ID, 8, LOCK_ID];

/// Presenter Mode's hotkey, on or off: a change to the settings, so the
/// controller handles it, not a `Command`.
pub const PRESENT_ID: i32 = 7;

/// The Guest Lock hotkey (ADR-038): locks, or asks to unlock when locked.
/// Fixed (`focal_core::platform::LOCK_HOTKEY`), not in the settings file.
pub const LOCK_ID: i32 = 5;

/// The first saved look's hotkey ID; the next look's is one more, and so
/// on, in the order of `ResolvedHotkeys::looks`.
const LOOK_IDS: i32 = 100;

thread_local! {
    /// How many looks' hotkeys are registered, to take them back.
    static LOOKS: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// The look a hotkey switches to: its place in `ResolvedHotkeys::looks`.
pub fn look(id: i32) -> Option<usize> {
    (LOOK_IDS..LOOK_IDS + LOOKS.get()).contains(&id).then(|| (id - LOOK_IDS) as usize)
}

/// The lock hotkey, unless one of the person's own hotkeys is the same.
pub fn lock_hotkey(taken: &ResolvedHotkeys) -> Option<Hotkey> {
    let lock = lock_key()?;
    (!taken_by_another(lock, taken)).then_some(lock)
}

fn lock_key() -> Option<Hotkey> {
    focal_core::hotkey::parse_hotkey(focal_core::platform::LOCK_HOTKEY).ok().flatten()
}

fn taken_by_another(lock: Hotkey, taken: &ResolvedHotkeys) -> bool {
    taken.all().contains(&Some(lock))
}

/// What each hotkey does.
pub fn command(id: i32) -> Option<Command> {
    match id {
        1 => Some(Command::Toggle),
        2 => Some(Command::ToggleIgnoreFrontmost),
        3 => Some(Command::OpenSettings),
        4 => Some(Command::TogglePinFocused),
        // The privacy curtain: one key up and down, nothing to verify.
        6 => Some(Command::Curtain(focal_core::remote::Switch::Toggle)),
        // "Hide Part of This Window": the drawing layer, or done with it.
        8 => Some(Command::HidePart),
        _ => None,
    }
}

/// The virtual-key code for `key` (US layout for punctuation).
fn vk(key: Key) -> Option<u32> {
    let code = match key {
        Key::Char(c) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u16,
        Key::Char(',') => VK_OEM_COMMA.0,
        Key::Char('.') => VK_OEM_PERIOD.0,
        Key::Char('-') => VK_OEM_MINUS.0,
        Key::Char('=') => VK_OEM_PLUS.0,
        Key::Char(';') => VK_OEM_1.0,
        Key::Char('/') => VK_OEM_2.0,
        Key::Char('`') => VK_OEM_3.0,
        Key::Char('[') => VK_OEM_4.0,
        Key::Char('\\') => VK_OEM_5.0,
        Key::Char(']') => VK_OEM_6.0,
        Key::Char('\'') => VK_OEM_7.0,
        Key::Char(_) => return None,
        Key::F(n) if (1..=24).contains(&n) => VK_F1.0 + u16::from(n) - 1,
        Key::F(_) => return None,
        Key::Space => VK_SPACE.0,
        Key::Tab => VK_TAB.0,
        Key::Return => VK_RETURN.0,
        Key::Escape => VK_ESCAPE.0,
        Key::Delete => VK_BACK.0,
        Key::Left => VK_LEFT.0,
        Key::Right => VK_RIGHT.0,
        Key::Up => VK_UP.0,
        Key::Down => VK_DOWN.0,
    };
    Some(u32::from(code))
}

fn modifiers(h: &Hotkey) -> HOT_KEY_MODIFIERS {
    let mut m = MOD_NOREPEAT;
    if h.ctrl {
        m |= MOD_CONTROL;
    }
    if h.alt {
        m |= MOD_ALT;
    }
    if h.shift {
        m |= MOD_SHIFT;
    }
    if h.cmd {
        m |= MOD_WIN;
    }
    m
}

/// Register the hotkeys on `hwnd`, replacing any registered before.
pub fn register(hwnd: HWND, keys: &ResolvedHotkeys) {
    // Said here, once per change of hotkeys, not each time the menu asks.
    if let Some(lock) = lock_key()
        && taken_by_another(lock, keys)
    {
        log::warn!("hotkey: {lock} is in use by another Focal action, so it won't lock");
    }
    for id in IDS.into_iter().chain(LOOK_IDS..LOOK_IDS + LOOKS.get()) {
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), id);
        }
    }
    LOOKS.set(keys.looks.len() as i32);
    let own = IDS.into_iter().zip([keys.toggle, keys.ignore_app, keys.settings, keys.pin, keys.curtain, keys.present, keys.hide_part, lock_hotkey(keys)]);
    // Each look with a shortcut, by its place among them.
    let looks = (LOOK_IDS..).zip(keys.looks.iter().map(|(_, hk)| Some(*hk)));
    for (id, key) in own.chain(looks) {
        let Some(h) = key else { continue };
        let Some(code) = vk(h.key) else {
            log::warn!("hotkey {h}: that key can't be a hotkey on Windows");
            continue;
        };
        match unsafe { RegisterHotKey(Some(hwnd), id, modifiers(&h), code) } {
            Ok(()) => log::info!("hotkey {h} registered"),
            // Another app (or the shell) already has it.
            Err(e) => log::warn!("hotkey {h} is taken by another app: {e}"),
        }
    }
}
