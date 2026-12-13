//! Screen geometry: DPI scaling and where the bar and the notch go.
//!
//! All inputs and outputs are physical pixels except where a name says
//! `logical`. One logical pixel is one physical pixel at 96 DPI.

use crate::config::Edge;

pub const BASE_DPI: u32 = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub const fn from_ltrb(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        }
    }

    pub const fn right(&self) -> i32 {
        self.x + self.w
    }

    pub const fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub const fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub const fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// Same centre, size changed.
    pub fn resized_around_center(&self, w: i32, h: i32) -> Rect {
        Rect {
            x: self.x + (self.w - w) / 2,
            y: self.y + (self.h - h) / 2,
            w,
            h,
        }
    }
}

/// DPI scale factor, never below 1/4 so a broken DPI value cannot collapse
/// the layout to nothing.
pub fn scale_for_dpi(dpi: u32) -> f64 {
    (f64::from(dpi) / f64::from(BASE_DPI)).max(0.25)
}

/// Logical length to physical pixels, rounded to the nearest pixel.
pub fn px(logical: f64, scale: f64) -> i32 {
    let v = (logical * scale).round();
    if v.is_finite() {
        v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    } else {
        0
    }
}

/// What the layout needs to know about one monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorGeometry {
    /// Full monitor rectangle.
    pub bounds: Rect,
    /// Work area: bounds minus AppBars such as the Windows taskbar.
    pub work: Rect,
    pub dpi: u32,
}

impl MonitorGeometry {
    pub fn scale(&self) -> f64 {
        scale_for_dpi(self.dpi)
    }
}

/// Sizes in logical pixels, already adjusted for touch (see `metrics`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLayout {
    pub height: f64,
    /// Gap between the bar and the screen edges.
    pub margin: f64,
}

/// The bar floats `margin` above (or below) the edge it docks to and spans the
/// width minus the side margins.
///
/// `area` is the rectangle the bar may use: the work area while the Windows
/// taskbar stays visible (so the two never overlap), the full monitor when the
/// Windows taskbar is hidden. Phase 3 replaces the work area with the AppBar
/// band once the bar reserves its own space.
pub fn bar_rect(area: Rect, edge: Edge, layout: BarLayout, scale: f64) -> Rect {
    let h = px(layout.height, scale).max(1);
    let m = px(layout.margin, scale).max(0);
    let w = (area.w - 2 * m).max(1);
    let y = match edge {
        Edge::Bottom => area.bottom() - m - h,
        Edge::Top => area.y + m,
    };
    Rect::new(area.x + m, y, w, h)
}

/// The notch is centred horizontally on the monitor and hangs `top_margin`
/// below its top edge. Its size is clamped to the monitor.
pub fn notch_rect(monitor: Rect, logical_w: f64, logical_h: f64, top_margin: f64, scale: f64) -> Rect {
    let w = px(logical_w, scale).clamp(1, monitor.w.max(1));
    let h = px(logical_h, scale).clamp(1, monitor.h.max(1));
    let y = monitor.y + px(top_margin, scale).max(0);
    Rect::new(monitor.x + (monitor.w - w) / 2, y, w, h)
}

/// Radius in physical pixels, limited to half the shorter side so a large
/// setting turns a small shape into a pill instead of breaking it.
pub fn corner_radius(rect: Rect, logical_radius: f64, scale: f64) -> f64 {
    let max = f64::from(rect.w.min(rect.h)) / 2.0;
    (logical_radius * scale).clamp(0.0, max.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FHD: Rect = Rect::new(0, 0, 1920, 1080);

    #[test]
    fn dpi_scale() {
        assert_eq!(scale_for_dpi(96), 1.0);
        assert_eq!(scale_for_dpi(144), 1.5);
        assert_eq!(scale_for_dpi(0), 0.25);
        assert_eq!(px(48.0, 1.25), 60);
        assert_eq!(px(f64::NAN, 1.0), 0);
    }

    #[test]
    fn bottom_bar_floats_above_the_area() {
        let work = Rect::new(0, 0, 1920, 1032); // 48 px Windows taskbar below
        let r = bar_rect(
            work,
            Edge::Bottom,
            BarLayout {
                height: 48.0,
                margin: 8.0,
            },
            1.0,
        );
        assert_eq!(r, Rect::new(8, 1032 - 8 - 48, 1904, 48));
    }

    #[test]
    fn top_bar_at_150_percent() {
        let r = bar_rect(
            FHD,
            Edge::Top,
            BarLayout {
                height: 48.0,
                margin: 8.0,
            },
            1.5,
        );
        assert_eq!(r, Rect::new(12, 12, 1896, 72));
    }

    #[test]
    fn bar_on_a_secondary_monitor_left_of_primary() {
        let second = Rect::new(-2560, 0, 2560, 1440);
        let r = bar_rect(
            second,
            Edge::Bottom,
            BarLayout {
                height: 40.0,
                margin: 0.0,
            },
            1.0,
        );
        assert_eq!(r, Rect::new(-2560, 1400, 2560, 40));
    }

    #[test]
    fn notch_is_centred_and_clamped() {
        let r = notch_rect(FHD, 200.0, 36.0, 6.0, 1.0);
        assert_eq!(r, Rect::new(860, 6, 200, 36));
        let tiny = Rect::new(0, 0, 100, 50);
        let r = notch_rect(tiny, 400.0, 200.0, 0.0, 1.0);
        assert_eq!((r.w, r.h), (100, 50));
    }

    #[test]
    fn radius_never_exceeds_half_the_short_side() {
        let r = Rect::new(0, 0, 200, 36);
        assert_eq!(corner_radius(r, 12.0, 1.0), 12.0);
        assert_eq!(corner_radius(r, 40.0, 1.0), 18.0);
        assert_eq!(corner_radius(r, 12.0, 2.0), 18.0);
    }

    #[test]
    fn rect_helpers() {
        let r = Rect::from_ltrb(10, 20, 110, 70);
        assert_eq!(r, Rect::new(10, 20, 100, 50));
        assert!(r.contains(10, 20) && !r.contains(110, 20));
        assert_eq!(r.resized_around_center(50, 10), Rect::new(35, 40, 50, 10));
        assert!(Rect::new(0, 0, 0, 5).is_empty());
    }
}
