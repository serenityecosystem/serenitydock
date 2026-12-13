//! The on-screen part of Serenity Dock: the bar and the notch.
//!
//! Phase 2 scope: both surfaces with their backdrop, opacity, blur and
//! corners; the notch opening on hover or tap with a spring; a clock in the
//! notch; live reload of `config.toml`. Pinned apps and running windows arrive
//! in phase 3, sensors in phase 4.
//!
//! Frame policy: the loop blocks in `GetMessage` while nothing moves. Only an
//! active spring switches it to a vsync-paced loop (`DwmFlush`), and it drops
//! back to blocking as soon as the springs settle.

use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use sd_core::backdrop::{self, Resolved};
use sd_core::config::{ConfigStore, Edge, LoadReport, NativeTaskbar, Settings};
use sd_core::geometry::{self, MonitorGeometry, Rect};
use sd_core::spring::{Spring, SpringParams};
use sd_core::style::{self, Metrics, Palette};
use sd_win::comp::{Composition, Surface};
use sd_win::text::{self, Align, Text, TextFormat};
use sd_win::window::{self, EventKind, Window, WindowClass};
use sd_win::{OsResult, dwm, monitor, os, time};

const TIMER_CLOCK: usize = 1;
const TIMER_CONFIG: usize = 2;
const CONFIG_POLL_MS: u32 = 1000;

/// A window and the visual tree drawn into it. Field order matters: the
/// surface (composition target) must be dropped before its window.
struct Pane {
    surface: Surface,
    window: Window,
}

impl Pane {
    fn new(comp: &Composition, class: &Rc<WindowClass>, title: &str) -> OsResult<Pane> {
        let window = Window::create(class, title)?;
        let surface = Surface::new(comp, window.hwnd())?;
        Ok(Pane { surface, window })
    }

    fn place(&mut self, rect: Rect, radius: f64) {
        self.window.set_bounds(rect);
        if let Err(e) = self.surface.set_size(rect.w, rect.h, radius as f32) {
            tracing::warn!(error = %e, "resize failed");
        }
    }
}

struct Fonts {
    notch_small: TextFormat,
    notch_large: TextFormat,
    notch_date: TextFormat,
    bar_label: TextFormat,
}

impl Fonts {
    fn new(text: &Text, scale: f64, touch: bool) -> OsResult<Fonts> {
        let s = |pt: f64| (pt * scale * if touch { 1.15 } else { 1.0 }) as f32;
        Ok(Fonts {
            notch_small: text.format(s(13.0), 600, Align::Center)?,
            notch_large: text.format(s(30.0), 600, Align::Center)?,
            notch_date: text.format(s(13.0), 400, Align::Center)?,
            bar_label: text.format(s(13.0), 500, Align::Leading)?,
        })
    }
}

struct Notch {
    pane: Pane,
    width: Spring,
    height: Spring,
    expanded: bool,
}

struct Shell {
    // Declared before `comp` so they drop first.
    bar: Pane,
    notch: Notch,
    fonts: Fonts,
    text: Text,
    // Kept alive for the dispatcher queue and compositor; dropped last.
    _comp: Composition,
    _class: Rc<WindowClass>,

    store: ConfigStore,
    settings: Settings,
    config_stamp: Option<SystemTime>,

    monitor: MonitorGeometry,
    build: u32,
    metrics: Metrics,
    palette: Palette,
    resolved: Resolved,
    last_frame: Instant,
}

fn config_stamp(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Fallback when Windows reports no monitor (e.g. while a remote session
/// reconnects): a plain 1080p layout until the next display change.
fn fallback_monitor() -> MonitorGeometry {
    let r = Rect::new(0, 0, 1920, 1080);
    MonitorGeometry {
        bounds: r,
        work: r,
        dpi: 96,
    }
}

impl Shell {
    fn new(store: ConfigStore, settings: Settings) -> OsResult<Shell> {
        let comp = Composition::new()?;
        let text = Text::new()?;
        let class = Rc::new(WindowClass::register("SerenityDock.Surface")?);
        let bar = Pane::new(&comp, &class, "Serenity Dock bar")?;
        let notch_pane = Pane::new(&comp, &class, "Serenity Dock notch")?;

        let monitor = monitor::primary().unwrap_or_else(fallback_monitor);
        let metrics = Metrics::new(&settings, false);
        let fonts = Fonts::new(&text, monitor.scale(), metrics.touch)?;
        let (w, h) = metrics.notch_collapsed;
        let notch = Notch {
            pane: notch_pane,
            width: Spring::new(w, SpringParams::BOUNCY).with_epsilon(0.2),
            height: Spring::new(h, SpringParams::BOUNCY).with_epsilon(0.2),
            expanded: false,
        };
        let config_stamp = config_stamp(&store.path().to_path_buf());

        let mut shell = Shell {
            bar,
            notch,
            fonts,
            text,
            _comp: comp,
            _class: class,
            store,
            settings,
            config_stamp,
            monitor,
            build: os::build_number(),
            metrics,
            palette: Palette::new(true, &Default::default()),
            resolved: backdrop::resolve(Default::default(), 40.0, 0, false),
            last_frame: Instant::now(),
        };
        tracing::info!(build = shell.build, "Windows build");
        shell.apply_settings();
        shell.notch.pane.window.set_timer(TIMER_CONFIG, CONFIG_POLL_MS);
        shell.schedule_clock();
        Ok(shell)
    }

    /// Recompute everything that depends on settings or on the OS state, and
    /// apply it. Called at start, on config reload and on WM_SETTINGCHANGE.
    fn apply_settings(&mut self) {
        let dark = style::is_dark(self.settings.appearance.theme, os::apps_use_dark_theme());
        let transparency = os::transparency_enabled();
        self.palette = Palette::new(dark, &self.settings.appearance);
        self.resolved = backdrop::resolve(
            self.settings.appearance.backdrop,
            self.settings.appearance.blur,
            self.build,
            transparency,
        );
        if self.resolved.degraded {
            tracing::info!(
                requested = ?self.settings.appearance.backdrop,
                effective = ?self.resolved.effect,
                transparency,
                "backdrop adjusted to what this system supports"
            );
        }
        let touch_before = self.metrics.touch;
        self.metrics = Metrics::new(&self.settings, false);
        if touch_before != self.metrics.touch
            && let Ok(f) = Fonts::new(&self.text, self.monitor.scale(), self.metrics.touch)
        {
            self.fonts = f;
        }

        for pane in [&mut self.bar, &mut self.notch.pane] {
            if let Err(e) = pane
                .surface
                .set_style(self.resolved, self.palette.tint, self.palette.outline)
            {
                tracing::error!(error = %e, "could not apply backdrop");
            }
        }
        self.relayout();
    }

    fn refresh_monitor(&mut self) {
        let before = self.monitor;
        self.monitor = monitor::primary().unwrap_or_else(fallback_monitor);
        if self.monitor.dpi != before.dpi {
            match Fonts::new(&self.text, self.monitor.scale(), self.metrics.touch) {
                Ok(f) => self.fonts = f,
                Err(e) => tracing::warn!(error = %e, "font rebuild failed"),
            }
        }
        self.relayout();
    }

    fn bar_rect(&self) -> Rect {
        let area = match self.settings.taskbar.native_taskbar {
            // Stay clear of the visible Windows taskbar. Hiding it is phase 3.
            NativeTaskbar::Coexist => self.monitor.work,
            NativeTaskbar::AutoHide | NativeTaskbar::Hidden => self.monitor.bounds,
        };
        geometry::bar_rect(
            area,
            self.settings.taskbar.edge,
            self.metrics.bar,
            self.monitor.scale(),
        )
    }

    /// Area the notch hangs from: the monitor top, or just under the bar when
    /// the bar sits at the top.
    fn notch_area(&self) -> Rect {
        let mut area = self.monitor.bounds;
        if self.settings.taskbar.enabled && self.settings.taskbar.edge == Edge::Top {
            let bar = self.bar_rect();
            area.h -= bar.bottom() - area.y;
            area.y = bar.bottom();
        }
        area
    }

    fn notch_rect(&self) -> Rect {
        geometry::notch_rect(
            self.notch_area(),
            self.notch.width.value(),
            self.notch.height.value(),
            self.metrics.notch_top_margin,
            self.monitor.scale(),
        )
    }

    fn relayout(&mut self) {
        let scale = self.monitor.scale();
        let radius_setting = self.settings.appearance.corner_radius;

        let bar = self.bar_rect();
        let bar_radius = geometry::corner_radius(bar, radius_setting, scale);
        self.bar.place(bar, bar_radius);
        self.bar.window.show(self.settings.taskbar.enabled);

        let (w, h) = if self.notch.expanded {
            self.metrics.notch_expanded
        } else {
            self.metrics.notch_collapsed
        };
        self.notch.width.set_target(w);
        self.notch.height.set_target(h);
        if self.notch.width.is_settled() && self.notch.height.is_settled() {
            self.notch.width.snap(w);
            self.notch.height.snap(h);
        }
        self.place_notch();
        self.notch.pane.window.show(self.settings.notch.enabled);
        self.draw_all();
    }

    fn place_notch(&mut self) {
        let rect = self.notch_rect();
        // The notch is a pill when collapsed; the setting rounds it further
        // only when expanded.
        let collapsed = self.notch.height.value() <= self.metrics.notch_collapsed.1 + 0.5;
        let logical = if collapsed {
            f64::MAX
        } else {
            self.settings.appearance.corner_radius.max(14.0)
        };
        let radius = geometry::corner_radius(rect, logical, self.monitor.scale());
        self.notch.pane.place(rect, radius);
    }

    fn draw_all(&self) {
        self.draw_bar();
        self.draw_notch();
    }

    fn draw_bar(&self) {
        let fonts = &self.fonts;
        let color = self.palette.text_dim;
        let pad = (16.0 * self.monitor.scale()) as f32;
        let _ = self.bar.surface.draw(|dc, (w, h)| {
            text::draw(
                dc,
                "Serenity Dock",
                &fonts.bar_label,
                [pad, 0.0, w - pad, h],
                color,
            );
        });
    }

    fn draw_notch(&self) {
        let t = time::now();
        let clock = time::short_time(&t);
        let date = time::long_date(&t);
        let fonts = &self.fonts;
        let (text, dim) = (self.palette.text, self.palette.text_dim);
        let scale = self.monitor.scale();
        let collapsed_h = (self.metrics.notch_collapsed.1 * scale) as f32;
        let expanded_h = (self.metrics.notch_expanded.1 * scale) as f32;
        let _ = self.notch.pane.surface.draw(|dc, (w, h)| {
            if h <= collapsed_h + 1.0 {
                text::draw(dc, &clock, &fonts.notch_small, [0.0, 0.0, w, h], text);
            } else {
                // Fade the large layout in as the notch opens.
                let open = ((h - collapsed_h) / (expanded_h - collapsed_h).max(1.0)).clamp(0.0, 1.0);
                let mid = h * 0.45;
                text::draw(
                    dc,
                    &clock,
                    &fonts.notch_large,
                    [0.0, 0.0, w, mid * 2.0 - 8.0],
                    text.with_alpha(open),
                );
                text::draw(
                    dc,
                    &date,
                    &fonts.notch_date,
                    [0.0, mid + 4.0, w, h - 8.0],
                    dim.with_alpha(dim.a * open),
                );
            }
        });
    }

    fn schedule_clock(&self) {
        let ms = time::ms_to_next_minute(&time::now());
        self.notch.pane.window.set_timer(TIMER_CLOCK, ms);
    }

    fn set_expanded(&mut self, expanded: bool) {
        if self.notch.expanded == expanded {
            return;
        }
        self.notch.expanded = expanded;
        let (w, h) = if expanded {
            self.metrics.notch_expanded
        } else {
            self.metrics.notch_collapsed
        };
        self.notch.width.set_target(w);
        self.notch.height.set_target(h);
        self.last_frame = Instant::now();
    }

    fn animating(&self) -> bool {
        !(self.notch.width.is_settled() && self.notch.height.is_settled())
    }

    /// Advance animations by the time since the previous frame.
    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;
        let moving_w = self.notch.width.step(dt);
        let moving_h = self.notch.height.step(dt);
        self.place_notch();
        self.draw_notch();
        if !(moving_w || moving_h) {
            tracing::trace!("notch settled");
        }
    }

    fn poll_config(&mut self) {
        let path = self.store.path().to_path_buf();
        let stamp = config_stamp(&path);
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        let (settings, report) = self.store.load();
        match &report {
            LoadReport::Recovered { .. } | LoadReport::Unreadable { .. } => {
                tracing::warn!(?report, "config change ignored: file not usable");
                return;
            }
            _ => tracing::info!("config.toml changed, applying"),
        }
        self.settings = settings;
        self.apply_settings();
    }

    /// Returns false when the app should quit.
    fn handle(&mut self, events: Vec<window::Event>) -> bool {
        let notch_id = self.notch.pane.window.id();
        for event in events {
            let on_notch = event.window == notch_id;
            match event.kind {
                EventKind::MouseMove { .. } if on_notch => {
                    self.notch.pane.window.track_leave();
                    if self.settings.notch.expand_on_hover {
                        self.set_expanded(true);
                    }
                }
                EventKind::MouseLeave if on_notch => {
                    self.notch.pane.window.leave_delivered();
                    self.set_expanded(false);
                }
                // Tap opens; a second tap closes unless hover already keeps
                // it open (a mouse click must not collapse it under the cursor).
                EventKind::Click { .. } if on_notch => {
                    let open = !self.notch.expanded || self.settings.notch.expand_on_hover;
                    self.set_expanded(open);
                }
                EventKind::RightClick { .. } => {
                    tracing::info!("quit requested from the context click");
                    return false;
                }
                EventKind::Timer(TIMER_CLOCK) => {
                    self.draw_notch();
                    self.schedule_clock();
                }
                EventKind::Timer(TIMER_CONFIG) => self.poll_config(),
                EventKind::SettingChange => self.apply_settings(),
                EventKind::DisplayChange | EventKind::DpiChanged => self.refresh_monitor(),
                EventKind::CloseRequested => return false,
                _ => {}
            }
        }
        true
    }
}

/// Run the shell until the user quits. Returns the process exit code.
pub fn run(store: ConfigStore, settings: Settings) -> ExitCode {
    monitor::enable_per_monitor_dpi();

    let _instance = match sd_win::single_instance::acquire() {
        Ok(sd_win::single_instance::Acquire::First(guard)) => guard,
        Ok(sd_win::single_instance::Acquire::AlreadyRunning) => {
            tracing::info!("another instance is running; exiting");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            tracing::error!(error = %e, "single-instance check failed");
            return ExitCode::FAILURE;
        }
    };

    let mut shell = match Shell::new(store, settings) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "could not create the shell surfaces");
            sd_win::console::error_box(
                "Serenity Dock",
                &format!("Serenity Dock could not start its windows.\n\n{e}\n\nDetails are in the log file."),
            );
            return ExitCode::FAILURE;
        }
    };
    tracing::info!("shell running; right-click the bar or the notch to quit");

    loop {
        let alive = if shell.animating() {
            let alive = window::pump_pending();
            if alive && !shell.handle(window::drain_events()) {
                break;
            }
            shell.tick();
            if !dwm::wait_for_vblank() {
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            alive
        } else {
            let alive = window::pump_wait();
            shell.last_frame = Instant::now();
            alive && shell.handle(window::drain_events())
        };
        if !alive {
            break;
        }
    }
    tracing::info!("shell stopped");
    ExitCode::SUCCESS
}
