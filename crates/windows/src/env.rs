//! System display preferences (ADR-032) and the accent colour.

use focal_core::color::Rgb;
use focal_core::plan::Environment;
use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};

pub struct Preferences {
    ui: Option<UISettings>,
}

fn rgb(c: Color) -> Rgb {
    Rgb { r: f64::from(c.R) / 255.0, g: f64::from(c.G) / 255.0, b: f64::from(c.B) / 255.0 }
}

impl Preferences {
    pub fn new() -> Self {
        let ui = UISettings::new().inspect_err(|e| log::warn!("UISettings unavailable: {e}")).ok();
        Self { ui }
    }

    pub fn environment(&self) -> Environment {
        let effects = self.ui.as_ref().and_then(|u| u.AdvancedEffectsEnabled().ok()).unwrap_or(true);
        // Dark mode: the app background colour is dark.
        let dark = self
            .ui
            .as_ref()
            .and_then(|u| u.GetColorValue(UIColorType::Background).ok())
            .is_some_and(|c| u32::from(c.R) + u32::from(c.G) + u32::from(c.B) < 3 * 128);
        Environment { dark, reduce_transparency: !effects, increase_contrast: high_contrast() }
    }

    /// The user's accent colour (Settings › Personalisation › Colours).
    pub fn accent(&self) -> Rgb {
        self.ui
            .as_ref()
            .and_then(|u| u.GetColorValue(UIColorType::Accent).ok())
            .map(rgb)
            .unwrap_or(Rgb { r: 0.0, g: 0.47, b: 0.84 })
    }
}

/// Whether Windows' animation effects are on (Settings › Accessibility ›
/// Visual effects): off is Windows' Reduce Motion.
pub fn animations_enabled() -> bool {
    let mut animate = windows::core::BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut animate).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    read.is_err() || animate.as_bool()
}

fn high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    ok.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}
