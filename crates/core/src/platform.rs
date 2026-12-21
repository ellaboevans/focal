//! The few things the core says or assumes differently per operating
//! system: names in user-facing text, defaults, and where files go.
//! Everything else in the core is the same on every platform. "Linux"
//! below means any platform that is neither macOS nor Windows.

use std::ffi::OsString;
use std::path::PathBuf;

/// The system setting that turns the blur off when on.
#[cfg(target_os = "macos")]
pub const NO_TRANSPARENCY_SETTING: &str = "Reduce Transparency";
#[cfg(windows)]
pub const NO_TRANSPARENCY_SETTING: &str = "Transparency effects being off";
/// Linux has no one setting for this; each desktop has its own.
#[cfg(not(any(target_os = "macos", windows)))]
pub const NO_TRANSPARENCY_SETTING: &str = "a desktop setting";

/// Whether Focal can keep its blur out of screenshots, recordings and
/// screen shares (ADR-027). On macOS a window can say its content may not
/// be captured (its sharing type); on Windows, its display affinity
/// ("exclude from capture"). Linux has none.
pub const CAPTURE_EXCLUSION: bool = cfg!(any(target_os = "macos", windows));

/// Whether the onlooker guard (ADR-044) is built here: the Mac and
/// Windows (spike S14). Elsewhere `[experimental] onlooker_guard` stays off.
pub const ONLOOKER_GUARD: bool = cfg!(any(target_os = "macos", windows));

/// What identifies an app in the settings file and commands: macOS bundle
/// IDs (`com.apple.Safari`); on Windows the program's file name
/// (`chrome.exe`), which survives updates into new versioned folders; on
/// Linux the app ID Wayland desktops report, the name of the app's
/// `.desktop` file without the extension (`org.gnome.Nautilus`).
#[cfg(target_os = "macos")]
pub const APP_ID: &str = "bundle ID";
#[cfg(windows)]
pub const APP_ID: &str = "program file name";
#[cfg(not(any(target_os = "macos", windows)))]
pub const APP_ID: &str = "app ID";

/// The apps ignored by default: the one that owns the desktop and the file
/// windows (Finder, File Explorer). Linux has none: no single app owns the
/// desktop there.
#[cfg(target_os = "macos")]
pub const DEFAULT_IGNORED_APPS: &[&str] = &["com.apple.finder"];
#[cfg(windows)]
pub const DEFAULT_IGNORED_APPS: &[&str] = &["explorer.exe"];
#[cfg(not(any(target_os = "macos", windows)))]
pub const DEFAULT_IGNORED_APPS: &[&str] = &[];

/// The default hotkeys, in settings-file form: toggle, ignore app,
/// settings, pin, curtain. On Windows and Linux the Windows (Super) key is avoided:
/// the Windows shell reserves many Win combinations, and GNOME and KDE use
/// many Super ones.
#[cfg(target_os = "macos")]
pub const DEFAULT_HOTKEYS: [&str; 5] = ["ctrl+alt+cmd+f", "ctrl+alt+cmd+e", "ctrl+alt+cmd+comma", "ctrl+alt+cmd+p", "ctrl+alt+cmd+h"];
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_HOTKEYS: [&str; 5] = ["ctrl+alt+shift+f", "ctrl+alt+shift+e", "ctrl+alt+shift+comma", "ctrl+alt+shift+p", "ctrl+alt+shift+h"];

/// The hotkey that locks to the window in front, and asks to unlock
/// (Guest Lock, ADR-038). Fixed for now; not in the settings file.
#[cfg(target_os = "macos")]
pub const LOCK_HOTKEY: &str = "ctrl+alt+cmd+l";
#[cfg(not(target_os = "macos"))]
pub const LOCK_HOTKEY: &str = "ctrl+alt+shift+l";

/// How the settings file writes the Command / Windows / Super key.
#[cfg(target_os = "macos")]
pub const CMD_MODIFIER: &str = "cmd";
#[cfg(windows)]
pub const CMD_MODIFIER: &str = "win";
#[cfg(not(any(target_os = "macos", windows)))]
pub const CMD_MODIFIER: &str = "super";

/// How to start Focal, for "Focal is not running" messages.
#[cfg(target_os = "macos")]
pub const START_HINT: &str = "open -a Focal";
#[cfg(windows)]
pub const START_HINT: &str = "start Focal from the Start menu";
#[cfg(not(any(target_os = "macos", windows)))]
pub const START_HINT: &str = "focal (with no arguments), or from your app launcher";

/// An XDG base directory (Linux): `$var` when it holds an absolute path,
/// else `default` under the home folder. The XDG Base Directory spec says
/// to ignore an unset, empty or relative value.
pub fn xdg_dir(var: &str, default: &str) -> PathBuf {
    absolute(std::env::var_os(var)).unwrap_or_else(|| home().join(default))
}

/// `$XDG_RUNTIME_DIR` (Linux), for the socket and the lock: the spec's
/// place for them. It has no default; `None` when unset or not absolute.
pub fn xdg_runtime_dir() -> Option<PathBuf> {
    absolute(std::env::var_os("XDG_RUNTIME_DIR"))
}

fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|p| p.is_absolute())
}

/// The home folder, as the settings and log paths have always found it.
fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// Unix only: `/run/user/1000` is not an absolute path on Windows.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn xdg_values_must_be_absolute() {
        assert_eq!(absolute(Some("/run/user/1000".into())), Some(PathBuf::from("/run/user/1000")));
        assert_eq!(absolute(Some("run/user/1000".into())), None, "relative: ignored");
        assert_eq!(absolute(Some("".into())), None, "empty: ignored");
        assert_eq!(absolute(None), None);
    }
}
