//! The on-screen part of Serenity Dock: the bar and the notch.
//!
//! Frame policy: the loop blocks in `GetMessage` while nothing moves. Only an
//! active spring switches it to a vsync-paced loop (`DwmFlush`), and it drops
//! back to blocking as soon as the springs settle. Window changes from other
//! apps arrive as WinEvents and are folded into one rescan per burst.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use sd_core::backdrop::{self, Resolved};
use sd_core::config::{ConfigStore, Edge, LoadReport, NativeTaskbar, PinnedApp, Settings};
use sd_core::geometry::{self, MonitorGeometry, Rect, px};
use sd_core::notch::{self as stage, PanelHit, PanelLayout, PanelSizes, Stage};
use sd_core::sensor::SensorId;
use sd_core::spring::{Spring, SpringParams};
use sd_core::style::{self, Metrics, Palette};
use sd_core::taskbar::{self as tb, AppKey, ClickAction, ItemMetrics, ResolvedPin, TaskItem, TaskWindow};
use sd_sensors::history::History;
use sd_sensors::{Command as SensorCommand, Quality, Sensors, Snapshot, format as sfmt};
use sd_win::appbar::AppBar;
use sd_win::comp::{Composition, Surface};
use sd_win::menu::Menu;
use sd_win::shell::IconPixels;
use sd_win::text::{self, Align, Text, TextFormat};
use sd_win::window::{self, EventKind, Window, WindowClass, WindowId};
use sd_win::{OsResult, dwm, gfx, input, monitor, os, tasks, time};

const TIMER_CLOCK: usize = 1;
const TIMER_CONFIG: usize = 2;
const TIMER_TASKS: usize = 3;
const TIMER_SAVE: usize = 4;
/// Toggles in the panel are saved once the user stops tapping for this long.
const SAVE_DEBOUNCE_MS: u32 = 800;
/// Samples kept per indicator for the panel's graphs (one minute at 1 s).
const HISTORY_LEN: usize = 60;
/// Rates and loads need two samples after a resume; borrow for this many.
const CARRY_OVER_SAMPLES: u8 = 3;
const CONFIG_POLL_MS: u32 = 1000;
/// Window events come in bursts (a browser retitling a tab fires dozens);
/// rescan once the burst is over.
const TASKS_DEBOUNCE_MS: u32 = 60;
const ICON_CACHE_MAX: usize = 256;

const HOTKEY_RESTORE: i32 = 0x5344; // "SD"
const VK_R: u32 = 0x52;

// Menu command ids. 0 is reserved for "dismissed".
const CMD_LAUNCH: u32 = 1;
const CMD_PIN: u32 = 2;
const CMD_UNPIN: u32 = 3;
const CMD_CLOSE: u32 = 4;
const CMD_SETTINGS: u32 = 10;
const CMD_QUIT: u32 = 11;

/// The switch knob: white in both themes, like most toggle switches.
const KNOB: style::Rgba = style::Rgba::rgb8(255, 255, 255);

/// `c` with its alpha multiplied by `a` (for fading layers in and out).
fn fade(c: style::Rgba, a: f32) -> style::Rgba {
    c.with_alpha(c.a * a.clamp(0.0, 1.0))
}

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
    sensors: TextFormat,
    letter: TextFormat,
    panel_clock: TextFormat,
    panel_date: TextFormat,
    panel_hint: TextFormat,
    group: TextFormat,
    tile_label: TextFormat,
    tile_value: TextFormat,
}

impl Fonts {
    fn new(text: &Text, scale: f64, touch: bool) -> OsResult<Fonts> {
        let s = |pt: f64| (pt * scale * if touch { 1.15 } else { 1.0 }) as f32;
        Ok(Fonts {
            notch_small: text.format(s(13.0), 600, Align::Center)?,
            notch_large: text.format(s(30.0), 600, Align::Center)?,
            notch_date: text.format(s(13.0), 400, Align::Center)?,
            sensors: text.format(s(12.5), 500, Align::Center)?,
            letter: text.format(s(14.0), 700, Align::Center)?,
            panel_clock: text.format(s(24.0), 600, Align::Leading)?,
            panel_date: text.format(s(12.5), 500, Align::Trailing)?,
            panel_hint: text.format(s(11.0), 400, Align::Trailing)?,
            group: text.format(s(12.5), 600, Align::Leading)?,
            tile_label: text.format(s(11.5), 500, Align::Leading)?,
            tile_value: text.format(s(16.0), 600, Align::Leading)?,
        })
    }
}

struct Notch {
    pane: Pane,
    width: Spring,
    height: Spring,
    stage: Stage,
    panel: PanelLayout,
    hover: Option<PanelHit>,
    /// The panel is closing and still fading out. Only then, or while the
    /// panel is the stage, is it drawn: the spring's overshoot when opening
    /// the compact view must not flash the panel.
    panel_fading: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Launcher,
    Item(usize),
}

/// Everything the bar knows about apps and windows.
struct Tasks {
    _hooks: tasks::Hooks,
    tracker: tasks::Tracker,
    pins: Vec<ResolvedPin>,
    windows: Vec<TaskWindow>,
    items: Vec<TaskItem>,
    order: Vec<AppKey>,
    foreground: Option<isize>,
    launcher: Rect,
    buttons: Vec<Rect>,
    hover: Option<Hit>,
    icons: HashMap<AppKey, Option<Rc<IconPixels>>>,
}

struct Shell {
    // Stopped first: the sensor thread posts to the bar window.
    sensors: Option<Sensors>,
    snapshot: Snapshot,
    history: [History<HISTORY_LEN>; SensorId::COUNT],
    /// A panel toggle changed the settings and the file is not written yet.
    save_pending: bool,
    /// Snapshots after a resume that may borrow missing values from the
    /// last one shown, so rows do not jump while rates warm up.
    carry_over: u8,
    // Declared before the panes so the band is released while the window lives.
    appbar: AppBar,
    bar: Pane,
    notch: Notch,
    tasks: Tasks,
    fonts: Fonts,
    text: Text,
    // Kept alive for the dispatcher queue and compositor; dropped late.
    _comp: Composition,
    _class: Rc<WindowClass>,

    store: ConfigStore,
    settings: Settings,
    config_stamp: Option<SystemTime>,
    applied_native: Option<NativeTaskbar>,

    monitor: MonitorGeometry,
    build: u32,
    metrics: Metrics,
    palette: Palette,
    resolved: Resolved,
    bar_rect: Rect,
    fullscreen: bool,
    last_frame: Instant,
}

fn config_stamp(path: &Path) -> Option<SystemTime> {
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

fn resolve_pins(pins: &[PinnedApp]) -> Vec<ResolvedPin> {
    pins.iter()
        .filter_map(|p| {
            let r = sd_win::shell::resolve_pin(p);
            if r.is_none() {
                tracing::warn!(target = %p.target, "pinned app could not be resolved; hidden");
            }
            r
        })
        .collect()
}

impl Shell {
    fn new(store: ConfigStore, settings: Settings) -> OsResult<Shell> {
        let comp = Composition::new()?;
        let text = Text::new()?;
        let class = Rc::new(WindowClass::register("SerenityDock.Surface")?);
        let mut bar = Pane::new(&comp, &class, "Serenity Dock bar")?;
        let notch_pane = Pane::new(&comp, &class, "Serenity Dock notch")?;
        let appbar = AppBar::new(bar.window.hwnd());

        // Ctrl+Alt+Shift+R: emergency exit that puts the Windows taskbar back.
        use sd_win::window::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};
        if !bar
            .window
            .register_hotkey(HOTKEY_RESTORE, MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_R)
        {
            tracing::warn!(
                "Ctrl+Alt+Shift+R is taken by another program; emergency restore hotkey unavailable"
            );
        }

        let monitor = monitor::primary().unwrap_or_else(fallback_monitor);
        let metrics = Metrics::new(&settings, false);
        let fonts = Fonts::new(&text, monitor.scale(), metrics.touch)?;
        let (w, h) = metrics.notch_collapsed;
        let notch = Notch {
            pane: notch_pane,
            width: Spring::new(w, SpringParams::BOUNCY).with_epsilon(0.2),
            height: Spring::new(h, SpringParams::BOUNCY).with_epsilon(0.2),
            stage: Stage::Pill,
            panel: PanelLayout::new(PanelSizes::for_touch(metrics.touch), monitor.scale()),
            hover: None,
            panel_fading: false,
        };
        let tasks = Tasks {
            _hooks: tasks::Hooks::install(),
            tracker: tasks::Tracker::default(),
            pins: resolve_pins(&settings.taskbar.pinned),
            windows: Vec::new(),
            items: Vec::new(),
            order: Vec::new(),
            foreground: None,
            launcher: Rect::default(),
            buttons: Vec::new(),
            hover: None,
            icons: HashMap::new(),
        };
        let stamp = config_stamp(store.path());

        let bar_hwnd = bar.window.hwnd().0 as isize;
        let sensors = match Sensors::spawn(
            sd_sensors::providers(sd_win::sensors::platform(settings.sensors.use_hardware_helper)),
            settings.sensors.indicators.to_set(),
            settings.sensors.interval_ms,
            Box::new(move || window::wake(bar_hwnd)),
        ) {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::error!(error = %e, "sensor thread could not start; indicators disabled");
                None
            }
        };

        let mut shell = Shell {
            sensors,
            snapshot: Snapshot::default(),
            history: std::array::from_fn(|_| History::default()),
            save_pending: false,
            carry_over: 0,
            appbar,
            bar,
            notch,
            tasks,
            fonts,
            text,
            _comp: comp,
            _class: class,
            store,
            settings,
            config_stamp: stamp,
            applied_native: None,
            monitor,
            build: os::build_number(),
            metrics,
            palette: Palette::new(true, &Default::default()),
            resolved: backdrop::resolve(Default::default(), 40.0, 0, false),
            bar_rect: Rect::default(),
            fullscreen: false,
            last_frame: Instant::now(),
        };
        tracing::info!(build = shell.build, "Windows build");
        shell.apply_settings();
        shell.refresh_tasks();
        shell.notch.pane.window.set_timer(TIMER_CONFIG, CONFIG_POLL_MS);
        shell.schedule_clock();
        Ok(shell)
    }

    /// Recompute everything that depends on settings or on the OS state, and
    /// apply it. Called at start, on config reload and on WM_SETTINGCHANGE.
    fn apply_settings(&mut self) {
        let native = self.settings.taskbar.native_taskbar;
        if self.applied_native != Some(native) {
            tracing::info!(?native, "Windows taskbar mode");
            sd_win::taskbar::apply(native);
            self.applied_native = Some(native);
            // Auto-hiding the Windows taskbar changes the work area.
            self.monitor = monitor::primary().unwrap_or_else(fallback_monitor);
        }

        let dark = style::is_dark(self.settings.appearance.theme, os::apps_use_dark_theme());
        sd_win::menu::set_dark_menus(dark);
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
        if touch_before != self.metrics.touch {
            self.rebuild_fonts();
            self.tasks.icons.clear();
        }

        if let Some(s) = &self.sensors {
            s.send(SensorCommand::SetEnabled(
                self.settings.sensors.indicators.to_set(),
            ));
            s.send(SensorCommand::SetInterval(sd_sensors::worker::clamp_interval(
                self.settings.sensors.interval_ms,
            )));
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

    fn rebuild_fonts(&mut self) {
        match Fonts::new(&self.text, self.monitor.scale(), self.metrics.touch) {
            Ok(f) => self.fonts = f,
            Err(e) => tracing::warn!(error = %e, "font rebuild failed"),
        }
    }

    fn refresh_monitor(&mut self) {
        let before = self.monitor;
        self.monitor = monitor::primary().unwrap_or_else(fallback_monitor);
        if self.monitor.dpi != before.dpi {
            self.rebuild_fonts();
            self.tasks.icons.clear();
        }
        self.relayout();
    }

    /// Place the bar: inside the band the shell granted when reserving space,
    /// otherwise floating over the work area (or the full monitor when the
    /// Windows taskbar is out of the way).
    fn compute_bar(&mut self) -> Rect {
        let scale = self.monitor.scale();
        let layout = self.metrics.bar;
        let tb_settings = &self.settings.taskbar;
        if tb_settings.enabled && tb_settings.reserve_space {
            let thickness = tb::band_thickness(layout, scale);
            if let Some(band) = self
                .appbar
                .reserve(self.monitor.bounds, tb_settings.edge, thickness)
            {
                return tb::bar_in_band(band, layout, scale);
            }
            tracing::warn!("AppBar registration failed; the bar floats over windows");
        } else {
            self.appbar.remove();
        }
        let area = match tb_settings.native_taskbar {
            NativeTaskbar::Coexist => self.monitor.work,
            NativeTaskbar::AutoHide | NativeTaskbar::Hidden => self.monitor.bounds,
        };
        geometry::bar_rect(area, tb_settings.edge, layout, scale)
    }

    /// Area the notch hangs from: the monitor top, or just under the bar when
    /// the bar sits at the top.
    fn notch_area(&self) -> Rect {
        let mut area = self.monitor.bounds;
        if self.settings.taskbar.enabled && self.settings.taskbar.edge == Edge::Top {
            area.h -= self.bar_rect.bottom() - area.y;
            area.y = self.bar_rect.bottom();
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
        self.bar_rect = self.compute_bar();
        let bar_radius =
            geometry::corner_radius(self.bar_rect, self.settings.appearance.corner_radius, scale);
        self.bar.place(self.bar_rect, bar_radius);
        self.appbar.window_moved();
        self.layout_buttons();

        self.notch.panel = PanelLayout::new(PanelSizes::for_touch(self.metrics.touch), scale);
        let (w, h) = self.stage_size(self.notch.stage);
        self.notch.width.set_target(w);
        self.notch.height.set_target(h);
        if self.notch.width.is_settled() && self.notch.height.is_settled() {
            self.notch.width.snap(w);
            self.notch.height.snap(h);
        }
        self.place_notch();
        self.update_visibility();
        self.draw_all();
    }

    fn update_visibility(&self) {
        let hide = self.fullscreen;
        self.bar.window.show(self.settings.taskbar.enabled && !hide);
        self.notch.pane.window.show(self.settings.notch.enabled && !hide);
    }

    fn item_metrics(&self) -> ItemMetrics {
        let scale = self.monitor.scale();
        ItemMetrics {
            button: px(self.metrics.hit_target, scale),
            gap: px(self.metrics.icon_gap, scale),
            padding: px(8.0, scale),
        }
    }

    fn layout_buttons(&mut self) {
        let (launcher, buttons) = tb::layout_buttons(
            self.bar_rect.w,
            self.bar_rect.h,
            self.tasks.items.len(),
            self.item_metrics(),
            self.settings.taskbar.alignment,
        );
        self.tasks.launcher = launcher;
        self.tasks.buttons = buttons;
    }

    fn place_notch(&mut self) {
        let rect = self.notch_rect();
        // A pill when collapsed; the corner setting applies once it opens.
        let collapsed = self.notch.height.value() <= self.metrics.notch_collapsed.1 + 0.5;
        let logical = if collapsed {
            f64::MAX
        } else {
            self.settings.appearance.corner_radius.max(14.0)
        };
        let radius = geometry::corner_radius(rect, logical, self.monitor.scale());
        self.notch.pane.place(rect, radius);
    }

    // ---- tasks -------------------------------------------------------------

    fn refresh_tasks(&mut self) {
        let t = &mut self.tasks;
        t.windows = t.tracker.refresh();
        t.foreground = tasks::foreground();
        t.items = tb::build_items(&t.pins, &t.windows, t.foreground, &t.order);
        t.order = t
            .items
            .iter()
            .filter(|i| i.pin.is_none())
            .map(|i| i.key.clone())
            .collect();
        if t.hover
            .is_some_and(|h| matches!(h, Hit::Item(i) if i >= t.items.len()))
        {
            t.hover = None;
        }
        self.load_icons();
        self.check_fullscreen();
        self.layout_buttons();
        self.draw_bar();
    }

    fn load_icons(&mut self) {
        let size = px(self.metrics.icon, self.monitor.scale());
        let t = &mut self.tasks;
        if t.icons.len() > ICON_CACHE_MAX {
            t.icons.clear();
        }
        for item in &t.items {
            if t.icons.contains_key(&item.key) {
                continue;
            }
            let icon = item
                .launch
                .as_deref()
                .and_then(|target| sd_win::shell::icon(target, size))
                .map(Rc::new);
            t.icons.insert(item.key.clone(), icon);
        }
    }

    fn check_fullscreen(&mut self) {
        let full = self.tasks.foreground.is_some_and(|fg| {
            tasks::window_rect(fg)
                .is_some_and(|r| tb::is_fullscreen(r, self.monitor.bounds, &tasks::class_name(fg)))
        });
        if full != self.fullscreen {
            self.fullscreen = full;
            tracing::debug!(full, "fullscreen app in front");
            self.update_visibility();
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if self.tasks.launcher.contains(x, y) {
            return Some(Hit::Launcher);
        }
        tb::hit_test(&self.tasks.buttons, x, y).map(Hit::Item)
    }

    fn click_bar(&mut self, x: i32, y: i32) {
        match self.hit(x, y) {
            Some(Hit::Launcher) => input::open_start_menu(),
            Some(Hit::Item(i)) => {
                let Some(item) = self.tasks.items.get(i).cloned() else {
                    return;
                };
                match tb::click_action(&item, self.tasks.foreground) {
                    ClickAction::Launch => self.launch(&item),
                    ClickAction::Activate(h) => tasks::activate(h),
                    ClickAction::Minimize(h) => tasks::minimize(h),
                }
                self.bar.window.set_timer(TIMER_TASKS, TASKS_DEBOUNCE_MS);
            }
            None => {}
        }
    }

    fn launch(&self, item: &TaskItem) {
        let args = item
            .pin
            .and_then(|i| self.tasks.pins.get(i))
            .and_then(|p| p.pin.args.clone());
        let Some(target) = item.launch.as_deref() else {
            return;
        };
        if let Err(e) = sd_win::shell::open(target, args.as_deref()) {
            tracing::warn!(error = %e, %target, "launch failed");
        }
    }

    fn item_menu(&mut self, i: usize) -> bool {
        let Some(item) = self.tasks.items.get(i).cloned() else {
            return true;
        };
        let Ok(menu) = Menu::new() else { return true };
        menu.item(CMD_LAUNCH, "Buka jendela baru", item.launch.is_some());
        if item.pin.is_some() {
            menu.item(CMD_UNPIN, "Lepas dari bar", true);
        } else {
            menu.item(CMD_PIN, "Sematkan ke bar", item.launch.is_some());
        }
        if item.is_running() {
            let label = if item.windows.len() > 1 {
                format!("Tutup {} jendela", item.windows.len())
            } else {
                "Tutup jendela".into()
            };
            menu.item(CMD_CLOSE, &label, true);
        }
        menu.separator();
        menu.item(CMD_SETTINGS, "Buka pengaturan", true);
        menu.item(CMD_QUIT, "Keluar dari Serenity Dock", true);

        let above = self.settings.taskbar.edge == Edge::Bottom;
        match menu.show(self.bar.window.hwnd(), above) {
            Some(CMD_LAUNCH) => self.launch(&item),
            Some(CMD_PIN) => self.pin(&item),
            Some(CMD_UNPIN) => {
                if let Some(p) = item.pin {
                    self.unpin(p);
                }
            }
            Some(CMD_CLOSE) => item.windows.iter().for_each(|h| tasks::close(*h)),
            Some(CMD_SETTINGS) => self.open_settings(),
            Some(CMD_QUIT) => return false,
            _ => {}
        }
        true
    }

    fn general_menu(&mut self, owner: WindowId, above: bool) -> bool {
        let Ok(menu) = Menu::new() else { return true };
        menu.item(CMD_SETTINGS, "Buka pengaturan", true);
        menu.separator();
        menu.item(CMD_QUIT, "Keluar dari Serenity Dock", true);
        let hwnd = if owner == self.notch.pane.window.id() {
            self.notch.pane.window.hwnd()
        } else {
            self.bar.window.hwnd()
        };
        match menu.show(hwnd, above) {
            Some(CMD_SETTINGS) => self.open_settings(),
            Some(CMD_QUIT) => return false,
            _ => {}
        }
        true
    }

    fn pin(&mut self, item: &TaskItem) {
        let Some(target) = item.launch.clone() else { return };
        let name = Path::new(&target)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|_| !target.starts_with("shell:"))
            .or_else(|| (!item.title.is_empty()).then(|| item.title.clone()));
        self.settings.taskbar.pinned.push(PinnedApp {
            target,
            name,
            args: None,
        });
        self.pins_changed();
    }

    fn unpin(&mut self, index: usize) {
        if index < self.settings.taskbar.pinned.len() {
            self.settings.taskbar.pinned.remove(index);
            self.pins_changed();
        }
    }

    fn pins_changed(&mut self) {
        self.settings.sanitize();
        self.save_settings();
        self.tasks.pins = resolve_pins(&self.settings.taskbar.pinned);
        self.refresh_tasks();
    }

    /// A tile in the panel was tapped: flip that indicator, apply it now and
    /// save shortly after (several quick taps make one write).
    fn toggle_indicator(&mut self, id: SensorId) {
        let indicators = &mut self.settings.sensors.indicators;
        let on = !indicators.get(id);
        indicators.set(id, on);
        tracing::info!(indicator = id.key(), on, "indicator toggled from the notch");
        if let Some(s) = &self.sensors {
            s.send(SensorCommand::SetEnabled(indicators.to_set()));
        }
        self.save_pending = true;
        self.notch.pane.window.set_timer(TIMER_SAVE, SAVE_DEBOUNCE_MS);
        self.draw_notch();
    }

    /// Write a pending toggle now (timer fired, or the app is closing).
    fn flush_save(&mut self) {
        self.notch.pane.window.kill_timer(TIMER_SAVE);
        if std::mem::take(&mut self.save_pending) {
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        match self.store.save(&self.settings) {
            // Our own write must not be picked up as an outside edit.
            Ok(()) => self.config_stamp = config_stamp(self.store.path()),
            Err(e) => tracing::error!(error = %e, "could not save settings"),
        }
    }

    fn open_settings(&self) {
        let path = self.store.path().to_string_lossy().into_owned();
        if sd_win::shell::open(&path, None).is_err()
            && let Err(e) = sd_win::shell::open("notepad.exe", Some(&format!("\"{path}\"")))
        {
            tracing::warn!(error = %e, "could not open the settings file");
        }
    }

    // ---- drawing -----------------------------------------------------------

    fn draw_all(&self) {
        self.draw_bar();
        self.draw_notch();
    }

    fn draw_bar(&self) {
        let t = &self.tasks;
        let p = self.palette;
        let scale = self.monitor.scale() as f32;
        let icon_px = px(self.metrics.icon, self.monitor.scale());
        let letter = &self.fonts.letter;
        let _ = self.bar.surface.draw(|dc, _| {
            let corner = |r: Rect| r.h as f32 * 0.28;

            // Launcher: a 3x3 grid of dots, our own mark for "all apps".
            let l = t.launcher;
            if t.hover == Some(Hit::Launcher) {
                gfx::fill_rounded(dc, l, corner(l), p.hover);
            }
            let (cx, cy) = (l.x as f32 + l.w as f32 / 2.0, l.y as f32 + l.h as f32 / 2.0);
            let step = 6.0 * scale;
            for row in -1..=1 {
                for col in -1..=1 {
                    gfx::fill_circle(
                        dc,
                        cx + col as f32 * step,
                        cy + row as f32 * step,
                        1.9 * scale,
                        p.text,
                    );
                }
            }

            for (i, (item, r)) in t.items.iter().zip(&t.buttons).enumerate() {
                if item.active {
                    gfx::fill_rounded(dc, *r, corner(*r), p.active);
                } else if t.hover == Some(Hit::Item(i)) {
                    gfx::fill_rounded(dc, *r, corner(*r), p.hover);
                }
                let icon_rect = r.resized_around_center(icon_px, icon_px);
                match t.icons.get(&item.key).and_then(|i| i.as_ref()) {
                    Some(icon) => gfx::draw_icon(dc, icon, icon_rect, 1.0),
                    None => {
                        // No icon: a lettered disc so the button is still recognisable.
                        let (x, y) = (
                            icon_rect.x as f32 + icon_rect.w as f32 / 2.0,
                            icon_rect.y as f32 + icon_rect.h as f32 / 2.0,
                        );
                        gfx::fill_circle(dc, x, y, icon_rect.w as f32 / 2.0, p.active);
                        let initial: String = item
                            .title
                            .chars()
                            .find(|c| c.is_alphanumeric())
                            .into_iter()
                            .collect();
                        let rf = [
                            icon_rect.x as f32,
                            icon_rect.y as f32,
                            icon_rect.right() as f32,
                            icon_rect.bottom() as f32,
                        ];
                        text::draw(dc, &initial.to_uppercase(), letter, rf, p.text);
                    }
                }
                if item.is_running() {
                    let w = if item.active { 14.0 * scale } else { 5.0 * scale };
                    let h = (2.5 * scale).max(2.0);
                    let x = r.x as f32 + (r.w as f32 - w) / 2.0;
                    let y = r.bottom() as f32 - h - 1.0 * scale;
                    let bar = Rect::new(
                        x.round() as i32,
                        y.round() as i32,
                        w.round() as i32,
                        h.round() as i32,
                    );
                    gfx::fill_rounded(dc, bar, h / 2.0, if item.active { p.accent } else { p.text_dim });
                }
            }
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
        let compact_h = (self.metrics.notch_expanded.1 * scale) as f32;
        let panel_h = (self.metrics.notch_panel.1 * scale) as f32;
        let enabled = self.settings.sensors.indicators.to_set();
        let mut rows = sfmt::notch_rows(&self.snapshot, enabled);
        if rows.is_empty() {
            rows.push(if enabled.is_empty() {
                "Semua indikator dimatikan. Klik untuk menyalakan.".into()
            } else {
                "Membaca sensor\u{2026}".into()
            });
        }
        let _ = self.notch.pane.surface.draw(|dc, (w, h)| {
            if h <= collapsed_h + 1.0 {
                text::draw(dc, &clock, &fonts.notch_small, [0.0, 0.0, w, h], text);
                return;
            }
            // How far past each stage the notch has grown, 0..1.
            let open = ((h - collapsed_h) / (compact_h - collapsed_h).max(1.0)).clamp(0.0, 1.0);
            let panel_visible = self.notch.stage == Stage::Panel || self.notch.panel_fading;
            let panel = if panel_visible {
                ((h - compact_h) / (panel_h - compact_h).max(1.0)).clamp(0.0, 1.0)
            } else {
                0.0
            };

            // Compact view, fading out as the panel takes over. It keeps its
            // own proportions instead of stretching with the window.
            let a = open * (1.0 - panel);
            if a > 0.01 {
                let ch = h.min(compact_h);
                let row = |top: f32, bottom: f32| [0.0, ch * top, w, ch * bottom];
                text::draw(dc, &clock, &fonts.notch_large, row(0.03, 0.31), fade(text, a));
                text::draw(dc, &date, &fonts.notch_date, row(0.29, 0.41), fade(dim, a));
                // Up to three rows (CPU, GPU, memory and network) share the
                // lower half evenly.
                let (top, bottom) = (0.46, 0.94);
                let step = (bottom - top) / rows.len().max(1) as f32;
                for (k, line) in rows.iter().enumerate() {
                    let y = top + step * k as f32;
                    text::draw(dc, line, &fonts.sensors, row(y, y + step), fade(text, a * 0.92));
                }
            }
            if panel > 0.01 {
                self.draw_panel(dc, &clock, &date, panel);
            }
        });
    }

    /// The indicator panel at opacity `a`.
    fn draw_panel(&self, dc: &gfx::DeviceContext, clock: &str, date: &str, a: f32) {
        let fonts = &self.fonts;
        let p = self.palette;
        let scale = self.monitor.scale() as f32;
        let layout = &self.notch.panel;
        let enabled = self.settings.sensors.indicators.to_set();
        let f = |r: Rect| [r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32];

        let hd = layout.header;
        let half = hd.h / 2;
        text::draw(dc, clock, &fonts.panel_clock, f(hd), fade(p.text, a));
        text::draw(
            dc,
            date,
            &fonts.panel_date,
            f(Rect::new(hd.x, hd.y, hd.w, half)),
            fade(p.text_dim, a),
        );
        text::draw(
            dc,
            "Ketuk kotak untuk menyalakan atau mematikan",
            &fonts.panel_hint,
            f(Rect::new(hd.x, hd.y + half, hd.w, hd.h - half)),
            fade(p.text_dim, a * 0.8),
        );

        for row in &layout.rows {
            text::draw(
                dc,
                row.title,
                &fonts.group,
                f(row.title_rect),
                fade(p.text_dim, a),
            );
            for tile in &row.tiles {
                let id = tile.id;
                let on = enabled.contains(id);
                let hovered = self.notch.hover == Some(PanelHit::Tile(id));
                let radius = 10.0 * scale;
                let bg = if hovered {
                    // Clearly brighter than its neighbours, even over a busy wallpaper.
                    p.active.with_alpha((p.active.a * 1.8).min(1.0))
                } else {
                    p.hover
                };
                gfx::fill_rounded(
                    dc,
                    tile.rect,
                    radius,
                    fade(bg, a * if on || hovered { 1.0 } else { 0.55 }),
                );
                if hovered {
                    gfx::stroke_rounded(dc, tile.rect, radius, 1.5 * scale, fade(p.accent, a * 0.8));
                } else if !on {
                    gfx::stroke_rounded(dc, tile.rect, radius, 1.0 * scale, fade(p.outline, a));
                }

                let ink = if on { p.text } else { p.text_dim };
                text::draw(
                    dc,
                    sfmt::tile_label(id),
                    &fonts.tile_label,
                    f(tile.label),
                    fade(p.text_dim, a),
                );

                // The switch: accent track with the knob on the right when on.
                let sw = tile.switch;
                let track = if on {
                    p.accent
                } else {
                    p.text_dim.with_alpha(p.text_dim.a * 0.45)
                };
                gfx::fill_rounded(dc, sw, sw.h as f32 / 2.0, fade(track, a));
                let knob_r = sw.h as f32 / 2.0 - 2.0 * scale;
                let knob_x = if on {
                    sw.right() as f32 - sw.h as f32 / 2.0
                } else {
                    sw.x as f32 + sw.h as f32 / 2.0
                };
                gfx::fill_circle(dc, knob_x, sw.y as f32 + sw.h as f32 / 2.0, knob_r, fade(KNOB, a));

                let reading = self.snapshot.get(id);
                let value = if !on {
                    "Mati".to_string()
                } else {
                    let v = sfmt::value(id, reading.value);
                    // Estimates are marked so nobody mistakes them for a measurement.
                    match (reading.value, reading.quality) {
                        (Some(_), Quality::Estimated) => format!("\u{2248} {v}"),
                        _ => v,
                    }
                };
                text::draw(dc, &value, &fonts.tile_value, f(tile.value), fade(ink, a));

                if on {
                    let values: Vec<f32> = self.history[id.index()].iter().collect();
                    let (floor, ceiling) = sfmt::graph_range(id);
                    let points = stage::graph_points(&values, tile.graph, floor, ceiling);
                    gfx::graph(
                        dc,
                        &points,
                        tile.graph.bottom() as f32,
                        1.5 * scale,
                        fade(p.accent, a * 0.9),
                        fade(p.accent, a * 0.16),
                    );
                }
            }
        }
    }

    fn schedule_clock(&self) {
        let ms = time::ms_to_next_minute(&time::now());
        self.notch.pane.window.set_timer(TIMER_CLOCK, ms);
    }

    // ---- notch animation ---------------------------------------------------

    fn stage_size(&self, stage: Stage) -> (f64, f64) {
        match stage {
            Stage::Pill => self.metrics.notch_collapsed,
            Stage::Compact => self.metrics.notch_expanded,
            Stage::Panel => self.metrics.notch_panel,
        }
    }

    fn set_stage(&mut self, next: Stage) {
        let before = self.notch.stage;
        if before == next {
            return;
        }
        self.notch.stage = next;
        self.notch.hover = None;
        self.notch.panel_fading = before == Stage::Panel;
        let (w, h) = self.stage_size(next);
        self.notch.width.set_target(w);
        self.notch.height.set_target(h);
        self.last_frame = Instant::now();
        // Indicators are only on screen while the notch is open; the sensor
        // thread sleeps the rest of the time.
        if before.shows_indicators() != next.shows_indicators()
            && let Some(s) = &self.sensors
        {
            if next.shows_indicators() {
                self.carry_over = CARRY_OVER_SAMPLES;
            }
            s.send(if next.shows_indicators() {
                SensorCommand::Resume
            } else {
                SensorCommand::Pause
            });
        }
    }

    /// A click or tap on the notch at (x, y).
    fn click_notch(&mut self, x: i32, y: i32) {
        let hover = self.settings.notch.expand_on_hover;
        if self.notch.stage == Stage::Panel {
            match self.notch.panel.hit(x, y) {
                Some(PanelHit::Tile(id)) => self.toggle_indicator(id),
                Some(PanelHit::Header) => self.set_stage(Stage::Panel.on_header(hover)),
                None => {}
            }
        } else {
            self.set_stage(self.notch.stage.on_tap());
        }
    }

    fn hover_notch(&mut self, x: i32, y: i32) {
        self.set_stage(self.notch.stage.on_hover(self.settings.notch.expand_on_hover));
        let hit = if self.notch.stage == Stage::Panel && !self.animating() {
            self.notch.panel.hit(x, y)
        } else {
            None
        };
        if hit != self.notch.hover {
            self.notch.hover = hit;
            self.draw_notch();
        }
    }

    fn animating(&self) -> bool {
        !(self.notch.width.is_settled() && self.notch.height.is_settled())
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;
        self.notch.width.step(dt);
        self.notch.height.step(dt);
        if !self.animating() {
            self.notch.panel_fading = false;
        }
        self.place_notch();
        self.draw_notch();
    }

    // ---- config ------------------------------------------------------------

    fn poll_config(&mut self) {
        let stamp = config_stamp(self.store.path());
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
        let pins_changed = settings.taskbar.pinned != self.settings.taskbar.pinned;
        self.settings = settings;
        if pins_changed {
            self.tasks.pins = resolve_pins(&self.settings.taskbar.pinned);
        }
        self.apply_settings();
        self.refresh_tasks();
    }

    // ---- events ------------------------------------------------------------

    /// Returns false when the app should quit.
    fn handle(&mut self, events: Vec<window::Event>) -> bool {
        let notch_id = self.notch.pane.window.id();
        let bar_id = self.bar.window.id();
        for event in events {
            let on_notch = event.window == notch_id;
            let on_bar = event.window == bar_id;
            match event.kind {
                EventKind::MouseMove { x, y } if on_notch => {
                    self.notch.pane.window.track_leave();
                    self.hover_notch(x, y);
                }
                EventKind::MouseMove { x, y } if on_bar => {
                    self.bar.window.track_leave();
                    let hover = self.hit(x, y);
                    if hover != self.tasks.hover {
                        self.tasks.hover = hover;
                        self.draw_bar();
                    }
                }
                EventKind::MouseLeave if on_notch => {
                    self.notch.pane.window.leave_delivered();
                    self.set_stage(Stage::Pill.on_leave());
                }
                EventKind::MouseLeave if on_bar => {
                    self.bar.window.leave_delivered();
                    if self.tasks.hover.take().is_some() {
                        self.draw_bar();
                    }
                }
                // Each tap opens one step further; in the panel a tap on a
                // tile toggles that indicator and the header steps back.
                EventKind::Click { x, y } if on_notch => self.click_notch(x, y),
                EventKind::Click { x, y } if on_bar => self.click_bar(x, y),
                EventKind::RightClick { x, y } if on_bar => {
                    let keep = match self.hit(x, y) {
                        Some(Hit::Item(i)) => self.item_menu(i),
                        _ => self.general_menu(bar_id, self.settings.taskbar.edge == Edge::Bottom),
                    };
                    if !keep {
                        return false;
                    }
                }
                EventKind::RightClick { .. } if on_notch => {
                    if !self.general_menu(notch_id, false) {
                        return false;
                    }
                }
                EventKind::Timer(TIMER_CLOCK) => {
                    self.draw_notch();
                    self.schedule_clock();
                }
                EventKind::Timer(TIMER_CONFIG) => self.poll_config(),
                EventKind::Timer(TIMER_SAVE) => self.flush_save(),
                EventKind::Timer(TIMER_TASKS) => {
                    self.bar.window.kill_timer(TIMER_TASKS);
                    self.refresh_tasks();
                }
                EventKind::TasksChanged | EventKind::ForegroundChanged => {
                    self.bar.window.set_timer(TIMER_TASKS, TASKS_DEBOUNCE_MS);
                }
                // ABN_POSCHANGED: another AppBar (usually the Windows taskbar) moved.
                EventKind::AppBar { code: 1, .. } => self.relayout(),
                EventKind::AppBar { .. } => {}
                EventKind::Hotkey(HOTKEY_RESTORE) => {
                    tracing::warn!("emergency hotkey: restoring the Windows taskbar and quitting");
                    return false;
                }
                EventKind::ExplorerRestarted => {
                    tracing::info!("Explorer restarted; re-registering");
                    self.appbar.forget();
                    if let Some(mode) = self.applied_native {
                        sd_win::taskbar::reapply(mode);
                    }
                    self.refresh_monitor();
                    self.refresh_tasks();
                }
                EventKind::SettingChange => {
                    self.monitor = monitor::primary().unwrap_or(self.monitor);
                    self.apply_settings();
                }
                EventKind::DisplayChange | EventKind::DpiChanged => self.refresh_monitor(),
                EventKind::SensorsReady => {
                    if let Some(snap) = self.sensors.as_ref().and_then(Sensors::latest) {
                        // Graphs get only fresh values; the display may
                        // borrow for a moment after the notch opens.
                        self.snapshot = if self.carry_over > 0 {
                            self.carry_over -= 1;
                            snap.filled_from(&self.snapshot)
                        } else {
                            snap
                        };
                        let enabled = self.settings.sensors.indicators.to_set();
                        for id in enabled.iter() {
                            self.history[id.index()].push(snap.value(id));
                        }
                        if self.notch.stage.shows_indicators() && !self.animating() {
                            self.draw_notch();
                        }
                    }
                }
                EventKind::CloseRequested => return false,
                _ => {}
            }
        }
        true
    }
}

/// First start: copy the Windows taskbar's pins so the bar is not empty.
fn import_pins(store: &ConfigStore, settings: &mut Settings) {
    if settings.taskbar.pins_imported {
        return;
    }
    let pins = sd_win::shell::windows_pins();
    tracing::info!(count = pins.len(), "imported pins from the Windows taskbar");
    if settings.taskbar.pinned.is_empty() {
        settings.taskbar.pinned = pins;
    }
    settings.taskbar.pins_imported = true;
    if let Err(e) = store.save(settings) {
        tracing::warn!(error = %e, "could not save imported pins");
    }
}

/// Run the shell until the user quits. Returns the process exit code.
pub fn run(store: ConfigStore, mut settings: Settings, state_dir: PathBuf) -> ExitCode {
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

    // Undo anything a crashed or killed run left behind before changing
    // anything ourselves.
    sd_win::appbar::init(&state_dir);
    if sd_win::taskbar::init(&state_dir) {
        tracing::warn!("the Windows taskbar was restored after an unclean exit");
    }
    import_pins(&store, &mut settings);

    let mut shell = match Shell::new(store, settings) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "could not create the shell surfaces");
            sd_win::taskbar::restore_all();
            sd_win::console::error_box(
                "Serenity Dock",
                &format!("Serenity Dock could not start its windows.\n\n{e}\n\nDetails are in the log file."),
            );
            return ExitCode::FAILURE;
        }
    };
    tracing::info!("shell running");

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
    shell.flush_save();
    drop(shell);
    sd_win::taskbar::restore_all();
    tracing::info!("shell stopped; Windows taskbar restored");
    ExitCode::SUCCESS
}
