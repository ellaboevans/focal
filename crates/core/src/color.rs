//! Tint colours (ADR-014): the system accent, a named preset, or `#rrggbb`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Self {
            r: ((v >> 16) & 0xff) as f64 / 255.0,
            g: ((v >> 8) & 0xff) as f64 / 255.0,
            b: (v & 0xff) as f64 / 255.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TintColor {
    /// Resolved by the platform (it can change at run time).
    Accent,
    Rgb(Rgb),
}

pub const PRESETS: [(&str, u32); 9] = [
    ("blue", 0x0A84FF),
    ("purple", 0xBF5AF2),
    ("pink", 0xFF375F),
    ("red", 0xFF453A),
    ("orange", 0xFF9F0A),
    ("yellow", 0xFFD60A),
    ("green", 0x30D158),
    ("graphite", 0x8E8E93),
    ("black", 0x000000),
];

/// `accent`, a preset name, or `#rrggbb` (case-insensitive).
pub fn parse_tint(text: &str) -> Result<TintColor, String> {
    let t = text.trim().to_ascii_lowercase();
    if t == "accent" {
        return Ok(TintColor::Accent);
    }
    if let Some((_, v)) = PRESETS.iter().find(|(name, _)| *name == t) {
        return Ok(TintColor::Rgb(Rgb::hex(*v)));
    }
    if let Some(hex) = t.strip_prefix('#')
        && hex.len() == 6
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return Ok(TintColor::Rgb(Rgb::hex(v)));
    }
    let names: Vec<&str> = PRESETS.iter().map(|(n, _)| *n).collect();
    Err(format!("unknown tint {text:?}: use \"accent\", {}, or \"#rrggbb\"", names.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_form() {
        assert_eq!(parse_tint("accent"), Ok(TintColor::Accent));
        assert_eq!(parse_tint(" Black "), Ok(TintColor::Rgb(Rgb { r: 0.0, g: 0.0, b: 0.0 })));
        assert_eq!(parse_tint("#FF0000"), Ok(TintColor::Rgb(Rgb { r: 1.0, g: 0.0, b: 0.0 })));
        assert!(parse_tint("#ff00").is_err());
        assert!(parse_tint("teal").is_err());
    }
}
