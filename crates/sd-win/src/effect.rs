//! A Direct2D Gaussian blur exposed as a composition graphics effect.
//!
//! Windows.UI.Composition accepts any object that implements
//! `IGraphicsEffect` plus `IGraphicsEffectD2D1Interop`; the latter tells the
//! compositor which Direct2D effect to run and with which properties. This is
//! the same contract Win2D fulfils, implemented here for the one effect we need.

use std::sync::Mutex;

use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::UI::Composition::CompositionEffectSourceParameter;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT, IGraphicsEffectD2D1Interop,
    IGraphicsEffectD2D1Interop_Impl,
};
use windows_core::{GUID, HSTRING, Interface, PCWSTR, implement};

/// CLSID_D2D1GaussianBlur.
const CLSID_GAUSSIAN_BLUR: GUID = GUID::from_u128(0x1feb6d69_2fe6_4ac9_8c58_1d7f93e7a6a5);
/// D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED.
const OPTIMIZATION_BALANCED: u32 = 1;
/// D2D1_BORDER_MODE_HARD: no fade-out at the edges of the sampled area.
const BORDER_MODE_HARD: u32 = 1;

/// Name of the source parameter the effect brush must be given.
pub const SOURCE_NAME: &str = "Backdrop";

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
#[derive(Debug)]
pub struct GaussianBlur {
    name: Mutex<HSTRING>,
    amount: f32,
    source: IGraphicsEffectSource,
}

impl GaussianBlur {
    /// Blur of `amount` DIPs over the source parameter named [`SOURCE_NAME`].
    pub fn create(amount: f32) -> windows::core::Result<IGraphicsEffect> {
        let source = CompositionEffectSourceParameter::Create(&HSTRING::from(SOURCE_NAME))?.cast()?;
        let effect = GaussianBlur {
            name: Mutex::new(HSTRING::from("Blur")),
            amount: amount.max(0.0),
            source,
        };
        Ok(effect.into())
    }
}

impl IGraphicsEffect_Impl for GaussianBlur_Impl {
    fn Name(&self) -> windows::core::Result<HSTRING> {
        Ok(self.name.lock().map(|n| n.clone()).unwrap_or_default())
    }

    fn SetName(&self, name: &HSTRING) -> windows::core::Result<()> {
        if let Ok(mut n) = self.name.lock() {
            *n = name.clone();
        }
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for GaussianBlur_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for GaussianBlur_Impl {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(CLSID_GAUSSIAN_BLUR)
    }

    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> windows::core::Result<()> {
        if name.is_null() || index.is_null() || mapping.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: checked non-null above; the compositor passes a
        // NUL-terminated string.
        let name = unsafe { name.to_string() }.map_err(|_| windows::core::Error::from(E_INVALIDARG))?;
        let i = match name.as_str() {
            "BlurAmount" => 0,
            "Optimization" => 1,
            "BorderMode" => 2,
            _ => return Err(E_INVALIDARG.into()),
        };
        // SAFETY: both out-pointers were checked non-null and are owned by
        // the caller for the duration of the call.
        unsafe {
            *index = i;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        Ok(3)
    }

    fn GetProperty(&self, index: u32) -> windows::core::Result<IPropertyValue> {
        let value = match index {
            0 => PropertyValue::CreateSingle(self.amount)?,
            1 => PropertyValue::CreateUInt32(OPTIMIZATION_BALANCED)?,
            2 => PropertyValue::CreateUInt32(BORDER_MODE_HARD)?,
            _ => return Err(E_INVALIDARG.into()),
        };
        value.cast()
    }

    fn GetSource(&self, index: u32) -> windows::core::Result<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_INVALIDARG.into())
        }
    }

    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }
}
