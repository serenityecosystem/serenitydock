//! The mini mode window: a small table of readings. Its layout (columns of
//! one width, separator lines, where it starts and how it stays on screen)
//! and the warning colours of the values. Physical pixels throughout; plain
//! data so it is tested without a window.

use crate::geometry::{Rect, px};
use crate::i18n::{Tr, tr};
use crate::sensor::SensorId;
use crate::style::Rgba;

/// One block of the table: column titles and rows of a label and one
/// indicator per column (`None` leaves the cell empty).
#[derive(Debug, Clone, Copy)]
pub struct Block {
    pub headers: [Tr; COLUMNS],
    pub rows: &'static [(Tr, [Option<SensorId>; COLUMNS])],
}

pub const COLUMNS: usize = 5;

/// What the window shows. Every indicator appears once.
pub const BLOCKS: [Block; 2] = [
    Block {
        headers: [
            tr("BEBAN", "LOAD"),
            tr("SUHU", "TEMP"),
            tr("CLOCK", "CLOCK"),
            tr("KIPAS", "FAN"),
            tr("DAYA", "POWER"),
        ],
        rows: &[
            (
                tr("CPU", "CPU"),
                [
                    Some(SensorId::CpuLoad),
                    Some(SensorId::CpuTemp),
                    Some(SensorId::CpuClock),
                    Some(SensorId::CpuFan),
                    None,
                ],
            ),
            (
                tr("GPU", "GPU"),
                [
                    Some(SensorId::GpuLoad),
                    Some(SensorId::GpuTemp),
                    Some(SensorId::GpuClock),
                    Some(SensorId::GpuFan),
                    Some(SensorId::GpuPower),
                ],
            ),
        ],
    },
    Block {
        headers: [
            tr("RAM", "RAM"),
            tr("BEBAN RAM", "RAM LOAD"),
            tr("UNDUH", "DOWN"),
            tr("UNGGAH", "UP"),
            tr("DAYA TOTAL", "TOTAL POWER"),
        ],
        rows: &[(
            tr("SISTEM", "SYSTEM"),
            [
                Some(SensorId::RamUsed),
                Some(SensorId::RamLoad),
                Some(SensorId::NetDown),
                Some(SensorId::NetUp),
                Some(SensorId::PowerTotal),
            ],
        )],
    },
];

/// Logical sizes.
const PAD: f64 = 12.0;
const LABEL_W: f64 = 54.0;
const COLUMN_W: f64 = 80.0;
const HEADER_H: f64 = 16.0;
const ROW_H: f64 = 24.0;
/// Space between the two blocks; the separator line runs in its middle.
const BLOCK_GAP: f64 = 11.0;
/// Distance from the screen edges where it first appears.
const MARGIN: f64 = 16.0;

/// Where everything goes, window-relative.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub size: (i32, i32),
    /// Per block: the header cells.
    pub headers: Vec<[Rect; COLUMNS]>,
    /// Per block, per row: the label and the value cells.
    pub rows: Vec<Vec<(Rect, [Rect; COLUMNS])>>,
    /// Vertical lines between columns, one set per block: (x, top, bottom).
    pub column_lines: Vec<(i32, i32, i32)>,
    /// Horizontal lines between blocks: (left, right, y).
    pub block_lines: Vec<(i32, i32, i32)>,
}

impl Layout {
    pub fn new(scale: f64) -> Layout {
        let p = |v: f64| px(v, scale);
        let (pad, label_w, col_w) = (p(PAD), p(LABEL_W), p(COLUMN_W));
        let (header_h, row_h, gap) = (p(HEADER_H), p(ROW_H), p(BLOCK_GAP));
        let width = 2 * pad + label_w + COLUMNS as i32 * col_w;
        let col_x = |c: usize| pad + label_w + c as i32 * col_w;
        let cells =
            |y: i32, h: i32| -> [Rect; COLUMNS] { std::array::from_fn(|c| Rect::new(col_x(c), y, col_w, h)) };

        let mut y = pad;
        let mut headers = Vec::new();
        let mut rows = Vec::new();
        let mut column_lines = Vec::new();
        let mut block_lines = Vec::new();
        for (b, block) in BLOCKS.iter().enumerate() {
            if b > 0 {
                block_lines.push((pad, width - pad, y + gap / 2));
                y += gap;
            }
            let top = y;
            headers.push(cells(y, header_h));
            y += header_h;
            let mut block_rows = Vec::new();
            for _ in block.rows {
                block_rows.push((Rect::new(pad, y, label_w, row_h), cells(y, row_h)));
                y += row_h;
            }
            rows.push(block_rows);
            // Between columns only, not before the first or after the last.
            let inset = p(2.0);
            for c in 1..COLUMNS {
                column_lines.push((col_x(c), top + inset, y - inset));
            }
        }
        Layout {
            size: (width, y + pad),
            headers,
            rows,
            column_lines,
            block_lines,
        }
    }
}

/// Indicators whose value warns by colour: loads and temperatures.
pub fn warns(id: SensorId) -> bool {
    matches!(
        id,
        SensorId::CpuLoad | SensorId::CpuTemp | SensorId::GpuLoad | SensorId::GpuTemp | SensorId::RamLoad
    )
}

/// The colour of a load (%) or temperature (°C) value: green up to 60,
/// shading to yellow by 70, to orange by 77.5, and red from 80, where the
/// load or heat is a risk. Continuous, so a value drifts in colour as it
/// climbs. Darker shades on a light theme so they stay readable.
pub fn heat_color(v: f64, dark: bool) -> Rgba {
    let stops: [(f64, Rgba); 4] = if dark {
        [
            (60.0, Rgba::rgb8(0x5C, 0xD6, 0x8A)),
            (70.0, Rgba::rgb8(0xF2, 0xD0, 0x4A)),
            (77.5, Rgba::rgb8(0xF7, 0x95, 0x3A)),
            (80.0, Rgba::rgb8(0xFF, 0x5A, 0x5A)),
        ]
    } else {
        [
            (60.0, Rgba::rgb8(0x1E, 0x8E, 0x4E)),
            (70.0, Rgba::rgb8(0xB0, 0x8A, 0x00)),
            (77.5, Rgba::rgb8(0xC9, 0x5E, 0x08)),
            (80.0, Rgba::rgb8(0xD1, 0x24, 0x24)),
        ]
    };
    let v = if v.is_finite() { v } else { 0.0 };
    if v <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if v <= b {
            let t = ((v - a) / (b - a)) as f32;
            return Rgba {
                r: ca.r + (cb.r - ca.r) * t,
                g: ca.g + (cb.g - ca.g) * t,
                b: ca.b + (cb.b - ca.b) * t,
                a: 1.0,
            };
        }
    }
    stops[3].1
}

/// First appearance: the top-right corner of the work area, clear of it.
pub fn default_position(work: Rect, size: (i32, i32), scale: f64) -> (i32, i32) {
    let m = px(MARGIN, scale);
    (work.right() - size.0 - m, work.y + m)
}

/// `pos` moved as little as needed for the whole window to be inside
/// `area` (the window is never larger than any real screen).
pub fn keep_inside(pos: (i32, i32), size: (i32, i32), area: Rect) -> (i32, i32) {
    let x = pos.0.min(area.right() - size.0).max(area.x);
    let y = pos.1.min(area.bottom() - size.1).max(area.y);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_indicator_appears_once() {
        let mut seen = Vec::new();
        for block in BLOCKS {
            for (_, ids) in block.rows {
                seen.extend(ids.iter().flatten().copied());
            }
        }
        for id in SensorId::ALL {
            assert_eq!(seen.iter().filter(|s| **s == id).count(), 1, "{id:?}");
        }
    }

    #[test]
    fn columns_are_one_width_and_stay_inside() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let l = Layout::new(scale);
            let inside = |r: &Rect| r.x >= 0 && r.y >= 0 && r.right() <= l.size.0 && r.bottom() <= l.size.1;
            let width = l.headers[0][0].w;
            for (b, header) in l.headers.iter().enumerate() {
                for (c, cell) in header.iter().enumerate() {
                    assert_eq!(cell.w, width);
                    assert!(inside(cell));
                    // Values sit exactly under their column title.
                    for (_, values) in &l.rows[b] {
                        assert_eq!(values[c].x, cell.x);
                        assert!(values[c].y >= cell.bottom());
                    }
                }
            }
            // Symmetric margins left and right.
            let last = l.headers[0][COLUMNS - 1];
            assert_eq!(l.size.0 - last.right(), l.rows[0][0].0.x, "{scale}");
            // Lines between columns only, inside the window.
            assert_eq!(l.column_lines.len(), BLOCKS.len() * (COLUMNS - 1));
            for (x, top, bottom) in &l.column_lines {
                assert!(*x > 0 && *x < l.size.0 && top < bottom && *bottom <= l.size.1);
            }
            assert_eq!(l.block_lines.len(), BLOCKS.len() - 1);
            // The block line runs between the blocks.
            let (_, _, y) = l.block_lines[0];
            assert!(y > l.rows[0].last().unwrap().0.bottom() && y < l.headers[1][0].y);
        }
    }

    #[test]
    fn colours_follow_the_thresholds() {
        let green = heat_color(0.0, true);
        assert_eq!(heat_color(59.9, true), green);
        assert_eq!(heat_color(60.0, true), green);
        // Shading toward yellow between 60 and 70.
        let mid = heat_color(65.0, true);
        assert!(mid != green && mid.r > green.r);
        let yellow = Rgba::rgb8(0xF2, 0xD0, 0x4A);
        let at70 = heat_color(70.0, true);
        assert!((at70.r - yellow.r).abs() < 1e-5 && (at70.g - yellow.g).abs() < 1e-5);
        // Orange past 75, red from 80 on.
        let red = Rgba::rgb8(0xFF, 0x5A, 0x5A);
        assert!(heat_color(76.0, true).g < heat_color(70.0, true).g);
        assert_eq!(heat_color(80.0, true), red);
        assert_eq!(heat_color(99.0, true), red);
        assert_eq!(heat_color(f64::NAN, true), green);
        // Light theme has its own, darker shades.
        assert_ne!(heat_color(90.0, false), red);
    }

    #[test]
    fn only_loads_and_temperatures_warn() {
        assert!(warns(SensorId::CpuTemp) && warns(SensorId::GpuLoad) && warns(SensorId::RamLoad));
        assert!(!warns(SensorId::CpuClock) && !warns(SensorId::NetDown) && !warns(SensorId::PowerTotal));
    }

    #[test]
    fn starts_top_right_inside_the_work_area() {
        let work = Rect::new(0, 0, 1920, 1032);
        let size = Layout::new(1.0).size;
        let (x, y) = default_position(work, size, 1.0);
        assert_eq!((x + size.0, y), (1920 - 16, 16));
        assert_eq!(keep_inside((x, y), size, work), (x, y));
    }

    #[test]
    fn a_window_off_screen_comes_back_to_its_own_monitor() {
        let area = Rect::new(0, 0, 1920, 1080);
        let s = (466, 138);
        assert_eq!(keep_inside((5000, -300), s, area), (1920 - 466, 0));
        assert_eq!(keep_inside((-50, 2000), s, area), (0, 1080 - 138));
        // A second monitor to the left (negative coordinates) is fine.
        let left = Rect::new(-1920, 0, 1920, 1080);
        assert_eq!(keep_inside((-1000, 100), s, left), (-1000, 100));
    }
}
