//! A tooltip: a small frosted label next to what the pointer rests on. It
//! never takes focus and goes away with this value (window and surface).

use std::rc::Rc;

use sd_core::backdrop::Resolved;
use sd_core::geometry::{Rect, px};
use sd_core::style::Palette;
use sd_core::tooltip;
use sd_win::OsResult;
use sd_win::comp::{Composition, Flush};
use sd_win::text::{self, Text, TextFormat};
use sd_win::window::WindowClass;

use crate::shell::Pane;

/// Logical sizes.
const PAD_X: f64 = 9.0;
const PAD_Y: f64 = 6.0;
const MAX_WIDTH: f64 = 360.0;
const GAP: f64 = 8.0;

/// Held only so the window stays up; dropping it removes the tooltip.
pub struct Tooltip {
    _pane: Pane,
}

impl Tooltip {
    /// Show `body` for `anchor` (screen pixels), above it when `above`.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        comp: &Composition,
        class: &Rc<WindowClass>,
        text: &Text,
        font: &TextFormat,
        body: &str,
        anchor: Rect,
        screen: Rect,
        above: bool,
        scale: f64,
        resolved: Resolved,
        palette: &Palette,
    ) -> OsResult<Tooltip> {
        let (pad_x, pad_y) = (px(PAD_X, scale), px(PAD_Y, scale));
        let wrap = (px(MAX_WIDTH, scale) - 2 * pad_x) as f32;
        let (tw, th) = text
            .measure(body, font, wrap)
            .unwrap_or((wrap, 16.0 * scale as f32));
        let size = (tw.ceil() as i32 + 2 * pad_x, th.ceil() as i32 + 2 * pad_y);
        let rect = tooltip::place(anchor, size, screen, above, px(GAP, scale));
        let mut pane = Pane::new(comp, class, "Serenity Dock tooltip")?;
        if let Err(e) = pane.surface.set_style(resolved, palette.tint, palette.outline) {
            tracing::warn!(error = %e, "tooltip backdrop failed");
        }
        pane.place(rect, 6.0 * scale, Flush::None);
        let ink = palette.text;
        let _ = pane.surface.draw(|dc, (w, h)| {
            let r = [
                pad_x as f32,
                pad_y as f32,
                w - pad_x as f32 + 1.0,
                h - pad_y as f32 + 1.0,
            ];
            text::draw(dc, body, font, r, ink);
        });
        pane.window.show(true);
        Ok(Tooltip { _pane: pane })
    }
}
