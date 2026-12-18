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
use std::time::{Duration, Instant, SystemTime};

use sd_core::backdrop::{self, Resolved};
use sd_core::config::{ConfigStore, Edge, LoadReport, PinnedApp, Settings};
use sd_core::geometry::{self, MonitorGeometry, Rect, px};
use sd_core::notch::{self as stage, PanelHit, PanelLayout, PanelSizes, Stage};
use sd_core::sensor::SensorId;
use sd_core::settings_ui::{Action, Outcome};
use sd_core::spring::{Spring, SpringParams};
use sd_core::style::{self, Metrics, Palette};
use sd_core::taskbar::{self as tb, AppKey, ClickAction, ItemMetrics, ResolvedPin, TaskItem, TaskWindow};
use sd_sensors::history::History;
use sd_sensors::{Command as SensorCommand, Quality, Sensors, Snapshot, format as sfmt};
use sd_win::appbar::AppBar;
use sd_win::comp::{Composition, Flush, Surface};
use sd_win::shell::IconPixels;
use sd_win::taskbar::Mode as TaskbarMode;
use sd_win::text::{self, Align, Text, TextFormat};
use sd_win::tray::Tray;
use sd_win::window::{self, EventKind, Window, WindowClass};
use sd_win::{OsResult, dwm, gfx, input, monitor, os, tasks, time};

use crate::mini_window::MiniWindow;
use crate::popup_menu::{Entry, PopupMenu};
use crate::settings_window::SettingsWindow;
use crate::tooltip_window::Tooltip;
use crate::tray_area::{TrayArea, TrayHit};
use sd_core::i18n as t;

const TIMER_CLOCK: usize = 1;
const TIMER_CONFIG: usize = 2;
const TIMER_TASKS: usize = 3;
const TIMER_SAVE: usize = 4;
const TIMER_TRAY: usize = 5;
const TIMER_TRAY_READD: usize = 6;
const TIMER_DRAG_HOVER: usize = 8;
/// Holding a dragged file over a running app's button this long brings the
/// app forward, as on the Windows taskbar.
const DRAG_HOVER_MS: u32 = 600;
/// Most files passed to an app from one drop.
const MAX_DROPPED_FILES: usize = 64;
/// Tray upkeep: drop icons of vanished apps, re-read Windows' choices.
const TRAY_UPKEEP_MS: u32 = 2000;
/// Toggles in the panel are saved once the user stops tapping for this long.
const SAVE_DEBOUNCE_MS: u32 = 800;
/// Samples kept per indicator for the panel's graphs (one minute at 1 s).
const HISTORY_LEN: usize = 60;
/// Tint over the frosted glass of menus and the tray panel: light enough
/// for the wallpaper to glow through, dark enough to read.
const POPUP_TINT: f64 = 0.42;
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
const CMD_AUTOSTART: u32 = 12;
const CMD_QUIT: u32 = 11;
const CMD_TASKMGR: u32 = 13;
const CMD_DESKTOP: u32 = 14;
const CMD_MINI: u32 = 15;
const CMD_MINI_TOP: u32 = 16;
const CMD_RESTORE: u32 = 20;
const CMD_MINIMIZE: u32 = 21;
const CMD_MAXIMIZE: u32 = 22;
/// One per window of an app with several: activates that window.
const CMD_WINDOW_FIRST: u32 = 100;
/// Most windows listed in a button's menu.
const MENU_WINDOWS: usize = 10;
const TIMER_MENU_AFTER_START: usize = 9;
const TIMER_TOOLTIP: usize = 10;
/// The pointer rests this long on a tray item before its tooltip shows.
const TOOLTIP_DELAY_MS: u32 = 500;
/// Time Start needs to close before our menu opens in its place.
const MENU_AFTER_START_MS: u32 = 180;

/// The switch knob: white in both themes, like most toggle switches.
const KNOB: style::Rgba = style::Rgba::rgb8(255, 255, 255);

/// `c` with its alpha multiplied by `a` (for fading layers in and out).
fn fade(c: style::Rgba, a: f32) -> style::Rgba {
    c.with_alpha(c.a * a.clamp(0.0, 1.0))
}

/// A window and the visual tree drawn into it. Field order matters: the
/// surface (composition target) must be dropped before its window.
pub(crate) struct Pane {
    pub(crate) surface: Surface,
    pub(crate) window: Window,
}

impl Pane {
    pub(crate) fn new(comp: &Composition, class: &Rc<WindowClass>, title: &str) -> OsResult<Pane> {
        let window = Window::create(class, title)?;
        let surface = Surface::new(comp, window.hwnd())?;
        Ok(Pane { surface, window })
    }

    pub(crate) fn place(&mut self, rect: Rect, radius: f64, flush: Flush) {
        self.window.set_bounds(rect);
        if let Err(e) = self.surface.set_size(rect.w, rect.h, radius as f32, flush) {
            tracing::warn!(error = %e, "resize failed");
        }
    }
}

struct Fonts {
    notch_small: TextFormat,
    notch_large: TextFormat,
    notch_date: TextFormat,
    sensors: TextFormat,
    system_icons: TextFormat,
    menu: TextFormat,
    tooltip: TextFormat,
    panel_clock: TextFormat,
    panel_date: TextFormat,
    panel_hint: TextFormat,
    group: TextFormat,
    tile_label: TextFormat,
    tile_value: TextFormat,
}

impl Fonts {
    fn new(text: &Text, scale: f64) -> OsResult<Fonts> {
        let s = |pt: f64| (pt * scale) as f32;
        Ok(Fonts {
            notch_small: text.format(s(13.0), 600, Align::Center)?,
            notch_large: text.format(s(30.0), 600, Align::Center)?,
            notch_date: text.format(s(13.0), 400, Align::Center)?,
            sensors: text.format(s(12.5), 500, Align::Center)?,
            system_icons: text.icon_format(s(14.0))?,
            menu: text.format(s(13.0), 400, Align::Leading)?,
            tooltip: text.format(s(12.0), 400, Align::Leading)?,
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

/// A tray item that can have a tooltip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TipTarget {
    Bar(TrayHit),
    Panel(sd_core::tray::IconKey),
}

/// What a context menu was opened for.
enum MenuKind {
    /// Empty space on the bar, or the notch.
    General,
    Item(TaskItem),
    /// Our own tray icon: the only place to quit from.
    Tray,
    /// The mini mode window.
    Mini,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Launcher,
    Item(usize),
    Tray(TrayHit),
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
    icons: HashMap<AppKey, IconSlot>,
    /// An app button being pressed or dragged.
    drag: Option<Drag>,
}

/// A press on an app button that may become a drag.
#[derive(Debug, Clone, Copy)]
struct Drag {
    /// Where the dragged button is in the row now.
    index: usize,
    start_x: i32,
    /// Moved far enough to be a drag rather than a click.
    moving: bool,
}

/// How far the pointer must travel before a press becomes a drag, logical px.
const DRAG_THRESHOLD: f64 = 6.0;

/// An app's icon in the cache. A failure is not final: a new app often has
/// no icon for its first moments, and the shell can fail once under load.
enum IconSlot {
    Ready(Rc<IconPixels>),
    Missing { tries: u8, next: Instant },
}

/// Attempts before an app keeps its placeholder until the next size change.
const ICON_TRIES: u8 = 6;
/// Wait between attempts, doubled each time (0.5 s, 1 s, 2 s, ...).
const ICON_RETRY: Duration = Duration::from_millis(500);

struct Shell {
    // Stopped first: the sensor thread posts to the bar window.
    sensors: Option<Sensors>,
    // Revoked while the bar window still exists.
    _drop_target: sd_win::dnd::DropTarget,
    /// The app button a file is held over during a drag.
    drag_hover: Option<usize>,
    /// A right click waiting for Start to close.
    pending_right_click: Option<(i32, i32)>,
    /// The tray item the pointer rests on, and its tooltip once shown.
    tip_target: Option<TipTarget>,
    tooltip: Option<Tooltip>,
    // Removed while the bar window (its owner) still exists.
    tray: Tray,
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
    // Before the compositor and window class it was created from.
    settings_win: Option<SettingsWindow>,
    /// The mini mode window, while it is on.
    mini: Option<MiniWindow>,
    /// The sensor thread is running (something on screen shows readings).
    sensors_running: bool,
    tray_area: TrayArea,
    /// The open context menu and what it belongs to.
    menu: Option<(MenuKind, PopupMenu)>,
    tasks: Tasks,
    fonts: Fonts,
    text: Text,
    // Kept alive for the dispatcher queue and compositor; dropped late.
    comp: Composition,
    class: Rc<WindowClass>,

    store: ConfigStore,
    settings: Settings,
    config_stamp: Option<SystemTime>,
    applied_taskbar: Option<TaskbarMode>,
    /// The Windows taskbar's band the dock sits in (bottom edge), physical px.
    band: Option<Rect>,
    /// Windows' taskbar size choice, re-read with the band.
    taskbar_size: style::TaskbarSize,
    /// Small buttons in use now (always, or because the apps no longer fit).
    small_buttons: bool,
    /// Last value written to the Run key this session.
    applied_autostart: Option<bool>,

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
        let metrics = Metrics::new(f64::from(settings.taskbar.height), false);
        let fonts = Fonts::new(&text, monitor.scale())?;
        let (w, h) = metrics.notch_collapsed;
        let notch = Notch {
            pane: notch_pane,
            width: Spring::new(w, SpringParams::BOUNCY).with_epsilon(0.2),
            height: Spring::new(h, SpringParams::BOUNCY).with_epsilon(0.2),
            stage: Stage::Pill,
            panel: PanelLayout::new(PanelSizes::DEFAULT, monitor.scale()),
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
            drag: None,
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

        // Events queued from hooks and sent messages wake the loop through
        // the bar window.
        sd_win::window::set_wake_window(bar.window.hwnd().0 as isize);
        let tray = Tray::new(bar.window.hwnd(), "Serenity Dock");
        let drop_target = sd_win::dnd::DropTarget::register(bar.window.hwnd(), bar.window.id());
        let mut shell = Shell {
            sensors,
            _drop_target: drop_target,
            drag_hover: None,
            pending_right_click: None,
            tip_target: None,
            tooltip: None,
            tray,
            settings_win: None,
            mini: None,
            sensors_running: false,
            tray_area: TrayArea::new(),
            menu: None,
            applied_autostart: None,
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
            comp,
            class,
            store,
            settings,
            config_stamp: stamp,
            applied_taskbar: None,
            band: None,
            taskbar_size: os::taskbar_size(),
            small_buttons: false,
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
        shell.tray.add();
        shell.refresh_tasks();
        shell.notch.pane.window.set_timer(TIMER_CONFIG, CONFIG_POLL_MS);
        shell.schedule_clock();
        Ok(shell)
    }

    /// Recompute everything that depends on settings or on the OS state, and
    /// apply it. Called at start, on config reload and on WM_SETTINGCHANGE.
    fn apply_settings(&mut self) {
        let mode = self.taskbar_mode();
        if self.applied_taskbar != Some(mode) {
            tracing::info!(?mode, "Windows taskbar mode");
            sd_win::taskbar::apply(mode);
            self.applied_taskbar = Some(mode);
            // The band appears or goes: the work area changes with it.
            self.monitor = monitor::primary().unwrap_or_else(fallback_monitor);
        }
        self.band = self.read_band();
        self.taskbar_size = os::taskbar_size();

        self.sync_tray();

        let autostart = self.settings.general.start_with_windows;
        if self.applied_autostart != Some(autostart) {
            match std::env::current_exe() {
                Ok(exe) => match sd_win::autostart::sync(autostart, &exe) {
                    Ok(()) => self.applied_autostart = Some(autostart),
                    Err(e) => tracing::warn!(error = %e, "could not update start with Windows"),
                },
                Err(e) => tracing::warn!(error = %e, "own executable path unknown"),
            }
        }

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
        self.update_metrics();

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
        let settings_look = self.settings_backdrop();
        if let Some(win) = self.settings_win.as_mut() {
            win.restyle(&self.settings, dark, settings_look);
            win.draw(&self.settings);
        }
        self.sync_mini();
        // A tooltip already up keeps its old language and look: take it down.
        self.tip_hover(None);
        // Indicators switched off while the panel was open: back to the pill.
        if !self.settings.notch.indicators && self.notch.stage == Stage::Panel {
            self.set_stage(Stage::Pill);
        }
        self.relayout();
    }

    /// Serenity Dock is the taskbar: the Windows one is out of sight while
    /// the dock shows. At the bottom the dock takes over its band.
    fn taskbar_mode(&self) -> TaskbarMode {
        match (self.settings.taskbar.enabled, self.settings.taskbar.edge) {
            (false, _) => TaskbarMode::Restored,
            (true, Edge::Bottom) => TaskbarMode::Band,
            (true, Edge::Top) => TaskbarMode::AutoHide,
        }
    }

    /// The dock's band: from the bottom of the work area to the bottom of
    /// the monitor. The work area is the one and only measure here: it is
    /// exactly where Windows stops maximized windows, in every taskbar size
    /// (small buttons, small, medium, large) and at every scale. The
    /// taskbar's own rectangle is not consulted: for a hidden taskbar it
    /// does not match the band, and checking it made the dock fall back to
    /// a fixed height.
    fn read_band(&self) -> Option<Rect> {
        if self.applied_taskbar != Some(TaskbarMode::Band) {
            return None;
        }
        tb::band_from_work_area(self.monitor.bounds, self.monitor.work)
    }

    /// Re-read the band (Explorer may move or resize it); true when it changed.
    fn check_band(&mut self) -> bool {
        if let Some(fresh) = monitor::primary()
            && fresh.dpi == self.monitor.dpi
        {
            self.monitor.work = fresh.work;
            self.monitor.bounds = fresh.bounds;
        }
        let band = self.read_band();
        let size = os::taskbar_size();
        if band == self.band && size == self.taskbar_size {
            return false;
        }
        tracing::info!(?band, ?size, "Windows taskbar band or size changed");
        self.band = band;
        self.taskbar_size = size;
        self.update_metrics();
        true
    }

    /// Whether Windows would use small buttons now: always, never, or
    /// when the apps no longer fit at the normal size.
    fn wants_small_buttons(&mut self) -> bool {
        match self.taskbar_size.small_buttons {
            style::SmallButtons::Always => true,
            style::SmallButtons::Never => false,
            style::SmallButtons::WhenFull => {
                let scale = self.monitor.scale();
                let normal = Metrics::new(self.metrics.bar.height, false);
                let m = ItemMetrics {
                    button: px(normal.hit_target, scale),
                    gap: px(normal.icon_gap, scale),
                    padding: px(8.0, scale),
                };
                let tray_w = self.tray_area.layout(self.bar_rect.w, self.bar_rect.h, scale);
                let count = self.tasks.items.len();
                let (_, shown) = tb::layout_buttons(
                    self.bar_rect.w,
                    self.bar_rect.h,
                    tray_w,
                    count,
                    m,
                    self.settings.taskbar.alignment,
                );
                shown.len() < count
            }
        }
    }

    /// Sizes follow the band's height when the dock sits in it.
    fn update_metrics(&mut self) {
        // The band is Windows' own size; at the top edge, Windows' size
        // choice where it has one, else the setting.
        let height = match (self.band, self.taskbar_size.height) {
            (Some(b), _) => (f64::from(b.h) / self.monitor.scale()).round(),
            (None, Some(h)) => h,
            (None, None) => f64::from(self.settings.taskbar.height),
        };
        let icon_before = self.metrics.icon;
        self.metrics = Metrics::new(height, self.small_buttons);
        if self.tray_area.set_compact(self.small_buttons) {
            self.tray_area.close_overflow();
        }
        if icon_before != self.metrics.icon {
            // Icons are cached per size: reload now, not on the next window
            // change, or the bar shows placeholders until then.
            self.tasks.icons.clear();
            self.load_icons();
        }
    }

    fn rebuild_fonts(&mut self) {
        match Fonts::new(&self.text, self.monitor.scale()) {
            Ok(f) => self.fonts = f,
            Err(e) => tracing::warn!(error = %e, "font rebuild failed"),
        }
    }

    fn refresh_monitor(&mut self) {
        let before = self.monitor;
        self.monitor = monitor::primary().unwrap_or_else(fallback_monitor);
        if self.monitor.dpi != before.dpi {
            self.rebuild_fonts();
            // Icons are cached per size: reload now, not on the next window
            // change, or the bar shows placeholders until then.
            self.tasks.icons.clear();
            self.load_icons();
            // The mini window is sized for one scale: reopen it.
            self.mini = None;
            self.sync_mini();
        }
        self.check_band();
        self.relayout();
    }

    // ---- mini mode ---------------------------------------------------------

    /// Open, close or restyle the mini window to match the settings.
    fn sync_mini(&mut self) {
        let want = self.settings.mini.enabled;
        let top = self.settings.mini.always_on_top;
        let (resolved, palette) = self.popup_look();
        match (want, self.mini.is_some()) {
            (true, false) => match MiniWindow::open(
                &self.comp,
                &self.class,
                &self.text,
                self.settings.mini.position,
                self.monitor,
                top,
                resolved,
                &palette,
            ) {
                Ok(m) => {
                    tracing::info!("mini mode on");
                    self.mini = Some(m);
                }
                Err(e) => tracing::warn!(error = %e, "mini window could not open"),
            },
            (false, true) => {
                tracing::info!("mini mode off");
                self.mini = None;
            }
            (true, true) => {
                if let Some(m) = self.mini.as_mut() {
                    m.restyle(resolved, &palette, top);
                }
            }
            (false, false) => {}
        }
        self.sync_sensors();
        self.draw_mini();
    }

    fn draw_mini(&self) {
        let Some(m) = &self.mini else { return };
        let dark = style::is_dark(self.settings.appearance.theme, os::apps_use_dark_theme());
        m.draw(
            &self.snapshot,
            self.settings.sensors.indicators.to_set(),
            &self.popup_look().1,
            dark,
            self.settings.general.language,
        );
    }

    /// The sensor thread runs while the open notch or the mini window shows
    /// readings, and sleeps otherwise.
    fn sync_sensors(&mut self) {
        let notch = self.settings.notch.indicators && self.notch.stage.shows_indicators();
        let want = notch || self.mini.is_some();
        if want == self.sensors_running {
            return;
        }
        let Some(s) = &self.sensors else { return };
        if want {
            self.carry_over = CARRY_OVER_SAMPLES;
        }
        s.send(if want {
            SensorCommand::Resume
        } else {
            SensorCommand::Pause
        });
        self.sensors_running = want;
    }

    fn mini_event(&mut self, kind: EventKind) {
        match kind {
            EventKind::MouseDown { .. } => {
                self.menu = None;
                if let Some(m) = self.mini.as_mut() {
                    m.press();
                }
            }
            EventKind::MouseMove { .. } => {
                if let Some(m) = self.mini.as_mut()
                    && m.dragging()
                {
                    m.drag();
                }
            }
            EventKind::Click { .. } | EventKind::CaptureLost => {
                let text = &self.text;
                if let Some(pos) = self.mini.as_mut().and_then(|m| m.release(text)) {
                    self.settings.mini.position = Some(pos);
                    self.save_pending = true;
                    self.notch.pane.window.set_timer(TIMER_SAVE, SAVE_DEBOUNCE_MS);
                    // It may have changed size on another monitor.
                    self.draw_mini();
                }
            }
            EventKind::RightClick { .. } => {
                let lang = self.settings.general.language;
                let entries = vec![
                    Entry::Check {
                        id: CMD_MINI_TOP,
                        label: t::menu::ALWAYS_ON_TOP.get(lang).into(),
                        checked: self.settings.mini.always_on_top,
                    },
                    Entry::Separator,
                    Entry::item(CMD_MINI, t::menu::CLOSE_MINI.get(lang), true),
                ];
                self.open_menu(MenuKind::Mini, entries, false);
            }
            _ => {}
        }
    }

    /// Place the bar: in the Windows taskbar's band at the bottom, in a band
    /// of our own at the top, and only floating if neither is available.
    fn compute_bar(&mut self) -> Rect {
        let scale = self.monitor.scale();
        let layout = self.metrics.bar;
        let tb_settings = &self.settings.taskbar;
        if let Some(band) = self.band {
            // Windows already keeps maximized windows out of this band; a
            // second reservation would only fight it.
            // Like the Windows taskbar: the whole band, edge to edge.
            self.appbar.remove();
            return band;
        }
        if self.applied_taskbar == Some(TaskbarMode::Band) {
            // Windows has not reserved its band yet (Explorer is still
            // applying the change). Never reserve a second band under it;
            // float at the bottom until the work area arrives, which the
            // work-area broadcast or the 2 s check picks up.
            self.appbar.remove();
            return geometry::bar_rect(self.monitor.bounds, tb_settings.edge, layout, scale);
        }
        if tb_settings.enabled {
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
        geometry::bar_rect(self.monitor.bounds, tb_settings.edge, layout, scale)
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
            self.monitor.scale(),
        )
    }

    fn relayout(&mut self) {
        let scale = self.monitor.scale();
        let before = self.bar_rect;
        self.bar_rect = self.compute_bar();
        if self.bar_rect != before {
            // Everything needed to check the dock against maximized windows.
            tracing::info!(
                monitor = ?self.monitor.bounds,
                work_area = ?self.monitor.work,
                band = ?self.band,
                dock = ?self.bar_rect,
                dpi = self.monitor.dpi,
                "dock placed"
            );
        }
        // In the taskbar's band the dock is square like the taskbar, so its
        // top line runs straight along the edge of maximized windows.
        let bar_radius = if self.band.is_some() {
            0.0
        } else {
            geometry::corner_radius(self.bar_rect, self.settings.appearance.corner_radius, scale)
        };
        let flush = match self.settings.taskbar.edge {
            Edge::Bottom => Flush::Bottom,
            Edge::Top => Flush::Top,
        };
        self.bar.place(self.bar_rect, bar_radius, flush);
        self.appbar.window_moved();
        self.layout_buttons();

        self.notch.panel = PanelLayout::new(PanelSizes::DEFAULT, scale);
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
        let small = self.wants_small_buttons();
        if small != self.small_buttons {
            self.small_buttons = small;
            self.update_metrics();
        }
        let scale = self.monitor.scale();
        self.tray_area
            // 16 logical pixels, the size Windows draws tray icons at.
            .set_icon_px(px(16.0, scale));
        let tray_w = self.tray_area.layout(self.bar_rect.w, self.bar_rect.h, scale);
        let (launcher, buttons) = tb::layout_buttons(
            self.bar_rect.w,
            self.bar_rect.h,
            tray_w,
            self.tasks.items.len(),
            self.item_metrics(),
            self.settings.taskbar.alignment,
        );
        self.tasks.launcher = launcher;
        self.tasks.buttons = buttons;
        self.publish_drop_targets();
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
        self.notch.pane.place(rect, radius, Flush::Top);
    }

    // ---- tasks -------------------------------------------------------------

    fn refresh_tasks(&mut self) {
        // Other always-on-top windows can come and go; stay in front of them.
        if !self.fullscreen {
            self.bar.window.raise_topmost();
            self.notch.pane.window.raise_topmost();
            if let Some(m) = &self.mini {
                m.raise();
            }
        }
        let t = &mut self.tasks;
        t.windows = t.tracker.refresh();
        t.foreground = tasks::foreground();
        t.items = tb::build_items(&t.pins, &t.windows, t.foreground, &t.order);
        // The whole row as it stands: kept across refreshes, changed by drags.
        t.order = t.items.iter().map(|i| i.key.clone()).collect();
        if t.drag.is_some_and(|d| d.index >= t.items.len()) {
            t.drag = None;
        }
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

    /// Some app still shows a placeholder and its next attempt is due.
    fn icon_retry_due(&self) -> bool {
        let now = Instant::now();
        self.tasks.items.iter().any(|item| {
            matches!(self.tasks.icons.get(&item.key),
                Some(IconSlot::Missing { tries, next }) if *tries < ICON_TRIES && now >= *next)
        })
    }

    fn load_icons(&mut self) {
        let size = px(self.metrics.icon, self.monitor.scale());
        let own_exe = std::env::current_exe()
            .ok()
            .map(|p| p.to_string_lossy().to_lowercase());
        let t = &mut self.tasks;
        if t.icons.len() > ICON_CACHE_MAX {
            t.icons.clear();
        }
        let now = Instant::now();
        for item in &t.items {
            match t.icons.get(&item.key) {
                Some(IconSlot::Ready(_)) => continue,
                Some(IconSlot::Missing { tries, next }) if *tries >= ICON_TRIES || now < *next => continue,
                _ => {}
            }
            let tries = match t.icons.get(&item.key) {
                Some(IconSlot::Missing { tries, .. }) => *tries,
                _ => 0,
            };
            // Our own windows (settings, mini mode) use the app logo; the
            // executable has no icon resource of its own.
            let ours = item
                .launch
                .as_deref()
                .is_some_and(|l| own_exe.as_deref() == Some(l.to_lowercase().as_str()));
            let icon = if ours {
                let dark_mark = !style::is_dark(self.settings.appearance.theme, os::apps_use_dark_theme());
                Some(sd_win::icon::logo_pixels(size as u32, dark_mark))
            } else {
                item.launch
                    .as_deref()
                    .and_then(|target| sd_win::shell::icon(target, size))
                    // The program has no icon the shell can read (or not
                    // yet): take the one its window shows.
                    .or_else(|| {
                        item.windows
                            .iter()
                            .find_map(|w| sd_win::icon::window_icon(*w, size))
                    })
            };
            let slot = match icon {
                Some(i) => IconSlot::Ready(Rc::new(i)),
                None => {
                    if tries + 1 == ICON_TRIES {
                        // What to look at when a button keeps its placeholder.
                        tracing::info!(title = %item.title, launch = ?item.launch, "no icon for app; showing a placeholder");
                    }
                    IconSlot::Missing {
                        tries: tries + 1,
                        next: now + ICON_RETRY * 2u32.pow(u32::from(tries)),
                    }
                }
            };
            t.icons.insert(item.key.clone(), slot);
        }
    }

    fn check_fullscreen(&mut self) {
        let full = self.tasks.foreground.is_some_and(|fg| {
            tasks::window_rect(fg).is_some_and(|r| {
                tb::is_fullscreen(
                    r,
                    self.monitor.bounds,
                    &tasks::class_name(fg),
                    tasks::is_maximized(fg),
                )
            })
        });
        if full != self.fullscreen {
            self.fullscreen = full;
            tracing::debug!(full, "fullscreen app in front");
            self.update_visibility();
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if let Some(t) = self.tray_area.hit(x, y) {
            return Some(Hit::Tray(t));
        }
        if self.tasks.launcher.contains(x, y) {
            return Some(Hit::Launcher);
        }
        tb::hit_test(&self.tasks.buttons, x, y).map(Hit::Item)
    }

    /// Left button down on the bar: an app button may be dragged from here.
    /// The Start button stays where it is.
    fn press_bar(&mut self, x: i32, y: i32) {
        if let Some(Hit::Item(index)) = self.hit(x, y) {
            self.tasks.drag = Some(Drag {
                index,
                start_x: x,
                moving: false,
            });
            // Keep the moves coming while the pointer leaves the bar.
            self.bar.window.capture();
        }
    }

    /// The pointer moved with an app button held: once past the threshold,
    /// the button follows it slot by slot and the others make room.
    fn drag_to(&mut self, x: i32) {
        let threshold = px(DRAG_THRESHOLD, self.monitor.scale());
        let t = &mut self.tasks;
        let Some(mut drag) = t.drag else { return };
        if !drag.moving && (x - drag.start_x).abs() < threshold {
            return;
        }
        drag.moving = true;
        if let Some(to) = tb::drop_slot(&t.buttons, x)
            && to != drag.index
            && to < t.items.len()
        {
            tb::move_item(&mut t.items, drag.index, to);
            drag.index = to;
            t.order = t.items.iter().map(|i| i.key.clone()).collect();
        }
        t.hover = Some(Hit::Item(drag.index));
        t.drag = Some(drag);
        self.draw_bar();
    }

    /// Button released or capture lost. Returns true when a drag ended (the
    /// release is then not a click). A drag that moved pinned apps saves
    /// their new order.
    fn end_drag(&mut self) -> bool {
        let Some(drag) = self.tasks.drag.take() else {
            return false;
        };
        Window::release_capture();
        if !drag.moving {
            return false;
        }
        let pinned: Vec<PinnedApp> = self
            .tasks
            .items
            .iter()
            .filter_map(|i| i.pin.and_then(|p| self.tasks.pins.get(p)))
            .map(|p| p.pin.clone())
            .collect();
        let mut reordered = pinned;
        // Pins that could not be resolved keep their place at the end.
        for p in &self.settings.taskbar.pinned {
            if !reordered.iter().any(|r| r.target == p.target) {
                reordered.push(p.clone());
            }
        }
        if reordered != self.settings.taskbar.pinned {
            self.settings.taskbar.pinned = reordered;
            self.pins_changed();
        } else {
            self.layout_buttons();
            self.draw_bar();
        }
        true
    }

    // ---- files dragged onto the dock -----------------------------------------

    /// Tell the drop target where the app buttons are and which can open
    /// files: anything with a program or shortcut to start (not Store apps,
    /// which take no file arguments this way).
    fn publish_drop_targets(&self) {
        let (bx, by) = (self.bar_rect.x, self.bar_rect.y);
        let targets = self
            .tasks
            .buttons
            .iter()
            .zip(&self.tasks.items)
            .map(|(r, item)| {
                let opens = item.launch.as_deref().is_some_and(|l| !l.starts_with("shell:"));
                (Rect::new(r.x + bx, r.y + by, r.w, r.h), opens)
            })
            .collect();
        sd_win::dnd::set_targets(targets);
    }

    /// A drag moved over the bar (screen coordinates).
    fn drag_over(&mut self, x: i32, y: i32) {
        let hit = match self.hit(x - self.bar_rect.x, y - self.bar_rect.y) {
            Some(Hit::Item(i)) => Some(i),
            _ => None,
        };
        if hit == self.drag_hover {
            return;
        }
        self.drag_hover = hit;
        self.bar.window.kill_timer(TIMER_DRAG_HOVER);
        if hit.is_some() {
            self.bar.window.set_timer(TIMER_DRAG_HOVER, DRAG_HOVER_MS);
        }
        self.tasks.hover = hit.map(Hit::Item);
        self.draw_bar();
    }

    fn drag_left(&mut self) {
        self.bar.window.kill_timer(TIMER_DRAG_HOVER);
        if self.drag_hover.take().is_some() {
            self.tasks.hover = None;
            self.draw_bar();
        }
    }

    /// Held long enough over a running app: bring it forward, so the file
    /// can be dropped into its window.
    fn drag_hover_elapsed(&mut self) {
        self.bar.window.kill_timer(TIMER_DRAG_HOVER);
        if let Some(window) = self
            .drag_hover
            .and_then(|i| self.tasks.items.get(i))
            .and_then(|item| item.windows.first().copied())
        {
            tasks::activate(window);
        }
    }

    /// Files dropped on a button: open them with that app.
    fn files_dropped(&mut self, x: i32, y: i32) {
        let files = sd_win::dnd::take_files();
        let Some(Hit::Item(i)) = self.hit(x - self.bar_rect.x, y - self.bar_rect.y) else {
            return;
        };
        let Some(target) = self.tasks.items.get(i).and_then(|it| it.launch.clone()) else {
            return;
        };
        let args = files
            .iter()
            .take(MAX_DROPPED_FILES)
            .filter(|f| !f.contains('"'))
            .map(|f| format!("\"{f}\""))
            .collect::<Vec<_>>()
            .join(" ");
        if args.is_empty() {
            return;
        }
        tracing::info!(count = files.len(), %target, "files dropped on the dock");
        if let Err(e) = sd_win::shell::open(&target, Some(&args)) {
            tracing::warn!(error = %e, %target, "could not open the dropped files");
        }
    }

    /// A right click on the bar, once nothing of the shell is in the way.
    fn right_click_bar(&mut self, x: i32, y: i32) {
        match self.hit(x, y) {
            Some(Hit::Tray(TrayHit::Icon(key))) => {
                if let Some(anchor) = self.tray_anchor(key) {
                    self.tray_area.click(key, true, anchor);
                }
            }
            Some(Hit::Tray(TrayHit::Chevron | TrayHit::System)) => {}
            Some(Hit::Item(i)) => self.item_menu(i),
            _ => self.general_menu(self.settings.taskbar.edge == Edge::Bottom),
        }
    }

    fn click_bar(&mut self, x: i32, y: i32) {
        self.menu = None;
        let hit = self.hit(x, y);
        // Any click on the dock other than the chevron closes the tray panel.
        if !matches!(hit, Some(Hit::Tray(TrayHit::Chevron))) {
            self.close_overflow();
        }
        match hit {
            Some(Hit::Launcher) => input::open_start_menu(),
            Some(Hit::Tray(TrayHit::Chevron)) => self.toggle_overflow(),
            Some(Hit::Tray(TrayHit::System)) => {
                self.close_overflow();
                input::open_quick_settings();
            }
            Some(Hit::Tray(TrayHit::Icon(key))) => {
                self.close_overflow();
                if let Some(anchor) = self.tray_anchor(key) {
                    self.tray_area.click(key, false, anchor);
                }
            }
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

    /// The name Windows shows for an app: its pin's name, else its
    /// program's name, else the window title.
    fn app_name(&self, item: &TaskItem) -> String {
        item.pin
            .and_then(|p| self.tasks.pins.get(p))
            .and_then(|p| p.pin.name.clone())
            .or_else(|| {
                item.launch
                    .as_deref()
                    .filter(|l| !l.starts_with("shell:"))
                    .and_then(|l| Path::new(l).file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| item.title.clone())
    }

    /// Right click on an app's button, laid out like the Windows taskbar's:
    /// its windows (when several), the app itself, pin or unpin, the window
    /// commands (one window) and close.
    fn item_menu(&mut self, i: usize) {
        let lang = self.settings.general.language;
        let Some(item) = self.tasks.items.get(i).cloned() else {
            return;
        };
        let mut entries = Vec::new();
        if item.windows.len() > 1 {
            for (n, w) in item.windows.iter().take(MENU_WINDOWS).enumerate() {
                let title = self
                    .tasks
                    .windows
                    .iter()
                    .find(|tw| tw.hwnd == *w)
                    .map(|tw| tw.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| self.app_name(&item));
                let short: String = if title.chars().count() > 40 {
                    title
                        .chars()
                        .take(39)
                        .chain(std::iter::once('\u{2026}'))
                        .collect()
                } else {
                    title
                };
                entries.push(Entry::item(CMD_WINDOW_FIRST + n as u32, short, true));
            }
            entries.push(Entry::Separator);
        }
        entries.push(Entry::item(
            CMD_LAUNCH,
            self.app_name(&item),
            item.launch.is_some(),
        ));
        if item.pin.is_some() {
            entries.push(Entry::item(CMD_UNPIN, t::menu::UNPIN.get(lang), true));
        } else {
            entries.push(Entry::item(
                CMD_PIN,
                t::menu::PIN.get(lang),
                item.launch.is_some(),
            ));
        }
        if let [only] = item.windows[..] {
            let (min, max) = (tasks::is_minimized(only), tasks::is_maximized(only));
            entries.push(Entry::Separator);
            entries.push(Entry::item(CMD_RESTORE, t::menu::RESTORE.get(lang), min || max));
            entries.push(Entry::item(CMD_MINIMIZE, t::menu::MINIMIZE.get(lang), !min));
            entries.push(Entry::item(CMD_MAXIMIZE, t::menu::MAXIMIZE.get(lang), !max));
        }
        if item.is_running() {
            let label = if item.windows.len() > 1 {
                t::menu::CLOSE_ALL.get(lang)
            } else {
                t::menu::CLOSE_WINDOW.get(lang)
            };
            if item.windows.len() == 1 {
                entries.push(Entry::Separator);
            }
            entries.push(Entry::item(CMD_CLOSE, label, true));
        }
        self.open_menu(
            MenuKind::Item(item),
            entries,
            self.settings.taskbar.edge == Edge::Bottom,
        );
    }

    /// Empty space on the bar: what the Windows taskbar offers. Settings
    /// and quit live on our tray icon, like other apps.
    fn general_menu(&mut self, above: bool) {
        let lang = self.settings.general.language;
        let entries = vec![
            Entry::item(CMD_TASKMGR, t::menu::TASK_MANAGER.get(lang), true),
            Entry::item(CMD_DESKTOP, t::menu::SHOW_DESKTOP.get(lang), true),
        ];
        self.open_menu(MenuKind::General, entries, above);
    }

    /// Right click on our own tray icon.
    fn tray_menu(&mut self) {
        let lang = self.settings.general.language;
        let entries = vec![
            Entry::item(CMD_SETTINGS, t::menu::SETTINGS.get(lang), true),
            Entry::Check {
                id: CMD_MINI,
                label: t::menu::MINI_MODE.get(lang).into(),
                checked: self.settings.mini.enabled,
            },
            Entry::Check {
                id: CMD_AUTOSTART,
                label: t::menu::START_WITH_WINDOWS.get(lang).into(),
                checked: self.settings.general.start_with_windows,
            },
            Entry::Separator,
            Entry::item(CMD_QUIT, t::menu::QUIT.get(lang), true),
        ];
        self.open_menu(MenuKind::Tray, entries, true);
    }

    /// Acrylic look for menus and panels: blurred, tinted enough to read.
    fn popup_look(&self) -> (Resolved, style::Palette) {
        let dark = style::is_dark(self.settings.appearance.theme, os::apps_use_dark_theme());
        let mut look = self.settings.appearance.clone();
        look.opacity = POPUP_TINT;
        let resolved = backdrop::frosted(self.build, os::transparency_enabled());
        (resolved, style::Palette::new(dark, &look))
    }

    // ---- tooltips -----------------------------------------------------------

    /// The pointer now rests on `target` (or on nothing): restart the
    /// tooltip delay, and take down a tooltip that no longer fits.
    fn tip_hover(&mut self, target: Option<TipTarget>) {
        if target == self.tip_target {
            return;
        }
        self.tip_target = target;
        self.tooltip = None;
        self.bar.window.kill_timer(TIMER_TOOLTIP);
        if target.is_some() {
            self.bar.window.set_timer(TIMER_TOOLTIP, TOOLTIP_DELAY_MS);
        }
    }

    /// The delay passed: show the tooltip for what the pointer rests on, in
    /// the chosen language (an app's own text stays as the app wrote it).
    fn show_tooltip(&mut self) {
        self.bar.window.kill_timer(TIMER_TOOLTIP);
        let lang = self.settings.general.language;
        let bar = |r: Rect| Rect::new(self.bar_rect.x + r.x, self.bar_rect.y + r.y, r.w, r.h);
        let Some((body, anchor)) = (match self.tip_target {
            Some(TipTarget::Bar(TrayHit::Icon(key))) => self
                .tray_area
                .tip_text(key)
                .zip(self.tray_area.button_rect(key).map(bar)),
            Some(TipTarget::Bar(TrayHit::Chevron)) => {
                let text = if self.tray_area.overflow_is_open() {
                    t::tip::HIDE_HIDDEN
                } else {
                    t::tip::SHOW_HIDDEN
                };
                self.tray_area
                    .chevron_rect()
                    .map(|r| (text.get(lang).to_owned(), bar(r)))
            }
            Some(TipTarget::Bar(TrayHit::System)) => self
                .tray_area
                .system_rect()
                .map(|r| (self.tray_area.system_tip(lang), bar(r))),
            Some(TipTarget::Panel(key)) => self
                .tray_area
                .tip_text(key)
                .zip(self.tray_area.overflow_cell_screen(key)),
            None => None,
        }) else {
            return;
        };
        let (resolved, palette) = self.popup_look();
        let above = self.settings.taskbar.edge == Edge::Bottom;
        match Tooltip::show(
            &self.comp,
            &self.class,
            &self.text,
            &self.fonts.tooltip,
            &body,
            anchor,
            self.monitor.bounds,
            above,
            self.monitor.scale(),
            resolved,
            &palette,
        ) {
            Ok(tip) => self.tooltip = Some(tip),
            Err(e) => tracing::warn!(error = %e, "tooltip could not open"),
        }
    }

    fn open_menu(&mut self, kind: MenuKind, entries: Vec<Entry>, above: bool) {
        self.tip_hover(None);
        // One menu at a time. The tray panel stays under a menu opened from
        // an icon in it (our own tray icon); menus of the dock replace it.
        self.menu = None;
        if matches!(kind, MenuKind::General | MenuKind::Item(_)) {
            self.close_overflow();
        }
        let (resolved, palette) = self.popup_look();
        let scale = self.monitor.scale();
        match PopupMenu::open(
            &self.comp,
            &self.class,
            entries,
            input::cursor_pos(),
            above,
            self.monitor.bounds,
            scale,
            resolved,
            &palette,
        ) {
            Ok(menu) => {
                menu.draw(&palette, &self.fonts.menu, scale as f32);
                self.menu = Some((kind, menu));
            }
            Err(e) => tracing::warn!(error = %e, "menu could not open"),
        }
    }

    fn menu_event(&mut self, kind: EventKind) -> bool {
        let (_, palette) = self.popup_look();
        let scale = self.monitor.scale() as f32;
        match kind {
            EventKind::MouseMove { x, y } => {
                if let Some((_, m)) = self.menu.as_mut()
                    && m.hover(x, y)
                {
                    m.draw(&palette, &self.fonts.menu, scale);
                }
            }
            EventKind::MouseLeave => {
                if self.menu.as_mut().is_some_and(|(_, m)| m.left()) {
                    self.menu = None;
                }
            }
            EventKind::Click { x, y } | EventKind::RightClick { x, y } => {
                let picked = self.menu.as_ref().and_then(|(_, m)| m.pick(x, y));
                if let Some(cmd) = picked
                    && let Some((what, _)) = self.menu.take()
                {
                    return self.run_menu(what, cmd);
                }
            }
            _ => {}
        }
        true
    }

    /// Carry out a menu pick. Returns false when the app should quit.
    fn run_menu(&mut self, what: MenuKind, cmd: u32) -> bool {
        match (what, cmd) {
            (MenuKind::Item(item), CMD_LAUNCH) => self.launch(&item),
            (MenuKind::Item(item), CMD_PIN) => self.pin(&item),
            (MenuKind::Item(item), CMD_UNPIN) => {
                if let Some(p) = item.pin {
                    self.unpin(p);
                }
            }
            (MenuKind::Item(item), CMD_CLOSE) => item.windows.iter().for_each(|h| tasks::close(*h)),
            (MenuKind::Item(item), CMD_RESTORE) => item.windows.iter().for_each(|h| tasks::restore(*h)),
            (MenuKind::Item(item), CMD_MINIMIZE) => item.windows.iter().for_each(|h| tasks::minimize(*h)),
            (MenuKind::Item(item), CMD_MAXIMIZE) => item.windows.iter().for_each(|h| tasks::maximize(*h)),
            (MenuKind::Item(item), c) if c >= CMD_WINDOW_FIRST => {
                if let Some(w) = item.windows.get((c - CMD_WINDOW_FIRST) as usize) {
                    tasks::activate(*w);
                }
            }
            (_, CMD_TASKMGR) => {
                if let Err(e) = sd_win::shell::open("taskmgr.exe", None) {
                    tracing::warn!(error = %e, "could not open Task Manager");
                }
            }
            (_, CMD_DESKTOP) => input::show_desktop(),
            (_, CMD_SETTINGS) => self.open_settings(),
            (MenuKind::Tray, CMD_AUTOSTART) => {
                self.settings.general.start_with_windows = !self.settings.general.start_with_windows;
                self.apply_settings();
                self.save_settings();
            }
            (MenuKind::Tray, CMD_QUIT) => return false,
            (MenuKind::Tray | MenuKind::Mini, CMD_MINI) => {
                self.settings.mini.enabled = !self.settings.mini.enabled;
                self.apply_settings();
                self.save_settings();
            }
            (MenuKind::Mini, CMD_MINI_TOP) => {
                self.settings.mini.always_on_top = !self.settings.mini.always_on_top;
                self.apply_settings();
                self.save_settings();
            }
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

    fn open_settings(&mut self) {
        if let Some(win) = &self.settings_win {
            win.focus();
            self.refresh_tasks();
            return;
        }
        let dark = style::is_dark(self.settings.appearance.theme, os::apps_use_dark_theme());
        match SettingsWindow::open(
            &self.comp,
            &self.class,
            &self.text,
            &self.settings,
            dark,
            self.settings_backdrop(),
        ) {
            Ok(win) => {
                self.settings_win = Some(win);
                self.refresh_tasks();
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings window failed; opening config.toml instead");
                self.open_config_file();
            }
        }
    }

    /// The settings window always uses a strong blur, whatever the bar uses,
    /// so what is behind it does not distract.
    fn settings_backdrop(&self) -> Resolved {
        backdrop::frosted(self.build, os::transparency_enabled())
    }

    fn overflow_event(&mut self, kind: EventKind) {
        let scale = self.monitor.scale() as f32;
        match kind {
            EventKind::MouseMove { x, y } => {
                self.tray_area.overflow_track_leave();
                let key = self.tray_area.overflow_hit(x, y);
                self.tip_hover(key.map(TipTarget::Panel));
                if self.tray_area.overflow_hover(key) {
                    if let Some(k) = key
                        && let Some(anchor) = self.tray_area.overflow_anchor(k)
                    {
                        self.tray_area.hover(k, anchor);
                    }
                    self.tray_area.draw_overflow(&self.popup_look().1, scale);
                }
            }
            // Leaving the panel closes it straight away, except after a right
            // click on one of its icons: then it stays, menu or no menu,
            // until a press lands anywhere else (the click watch).
            EventKind::MouseLeave => {
                self.tip_hover(None);
                if self.tray_area.overflow_left() {
                    self.close_overflow();
                }
            }
            // Left and right click both leave the panel open: the app
            // reacts, or shows its menu next to the panel.
            EventKind::Click { x, y } | EventKind::RightClick { x, y } => {
                self.tip_hover(None);
                let right = matches!(kind, EventKind::RightClick { .. });
                if let Some(key) = self.tray_area.overflow_hit(x, y)
                    && let Some(anchor) = self.tray_area.overflow_anchor(key)
                {
                    self.tray_area.overflow_clicked(right);
                    self.tray_area.click(key, right, anchor);
                }
            }
            _ => {}
        }
    }

    /// A click in the settings window.
    fn click_settings(&mut self, x: i32, y: i32) {
        let Some(win) = self.settings_win.as_mut() else {
            return;
        };
        let outcome = win.on_click(x, y, &mut self.settings);
        self.settings_outcome(outcome);
    }

    fn settings_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Changed => {
                for note in self.settings.sanitize() {
                    tracing::warn!(%note, "settings window produced an out-of-range value");
                }
                self.apply_settings();
                self.save_pending = true;
                self.notch.pane.window.set_timer(TIMER_SAVE, SAVE_DEBOUNCE_MS);
            }
            Outcome::Close => {
                self.settings_win = None;
                self.refresh_tasks();
            }
            // Our own windows raise no window events (the hooks skip our
            // process), so the dock is refreshed by hand.
            Outcome::Minimize => self.refresh_tasks(),
            Outcome::Run(Action::OpenConfigFile) => self.open_config_file(),
            Outcome::ShowPage(_) | Outcome::Nothing => {}
        }
    }

    fn open_config_file(&self) {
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
                match t.icons.get(&item.key) {
                    Some(IconSlot::Ready(icon)) => gfx::draw_icon(dc, icon, icon_rect, 1.0),
                    _ => {
                        // No icon (yet): a plain window shape drawn at the
                        // icon's own size. No text, so nothing can look like
                        // a stray character at any size.
                        let w = icon_rect.w as f32;
                        let frame =
                            icon_rect.resized_around_center(icon_rect.w * 4 / 5, icon_rect.h * 7 / 10);
                        gfx::stroke_rounded(dc, frame, w * 0.12, (w * 0.08).max(1.0), p.text_dim);
                        let bar = Rect::new(frame.x, frame.y, frame.w, (frame.h / 4).max(1));
                        gfx::fill_rounded(dc, bar, w * 0.08, p.text_dim);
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
            self.tray_area.draw(dc, &p, &self.fonts.system_icons, scale);
        });
    }

    // ---- tray --------------------------------------------------------------

    /// Host the tray while the Windows taskbar is out of sight.
    fn sync_tray(&mut self) {
        let tb = &self.settings.taskbar;
        let want = tb.enabled;
        if self.tray_area.set_enabled(want) {
            // Our own icon goes to whichever host is in charge now.
            self.tray.add();
            if want {
                self.bar.window.set_timer(TIMER_TRAY, TRAY_UPKEEP_MS);
            } else {
                self.bar.window.kill_timer(TIMER_TRAY);
            }
        }
    }

    /// Screen centre of a tray icon on the bar.
    fn tray_anchor(&self, key: sd_core::tray::IconKey) -> Option<(i32, i32)> {
        let r = self.tray_area.button_rect(key)?;
        Some((self.bar_rect.x + r.x + r.w / 2, self.bar_rect.y + r.y + r.h / 2))
    }

    fn toggle_overflow(&mut self) {
        self.tip_hover(None);
        if self.close_overflow() {
            return;
        }
        self.menu = None;
        let Some(c) = self.tray_area.chevron_rect() else {
            return;
        };
        let chevron = Rect::new(self.bar_rect.x + c.x, self.bar_rect.y + c.y, c.w, c.h);
        let scale = self.monitor.scale();
        let (resolved, palette) = self.popup_look();
        if let Err(e) = self.tray_area.open_overflow(
            &self.comp,
            &self.class,
            chevron,
            self.settings.taskbar.edge == Edge::Bottom,
            self.monitor.bounds,
            scale,
            resolved,
            &palette,
        ) {
            tracing::warn!(error = %e, "tray panel could not open");
        }
        self.tray_area.draw_overflow(&palette, scale as f32);
        self.draw_bar();
    }

    fn close_overflow(&mut self) -> bool {
        let closed = self.tray_area.close_overflow();
        if closed {
            if matches!(self.tip_target, Some(TipTarget::Panel(_))) {
                self.tip_hover(None);
            }
            self.draw_bar();
        }
        closed
    }

    fn tray_changed(&mut self) {
        self.layout_buttons();
        self.draw_bar();
        self.tray_area
            .draw_overflow(&self.popup_look().1, self.monitor.scale() as f32);
    }

    fn draw_notch(&self) {
        let t = time::now();
        let clock = time::short_time(&t);
        let date = time::long_date(&t);
        let fonts = &self.fonts;
        let (text, dim) = (self.palette.text, self.palette.text_dim);
        let scale = self.monitor.scale();
        let collapsed_h = (self.metrics.notch_collapsed.1 * scale) as f32;
        let indicators = self.settings.notch.indicators;
        let lang = self.settings.general.language;
        let compact_h = (self.stage_size(Stage::Compact).1 * scale) as f32;
        let panel_h = (self.metrics.notch_panel.1 * scale) as f32;
        let enabled = self.settings.sensors.indicators.to_set();
        let mut rows = sfmt::notch_rows(&self.snapshot, enabled);
        if rows.is_empty() && indicators {
            rows.push(if enabled.is_empty() {
                t::notch::ALL_OFF.get(lang).into()
            } else {
                t::notch::READING.get(lang).into()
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
                if !indicators {
                    // Clock and date alone, filling the smaller notch.
                    text::draw(dc, &clock, &fonts.notch_large, row(0.08, 0.62), fade(text, a));
                    text::draw(dc, &date, &fonts.notch_date, row(0.58, 0.90), fade(dim, a));
                    return;
                }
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
        let lang = self.settings.general.language;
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
            t::notch::PANEL_HINT.get(lang),
            &fonts.panel_hint,
            f(Rect::new(hd.x, hd.y + half, hd.w, hd.h - half)),
            fade(p.text_dim, a * 0.8),
        );

        for row in &layout.rows {
            text::draw(
                dc,
                row.title.get(lang),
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
                    sfmt::tile_label(id, lang),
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
                    t::notch::OFF.get(lang).to_string()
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
            Stage::Compact if self.settings.notch.indicators => self.metrics.notch_expanded,
            Stage::Compact => self.metrics.notch_clock,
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
        // Readings are only needed while something shows them.
        self.sync_sensors();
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
            self.set_stage(self.notch.stage.on_tap(self.settings.notch.indicators, hover));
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
        let settings_id = self.settings_win.as_ref().map(SettingsWindow::id);
        let overflow_id = self.tray_area.overflow_id();
        let menu_id = self.menu.as_ref().map(|(_, m)| m.id());
        let mini_id = self.mini.as_ref().map(MiniWindow::id);
        for event in events {
            if mini_id.is_some() && Some(event.window) == mini_id {
                self.mini_event(event.kind);
                continue;
            }
            if menu_id.is_some() && Some(event.window) == menu_id {
                if !self.menu_event(event.kind) {
                    return false;
                }
                continue;
            }
            if overflow_id.is_some() && Some(event.window) == overflow_id {
                self.overflow_event(event.kind);
                continue;
            }
            if Some(event.window) == settings_id {
                match event.kind {
                    EventKind::MouseMove { x, y } => {
                        if let Some(w) = self.settings_win.as_mut() {
                            let outcome = w.on_hover(x, y, &mut self.settings);
                            self.settings_outcome(outcome);
                        }
                    }
                    EventKind::MouseDown { x, y } => {
                        if let Some(w) = self.settings_win.as_mut() {
                            let outcome = w.on_mouse_down(x, y, &mut self.settings);
                            self.settings_outcome(outcome);
                        }
                    }
                    EventKind::CaptureLost => {
                        if let Some(w) = self.settings_win.as_mut() {
                            w.end_drag(&self.settings);
                        }
                    }
                    EventKind::MouseLeave => {
                        if let Some(w) = self.settings_win.as_mut() {
                            w.on_leave(&self.settings);
                        }
                    }
                    EventKind::Click { x, y } => self.click_settings(x, y),
                    EventKind::Key(vk) if self.settings_win.as_ref().is_some_and(|w| w.on_key(vk)) => {
                        self.settings_win = None;
                        self.refresh_tasks();
                    }
                    // Alt+F4 or the taskbar's close: only this window goes.
                    EventKind::CloseRequested => {
                        self.settings_win = None;
                        self.refresh_tasks();
                    }
                    _ => {}
                }
                continue;
            }
            let on_notch = event.window == notch_id;
            let on_bar = event.window == bar_id;
            match event.kind {
                EventKind::MouseMove { x, y } if on_notch => {
                    self.notch.pane.window.track_leave();
                    self.hover_notch(x, y);
                }
                EventKind::MouseMove { x, .. } if on_bar && self.tasks.drag.is_some() => self.drag_to(x),
                EventKind::MouseMove { x, y } if on_bar => {
                    self.bar.window.track_leave();
                    let hover = self.hit(x, y);
                    self.tip_hover(match hover {
                        Some(Hit::Tray(t)) => Some(TipTarget::Bar(t)),
                        _ => None,
                    });
                    if hover != self.tasks.hover {
                        self.tasks.hover = hover;
                        self.tray_area.hover = match hover {
                            Some(Hit::Tray(t)) => Some(t),
                            _ => None,
                        };
                        if let Some(Hit::Tray(TrayHit::Icon(key))) = hover
                            && let Some(anchor) = self.tray_anchor(key)
                        {
                            self.tray_area.hover(key, anchor);
                        }
                        self.draw_bar();
                    }
                }
                EventKind::MouseLeave if on_notch => {
                    self.notch.pane.window.leave_delivered();
                    self.set_stage(Stage::Pill.on_leave());
                }
                EventKind::MouseLeave if on_bar => {
                    self.bar.window.leave_delivered();
                    self.tip_hover(None);
                    self.tray_area.hover = None;
                    if self.tasks.hover.take().is_some() {
                        self.draw_bar();
                    }
                }
                // Each tap opens one step further; in the panel a tap on a
                // tile toggles that indicator and the header steps back.
                EventKind::Click { x, y } if on_notch => self.click_notch(x, y),
                EventKind::MouseDown { x, y } if on_bar => {
                    self.tip_hover(None);
                    self.press_bar(x, y);
                }
                EventKind::Click { x, y } if on_bar => {
                    if !self.end_drag() {
                        self.click_bar(x, y);
                    }
                }
                EventKind::CaptureLost if on_bar => {
                    self.end_drag();
                }
                EventKind::RightClick { x, y } if on_bar => {
                    self.tip_hover(None);
                    self.menu = None;
                    self.close_overflow();
                    if tasks::shell_overlay_open() {
                        // Start or Search is open and would cover our menu:
                        // close it first, then open the menu in its place.
                        sd_win::input::dismiss_shell_overlay();
                        self.pending_right_click = Some((x, y));
                        self.bar
                            .window
                            .set_timer(TIMER_MENU_AFTER_START, MENU_AFTER_START_MS);
                    } else {
                        self.right_click_bar(x, y);
                    }
                }
                EventKind::Timer(TIMER_TOOLTIP) => self.show_tooltip(),
                EventKind::Timer(TIMER_MENU_AFTER_START) => {
                    self.bar.window.kill_timer(TIMER_MENU_AFTER_START);
                    if let Some((x, y)) = self.pending_right_click.take() {
                        self.right_click_bar(x, y);
                    }
                }
                EventKind::Timer(TIMER_CLOCK) => {
                    self.draw_notch();
                    self.schedule_clock();
                }
                EventKind::Timer(TIMER_CONFIG) => self.poll_config(),
                EventKind::Timer(TIMER_SAVE) => self.flush_save(),
                EventKind::Timer(TIMER_TRAY) => {
                    if self.tray_area.housekeeping() {
                        self.tray_changed();
                    }
                    // The same 2 s upkeep keeps the dock on the band.
                    if self.check_band() {
                        self.relayout();
                    }
                    // The Windows taskbar must stay hidden, whatever brought
                    // it back (display change, lock screen, remote session).
                    let back = sd_win::taskbar::enforce_hidden();
                    if back > 0 {
                        tracing::info!(back, "Windows taskbar was visible again; hidden");
                        self.tray_area.raise();
                    }
                    // Icons that were not ready yet get another try.
                    if self.icon_retry_due() {
                        self.load_icons();
                        self.draw_bar();
                    }
                }
                EventKind::DragHover { x, y } if on_bar => self.drag_over(x, y),
                EventKind::DragLeave if on_bar => self.drag_left(),
                EventKind::FilesDropped { x, y } if on_bar => self.files_dropped(x, y),
                EventKind::Timer(TIMER_DRAG_HOVER) => self.drag_hover_elapsed(),
                EventKind::Timer(TIMER_TRAY_READD) => {
                    self.bar.window.kill_timer(TIMER_TRAY_READD);
                    if self.tray_area.active() {
                        sd_win::trayhost::ask_apps_to_readd();
                    }
                }
                EventKind::NativeTaskbarShown => self.tray_area.raise(),
                // A press somewhere: each open popup closes unless the press
                // was on it (a pick in our menu must not lose its menu, a
                // press on the panel must not close the panel).
                EventKind::ClickOutside { x, y } => {
                    if !self.tray_area.overflow_keeps(x, y) {
                        self.close_overflow();
                    }
                    if self.menu.as_ref().is_some_and(|(_, m)| !m.contains(x, y)) {
                        self.menu = None;
                    }
                }
                EventKind::TrayIconsChanged => {
                    if self.tray_area.drain() {
                        self.tray_changed();
                    }
                }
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
                EventKind::TrayOpen => self.open_settings(),
                EventKind::TrayMenu => self.tray_menu(),
                EventKind::ExplorerRestarted => {
                    self.tray_area.explorer_restarted();
                    self.tray.add();
                    // Apps answer Explorer's own signal at once; ask again
                    // shortly so their icons also reach our host.
                    self.bar.window.set_timer(TIMER_TRAY_READD, 1500);
                    tracing::info!("Explorer restarted; re-registering");
                    self.appbar.forget();
                    if let Some(mode) = self.applied_taskbar {
                        sd_win::taskbar::reapply(mode);
                    }
                    self.band = self.read_band();
                    self.taskbar_size = os::taskbar_size();
                    self.update_metrics();
                    self.refresh_monitor();
                    self.refresh_tasks();
                }
                EventKind::SettingChange => {
                    self.tray.refresh_theme();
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
                        self.draw_mini();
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
