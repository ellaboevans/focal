//! Whether Focal's blur shows in screenshots, screen recordings and shared
//! screens (ADR-027). By default it does, like any window. With
//! `displays.show_in_captures` off, the adapter marks the windows of the
//! focus effect as not to be captured, so the blur is for the person at
//! the computer only, and a viewer sees the screen without it.
//!
//! That setting gives way whenever the blur is there to keep something
//! from being seen ([`shown`]): then a capture must show what the screen
//! shows. The rule is here, in one place, so no adapter can get the
//! precedence wrong.
//!
//! It covers the windows of the focus effect: the blur's overlays (with
//! their tint and texture), the app strip, and Guest Lock's click
//! catchers and Dock veil. Hidden parts (`hidden`) are not part of it:
//! they are a privacy setting, and are always captured.
//!
//! macOS only so far (`NSWindow.sharingType`); how far capture tools
//! honour it is recorded in ADR-027.

use crate::settings::Settings;

/// The states in which the blur hides something from whoever is looking,
/// and so is captured whatever the setting says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Privacy {
    /// Presenter Mode is on (`presenter`): it exists to make a shared
    /// screen safe, so its blur must be in the share.
    pub presenting: bool,
    /// The privacy curtain is up (ADR-040): "Hide Everything" hides it
    /// from a recording too.
    pub curtain: bool,
    /// A guest lock is on (ADR-038): a screenshot taken by the guest must
    /// not show what the lock covers.
    pub locked: bool,
}

impl Privacy {
    /// Whether any of them is on.
    pub fn any(&self) -> bool {
        self.presenting || self.curtain || self.locked
    }
}

/// Whether the focus effect's windows show in captures now: the setting
/// says so, or the blur is hiding something (`privacy`), which always
/// wins.
pub fn shown(settings: &Settings, privacy: Privacy) -> bool {
    settings.displays.show_in_captures || privacy.any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(show: bool) -> Settings {
        let mut s = Settings::default();
        s.displays.show_in_captures = show;
        s
    }

    #[test]
    fn the_blur_is_captured_by_default() {
        assert!(Settings::default().displays.show_in_captures);
        assert!(shown(&Settings::default(), Privacy::default()));
    }

    #[test]
    fn the_setting_keeps_the_blur_out_of_captures() {
        assert!(!shown(&settings(false), Privacy::default()));
        assert!(shown(&settings(true), Privacy::default()));
    }

    #[test]
    fn presenter_mode_is_always_captured_whatever_the_setting_says() {
        let presenting = Privacy { presenting: true, ..Default::default() };
        assert!(shown(&settings(false), presenting));
        assert!(shown(&settings(true), presenting));
    }

    #[test]
    fn every_privacy_state_wins_over_the_setting() {
        // Each on its own, and every mix of them, with the setting on or
        // off: only "setting off, nothing to hide" leaves the blur out.
        for bits in 0..8u8 {
            let privacy = Privacy { presenting: bits & 1 != 0, curtain: bits & 2 != 0, locked: bits & 4 != 0 };
            for show in [false, true] {
                assert_eq!(shown(&settings(show), privacy), show || bits != 0, "show {show}, {privacy:?}");
            }
        }
    }
}
