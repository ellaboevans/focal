//! The few things the core says or assumes differently per operating
//! system: names in user-facing text, and defaults. Everything else in the
//! core is the same on every platform.

/// The system setting that turns the blur off when on.
#[cfg(not(windows))]
pub const NO_TRANSPARENCY_SETTING: &str = "Reduce Transparency";
#[cfg(windows)]
pub const NO_TRANSPARENCY_SETTING: &str = "Transparency effects being off";

/// What identifies an app in the settings file and commands: macOS bundle
/// IDs (`com.apple.Safari`); on Windows the program's file name
/// (`chrome.exe`), which survives updates into new versioned folders.
#[cfg(not(windows))]
pub const APP_ID: &str = "bundle ID";
#[cfg(windows)]
pub const APP_ID: &str = "program file name";

/// The app ignored by default: the one that owns the desktop and the file
/// windows (Finder, File Explorer).
#[cfg(not(windows))]
pub const DEFAULT_IGNORED_APP: &str = "com.apple.finder";
#[cfg(windows)]
pub const DEFAULT_IGNORED_APP: &str = "explorer.exe";

/// The default hotkeys, in settings-file form: toggle, ignore app,
/// settings, pin. On Windows the Win key is avoided: the shell reserves
/// many Win combinations.
#[cfg(not(windows))]
pub const DEFAULT_HOTKEYS: [&str; 4] = ["ctrl+alt+cmd+f", "ctrl+alt+cmd+e", "ctrl+alt+cmd+comma", "ctrl+alt+cmd+p"];
#[cfg(windows)]
pub const DEFAULT_HOTKEYS: [&str; 4] = ["ctrl+alt+shift+f", "ctrl+alt+shift+e", "ctrl+alt+shift+comma", "ctrl+alt+shift+p"];

/// How the settings file writes the Command / Windows key.
#[cfg(not(windows))]
pub const CMD_MODIFIER: &str = "cmd";
#[cfg(windows)]
pub const CMD_MODIFIER: &str = "win";

/// How to start Focal, for "Focal is not running" messages.
#[cfg(not(windows))]
pub const START_HINT: &str = "open -a Focal";
#[cfg(windows)]
pub const START_HINT: &str = "start Focal from the Start menu";
