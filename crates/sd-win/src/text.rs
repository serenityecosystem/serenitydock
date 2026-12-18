//! Text drawing with DirectWrite on a Direct2D context.

use sd_core::style::Rgba;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{D2D1_DRAW_TEXT_OPTIONS_NONE, ID2D1DeviceContext};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat,
};
use windows::core::PCWSTR;

use crate::wide;

pub use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat as TextFormat;

/// Windows 11 ships "Segoe UI Variable"; DirectWrite substitutes Segoe UI
/// on Windows 10 when the family is missing.
const FAMILY: &str = "Segoe UI Variable Text";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Leading,
    Center,
    Trailing,
}

#[derive(Debug)]
pub struct Text {
    factory: IDWriteFactory,
}

impl Text {
    pub fn new() -> windows::core::Result<Text> {
        // SAFETY: shared factory; no pointers.
        let factory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Text { factory })
    }

    /// A single-line format. `size` is in physical pixels (we draw at 96 DPI
    /// and scale sizes ourselves).
    pub fn format(&self, size: f32, weight: i32, align: Align) -> windows::core::Result<IDWriteTextFormat> {
        self.format_in(FAMILY, size, weight, align)
    }

    /// Size of `text` laid out with `format`, wrapped at `max_width` (DIPs
    /// equal pixels here). `None` when DirectWrite cannot lay it out.
    pub fn measure(&self, text: &str, format: &IDWriteTextFormat, max_width: f32) -> Option<(f32, f32)> {
        let units: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the layout is created and read here; it is a COM object
        // released on drop.
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&units, format, max_width.max(1.0), f32::MAX)
                .ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m).ok()?;
            Some((m.widthIncludingTrailingWhitespace, m.height))
        }
    }

    /// The system's icon font: "Segoe Fluent Icons" on Windows 11, "Segoe
    /// MDL2 Assets" on Windows 10 (same code points for what we use).
    pub fn icon_format(&self, size: f32) -> windows::core::Result<IDWriteTextFormat> {
        let family = if crate::os::build_number() >= 22000 {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        };
        self.format_in(family, size, 400, Align::Center)
    }

    fn format_in(
        &self,
        family: &str,
        size: f32,
        weight: i32,
        align: Align,
    ) -> windows::core::Result<IDWriteTextFormat> {
        let family = wide(family);
        let locale = wide("");
        // SAFETY: both strings are NUL-terminated and outlive the call.
        let format = unsafe {
            self.factory.CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size.max(1.0),
                PCWSTR(locale.as_ptr()),
            )?
        };
        let text_align: DWRITE_TEXT_ALIGNMENT = match align {
            Align::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        // SAFETY: setting enum properties on a format we own.
        unsafe {
            format.SetTextAlignment(text_align)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        }
        Ok(format)
    }
}

pub fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

/// Draw `text` inside `rect` (left, top, right, bottom). Errors are ignored:
/// a missing glyph is not worth failing a frame over.
pub fn draw(dc: &ID2D1DeviceContext, text: &str, format: &IDWriteTextFormat, rect: [f32; 4], c: Rgba) {
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: `dc` is inside BeginDraw/EndDraw (guaranteed by the caller,
    // see `comp::Surface::draw`); the brush lives until the end of the block.
    unsafe {
        let Ok(brush) = dc.CreateSolidColorBrush(&color(c), None) else {
            return;
        };
        let r = D2D_RECT_F {
            left: rect[0],
            top: rect[1],
            right: rect[2],
            bottom: rect[3],
        };
        dc.DrawText(
            &units,
            format,
            &r,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}
