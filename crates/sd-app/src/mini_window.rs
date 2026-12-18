//! The mini mode window: a small frosted table of readings, which the user
//! can drag anywhere, onto any monitor. It never takes focus. Dragging is
//! done here (not by making it a caption), so a right click still opens its
//! menu. It sizes itself, and its own fonts, for the monitor it is on.

use std::rc::Rc;

use sd_core::backdrop::Resolved;
use sd_core::geometry::{MonitorGeometry, Rect, px};
use sd_core::i18n::Language;
use sd_core::mini::{self, BLOCKS, Layout};
use sd_core::sensor::SensorSet;
use sd_core::style::{Palette, Rgba};
use sd_sensors::Snapshot;
use sd_sensors::format as sfmt;
use sd_win::comp::{Composition, Flush};
use sd_win::gfx;
use sd_win::text::{self, Align, Text, TextFormat};
use sd_win::window::{Window, WindowClass, WindowId};
use sd_win::{OsResult, input, monitor};

use crate::shell::Pane;

/// How far the pointer must travel before a press becomes a drag, logical px.
const DRAG_THRESHOLD: f64 = 4.0;

#[derive(Debug, Clone, Copy)]
struct Drag {
    /// Pointer position on screen when the button went down.
    start: (i32, i32),
    /// Window position then.
    origin: (i32, i32),
    moving: bool,
}

struct Fonts {
    header: TextFormat,
    label: TextFormat,
    value: TextFormat,
}

impl Fonts {
    fn new(text: &Text, scale: f64) -> OsResult<Fonts> {
        let s = |pt: f64| (pt * scale) as f32;
        Ok(Fonts {
            header: text.format(s(9.5), 600, Align::Center)?,
            label: text.format(s(11.0), 700, Align::Leading)?,
            value: text.format(s(12.5), 600, Align::Center)?,
        })
    }
}

pub struct MiniWindow {
    // The composition surface goes before its window.
    pane: Pane,
    rect: Rect,
    scale: f64,
    layout: Layout,
    fonts: Fonts,
    drag: Option<Drag>,
}

impl MiniWindow {
    /// Open at the saved position on whichever monitor holds it (kept on
    /// that screen), or top right of the primary monitor.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        comp: &Composition,
        class: &Rc<WindowClass>,
        text: &Text,
        saved: Option<[i32; 2]>,
        primary: MonitorGeometry,
        always_on_top: bool,
        resolved: Resolved,
        palette: &Palette,
    ) -> OsResult<MiniWindow> {
        // The monitor first: it decides the scale, which decides the size.
        let probe = |m: &MonitorGeometry| Layout::new(m.scale()).size;
        let (home, pos) = match saved {
            Some([x, y]) => {
                let guess = Rect::new(x, y, probe(&primary).0, probe(&primary).1);
                let m = monitor::nearest(guess).unwrap_or(primary);
                (m, (x, y))
            }
            None => (
                primary,
                mini::default_position(primary.work, probe(&primary), primary.scale()),
            ),
        };
        let scale = home.scale();
        let layout = Layout::new(scale);
        let (x, y) = mini::keep_inside(pos, layout.size, home.bounds);
        let mut pane = Pane::new(comp, class, "Serenity Dock mini")?;
        pane.window.set_topmost(always_on_top);
        if let Err(e) = pane.surface.set_style(resolved, palette.tint, palette.outline) {
            tracing::warn!(error = %e, "mini window backdrop failed");
        }
        let rect = Rect::new(x, y, layout.size.0, layout.size.1);
        pane.place(rect, 8.0 * scale, Flush::None);
        pane.window.show(true);
        Ok(MiniWindow {
            pane,
            rect,
            scale,
            layout,
            fonts: Fonts::new(text, scale)?,
            drag: None,
        })
    }

    pub fn id(&self) -> WindowId {
        self.pane.window.id()
    }

    pub fn restyle(&mut self, resolved: Resolved, palette: &Palette, always_on_top: bool) {
        self.pane.window.set_topmost(always_on_top);
        if let Err(e) = self
            .pane
            .surface
            .set_style(resolved, palette.tint, palette.outline)
        {
            tracing::warn!(error = %e, "mini window backdrop failed");
        }
    }

    /// Back on top of other always-on-top windows (when it is one).
    pub fn raise(&self) {
        self.pane.window.raise_topmost();
    }

    /// Left button down: the window may be dragged from here.
    pub fn press(&mut self) {
        self.drag = Some(Drag {
            start: input::cursor_pos(),
            origin: (self.rect.x, self.rect.y),
            moving: false,
        });
        self.pane.window.capture();
    }

    /// Pointer moved while pressed: follow it, across monitors too.
    pub fn drag(&mut self) {
        let Some(mut d) = self.drag else { return };
        let now = input::cursor_pos();
        let (dx, dy) = (now.0 - d.start.0, now.1 - d.start.1);
        if !d.moving && dx.abs().max(dy.abs()) < px(DRAG_THRESHOLD, self.scale) {
            return;
        }
        d.moving = true;
        self.drag = Some(d);
        self.rect.x = d.origin.0 + dx;
        self.rect.y = d.origin.1 + dy;
        self.pane.window.set_bounds(self.rect);
    }

    /// Button released (or capture lost). Returns the position to save when
    /// the window was moved. It lands fully on the monitor that holds most
    /// of it, at that monitor's scale.
    pub fn release(&mut self, text: &Text) -> Option<[i32; 2]> {
        let d = self.drag.take()?;
        Window::release_capture();
        if !d.moving {
            return None;
        }
        if let Some(m) = monitor::nearest(self.rect) {
            let scale = m.scale();
            if (scale - self.scale).abs() > f64::EPSILON {
                // Another DPI: new size and crisp text for this monitor.
                match Fonts::new(text, scale) {
                    Ok(f) => {
                        self.fonts = f;
                        self.scale = scale;
                        self.layout = Layout::new(scale);
                        self.rect.w = self.layout.size.0;
                        self.rect.h = self.layout.size.1;
                    }
                    Err(e) => tracing::warn!(error = %e, "mini fonts for the new monitor failed"),
                }
            }
            let (x, y) = mini::keep_inside((self.rect.x, self.rect.y), (self.rect.w, self.rect.h), m.bounds);
            self.rect.x = x;
            self.rect.y = y;
        }
        self.pane.place(self.rect, 8.0 * self.scale, Flush::None);
        Some([self.rect.x, self.rect.y])
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Draw the table: column titles, labels, values (loads and
    /// temperatures in their warning colour) and the separator lines.
    pub fn draw(&self, snap: &Snapshot, enabled: SensorSet, palette: &Palette, dark: bool, lang: Language) {
        let l = &self.layout;
        let f = &self.fonts;
        let line_color = palette.outline;
        let _ = self.pane.surface.draw(|dc, _| {
            let fr = |r: Rect| [r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32];
            for (x, top, bottom) in &l.column_lines {
                gfx::fill_rounded(dc, Rect::new(*x, *top, 1, bottom - top), 0.0, line_color);
            }
            for (left, right, y) in &l.block_lines {
                gfx::fill_rounded(dc, Rect::new(*left, *y, right - left, 1), 0.0, line_color);
            }
            for (b, block) in BLOCKS.iter().enumerate() {
                for (title, cell) in block.headers.iter().zip(&l.headers[b]) {
                    text::draw(dc, title.get(lang), &f.header, fr(*cell), palette.text_dim);
                }
                for ((label, ids), (label_rect, cells)) in block.rows.iter().zip(&l.rows[b]) {
                    text::draw(dc, label.get(lang), &f.label, fr(*label_rect), palette.text);
                    for (id, cell) in ids.iter().zip(cells) {
                        let Some(id) = id else { continue };
                        let v = snap.value(*id).filter(|_| enabled.contains(*id));
                        let ink: Rgba = match v {
                            Some(v) if mini::warns(*id) => mini::heat_color(f64::from(v), dark),
                            Some(_) => palette.text,
                            None => palette.text_dim,
                        };
                        text::draw(dc, &sfmt::value(*id, v), &f.value, fr(*cell), ink);
                    }
                }
            }
        });
    }
}
