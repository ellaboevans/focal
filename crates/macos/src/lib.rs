//! Focal's macOS adapter (docs/08 §8.4): overlay windows, focus tracking
//! through the window list, the menu-bar item, hotkeys and environment
//! events, all driving `focal_core::Engine`.
#![cfg(target_os = "macos")]

mod app;
mod barrier;
mod capture;
mod displays;
mod focus;
mod onlooker;
mod guard;
mod hidden;
mod hide_draw;
mod hotkeys;
mod keyfilter;
mod mc_cover;
pub mod keycodes;
mod login;
mod overlay;
mod page;
mod owner;
mod phone;
mod panel;
mod remote;
mod shortcuts;
mod statusbar;
mod updater;
mod windowlist;

pub use app::{run, settings_path};
pub use guard::{ARG as LOCK_GUARD_ARG, run as lock_guard};
