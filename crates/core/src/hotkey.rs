//! Global hotkeys as written in the settings file (ADR-011): `ctrl+alt+cmd+f`
//! (`win` and `super` are the same modifier as `cmd`).
//! The adapter maps them to the OS's key codes and registers them.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A letter or digit (lowercase), or one of `,.-=;'/[]\``.
    Char(char),
    /// F1–F20.
    F(u8),
    Space,
    Tab,
    Return,
    Escape,
    Delete,
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Command on macOS, the Windows key on Windows, Super on Linux.
    pub cmd: bool,
    pub key: Key,
}

const PUNCTUATION: &str = ",.-=;'/[]\\`";

fn parse_key(name: &str) -> Option<Key> {
    let named = match name {
        "space" => Key::Space,
        "tab" => Key::Tab,
        "return" | "enter" => Key::Return,
        "escape" | "esc" => Key::Escape,
        "delete" | "backspace" => Key::Delete,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "comma" => Key::Char(','),
        "period" => Key::Char('.'),
        "minus" => Key::Char('-'),
        "equal" | "equals" => Key::Char('='),
        "slash" => Key::Char('/'),
        _ => {
            if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                return (1..=20).contains(&n).then_some(Key::F(n));
            }
            let mut chars = name.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return None };
            return (c.is_ascii_alphanumeric() || PUNCTUATION.contains(c)).then_some(Key::Char(c));
        }
    };
    Some(named)
}

/// Parse `ctrl+alt+cmd+f`. Empty or `none` means "no hotkey".
pub fn parse_hotkey(text: &str) -> Result<Option<Hotkey>, String> {
    let t = text.trim().to_ascii_lowercase();
    if t.is_empty() || t == "none" {
        return Ok(None);
    }
    let parts: Vec<&str> = t.split('+').map(str::trim).collect();
    let (key_name, mods) = parts.split_last().expect("split yields at least one part");
    let mut hk = Hotkey { ctrl: false, alt: false, shift: false, cmd: false, key: Key::Space };
    for m in mods {
        let flag = match *m {
            "ctrl" | "control" => &mut hk.ctrl,
            "alt" | "opt" | "option" => &mut hk.alt,
            "shift" => &mut hk.shift,
            "cmd" | "command" | "super" | "win" => &mut hk.cmd,
            other => return Err(format!("unknown modifier {other:?} in {text:?}")),
        };
        *flag = true;
    }
    hk.key = parse_key(key_name).ok_or_else(|| format!("unknown key {key_name:?} in {text:?}"))?;
    let has_modifier = hk.ctrl || hk.alt || hk.cmd;
    if !has_modifier && !matches!(hk.key, Key::F(_)) {
        return Err(format!("{text:?} needs ctrl, alt or {} (only F-keys may go without)", crate::platform::CMD_MODIFIER));
    }
    Ok(Some(hk))
}

/// What the system already does with `hk`, if Focal knows of it: a
/// shortcut it would be wrong to take over. Only for the shortcuts Focal
/// knows; another app's are found when the adapter registers the hotkey.
pub fn reserved(hk: &Hotkey) -> Option<&'static str> {
    #[cfg(target_os = "macos")]
    return mac_reserved(hk);
    #[cfg(windows)]
    return windows_reserved(hk);
    #[cfg(not(any(target_os = "macos", windows)))]
    return linux_reserved(hk);
}

/// macOS's own shortcuts (System Settings › Keyboard › Keyboard Shortcuts,
/// and the ones every app has). Modifiers must match exactly: ⌃⌥⌘H is not
/// ⌘H.
pub fn mac_reserved(hk: &Hotkey) -> Option<&'static str> {
    // (ctrl, alt, shift, cmd)
    let m = (hk.ctrl, hk.alt, hk.shift, hk.cmd);
    const CMD: (bool, bool, bool, bool) = (false, false, false, true);
    const SHIFT_CMD: (bool, bool, bool, bool) = (false, false, true, true);
    const ALT_CMD: (bool, bool, bool, bool) = (false, true, false, true);
    const CTRL_CMD: (bool, bool, bool, bool) = (true, false, false, true);
    const CTRL: (bool, bool, bool, bool) = (true, false, false, false);
    const NONE: (bool, bool, bool, bool) = (false, false, false, false);
    Some(match hk.key {
        Key::Space if m == CMD => "macOS opens Spotlight with it",
        Key::Space if m == ALT_CMD => "macOS opens a Finder search with it",
        Key::Space if m == CTRL || m == (true, true, false, false) => "macOS switches input sources with it",
        Key::Space if m == CTRL_CMD => "macOS opens the emoji picker with it",
        Key::Tab | Key::Char('`') if m == CMD || m == SHIFT_CMD => "macOS switches apps and windows with it",
        Key::Escape if m == ALT_CMD => "macOS opens Force Quit with it",
        Key::Char('q') if m == CTRL_CMD => "macOS locks the screen with it",
        Key::Char('q') if m == SHIFT_CMD || m == (false, true, true, true) => "macOS logs out with it",
        Key::Char('h' | 'm' | 'w') if m == CMD || m == ALT_CMD => "macOS hides, minimises and closes windows with it",
        Key::Char('q' | ',') if m == CMD => "every app quits or opens its settings with it",
        Key::Char('d') if m == ALT_CMD => "macOS shows and hides the Dock with it",
        Key::Char('f') if m == CTRL_CMD => "apps go full screen with it",
        Key::Char('3' | '4' | '5' | '6') if m == SHIFT_CMD || m == (true, false, true, true) => "macOS takes screenshots with it",
        Key::Up | Key::Down | Key::Left | Key::Right if m == CTRL => "macOS opens Mission Control and switches desktops with it",
        Key::Char('1'..='9') if m == CTRL => "macOS switches desktops with it",
        Key::F(3 | 11) if m == NONE => "macOS opens Mission Control or shows the desktop with it",
        Key::F(5) if m == CMD || m == ALT_CMD => "macOS turns on VoiceOver and other accessibility options with it",
        Key::Char('8' | '=' | '-') if m == ALT_CMD => "macOS zooms the screen with it",
        Key::Char('8') if m == (true, true, false, true) => "macOS inverts colours with it",
        Key::Char('c' | 'v' | 'x' | 'z' | 'a' | 's' | 'f' | 'n' | 'o' | 'p' | 't' | 'r') if m == CMD => "nearly every app uses it",
        Key::Char('z') if m == SHIFT_CMD => "nearly every app uses it",
        _ => return None,
    })
}

/// Windows's own shortcuts. Every Windows-key combination counts: the
/// shell keeps most of them, and takes more with each release.
pub fn windows_reserved(hk: &Hotkey) -> Option<&'static str> {
    let ctrl_only = hk.ctrl && !hk.alt && !hk.shift;
    Some(match hk.key {
        _ if hk.cmd => "Windows keeps Windows-key shortcuts for itself",
        Key::Tab | Key::Escape | Key::Space | Key::F(4) if hk.alt && !hk.ctrl => "Windows switches and closes windows with it",
        Key::Escape if hk.ctrl => "Windows opens Start or Task Manager with it",
        Key::Delete if hk.ctrl && hk.alt => "Windows keeps it for the security screen",
        Key::Tab if hk.ctrl && hk.alt => "Windows switches windows with it",
        Key::Char('c' | 'v' | 'x' | 'z' | 'y' | 'a' | 's' | 'f' | 'n' | 'o' | 'p' | 't' | 'w') if ctrl_only => "nearly every app uses it",
        _ => return None,
    })
}

/// Linux desktops: GNOME and KDE keep the Super key, and both switch and
/// close windows the way Windows does.
pub fn linux_reserved(hk: &Hotkey) -> Option<&'static str> {
    let ctrl_only = hk.ctrl && !hk.alt && !hk.shift;
    Some(match hk.key {
        _ if hk.cmd => "the desktop keeps Super-key shortcuts for itself",
        Key::Tab | Key::Escape | Key::Space | Key::F(4) if hk.alt && !hk.ctrl => "the desktop switches and closes windows with it",
        Key::Delete if hk.ctrl && hk.alt => "the desktop keeps it for logging out",
        Key::Char('c' | 'v' | 'x' | 'z' | 'a' | 's' | 'f' | 'n' | 'o' | 'p' | 't' | 'w' | 'q') if ctrl_only => "nearly every app uses it",
        _ => return None,
    })
}

impl Hotkey {
    /// The settings-file form, e.g. `ctrl+alt+cmd+comma` (the inverse of
    /// [`parse_hotkey`]).
    pub fn spec(&self) -> String {
        let mut parts: Vec<String> = [(self.ctrl, "ctrl"), (self.alt, "alt"), (self.shift, "shift"), (self.cmd, crate::platform::CMD_MODIFIER)]
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, n)| n.to_string())
            .collect();
        parts.push(match self.key {
            Key::Char(',') => "comma".into(),
            Key::Char('.') => "period".into(),
            Key::Char('-') => "minus".into(),
            Key::Char('=') => "equal".into(),
            Key::Char('/') => "slash".into(),
            Key::Char(c) => c.to_string(),
            Key::F(n) => format!("f{n}"),
            Key::Space => "space".into(),
            Key::Tab => "tab".into(),
            Key::Return => "return".into(),
            Key::Escape => "escape".into(),
            Key::Delete => "delete".into(),
            Key::Left => "left".into(),
            Key::Right => "right".into(),
            Key::Up => "up".into(),
            Key::Down => "down".into(),
        });
        parts.join("+")
    }
}

#[cfg(target_os = "macos")]
impl fmt::Display for Hotkey {
    /// macOS-style symbols, e.g. ⌃⌥⌘F.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, sym) in [(self.ctrl, "⌃"), (self.alt, "⌥"), (self.shift, "⇧"), (self.cmd, "⌘")] {
            if on {
                f.write_str(sym)?;
            }
        }
        match self.key {
            Key::Char(c) => write!(f, "{}", c.to_ascii_uppercase()),
            Key::F(n) => write!(f, "F{n}"),
            Key::Space => f.write_str("Space"),
            Key::Tab => f.write_str("⇥"),
            Key::Return => f.write_str("↩"),
            Key::Escape => f.write_str("⎋"),
            Key::Delete => f.write_str("⌫"),
            Key::Left => f.write_str("←"),
            Key::Right => f.write_str("→"),
            Key::Up => f.write_str("↑"),
            Key::Down => f.write_str("↓"),
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl fmt::Display for Hotkey {
    /// Windows-style names, e.g. Ctrl+Alt+Shift+F (Linux desktops write
    /// shortcuts the same way, with Super for the Windows key).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cmd = if cfg!(windows) { "Win+" } else { "Super+" };
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+"), (self.cmd, cmd)] {
            if on {
                f.write_str(name)?;
            }
        }
        match self.key {
            Key::Char(c) => write!(f, "{}", c.to_ascii_uppercase()),
            Key::F(n) => write!(f, "F{n}"),
            Key::Space => f.write_str("Space"),
            Key::Tab => f.write_str("Tab"),
            Key::Return => f.write_str("Enter"),
            Key::Escape => f.write_str("Esc"),
            Key::Delete => f.write_str("Backspace"),
            Key::Left => f.write_str("Left"),
            Key::Right => f.write_str("Right"),
            Key::Up => f.write_str("Up"),
            Key::Down => f.write_str("Down"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_and_aliases() {
        let hk = parse_hotkey("ctrl+alt+cmd+f").unwrap().unwrap();
        assert!(hk.ctrl && hk.alt && hk.cmd && !hk.shift);
        assert_eq!(hk.key, Key::Char('f'));
        #[cfg(target_os = "macos")]
        assert_eq!(hk.to_string(), "⌃⌥⌘F");
        #[cfg(windows)]
        assert_eq!(hk.to_string(), "Ctrl+Alt+Win+F");
        #[cfg(not(any(target_os = "macos", windows)))]
        assert_eq!(hk.to_string(), "Ctrl+Alt+Super+F");
        assert_eq!(parse_hotkey("Control + Option + Command + comma").unwrap().unwrap().key, Key::Char(','));
        assert_eq!(parse_hotkey("f13").unwrap().unwrap().key, Key::F(13));
    }

    #[test]
    fn knows_the_systems_own_shortcuts_on_every_platform() {
        let key = |text: &str| parse_hotkey(text).unwrap().unwrap();
        // macOS: by exact modifiers. Focal's own style of shortcut is free.
        for taken in ["cmd+space", "cmd+tab", "shift+cmd+4", "ctrl+left", "cmd+h", "alt+cmd+h", "ctrl+cmd+q", "alt+cmd+escape", "f11"] {
            assert!(mac_reserved(&key(taken)).is_some(), "{taken}");
        }
        for free in ["ctrl+alt+cmd+h", "ctrl+alt+cmd+1", "ctrl+alt+shift+1", "f13"] {
            assert!(mac_reserved(&key(free)).is_none(), "{free}");
        }
        // Windows and Linux: every Windows (Super) key shortcut, and the
        // ones that switch and close windows.
        for taken in ["win+d", "ctrl+alt+win+1", "alt+tab", "alt+f4", "ctrl+escape", "ctrl+alt+delete", "ctrl+c"] {
            assert!(windows_reserved(&key(taken)).is_some(), "{taken}");
        }
        for taken in ["super+l", "ctrl+alt+super+1", "alt+tab", "alt+f4", "ctrl+alt+delete", "ctrl+q"] {
            assert!(linux_reserved(&key(taken)).is_some(), "{taken}");
        }
        for free in ["ctrl+alt+shift+1", "ctrl+alt+shift+h", "ctrl+alt+r", "f13"] {
            assert!(windows_reserved(&key(free)).is_none() && linux_reserved(&key(free)).is_none(), "{free}");
        }
    }

    #[test]
    fn spec_round_trips() {
        for text in ["ctrl+alt+cmd+f", "ctrl+alt+cmd+comma", "shift+cmd+f13", "alt+cmd+space", "ctrl+cmd+;"] {
            let hk = parse_hotkey(text).unwrap().unwrap();
            assert_eq!(parse_hotkey(&hk.spec()).unwrap(), Some(hk), "{text}");
        }
    }

    #[test]
    fn win_is_cmd() {
        assert_eq!(parse_hotkey("ctrl+win+f"), parse_hotkey("ctrl+cmd+f"));
        assert_eq!(parse_hotkey("ctrl+super+f"), parse_hotkey("ctrl+cmd+f"));
        let spec = parse_hotkey("ctrl+cmd+f").unwrap().unwrap().spec();
        assert_eq!(spec, format!("ctrl+{}+f", crate::platform::CMD_MODIFIER));
    }

    #[test]
    fn defaults_parse() {
        for text in crate::platform::DEFAULT_HOTKEYS {
            assert!(parse_hotkey(text).unwrap().is_some(), "{text}");
        }
    }

    #[test]
    fn empty_or_none_disables() {
        assert_eq!(parse_hotkey(""), Ok(None));
        assert_eq!(parse_hotkey("none"), Ok(None));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_hotkey("ctrl+alt+hyper+f").is_err());
        assert!(parse_hotkey("ctrl+alt+ff").is_err());
        assert!(parse_hotkey("shift+a").is_err(), "plain typing keys need a real modifier");
        assert!(parse_hotkey("f21").is_err());
    }
}
