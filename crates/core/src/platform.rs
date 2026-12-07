//! The few things the core says or assumes differently per operating
//! system: names in user-facing text, and defaults. Everything else in the
//! core is the same on every platform.

/// The system setting that turns the blur off when on.
#[cfg(not(windows))]
pub const NO_TRANSPARENCY_SETTING: &str = "Reduce Transparency";
#[cfg(windows)]
pub const NO_TRANSPARENCY_SETTING: &str = "Transparency effects being off";
