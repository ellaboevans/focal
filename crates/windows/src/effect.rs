//! A minimal Direct2D effect description for Windows.UI.Composition (what
//! Win2D's effect classes provide in C#): the effect's CLSID, its
//! properties by index, and its sources. The compositor reads it through
//! `IGraphicsEffectD2D1Interop` when it compiles an effect factory (spike S6).

use std::cell::RefCell;

use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl};
use windows::Win32::Foundation::{E_BOUNDS, E_INVALIDARG};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT, IGraphicsEffectD2D1Interop,
    IGraphicsEffectD2D1Interop_Impl,
};
use windows::core::*;

/// CLSID_D2D1GaussianBlur. Properties: 0 standard deviation (DIPs),
/// 1 optimization, 2 border mode.
pub const GAUSSIAN_BLUR: GUID = GUID::from_u128(0x1feb6d69_2fe6_4ac9_8c58_1d7f93e7a6a5);
/// CLSID_D2D1Saturation. Property 0: saturation 0 (grey) – 1 (unchanged).
pub const SATURATION: GUID = GUID::from_u128(0x5cb2d9cf_327d_459f_a0ce_40c0b2086bf7);
/// CLSID_D2D1ColorMatrix. Properties: 0 a 5×4 matrix, row by row (each
/// output channel is (r, g, b, a, 1) times its column), 1 alpha mode,
/// 2 clamp output. All three must be given, or the compositor fails with
/// E_BOUNDS asking for the missing ones.
pub const COLOR_MATRIX: GUID = GUID::from_u128(0x921f03d6_641c_47df_852d_b4bb6153ae11);
/// CLSID_D2D1AlphaMask. Sources: the image, then the mask (its alpha).
pub const ALPHA_MASK: GUID = GUID::from_u128(0xc80ecff0_3fd5_4f05_8328_c5d1724b4f0a);

#[derive(Clone, Copy)]
pub enum Value {
    F32(f32),
    U32(u32),
    Matrix([f32; 20]),
    Bool(bool),
}

/// A property, by D2D index (its position in the list). `name` is what
/// animation keys use: `"<effect name>.<name>"`.
pub struct Prop {
    pub name: &'static str,
    pub value: Value,
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub struct Effect {
    name: RefCell<HSTRING>,
    clsid: GUID,
    props: Vec<Prop>,
    sources: Vec<IGraphicsEffectSource>,
}

impl Effect {
    pub fn create(name: &str, clsid: GUID, props: Vec<Prop>, sources: Vec<IGraphicsEffectSource>) -> IGraphicsEffect {
        Effect { name: RefCell::new(HSTRING::from(name)), clsid, props, sources }.into()
    }
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.borrow().clone())
    }

    fn SetName(&self, name: &HSTRING) -> Result<()> {
        *self.name.borrow_mut() = name.clone();
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.clsid)
    }

    fn GetNamedPropertyMapping(&self, name: &PCWSTR, index: *mut u32, mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        let name = unsafe { name.to_string() }.map_err(|_| Error::from(E_INVALIDARG))?;
        let i = self.props.iter().position(|p| p.name.eq_ignore_ascii_case(&name)).ok_or(Error::from(E_INVALIDARG))?;
        unsafe {
            *index = i as u32;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.props.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        let p = self.props.get(index as usize).ok_or(Error::from(E_BOUNDS))?;
        let v = match p.value {
            Value::F32(f) => PropertyValue::CreateSingle(f)?,
            Value::U32(u) => PropertyValue::CreateUInt32(u)?,
            Value::Matrix(m) => PropertyValue::CreateSingleArray(&m)?,
            Value::Bool(b) => PropertyValue::CreateBoolean(b)?,
        };
        v.cast()
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(index as usize).cloned().ok_or(Error::from(E_BOUNDS))
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}
