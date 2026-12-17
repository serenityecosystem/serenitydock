//! Our own context menu: an acrylic popup drawn like the rest of the dock,
//! in place of the Win32 menu (which cannot be blurred).
//!
//! It never takes focus. It closes on a pick, on a press anywhere else
//! (through a `ClickWatch` that only lives while the menu is open) and when
//! the pointer leaves it after having been inside. Dropping it destroys the
//! window, its surface and the hook, in that order.

use std::rc::Rc;

use sd_core::backdrop::Resolved;
use sd_core::geometry::{Rect, px};
use sd_core::style::{Palette, Rgba};
use sd_win::OsResult;
use sd_win::clickwatch::ClickWatch;
use sd_win::comp::{Composition, Flush};
use sd_win::gfx;
use sd_win::text::{self, TextFormat};
use sd_win::window::{WindowClass, WindowId};

use crate::shell::Pane;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Item { id: u32, label: String, enabled: bool },
    Check { id: u32, label: String, checked: bool },
    Separator,
}

impl Entry {
    pub fn item(id: u32, label: impl Into<String>, enabled: bool) -> Entry {
        Entry::Item {
            id,
            label: label.into(),
            enabled,
        }
    }

    fn pick(&self) -> Option<u32> {
        match self {
            Entry::Item {
                id, enabled: true, ..
            }
            | Entry::Check { id, .. } => Some(*id),
            _ => None,
        }
    }
}

/// Logical sizes.
const WIDTH: f64 = 240.0;
const ITEM_H: f64 = 32.0;
const SEPARATOR_H: f64 = 9.0;
const PAD: f64 = 5.0;

/// Item rectangles inside a menu `width` wide, plus the total height.
fn layout(entries: &[Entry], scale: f64) -> (Vec<Rect>, i32) {
    let pad = px(PAD, scale);
    let w = px(WIDTH, scale);
    let mut y = pad;
    let rects = entries
        .iter()
        .map(|e| {
            let h = px(
                if *e == Entry::Separator {
                    SEPARATOR_H
                } else {
                    ITEM_H
                },
                scale,
            );
            let r = Rect::new(pad, y, w - 2 * pad, h);
            y += h;
            r
        })
        .collect();
    (rects, y + pad)
}

pub struct PopupMenu {
    // The hook goes first, then the window it guards.
    _watch: Option<ClickWatch>,
    pane: Pane,
    entries: Vec<Entry>,
    rects: Vec<Rect>,
    /// Where the menu is on screen.
    rect: Rect,
    hover: Option<usize>,
    /// Set once the pointer has been inside; leaving after that closes.
    entered: bool,
}

impl PopupMenu {
    /// Open at the screen point `at`, above it when `above` (menus from a
    /// bottom bar), kept inside `monitor`.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        comp: &Composition,
        class: &Rc<WindowClass>,
        entries: Vec<Entry>,
        at: (i32, i32),
        above: bool,
        monitor: Rect,
        scale: f64,
        resolved: Resolved,
        palette: &Palette,
    ) -> OsResult<PopupMenu> {
        let (rects, h) = layout(&entries, scale);
        let w = px(WIDTH, scale);
        let x = at.0.clamp(monitor.x, (monitor.right() - w).max(monitor.x));
        let y = if above { at.1 - h } else { at.1 };
        let y = y.clamp(monitor.y, (monitor.bottom() - h).max(monitor.y));
        let rect = Rect::new(x, y, w, h);
        let mut pane = Pane::new(comp, class, "Serenity Dock menu")?;
        if let Err(e) = pane.surface.set_style(resolved, palette.tint, palette.outline) {
            tracing::warn!(error = %e, "menu backdrop failed");
        }
        pane.place(rect, 8.0 * scale, Flush::None);
        pane.window.show(true);
        Ok(PopupMenu {
            _watch: ClickWatch::start(vec![rect]),
            pane,
            entries,
            rects,
            rect,
            hover: None,
            entered: false,
        })
    }

    /// Whether a screen point is on the menu.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.rect.contains(x, y)
    }

    pub fn id(&self) -> WindowId {
        self.pane.window.id()
    }

    fn index_at(&self, x: i32, y: i32) -> Option<usize> {
        self.rects
            .iter()
            .position(|r| r.contains(x, y))
            .filter(|i| self.entries[*i].pick().is_some())
    }

    /// Pointer moved inside; returns true when the menu needs a redraw.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        self.entered = true;
        self.pane.window.track_leave();
        let h = self.index_at(x, y);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    /// Pointer left; true when the menu should close.
    pub fn left(&mut self) -> bool {
        self.pane.window.leave_delivered();
        self.entered
    }

    /// The command under (x, y), if it is enabled.
    pub fn pick(&self, x: i32, y: i32) -> Option<u32> {
        self.index_at(x, y).and_then(|i| self.entries[i].pick())
    }

    pub fn draw(&self, palette: &Palette, item_font: &TextFormat, scale: f32) {
        let p = palette;
        let _ = self.pane.surface.draw(|dc, _| {
            for (i, (entry, r)) in self.entries.iter().zip(&self.rects).enumerate() {
                let label_rect = |r: &Rect, indent: f32| {
                    [
                        r.x as f32 + indent * scale,
                        r.y as f32,
                        r.right() as f32,
                        r.bottom() as f32,
                    ]
                };
                match entry {
                    Entry::Separator => {
                        let line = Rect::new(
                            r.x + (8.0 * scale) as i32,
                            r.y + r.h / 2,
                            r.w - (16.0 * scale) as i32,
                            1,
                        );
                        gfx::fill_rounded(dc, line, 0.0, p.outline);
                    }
                    Entry::Item { label, enabled, .. } => {
                        if self.hover == Some(i) {
                            gfx::fill_rounded(dc, *r, 5.0 * scale, p.hover);
                        }
                        let ink: Rgba = if *enabled { p.text } else { p.text_dim };
                        text::draw(dc, label, item_font, label_rect(r, 32.0), ink);
                    }
                    Entry::Check { label, checked, .. } => {
                        if self.hover == Some(i) {
                            gfx::fill_rounded(dc, *r, 5.0 * scale, p.hover);
                        }
                        if *checked {
                            let (cx, cy) = (r.x as f32 + 16.0 * scale, r.y as f32 + r.h as f32 / 2.0);
                            let s = scale;
                            gfx::polyline(
                                dc,
                                &[
                                    (cx - 4.5 * s, cy),
                                    (cx - 1.5 * s, cy + 3.0 * s),
                                    (cx + 4.5 * s, cy - 3.5 * s),
                                ],
                                1.6 * s,
                                p.accent,
                            );
                        }
                        text::draw(dc, label, item_font, label_rect(r, 32.0), p.text);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_stacks_items_and_separators() {
        let entries = vec![
            Entry::item(1, "A", true),
            Entry::Separator,
            Entry::Check {
                id: 2,
                label: "B".into(),
                checked: true,
            },
        ];
        let (rects, h) = layout(&entries, 1.0);
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[0].h, 32);
        assert_eq!(rects[1].h, 9);
        assert_eq!(rects[1].y, rects[0].bottom());
        assert_eq!(h, rects[2].bottom() + 5);
        assert_eq!(
            Entry::item(3, "x", false).pick(),
            None,
            "disabled items cannot be picked"
        );
        assert_eq!(Entry::Separator.pick(), None);
    }
}
