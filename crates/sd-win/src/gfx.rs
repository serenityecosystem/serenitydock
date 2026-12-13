//! Small Direct2D drawing helpers used by the bar and the notch.

use sd_core::geometry::Rect;
use sd_core::style::Rgba;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
    ID2D1DeviceContext, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Vector2;

use crate::shell::IconPixels;
use crate::text::color;

fn rect_f(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x as f32,
        top: r.y as f32,
        right: r.right() as f32,
        bottom: r.bottom() as f32,
    }
}

pub fn fill_rounded(dc: &ID2D1DeviceContext, r: Rect, radius: f32, c: Rgba) {
    // SAFETY: `dc` is inside BeginDraw/EndDraw (see comp::Surface::draw);
    // the brush is released at the end of the block.
    unsafe {
        let Ok(brush) = dc.CreateSolidColorBrush(&color(c), None) else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: rect_f(r),
            radiusX: radius,
            radiusY: radius,
        };
        dc.FillRoundedRectangle(&rr, &brush);
    }
}

pub fn fill_circle(dc: &ID2D1DeviceContext, cx: f32, cy: f32, radius: f32, c: Rgba) {
    // SAFETY: as above.
    unsafe {
        let Ok(brush) = dc.CreateSolidColorBrush(&color(c), None) else {
            return;
        };
        let e = D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: radius,
            radiusY: radius,
        };
        dc.FillEllipse(&e, &brush);
    }
}

/// Draw `icon` scaled into `r`.
pub fn draw_icon(dc: &ID2D1DeviceContext, icon: &IconPixels, r: Rect, opacity: f32) {
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let size = D2D_SIZE_U {
        width: icon.width,
        height: icon.height,
    };
    if icon.bgra.len() < (icon.width * icon.height * 4) as usize {
        return;
    }
    // The render-target versions take the simpler bitmap properties.
    let rt: &ID2D1RenderTarget = dc;
    // SAFETY: `icon.bgra` holds width*height*4 bytes (checked above) with the
    // pitch given; the bitmap is released at the end of the block.
    unsafe {
        let Ok(bitmap) = rt.CreateBitmap(size, Some(icon.bgra.as_ptr().cast()), icon.width * 4, &props)
        else {
            return;
        };
        rt.DrawBitmap(
            &bitmap,
            Some(&rect_f(r)),
            opacity.clamp(0.0, 1.0),
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );
    }
}
