//! Global hotkeys as written in the settings file (ADR-011): `ctrl+alt+cmd+f`.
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
    /// Command on macOS, the Windows key on Windows.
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
        return Err(format!("{text:?} needs ctrl, alt or cmd (only F-keys may go without)"));
    }
    Ok(Some(hk))
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_and_aliases() {
        let hk = parse_hotkey("ctrl+alt+cmd+f").unwrap().unwrap();
        assert!(hk.ctrl && hk.alt && hk.cmd && !hk.shift);
        assert_eq!(hk.key, Key::Char('f'));
        assert_eq!(hk.to_string(), "⌃⌥⌘F");
        assert_eq!(parse_hotkey("Control + Option + Command + comma").unwrap().unwrap().key, Key::Char(','));
        assert_eq!(parse_hotkey("f13").unwrap().unwrap().key, Key::F(13));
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
