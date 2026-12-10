//! Focal's Windows adapter (docs/windows-port-findings.md §4): overlay
//! windows drawn with the system's host backdrop, focus tracking through
//! WinEvents and the window list, hotkeys and environment events, all
//! driving `focal_core::Engine`. Spike S6/S5 (`spikes/windows-backdrop`)
//! proved the approach.
#![cfg(windows)]

mod app;
mod displays;
mod effect;
mod env;
mod hotkeys;
mod login;
mod overlay;
mod pointer;
mod remote;
mod settings_window;
mod strip;
mod texture;
mod tray;
mod updater;
mod windowlist;

pub use app::run;

/// The settings window, run as `focal.exe --settings`.
pub fn settings() {
    settings_window::run();
}

/// Let the command line print to the terminal it was started from:
/// `focal.exe` is a windowed program, so it has no console of its own.
pub fn attach_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
