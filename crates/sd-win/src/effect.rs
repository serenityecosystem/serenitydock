//! Direct2D effects exposed as composition graphics effects.
//!
//! Windows.UI.Composition accepts any object that implements
//! `IGraphicsEffect` plus `IGraphicsEffectD2D1Interop`; the latter tells the
//! compositor which Direct2D effect to run and with which properties. This is
//! the same contract Win2D fulfils, implemented here for the one effect we
//! need: a Gaussian blur (the Glass backdrop).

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

#[derive(Debug, Clone)]
enum Prop {
    F32(f32),
    U32(u32),
}

/// One Direct2D effect node: its class, its properties by name, and its
/// inputs (the backdrop parameter or another node).
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
#[derive(Debug)]
struct D2dEffect {
    name: Mutex<HSTRING>,
    clsid: GUID,
    props: Vec<(&'static str, Prop)>,
    sources: Vec<IGraphicsEffectSource>,
}

fn node(
    name: &str,
    clsid: GUID,
    props: Vec<(&'static str, Prop)>,
    source: IGraphicsEffectSource,
) -> IGraphicsEffect {
    D2dEffect {
        name: Mutex::new(HSTRING::from(name)),
        clsid,
        props,
        sources: vec![source],
    }
    .into()
}

fn backdrop() -> windows::core::Result<IGraphicsEffectSource> {
    CompositionEffectSourceParameter::Create(&HSTRING::from(SOURCE_NAME))?.cast()
}

fn blur_node(amount: f32, source: IGraphicsEffectSource) -> IGraphicsEffect {
    node(
        "Blur",
        CLSID_GAUSSIAN_BLUR,
        vec![
            ("BlurAmount", Prop::F32(amount.max(0.0))),
            ("Optimization", Prop::U32(OPTIMIZATION_BALANCED)),
            ("BorderMode", Prop::U32(BORDER_MODE_HARD)),
        ],
        source,
    )
}

/// Blur of `amount` DIPs over the source parameter named [`SOURCE_NAME`].
pub fn gaussian_blur(amount: f32) -> windows::core::Result<IGraphicsEffect> {
    Ok(blur_node(amount, backdrop()?))
}

impl IGraphicsEffect_Impl for D2dEffect_Impl {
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

impl IGraphicsEffectSource_Impl for D2dEffect_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for D2dEffect_Impl {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(self.clsid)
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
        let i = self
            .props
            .iter()
            .position(|(n, _)| *n == name)
            .ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
        // SAFETY: both out-pointers were checked non-null and are owned by
        // the caller for the duration of the call.
        unsafe {
            *index = i as u32;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        Ok(self.props.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> windows::core::Result<IPropertyValue> {
        let (_, prop) = self
            .props
            .get(index as usize)
            .ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
        let value = match prop {
            Prop::F32(v) => PropertyValue::CreateSingle(*v)?,
            Prop::U32(v) => PropertyValue::CreateUInt32(*v)?,
        };
        value.cast()
    }

    fn GetSource(&self, index: u32) -> windows::core::Result<IGraphicsEffectSource> {
        self.sources
            .get(index as usize)
            .cloned()
            .ok_or_else(|| E_INVALIDARG.into())
    }

    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(self.sources.len() as u32)
    }
}
