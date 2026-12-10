//! Focal's macOS adapter (docs/08 §8.4): overlay windows, focus tracking
//! through the window list, the menu-bar item, hotkeys and environment
//! events, all driving `focal_core::Engine`.
#![cfg(target_os = "macos")]

mod app;
mod displays;
mod hotkeys;
pub mod keycodes;
mod login;
mod overlay;
mod phone;
mod panel;
mod remote;
mod statusbar;
mod updater;
mod windowlist;

pub use app::{run, settings_path};
