//! Small Direct2D drawing helpers used by the bar and the notch.

use sd_core::geometry::Rect;
use sd_core::style::Rgba;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
    ID2D1DeviceContext, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Vector2;

use crate::shell::IconPixels;

use crate::text::color;
/// The Direct2D context the draw callbacks receive.
pub use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext as DeviceContext;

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

/// Outline of a rounded rectangle, `width` pixels wide, drawn inside `r`.
pub fn stroke_rounded(dc: &ID2D1DeviceContext, r: Rect, radius: f32, width: f32, c: Rgba) {
    let half = width / 2.0;
    // SAFETY: as for `fill_rounded`.
    unsafe {
        let Ok(brush) = dc.CreateSolidColorBrush(&color(c), None) else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: r.x as f32 + half,
                top: r.y as f32 + half,
                right: r.right() as f32 - half,
                bottom: r.bottom() as f32 - half,
            },
            radiusX: radius,
            radiusY: radius,
        };
        dc.DrawRoundedRectangle(&rr, &brush, width, None);
    }
}

/// An open line through `points`, `width` pixels wide with round ends.
pub fn polyline(dc: &ID2D1DeviceContext, points: &[(f32, f32)], width: f32, c: Rgba) {
    let v = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
    for pair in points.windows(2) {
        // SAFETY: inside BeginDraw/EndDraw; the brush lives for this call.
        unsafe {
            if let Ok(brush) = dc.CreateSolidColorBrush(&color(c), None) {
                dc.DrawLine(v(pair[0]), v(pair[1]), &brush, width, None);
            }
        }
    }
    // Round the joints and ends so a thin chevron does not look cut off.
    for p in points {
        fill_circle(dc, p.0, p.1, width / 2.0, c);
    }
}

/// A line graph through `points`, with the area under it down to `base_y`
/// filled in `fill`. Nothing is drawn for fewer than two points.
pub fn graph(
    dc: &ID2D1DeviceContext,
    points: &[(f32, f32)],
    base_y: f32,
    width: f32,
    line: Rgba,
    fill: Rgba,
) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    if points.len() < 2 {
        return;
    }
    let v = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
    let rest: Vec<Vector2> = points[1..].iter().map(|p| v(*p)).collect();
    // SAFETY: `dc` is inside BeginDraw/EndDraw. The geometries are built and
    // closed before use and, like the brushes, released at the end of the
    // block. Any failure just skips the graph for this frame.
    unsafe {
        let Ok(factory) = dc.GetFactory() else { return };
        let (Ok(area), Ok(stroke)) = (factory.CreatePathGeometry(), factory.CreatePathGeometry()) else {
            return;
        };
        let (Ok(area_sink), Ok(stroke_sink)) = (area.Open(), stroke.Open()) else {
            return;
        };
        area_sink.BeginFigure(v((first.0, base_y)), D2D1_FIGURE_BEGIN_FILLED);
        area_sink.AddLine(v(*first));
        area_sink.AddLines(&rest);
        area_sink.AddLine(v((last.0, base_y)));
        area_sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        stroke_sink.BeginFigure(v(*first), D2D1_FIGURE_BEGIN_HOLLOW);
        stroke_sink.AddLines(&rest);
        stroke_sink.EndFigure(D2D1_FIGURE_END_OPEN);
        if area_sink.Close().is_err() || stroke_sink.Close().is_err() {
            return;
        }
        if let Ok(brush) = dc.CreateSolidColorBrush(&color(fill), None) {
            dc.FillGeometry(&area, &brush, None);
        }
        if let Ok(brush) = dc.CreateSolidColorBrush(&color(line), None) {
            dc.DrawGeometry(&stroke, &brush, width, None);
        }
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
