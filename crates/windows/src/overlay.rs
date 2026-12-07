//! The overlay windows (spike S6): click-through, never activated, drawn
//! only by the compositor. Each shows the host backdrop (the desktop behind
//! it, blurred by the system) through our own effects: extra Gaussian blur
//! and saturation. A tint layer goes on top. Each display has two, which
//! crossfade when the window to keep sharp changes (`focal_core::fade`).

use std::cell::Cell;

use focal_core::color::{Rgb, TintColor};
use focal_core::{EffectParams, Fader};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionEffectBrush, CompositionEffectSourceParameter, Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{COLORREF, E_ACCESSDENIED, ERROR_INVALID_WINDOW_HANDLE, HINSTANCE, HWND};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

use crate::displays::Screen;
use crate::effect::{Effect, GAUSSIAN_BLUR, Prop, SATURATION, Value};
use crate::windowlist;

/// Our blur on top of the system's: the core's radius (0.5–80 pt) as a
/// Direct2D standard deviation. The system blur is the floor (spike S6).
const STDDEV_PER_RADIUS: f64 = 0.5;

pub const CLASS: PCWSTR = w!("FocalOverlay");

/// The backdrop's effect graph: host backdrop → extra blur → saturation,
/// both animatable so changes need no rebuild.
fn effect_brush(c: &Compositor) -> Result<CompositionEffectBrush> {
    let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(&HSTRING::from("backdrop"))?.cast()?;
    let blur = Effect::create(
        "Blur",
        GAUSSIAN_BLUR,
        vec![
            Prop { name: "BlurAmount", value: Value::F32(0.0) },
            // Speed over quality, and a hard border: no dark rim at the edges.
            Prop { name: "Optimization", value: Value::U32(1) },
            Prop { name: "BorderMode", value: Value::U32(1) },
        ],
        vec![source],
    );
    let saturation = Effect::create("Saturation", SATURATION, vec![Prop { name: "Saturation", value: Value::F32(1.0) }], vec![blur.cast()?]);
    let animatable: windows_collections::IIterable<HSTRING> =
        vec![HSTRING::from("Blur.BlurAmount"), HSTRING::from("Saturation.Saturation")].into();
    c.CreateEffectFactoryWithProperties(&saturation, &animatable)?.CreateBrush()
}

/// What `set_effect` last applied, to skip repeats.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    blur: f32,
    saturation: f32,
    blur_free: bool,
    tint: (u8, u8, u8, u8),
}

pub enum Placed {
    Already,
    Moved,
    /// Windows refused: the window is elevated (UIPI).
    Denied,
}

pub struct Overlay {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    backdrop: SpriteVisual,
    effect: CompositionEffectBrush,
    tint: CompositionColorBrush,
    look: Cell<Option<Look>>,
    level: Cell<f32>,
    denied: Cell<bool>,
}

impl Overlay {
    pub fn new(c: &Compositor, instance: HINSTANCE, screen: &Screen) -> Result<Self> {
        let r = screen.rect;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                w!("Focal overlay"),
                WS_POPUP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        // A layered window shows nothing until it has attributes; clicks
        // pass through only when it is layered (spike S6).
        unsafe {
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let on: i32 = 1;
            DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const i32 as *const _, size_of::<i32>() as u32)?;
        }
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let full = Vector2 { X: 1.0, Y: 1.0 };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(full)?;
        root.SetOpacity(0.0)?;
        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetRelativeSizeAdjustment(full)?;
        let effect = effect_brush(c)?;
        effect.SetSourceParameter(&HSTRING::from("backdrop"), &c.CreateHostBackdropBrush()?)?;
        backdrop.SetBrush(&effect)?;
        let tint_visual = c.CreateSpriteVisual()?;
        tint_visual.SetRelativeSizeAdjustment(full)?;
        let tint = c.CreateColorBrushWithColor(Color { A: 0, R: 0, G: 0, B: 0 })?;
        tint_visual.SetBrush(&tint)?;
        root.Children()?.InsertAtTop(&backdrop)?;
        root.Children()?.InsertAtTop(&tint_visual)?;
        target.SetRoot(&root)?;
        Ok(Self {
            hwnd,
            _target: target,
            root,
            backdrop,
            effect,
            tint,
            look: Cell::new(None),
            level: Cell::new(0.0),
            denied: Cell::new(false),
        })
    }

    pub fn set_effect(&self, e: &EffectParams, accent: Rgb) {
        let color = match e.tint {
            TintColor::Accent => accent,
            TintColor::Rgb(c) => c,
        };
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let look = Look {
            blur: (e.blur_radius * STDDEV_PER_RADIUS) as f32,
            saturation: (1.0 - e.desaturate).clamp(0.0, 1.0) as f32,
            blur_free: e.blur_free,
            tint: (byte(e.tint_alpha), byte(color.r), byte(color.g), byte(color.b)),
        };
        if self.look.get() == Some(look) {
            return;
        }
        self.look.set(Some(look));
        let applied = (|| -> Result<()> {
            let props = self.effect.Properties()?;
            props.InsertScalar(&HSTRING::from("Blur.BlurAmount"), look.blur)?;
            props.InsertScalar(&HSTRING::from("Saturation.Saturation"), look.saturation)?;
            // Blur-free: no backdrop, only the tint. (The host backdrop
            // comes blurred, so there is no sharp-but-grey on Windows.)
            self.backdrop.SetIsVisible(!look.blur_free)?;
            let (a, r, g, b) = look.tint;
            self.tint.SetColor(Color { A: a, R: r, G: g, B: b })
        })();
        if let Err(e) = applied {
            log::warn!("overlay effect not applied: {e}");
        }
    }

    /// The whole overlay's opacity, 0–1.
    pub fn set_alpha(&self, alpha: f64) {
        let alpha = alpha.clamp(0.0, 1.0) as f32;
        if self.level.get() != alpha {
            self.level.set(alpha);
            let _ = self.root.SetOpacity(alpha);
        }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) }.as_bool()
    }

    /// Order directly below window `below`, or just above the desktop
    /// when `None`. Showing a hidden window raises it to the top, so it is
    /// shown first and then placed (spike S5).
    pub fn place(&self, below: Option<u64>) -> Placed {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let after = match below {
            Some(id) => {
                let target = HWND(id as *mut _);
                if windowlist::elevated(target) {
                    return self.refused(target);
                }
                target
            }
            None => match unsafe { FindWindowW(w!("Progman"), None) } {
                Ok(desktop) => match unsafe { GetWindow(desktop, GW_HWNDPREV) } {
                    Ok(above) if !above.is_invalid() => above,
                    _ => HWND_BOTTOM,
                },
                Err(_) => HWND_BOTTOM,
            },
        };
        unsafe {
            if !self.is_visible() {
                let _ = ShowWindow(self.hwnd, SW_SHOWNA);
            } else if after == self.hwnd || GetWindow(self.hwnd, GW_HWNDPREV).ok() == Some(after) {
                return Placed::Already;
            }
            match SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, flags) {
                Ok(()) => {
                    if self.denied.replace(false) {
                        log::info!("blur back: the window in front can be blurred around again");
                    }
                    Placed::Moved
                }
                Err(e) if e.code() == E_ACCESSDENIED => self.refused(after),
                // The window closed since the last look; the next one
                // places the overlay again.
                Err(e) if e.code() == ERROR_INVALID_WINDOW_HANDLE.to_hresult() => {
                    log::debug!("overlay placement skipped: the window closed");
                    Placed::Already
                }
                Err(e) => {
                    log::warn!("overlay placement failed: {e}");
                    Placed::Moved
                }
            }
        }
    }

    fn refused(&self, target: HWND) -> Placed {
        self.hide();
        if !self.denied.replace(true) {
            let name = windowlist::exe_name(windowlist::pid_of(target)).unwrap_or_else(|| "it".into());
            log::info!("blur paused: {name} runs as administrator, so Focal can't place the blur behind it");
        }
        Placed::Denied
    }

    pub fn hide(&self) {
        if self.is_visible() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// A display's two overlay windows and the fades between them.
pub struct DisplayOverlays {
    pub display: u32,
    slots: [Overlay; 2],
    pub fader: Fader,
}

impl DisplayOverlays {
    pub fn new(c: &Compositor, instance: HINSTANCE, screen: &Screen) -> Result<Self> {
        Ok(Self { display: screen.id, slots: [Overlay::new(c, instance, screen)?, Overlay::new(c, instance, screen)?], fader: Fader::new() })
    }

    pub fn hwnds(&self) -> [HWND; 2] {
        [self.slots[0].hwnd, self.slots[1].hwnd]
    }

    /// Draw the fader's state at `now`. `reorder`: also put the tracking
    /// slot back below its window if the order changed (after an
    /// observation). Returns whether a window moved.
    pub fn draw(&self, now: f64, effect: &EffectParams, accent: Rgb, reorder: bool) -> bool {
        let mut moved = false;
        for (o, v) in self.slots.iter().zip(self.fader.view(now)) {
            if v.level <= 0.0 {
                o.hide();
                o.set_alpha(0.0);
                continue;
            }
            o.set_effect(effect, accent);
            o.set_alpha(v.level * effect.opacity);
            if !o.is_visible() || (reorder && v.tracks) {
                moved |= matches!(o.place(v.below), Placed::Moved);
            }
        }
        moved
    }

    pub fn close(&self) {
        for o in &self.slots {
            o.close();
        }
    }
}
