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
mod tray;
mod windowlist;

pub use app::run;
