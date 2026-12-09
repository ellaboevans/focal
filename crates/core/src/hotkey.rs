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
