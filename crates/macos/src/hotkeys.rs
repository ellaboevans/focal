//! Global hotkeys through Carbon's `RegisterEventHotKey` (ADR-011). It needs
//! no permission, and a combination another app already holds fails cleanly.
//! Key codes are ANSI-layout positions (on other layouts a letter means the
//! key in that position).

use std::ffi::c_void;
use std::ptr;

use focal_core::hotkey::{Hotkey, Key};

type OSStatus = i32;
type EventTargetRef = *mut c_void;
type EventHandlerRef = *mut c_void;
type EventHandlerCallRef = *mut c_void;
type EventRef = *mut c_void;
type EventHotKeyRef = *mut c_void;
type Handler = extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> OSStatus;

#[repr(C)]
#[derive(Clone, Copy)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> EventTargetRef;
    fn InstallEventHandler(
        target: EventTargetRef,
        handler: Handler,
        num_types: u32,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out: *mut EventHandlerRef,
    ) -> OSStatus;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: EventHotKeyID,
        target: EventTargetRef,
        options: u32,
        out: *mut EventHotKeyRef,
    ) -> OSStatus;
    fn UnregisterEventHotKey(hot_key: EventHotKeyRef) -> OSStatus;
    fn GetEventParameter(
        event: EventRef,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> OSStatus;
}

const fn four(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

const SIGNATURE: u32 = four(b"Fcal");
const EVENT_CLASS_KEYBOARD: u32 = four(b"keyb");
const EVENT_HOT_KEY_PRESSED: u32 = 5;
const PARAM_DIRECT_OBJECT: u32 = four(b"----");
const TYPE_EVENT_HOT_KEY_ID: u32 = four(b"hkid");
const ERR_HOT_KEY_EXISTS: OSStatus = -9878;

const CMD: u32 = 1 << 8;
const SHIFT: u32 = 1 << 9;
const OPTION: u32 = 1 << 11;
const CONTROL: u32 = 1 << 12;

/// Actions a hotkey can trigger; the id passed back on press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    Toggle = 1,
    IgnoreApp = 2,
    Settings = 3,
}

impl HotkeyAction {
    fn from_id(id: u32) -> Option<Self> {
        [Self::Toggle, Self::IgnoreApp, Self::Settings].into_iter().find(|a| *a as u32 == id)
    }
}

fn key_code(key: Key) -> Option<u32> {
    let code = match key {
        Key::Char(c) => match c {
            'a' => 0x00, 's' => 0x01, 'd' => 0x02, 'f' => 0x03, 'h' => 0x04, 'g' => 0x05,
            'z' => 0x06, 'x' => 0x07, 'c' => 0x08, 'v' => 0x09, 'b' => 0x0B, 'q' => 0x0C,
            'w' => 0x0D, 'e' => 0x0E, 'r' => 0x0F, 'y' => 0x10, 't' => 0x11, '1' => 0x12,
            '2' => 0x13, '3' => 0x14, '4' => 0x15, '6' => 0x16, '5' => 0x17, '=' => 0x18,
            '9' => 0x19, '7' => 0x1A, '-' => 0x1B, '8' => 0x1C, '0' => 0x1D, ']' => 0x1E,
            'o' => 0x1F, 'u' => 0x20, '[' => 0x21, 'i' => 0x22, 'p' => 0x23, 'l' => 0x25,
            'j' => 0x26, '\'' => 0x27, 'k' => 0x28, ';' => 0x29, '\\' => 0x2A, ',' => 0x2B,
            '/' => 0x2C, 'n' => 0x2D, 'm' => 0x2E, '.' => 0x2F, '`' => 0x32,
            _ => return None,
        },
        Key::F(n) => *[0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B, 0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A]
            .get(n.checked_sub(1)? as usize)?,
        Key::Return => 0x24,
        Key::Tab => 0x30,
        Key::Space => 0x31,
        Key::Delete => 0x33,
        Key::Escape => 0x35,
        Key::Left => 0x7B,
        Key::Right => 0x7C,
        Key::Down => 0x7D,
        Key::Up => 0x7E,
    };
    Some(code)
}

fn modifiers(hk: &Hotkey) -> u32 {
    [(hk.cmd, CMD), (hk.shift, SHIFT), (hk.alt, OPTION), (hk.ctrl, CONTROL)]
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(0, |m, (_, bit)| m | bit)
}

pub struct Hotkeys {
    registered: Vec<EventHotKeyRef>,
}

extern "C" fn on_hot_key(_call: EventHandlerCallRef, event: EventRef, _data: *mut c_void) -> OSStatus {
    let mut id = EventHotKeyID { signature: 0, id: 0 };
    let status = unsafe {
        GetEventParameter(
            event,
            PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOT_KEY_ID,
            ptr::null_mut(),
            size_of::<EventHotKeyID>(),
            ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status == 0
        && id.signature == SIGNATURE
        && let Some(action) = HotkeyAction::from_id(id.id)
    {
        crate::app::hotkey_pressed(action);
    }
    0
}

impl Hotkeys {
    /// Install the event handler. Call once, on the main thread.
    pub fn new() -> Self {
        let spec = EventTypeSpec { event_class: EVENT_CLASS_KEYBOARD, event_kind: EVENT_HOT_KEY_PRESSED };
        let mut handler: EventHandlerRef = ptr::null_mut();
        let status =
            unsafe { InstallEventHandler(GetApplicationEventTarget(), on_hot_key, 1, &spec, ptr::null_mut(), &mut handler) };
        if status != 0 {
            log::error!("hotkeys unavailable: InstallEventHandler failed ({status})");
        }
        Self { registered: Vec::new() }
    }

    /// Replace every registration. Returns one message per hotkey that
    /// could not be registered.
    pub fn register(&mut self, keys: &[(HotkeyAction, Option<Hotkey>)]) -> Vec<String> {
        for r in self.registered.drain(..) {
            unsafe { UnregisterEventHotKey(r) };
        }
        let mut problems = Vec::new();
        for (action, hk) in keys {
            let Some(hk) = hk else { continue };
            let Some(code) = key_code(hk.key) else {
                problems.push(format!("{hk}: no key code for this key"));
                continue;
            };
            let mut out: EventHotKeyRef = ptr::null_mut();
            let id = EventHotKeyID { signature: SIGNATURE, id: *action as u32 };
            let status = unsafe { RegisterEventHotKey(code, modifiers(hk), id, GetApplicationEventTarget(), 0, &mut out) };
            match status {
                0 => {
                    self.registered.push(out);
                    log::info!("hotkey {hk} → {action:?}");
                }
                ERR_HOT_KEY_EXISTS => problems.push(format!("{hk} ({action:?}) is already used by another app")),
                other => problems.push(format!("{hk} ({action:?}) could not be registered ({other})")),
            }
        }
        for p in &problems {
            log::warn!("hotkey: {p}");
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_default_hotkeys() {
        let hk = focal_core::hotkey::parse_hotkey("ctrl+alt+cmd+comma").unwrap().unwrap();
        assert_eq!(key_code(hk.key), Some(0x2B));
        assert_eq!(modifiers(&hk), CMD | OPTION | CONTROL);
        assert_eq!(key_code(Key::F(1)), Some(0x7A));
        assert_eq!(key_code(Key::F(20)), Some(0x5A));
        assert_eq!(key_code(Key::F(0)), None);
    }
}
