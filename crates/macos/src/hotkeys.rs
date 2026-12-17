//! Global hotkeys through Carbon's `RegisterEventHotKey` (ADR-011). It needs
//! no permission, and a combination another app already holds fails cleanly.
//! Key codes are ANSI-layout positions (on other layouts a letter means the
//! key in that position).

use std::ffi::c_void;
use std::ptr;

use focal_core::hotkey::Hotkey;

use crate::keycodes::key_code;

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
    Toggle,
    IgnoreApp,
    Settings,
    Pin,
    /// Lock to the window in front, or ask to unlock (ADR-038).
    Lock,
    /// Put the privacy curtain up, or take it down.
    Curtain,
    /// Turn Presenter Mode on or off.
    Present,
    /// Draw hidden parts over the window in front.
    HidePart,
    /// Switch to a saved look: its place among the looks with a shortcut
    /// (`ResolvedHotkeys::looks`).
    Look(u32),
}

/// The first look's id; the next look's is one more, and so on.
const LOOK_IDS: u32 = 100;

impl HotkeyAction {
    fn id(self) -> u32 {
        match self {
            Self::Toggle => 1,
            Self::IgnoreApp => 2,
            Self::Settings => 3,
            Self::Pin => 4,
            Self::Lock => 5,
            Self::Curtain => 6,
            Self::Present => 7,
            Self::HidePart => 8,
            Self::Look(i) => LOOK_IDS + i,
        }
    }

    fn from_id(id: u32) -> Option<Self> {
        if id >= LOOK_IDS {
            return Some(Self::Look(id - LOOK_IDS));
        }
        [Self::Toggle, Self::IgnoreApp, Self::Settings, Self::Pin, Self::Lock, Self::Curtain, Self::Present, Self::HidePart].into_iter().find(|a| a.id() == id)
    }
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
            let id = EventHotKeyID { signature: SIGNATURE, id: action.id() };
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
    fn modifier_bits() {
        let hk = focal_core::hotkey::parse_hotkey("ctrl+alt+cmd+comma").unwrap().unwrap();
        assert_eq!(modifiers(&hk), CMD | OPTION | CONTROL);
    }
}
