//! The settings window: pages on the left, controls on the right, every
//! change applied at once. What the controls are and what a click does lives
//! in `sd_core::settings_ui`; this file only draws it and forwards events.

use std::rc::Rc;

use sd_core::backdrop::Resolved;
use sd_core::config::Settings;
use sd_core::geometry::{Rect, px};
use sd_core::settings_ui::{self as ui, Hit, Kind, Layout, Outcome, Page, Parts, Sizes};
use sd_core::style::{Palette, Rgba};
use sd_win::comp::{Composition, Surface};
use sd_win::gfx::{self, DeviceContext};
use sd_win::icon::{self, Icon};
use sd_win::shell::IconPixels;
use sd_win::text::{self, Align, Text, TextFormat};
use sd_win::window::Window as Win;
use sd_win::window::{Window, WindowClass, WindowId};
use sd_win::{OsResult, monitor};

const VK_ESCAPE: u32 = 0x1B;

struct Fonts {
    caption: TextFormat,
    close: TextFormat,
    nav: TextFormat,
    title: TextFormat,
    label: TextFormat,
    hint: TextFormat,
    option: TextFormat,
    footer: TextFormat,
}

impl Fonts {
    fn new(text: &Text, scale: f64) -> OsResult<Fonts> {
        let s = |pt: f64| (pt * scale) as f32;
        Ok(Fonts {
            caption: text.format(s(12.0), 500, Align::Leading)?,
            close: text.format(s(13.0), 400, Align::Center)?,
            nav: text.format(s(13.0), 500, Align::Leading)?,
            title: text.format(s(19.0), 600, Align::Leading)?,
            label: text.format(s(13.5), 500, Align::Leading)?,
            hint: text.format(s(11.5), 400, Align::Leading)?,
            option: text.format(s(12.0), 500, Align::Center)?,
            footer: text.format(s(11.0), 400, Align::Leading)?,
        })
    }
}

/// Black or white, whichever reads better on `bg`.
fn ink_on(bg: Rgba) -> Rgba {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.55 {
        Rgba::rgb8(0x10, 0x11, 0x14)
    } else {
        Rgba::rgb8(0xFF, 0xFF, 0xFF)
    }
}

/// The open settings window. Field order matters: the composition surface
/// goes before its window, and the icons after it (Windows keeps using them
/// until the window is gone).
pub struct SettingsWindow {
    surface: Surface,
    window: Window,
    _small_icon: Option<Icon>,
    _big_icon: Option<Icon>,
    fonts: Fonts,
    /// White mark for the dark theme, dark mark for the light one.
    logo_white: IconPixels,
    logo_dark: IconPixels,
    dark: bool,
    page: Page,
    layout: Layout,
    hover: Option<Hit>,
    /// The slider row being dragged, if any.
    drag: Option<usize>,
    palette: Palette,
    scale: f64,
}

const SIZES: Sizes = Sizes::WINDOW;

/// Tint over the frosted glass: more than the menus, since this window is
/// full of small text, while the desktop still shows through.
const TINT_OPACITY: f64 = 0.55;

impl SettingsWindow {
    pub fn open(
        comp: &Composition,
        class: &Rc<WindowClass>,
        text: &Text,
        settings: &Settings,
        dark: bool,
        resolved: Resolved,
    ) -> OsResult<SettingsWindow> {
        let window = Window::create_app(
            class,
            sd_core::i18n::settings::TITLE.get(settings.general.language),
        )?;
        let surface = Surface::new(comp, window.hwnd())?;
        let mon = monitor::primary().unwrap_or(sd_core::geometry::MonitorGeometry {
            bounds: Rect::new(0, 0, 1920, 1080),
            work: Rect::new(0, 0, 1920, 1040),
            dpi: 96,
        });
        let scale = mon.scale();
        let light_taskbar = sd_win::os::system_uses_light_theme();
        let small = Icon::app(px(16.0, scale) as u32, light_taskbar);
        let big = Icon::app(px(32.0, scale) as u32, light_taskbar);
        let logo_px = px(28.0, scale) as u32;
        window.set_icons(small.as_ref(), big.as_ref());
        let mut me = SettingsWindow {
            surface,
            window,
            _small_icon: small,
            _big_icon: big,
            fonts: Fonts::new(text, scale)?,
            logo_white: icon::logo_pixels(logo_px, false),
            logo_dark: icon::logo_pixels(logo_px, true),
            dark,
            page: Page::default(),
            layout: Layout::new(Page::default(), SIZES, scale),
            hover: None,
            drag: None,
            palette: Palette::new(dark, &settings.appearance),
            scale,
        };
        me.restyle(settings, dark, resolved);
        let (w, h) = me.layout.size;
        let work = mon.work;
        let rect = Rect::new(
            work.x + (work.w - w).max(0) / 2,
            work.y + (work.h - h).max(0) / 2,
            w.min(work.w),
            h.min(work.h),
        );
        me.place(rect);
        me.draw(settings);
        me.window.show_active();
        Ok(me)
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn focus(&self) {
        self.window.show_active();
    }

    fn place(&mut self, rect: Rect) {
        self.window.set_bounds(rect);
        let radius = 8.0 * self.scale as f32;
        if let Err(e) = self
            .surface
            .set_size(rect.w, rect.h, radius, sd_win::comp::Flush::None)
        {
            tracing::warn!(error = %e, "settings window resize failed");
        }
        self.window
            .set_drag_region(self.layout.drag_height(), self.layout.caption_buttons_width());
    }

    /// Theme or backdrop may have changed. `resolved` is the window's own
    /// backdrop (strong blur), not the bar's.
    pub fn restyle(&mut self, settings: &Settings, dark: bool, resolved: Resolved) {
        self.window
            .set_title(sd_core::i18n::settings::TITLE.get(settings.general.language));
        let mut look = settings.appearance.clone();
        look.opacity = TINT_OPACITY;
        self.palette = Palette::new(dark, &look);
        self.dark = dark;
        if let Err(e) = self
            .surface
            .set_style(resolved, self.palette.tint, self.palette.outline)
        {
            tracing::warn!(error = %e, "settings window backdrop failed");
        }
    }

    /// Pointer moved. While a slider is dragged this moves its value, so
    /// the caller applies the settings when it returns `Changed`.
    pub fn on_hover(&mut self, x: i32, y: i32, settings: &mut Settings) -> Outcome {
        self.window.track_leave();
        if let Some(row) = self.drag {
            let outcome = ui::slider_value(self.page, &self.layout, row, x)
                .map_or(Outcome::Nothing, |v| ui::set_slider(self.page, row, v, settings));
            if outcome == Outcome::Changed {
                self.draw(settings);
            }
            return outcome;
        }
        let hit = self.layout.hit(x, y);
        if hit != self.hover {
            self.hover = hit;
            self.draw(settings);
        }
        Outcome::Nothing
    }

    /// Button pressed: a press on a slider jumps there and starts a drag.
    pub fn on_mouse_down(&mut self, x: i32, y: i32, settings: &mut Settings) -> Outcome {
        let Some(Hit::Slider(row)) = self.layout.hit(x, y) else {
            return Outcome::Nothing;
        };
        self.drag = Some(row);
        self.window.capture();
        let outcome = ui::slider_value(self.page, &self.layout, row, x)
            .map_or(Outcome::Nothing, |v| ui::set_slider(self.page, row, v, settings));
        self.draw(settings);
        outcome
    }

    /// The drag ended without a button-up here (focus moved away).
    pub fn end_drag(&mut self, settings: &Settings) {
        if self.drag.take().is_some() {
            self.draw(settings);
        }
    }

    pub fn on_leave(&mut self, settings: &Settings) {
        self.window.leave_delivered();
        if self.hover.take().is_some() {
            self.draw(settings);
        }
    }

    /// A click at (x, y). Changes `settings` in place; the caller applies
    /// and saves them when the outcome is `Changed`.
    pub fn on_click(&mut self, x: i32, y: i32, settings: &mut Settings) -> Outcome {
        if self.drag.take().is_some() {
            // The release that ends a drag; the value is already set.
            Win::release_capture();
            self.hover = self.layout.hit(x, y);
            self.draw(settings);
            return Outcome::Nothing;
        }
        let Some(hit) = self.layout.hit(x, y) else {
            return Outcome::Nothing;
        };
        let outcome = ui::apply(self.page, hit, settings);
        if outcome == Outcome::Minimize {
            self.hover = None;
            self.window.minimize();
        }
        if let Outcome::ShowPage(page) = outcome {
            self.page = page;
            self.layout = Layout::new(page, SIZES, self.scale);
            self.hover = self.layout.hit(x, y);
        }
        self.draw(settings);
        outcome
    }

    /// Escape closes the window.
    pub fn on_key(&self, vk: u32) -> bool {
        vk == VK_ESCAPE
    }

    pub fn draw(&self, settings: &Settings) {
        let p = self.palette;
        let f = |r: Rect| [r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32];
        let scale = self.scale as f32;
        let fonts = &self.fonts;
        let layout = &self.layout;
        let hover = self.drag.map(Hit::Slider).or(self.hover);
        let lang = settings.general.language;
        let page = self.page;
        let _ = self.surface.draw(|dc, (w, _)| {
            // Caption.
            let cap = layout.caption;
            let cap_text = Rect::new(cap.x + (14.0 * scale) as i32, cap.y, cap.w / 2, cap.h);
            text::draw(
                dc,
                sd_core::i18n::settings::TITLE.get(lang),
                &fonts.caption,
                f(cap_text),
                p.text_dim,
            );
            if hover == Some(Hit::Close) {
                gfx::fill_rounded(dc, layout.close, 0.0, Rgba::rgb8(0xC4, 0x2B, 0x1C));
            }
            let close_ink = if hover == Some(Hit::Close) {
                Rgba::rgb8(0xFF, 0xFF, 0xFF)
            } else {
                p.text
            };
            text::draw(dc, "\u{2715}", &fonts.close, f(layout.close), close_ink);
            // Minimize: a short line, like every Windows title bar.
            let m = layout.minimize;
            if hover == Some(Hit::Minimize) {
                gfx::fill_rounded(dc, m, 0.0, p.hover);
            }
            let (cx, cy) = (m.x as f32 + m.w as f32 / 2.0, m.y as f32 + m.h as f32 / 2.0);
            let half = 5.5 * scale;
            gfx::polyline(dc, &[(cx - half, cy), (cx + half, cy)], 1.2 * scale, p.text);
            let line = Rect::new(0, cap.bottom() - 1, w as i32, 1);
            gfx::fill_rounded(dc, line, 0.0, p.outline);

            // Pages.
            for (i, r) in layout.nav.iter().enumerate() {
                let this = Page::ALL[i];
                let radius = 6.0 * scale;
                if this == page {
                    gfx::fill_rounded(dc, *r, radius, p.active);
                    let bar = Rect::new(r.x, r.y + r.h / 4, (3.0 * scale) as i32, r.h / 2);
                    gfx::fill_rounded(dc, bar, 1.5 * scale, p.accent);
                } else if hover == Some(Hit::Page(this)) {
                    gfx::fill_rounded(dc, *r, radius, p.hover);
                }
                let label = Rect::new(r.x + (12.0 * scale) as i32, r.y, r.w, r.h);
                let ink = if this == page { p.text } else { p.text_dim };
                text::draw(dc, this.title().get(lang), &fonts.nav, f(label), ink);
            }
            let logo = if self.dark {
                &self.logo_white
            } else {
                &self.logo_dark
            };
            gfx::draw_icon(dc, logo, layout.logo, 1.0);
            let version = format!("Serenity Dock {}", sd_core::VERSION);
            text::draw(dc, &version, &fonts.footer, f(layout.footer), p.text_dim);

            text::draw(dc, page.title().get(lang), &fonts.title, f(layout.title), p.text);

            for (i, (control, row)) in page.controls().iter().zip(&layout.rows).enumerate() {
                text::draw(dc, control.label.get(lang), &fonts.label, f(row.label), p.text);
                if !control.hint.id.is_empty() {
                    text::draw(dc, control.hint.get(lang), &fonts.hint, f(row.hint), p.text_dim);
                }
                draw_control(
                    dc,
                    &control.kind,
                    &row.parts,
                    i,
                    settings,
                    hover,
                    &p,
                    fonts,
                    scale,
                );
            }
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_control(
    dc: &DeviceContext,
    kind: &Kind,
    parts: &Parts,
    row: usize,
    settings: &Settings,
    hover: Option<Hit>,
    p: &Palette,
    fonts: &Fonts,
    scale: f32,
) {
    let f = |r: Rect| [r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32];
    match (kind, parts) {
        (Kind::Toggle { get, .. }, Parts::Toggle(r)) => {
            let on = get(settings);
            let track = if on {
                p.accent
            } else {
                p.text_dim.with_alpha(p.text_dim.a * 0.45)
            };
            gfx::fill_rounded(dc, *r, r.h as f32 / 2.0, track);
            if hover == Some(Hit::Toggle(row)) {
                gfx::stroke_rounded(dc, *r, r.h as f32 / 2.0, 1.5 * scale, p.text_dim);
            }
            let knob_r = r.h as f32 / 2.0 - 3.0 * scale;
            let cx = if on {
                r.right() as f32 - r.h as f32 / 2.0
            } else {
                r.x as f32 + r.h as f32 / 2.0
            };
            gfx::fill_circle(
                dc,
                cx,
                r.y as f32 + r.h as f32 / 2.0,
                knob_r,
                Rgba::rgb8(0xFF, 0xFF, 0xFF),
            );
        }
        (Kind::Choice { options, get, .. }, Parts::Choice(rects)) => {
            let selected = get(settings);
            for (k, (label, r)) in options.iter().zip(rects).enumerate() {
                let radius = 6.0 * scale;
                let ink = if k == selected {
                    gfx::fill_rounded(dc, *r, radius, p.accent);
                    ink_on(p.accent)
                } else {
                    let bg = if hover == Some(Hit::Option(row, k)) {
                        p.active
                    } else {
                        p.hover
                    };
                    gfx::fill_rounded(dc, *r, radius, bg);
                    p.text
                };
                text::draw(
                    dc,
                    label.get(settings.general.language),
                    &fonts.option,
                    f(*r),
                    ink,
                );
            }
        }
        (Kind::Slider { .. }, Parts::Slider { track, value }) => {
            let frac = ui::slider_fraction(kind, settings) as f32;
            let line_h = (4.0 * scale).max(2.0);
            let knob = 9.0 * scale;
            // Keep the knob fully on the track at both ends.
            let x0 = track.x as f32 + knob;
            let x1 = track.right() as f32 - knob;
            let cy = track.y as f32 + track.h as f32 / 2.0;
            let kx = x0 + (x1 - x0) * frac;
            let rail = Rect::new(
                x0 as i32,
                (cy - line_h / 2.0) as i32,
                (x1 - x0) as i32,
                line_h as i32,
            );
            gfx::fill_rounded(dc, rail, line_h / 2.0, p.text_dim.with_alpha(p.text_dim.a * 0.35));
            let filled = Rect::new(x0 as i32, rail.y, (kx - x0) as i32, rail.h);
            gfx::fill_rounded(dc, filled, line_h / 2.0, p.accent);
            let active = hover == Some(Hit::Slider(row));
            gfx::fill_circle(dc, kx, cy, knob, Rgba::rgb8(0xFF, 0xFF, 0xFF));
            gfx::fill_circle(
                dc,
                kx,
                cy,
                if active { knob * 0.62 } else { knob * 0.5 },
                p.accent,
            );
            text::draw(dc, &kind.display(settings), &fonts.option, f(*value), p.text);
        }
        (Kind::Button { label, .. }, Parts::Button(r)) => {
            let bg = if hover == Some(Hit::Button(row)) {
                p.active
            } else {
                p.hover
            };
            gfx::fill_rounded(dc, *r, 6.0 * scale, bg);
            gfx::stroke_rounded(dc, *r, 6.0 * scale, 1.0 * scale, p.outline);
            text::draw(
                dc,
                label.get(settings.general.language),
                &fonts.option,
                f(*r),
                p.text,
            );
        }
        _ => {}
    }
}
