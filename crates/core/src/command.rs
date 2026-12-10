//! Everything that changes Focal's state is a command (ADR-016): hotkeys,
//! the menu, the URL scheme, the CLI and system events all produce these.

use crate::settings::{Resolved, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Hotkey,
    Menu,
    Url,
    Cli,
    Gesture,
    SettingsFile,
    System,
    /// A paired phone on the same network (ADR-037).
    Phone,
}

/// Reasons the overlay is temporarily hidden while Focal stays on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Suspension {
    /// Displays changed; overlays are being rebuilt (ADR-021).
    DisplayRebuild,
    /// The machine is going to sleep or the displays are asleep.
    Sleep,
    /// The session is locked or switched out.
    SessionInactive,
    /// Peeking behind the blur: Shift-shake (ADR-022). Never persisted.
    Peek,
    /// A file is being dragged, so drop targets behind the blur show (F-drag).
    FileDrag,
    /// The pointer is in the Corner Peek corner (ADR-022). Never persisted.
    CornerPeek,
    /// Mission Control is open (macOS). Once a window is dragged there, the
    /// system draws the windows and wallpaper where a behind-window blur
    /// can't see them, so the blur would turn into a flat sheet over the
    /// whole screen. Mission Control is for picking windows anyway.
    MissionControl,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Toggle,
    On,
    Off,
    /// Add the frontmost app to the ignore list, or remove it if already there.
    ToggleIgnoreFrontmost,
    IgnoreApp(String),
    UnignoreApp(String),
    /// Pin the focused window so it stays sharp (`true`), or unpin it.
    PinFocused(bool),
    TogglePinFocused,
    /// Pin a window chosen by ID, owned by this process.
    Pin(crate::geometry::WindowId, i32),
    /// Unpin one window, e.g. from the list of pinned windows.
    Unpin(crate::geometry::WindowId),
    UnpinAll,
    /// A new, already validated settings file.
    ApplySettings(Box<(Settings, Resolved)>),
    Suspend(Suspension),
    Resume(Suspension),
    OpenSettings,
    /// Look for a new version of Focal now ("Check for Updates…").
    CheckForUpdates,
    Quit,
}
