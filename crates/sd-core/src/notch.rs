//! The notch's three stages and the layout of its indicator panel.
//!
//! Pill: just the clock. Compact: clock, date and a few summary rows.
//! Panel: every indicator as a tile with a small history graph; tapping a
//! tile turns that indicator on or off. Everything here is plain arithmetic
//! so it can be tested without a window.

use crate::geometry::{Rect, px};
use crate::i18n::{Tr, tr};
use crate::sensor::SensorId;

/// How far the notch is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Pill,
    Compact,
    Panel,
}

impl Stage {
    /// Whether indicators are on screen (and the sensor thread should run).
    pub const fn shows_indicators(self) -> bool {
        !matches!(self, Stage::Pill)
    }

    /// The pointer moved over the notch.
    pub const fn on_hover(self, expand_on_hover: bool) -> Stage {
        match self {
            Stage::Pill if expand_on_hover => Stage::Compact,
            other => other,
        }
    }

    /// A click or tap that did not land on a panel control.
    /// Each tap opens one step further; the panel's header steps back.
    /// Without indicators there is no panel: a tap opens the clock view, and
    /// closes it again when hovering does not.
    pub const fn on_tap(self, indicators: bool, expand_on_hover: bool) -> Stage {
        match self {
            Stage::Pill => Stage::Compact,
            Stage::Compact | Stage::Panel if indicators => Stage::Panel,
            Stage::Compact | Stage::Panel if expand_on_hover => Stage::Compact,
            Stage::Compact | Stage::Panel => Stage::Pill,
        }
    }

    /// The panel's header was tapped: step back. With hover the pointer is
    /// still over the notch, so the compact view stays; without hover the
    /// notch closes, so a tap always has a way out.
    pub const fn on_header(self, expand_on_hover: bool) -> Stage {
        if expand_on_hover {
            Stage::Compact
        } else {
            Stage::Pill
        }
    }

    /// The pointer left the notch.
    pub const fn on_leave(self) -> Stage {
        Stage::Pill
    }
}

/// One row of the panel: a title and its indicators, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    pub title: Tr,
    pub ids: &'static [SensorId],
}

/// The panel's rows. Every indicator appears exactly once.
pub const GROUPS: [Group; 4] = [
    Group {
        title: tr("CPU", "CPU"),
        ids: &[
            SensorId::CpuLoad,
            SensorId::CpuTemp,
            SensorId::CpuClock,
            SensorId::CpuFan,
        ],
    },
    Group {
        title: tr("GPU", "GPU"),
        ids: &[
            SensorId::GpuLoad,
            SensorId::GpuTemp,
            SensorId::GpuClock,
            SensorId::GpuFan,
        ],
    },
    Group {
        title: tr("Memori\ndan jaringan", "Memory\nand network"),
        ids: &[
            SensorId::RamUsed,
            SensorId::RamLoad,
            SensorId::NetDown,
            SensorId::NetUp,
        ],
    },
    Group {
        title: tr("Daya", "Power"),
        ids: &[SensorId::PowerTotal, SensorId::GpuPower],
    },
];

/// Tiles per row, the widest group.
pub const COLUMNS: usize = 4;

/// Logical sizes of the panel's parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSizes {
    pub padding: f64,
    pub header: f64,
    pub title_column: f64,
    pub tile_w: f64,
    pub tile_h: f64,
    pub gap: f64,
}

impl PanelSizes {
    pub const DEFAULT: PanelSizes = PanelSizes {
        padding: 14.0,
        header: 46.0,
        title_column: 88.0,
        tile_w: 118.0,
        tile_h: 62.0,
        gap: 8.0,
    };

    /// Logical size of the whole panel.
    pub fn size(&self) -> (f64, f64) {
        let rows = GROUPS.len() as f64;
        let cols = COLUMNS as f64;
        let w = self.padding * 2.0 + self.title_column + cols * self.tile_w + (cols - 1.0) * self.gap;
        let h = self.padding * 2.0 + self.header + rows * self.tile_h + (rows - 1.0) * self.gap;
        (w, h)
    }
}

/// Inside one tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub id: SensorId,
    pub rect: Rect,
    pub label: Rect,
    pub switch: Rect,
    pub value: Rect,
    pub graph: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub title: Tr,
    pub title_rect: Rect,
    pub tiles: Vec<Tile>,
}

/// The panel in physical pixels, relative to the notch window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelLayout {
    pub header: Rect,
    pub rows: Vec<Row>,
}

/// What a point in the panel is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelHit {
    Header,
    Tile(SensorId),
}

impl PanelLayout {
    pub fn new(sizes: PanelSizes, scale: f64) -> PanelLayout {
        let p = |v: f64| px(v, scale);
        let pad = p(sizes.padding);
        let (w, _) = sizes.size();
        let header = Rect::new(pad, pad, p(w) - 2 * pad, p(sizes.header));

        let tile_w = p(sizes.tile_w);
        let tile_h = p(sizes.tile_h);
        let gap = p(sizes.gap);
        let first_tile_x = pad + p(sizes.title_column);
        let inner = p(8.0);

        let rows = GROUPS
            .iter()
            .enumerate()
            .map(|(r, group)| {
                let y = header.bottom() + r as i32 * (tile_h + gap);
                let tiles = group
                    .ids
                    .iter()
                    .enumerate()
                    .map(|(c, id)| {
                        let rect = Rect::new(first_tile_x + c as i32 * (tile_w + gap), y, tile_w, tile_h);
                        let switch_w = p(26.0);
                        let switch_h = p(14.0);
                        let line = (tile_h - 2 * inner) / 3;
                        Tile {
                            id: *id,
                            rect,
                            label: Rect::new(
                                rect.x + inner,
                                rect.y + inner,
                                tile_w - 3 * inner - switch_w,
                                line,
                            ),
                            switch: Rect::new(
                                rect.right() - inner - switch_w,
                                rect.y + inner + (line - switch_h) / 2,
                                switch_w,
                                switch_h,
                            ),
                            value: Rect::new(rect.x + inner, rect.y + inner + line, tile_w - 2 * inner, line),
                            graph: Rect::new(
                                rect.x + inner,
                                rect.y + inner + 2 * line + p(2.0),
                                tile_w - 2 * inner,
                                line - p(2.0),
                            ),
                        }
                    })
                    .collect();
                Row {
                    title: group.title,
                    title_rect: Rect::new(pad, y, p(sizes.title_column) - gap, tile_h),
                    tiles,
                }
            })
            .collect();
        PanelLayout { header, rows }
    }

    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.rows.iter().flat_map(|r| r.tiles.iter())
    }

    /// The whole tile toggles its indicator, so the target is large enough
    /// for a finger; the header steps back to the compact view.
    pub fn hit(&self, x: i32, y: i32) -> Option<PanelHit> {
        if self.header.contains(x, y) {
            return Some(PanelHit::Header);
        }
        self.tiles()
            .find(|t| t.rect.contains(x, y))
            .map(|t| PanelHit::Tile(t.id))
    }
}

/// Points of a history graph inside `area`, oldest on the left. Values are
/// scaled between `floor` and the larger of `ceiling` and the biggest value,
/// so a flat line sits at the bottom instead of jumping to the top.
pub fn graph_points(values: &[f32], area: Rect, floor: f32, ceiling: f32) -> Vec<(f32, f32)> {
    if values.len() < 2 || area.w <= 0 || area.h <= 0 {
        return Vec::new();
    }
    let top = values.iter().copied().fold(ceiling, f32::max);
    let span = (top - floor).max(f32::EPSILON);
    let step = area.w as f32 / (values.len() - 1) as f32;
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let t = if v.is_finite() {
                ((v - floor) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (
                area.x as f32 + i as f32 * step,
                area.bottom() as f32 - t * area.h as f32,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_opens_only_when_allowed_and_taps_step_forward() {
        assert_eq!(Stage::Pill.on_hover(true), Stage::Compact);
        assert_eq!(Stage::Pill.on_hover(false), Stage::Pill);
        assert_eq!(
            Stage::Panel.on_hover(true),
            Stage::Panel,
            "hover never shrinks the panel"
        );
        assert_eq!(Stage::Pill.on_tap(true, true), Stage::Compact);
        assert_eq!(Stage::Compact.on_tap(true, true), Stage::Panel);
        assert_eq!(Stage::Panel.on_tap(true, false), Stage::Panel);
        // Without indicators there is no panel to reach.
        assert_eq!(Stage::Pill.on_tap(false, true), Stage::Compact);
        assert_eq!(Stage::Compact.on_tap(false, true), Stage::Compact);
        // Without hover a second tap closes the clock view.
        assert_eq!(Stage::Compact.on_tap(false, false), Stage::Pill);
        assert_eq!(Stage::Panel.on_leave(), Stage::Pill);
        assert_eq!(Stage::Panel.on_header(true), Stage::Compact);
        assert_eq!(Stage::Panel.on_header(false), Stage::Pill);
        assert!(!Stage::Pill.shows_indicators());
        assert!(Stage::Compact.shows_indicators() && Stage::Panel.shows_indicators());
    }

    #[test]
    fn every_indicator_has_exactly_one_tile() {
        let layout = PanelLayout::new(PanelSizes::DEFAULT, 1.0);
        let mut seen: Vec<SensorId> = layout.tiles().map(|t| t.id).collect();
        assert_eq!(seen.len(), SensorId::COUNT);
        seen.sort_by_key(|id| id.index());
        seen.dedup();
        assert_eq!(seen.len(), SensorId::COUNT);
    }

    #[test]
    fn tiles_fit_inside_the_panel_and_do_not_overlap() {
        for (sizes, scale) in [
            (PanelSizes::DEFAULT, 1.0),
            (PanelSizes::DEFAULT, 1.5),
            (PanelSizes::DEFAULT, 1.25),
        ] {
            let layout = PanelLayout::new(sizes, scale);
            let (w, h) = sizes.size();
            let bounds = Rect::new(0, 0, px(w, scale), px(h, scale));
            let tiles: Vec<&Tile> = layout.tiles().collect();
            for t in &tiles {
                assert!(
                    t.rect.x >= 0 && t.rect.right() <= bounds.right(),
                    "{t:?} at {scale}"
                );
                assert!(t.rect.bottom() <= bounds.bottom(), "{t:?} at {scale}");
                for part in [t.label, t.switch, t.value, t.graph] {
                    assert!(
                        part.x >= t.rect.x && part.right() <= t.rect.right(),
                        "{part:?} in {t:?}"
                    );
                    assert!(
                        part.y >= t.rect.y && part.bottom() <= t.rect.bottom(),
                        "{part:?} in {t:?}"
                    );
                }
            }
            for (i, a) in tiles.iter().enumerate() {
                for b in &tiles[i + 1..] {
                    let apart = a.rect.right() <= b.rect.x
                        || b.rect.right() <= a.rect.x
                        || a.rect.bottom() <= b.rect.y
                        || b.rect.bottom() <= a.rect.y;
                    assert!(apart, "{:?} overlaps {:?}", a.id, b.id);
                }
            }
        }
    }

    #[test]
    fn hits_find_tiles_and_header() {
        let layout = PanelLayout::new(PanelSizes::DEFAULT, 1.0);
        let h = layout.header;
        assert_eq!(layout.hit(h.x + 5, h.y + 5), Some(PanelHit::Header));
        for t in layout.tiles() {
            let c = t.rect.resized_around_center(2, 2);
            assert_eq!(layout.hit(c.x, c.y), Some(PanelHit::Tile(t.id)));
        }
        // The padding is nothing.
        assert_eq!(layout.hit(1, 1), None);
        // The empty cells next to "Daya" are nothing too.
        let power_row = &layout.rows[3];
        let last = power_row.tiles[power_row.tiles.len() - 1].rect;
        assert_eq!(layout.hit(last.right() + 20, last.y + 5), None);
    }

    #[test]
    fn graph_points_span_the_area_and_respect_the_floor() {
        let area = Rect::new(10, 20, 100, 30);
        let pts = graph_points(&[0.0, 50.0, 100.0], area, 0.0, 100.0);
        assert_eq!(pts.len(), 3);
        assert_eq!(pts[0], (10.0, 50.0));
        assert_eq!(pts[1], (60.0, 35.0));
        assert_eq!(pts[2], (110.0, 20.0));
        // Flat low values stay low instead of filling the box.
        let flat = graph_points(&[2.0, 2.0, 2.0], area, 0.0, 100.0);
        assert!(flat.iter().all(|(_, y)| *y > 48.0));
        // A value above the ceiling stretches the scale instead of clipping.
        let tall = graph_points(&[0.0, 300.0], area, 0.0, 100.0);
        assert_eq!(tall[1].1, 20.0);
        assert!(graph_points(&[1.0], area, 0.0, 1.0).is_empty());
        let odd = graph_points(&[1.0, f32::NAN], area, 0.0, 1.0);
        assert!(odd.iter().all(|(x, y)| x.is_finite() && y.is_finite()));
    }
}
