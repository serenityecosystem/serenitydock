//! The settings document.
//!
//! Every struct uses `#[serde(default)]`, so a file that lacks a section or a
//! field still loads; unknown fields are ignored so a newer file can be read by
//! an older build. Values are not trusted after parsing: [`Settings::sanitize`]
//! clamps every number and drops broken entries before anything uses them.

use crate::i18n::Language;
use serde::{Deserialize, Serialize};

use crate::sensor::{SensorId, SensorSet};

/// Version of the layout below. Bump it together with a step in `migrate.rs`.
pub const SCHEMA_VERSION: u32 = 1;

/// Most pins kept; extra entries are dropped by `sanitize`.
pub const MAX_PINNED: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema: u32,
    pub general: General,
    pub appearance: Appearance,
    pub taskbar: Taskbar,
    pub notch: Notch,
    pub sensors: Sensors,
    pub mini: Mini,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            schema: SCHEMA_VERSION,
            general: General::default(),
            appearance: Appearance::default(),
            taskbar: Taskbar::default(),
            notch: Notch::default(),
            sensors: Sensors::default(),
            mini: Mini::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Language of Serenity Dock's own texts: `id` or `en`.
    pub language: Language,
    pub start_with_windows: bool,
    pub log_level: LogLevel,
}

impl Default for General {
    fn default() -> Self {
        General {
            language: Language::Id,
            start_with_windows: false,
            log_level: LogLevel::Info,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            LogLevel::Error => "error",
            LogLevel::Warn => "warn",
            LogLevel::Info => "info",
            LogLevel::Debug => "debug",
            LogLevel::Trace => "trace",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: Theme,
    pub backdrop: Backdrop,
    /// Opacity of the tint layer over the backdrop, 0.0 (clear) to 1.0 (solid).
    pub opacity: f64,
    /// Blur strength for the `glass` backdrop, 0 to 100. Mica and Acrylic use
    /// the system's fixed blur and ignore this value.
    pub blur: f64,
    /// Corner radius in logical pixels.
    pub corner_radius: f64,
}

impl Appearance {
    pub const OPACITY: (f64, f64) = (0.0, 1.0);
    pub const BLUR: (f64, f64) = (0.0, 100.0);
    pub const CORNER_RADIUS: (f64, f64) = (0.0, 24.0);
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            theme: Theme::System,
            backdrop: Backdrop::Acrylic,
            // Low enough that the blur reads as glass over dark and bright
            // wallpapers alike; 0.7 and above looks almost solid.
            opacity: 0.45,
            blur: 40.0,
            corner_radius: 12.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    /// Windows 11 Mica (falls back to `acrylic` on Windows 10).
    Mica,
    /// DWM acrylic.
    #[default]
    Acrylic,
    /// Composition backdrop with adjustable blur.
    Glass,
    /// No blur: the tint at the chosen opacity over the plain desktop.
    Solid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taskbar {
    pub enabled: bool,
    pub edge: Edge,
    /// Bar height in logical pixels. At the bottom edge the dock takes the
    /// Windows taskbar's own band, so this only applies at the top.
    pub height: u32,
    pub monitors: MonitorScope,
    pub alignment: Alignment,
    pub pinned: Vec<PinnedApp>,
    /// Set once the Windows taskbar pins have been copied on first start, so
    /// an empty list the user chose stays empty.
    pub pins_imported: bool,
}

impl Taskbar {
    pub const HEIGHT: (u32, u32) = (32, 96);
}

impl Default for Taskbar {
    fn default() -> Self {
        Taskbar {
            enabled: true,
            edge: Edge::Bottom,
            height: 48,
            monitors: MonitorScope::Primary,
            alignment: Alignment::Center,
            pinned: Vec::new(),
            pins_imported: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    #[default]
    Bottom,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    #[default]
    Center,
    Start,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MonitorScope {
    #[default]
    Primary,
    All,
}

/// A pinned launcher. `target` is an executable or `.lnk` path, or
/// `shell:AppsFolder\<AUMID>` for packaged apps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PinnedApp {
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
}

/// The mini mode: a small floating window with the readings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mini {
    pub enabled: bool,
    pub always_on_top: bool,
    /// Top-left corner on screen in physical pixels, where the user last
    /// left it. Missing until the window is first moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<[i32; 2]>,
}

impl Default for Mini {
    fn default() -> Self {
        Mini {
            enabled: false,
            always_on_top: true,
            position: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notch {
    pub enabled: bool,
    pub expand_on_hover: bool,
    /// Sensor rows and the indicator panel in the notch. Off by default:
    /// the readings live in the mini mode; the notch shows clock and date.
    pub indicators: bool,
}

impl Default for Notch {
    fn default() -> Self {
        Notch {
            enabled: true,
            expand_on_hover: true,
            indicators: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sensors {
    /// Polling interval in milliseconds.
    pub interval_ms: u32,
    /// Read the LibreHardwareMonitor helper when it is installed (priority 2).
    pub use_hardware_helper: bool,
    pub indicators: Indicators,
}

impl Sensors {
    pub const INTERVAL_MS: (u32, u32) = (500, 5000);
}

impl Default for Sensors {
    fn default() -> Self {
        Sensors {
            interval_ms: 1000,
            use_hardware_helper: true,
            indicators: Indicators::default(),
        }
    }
}

/// One switch per indicator. Kept as named fields so the TOML stays readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Indicators {
    pub cpu_temp: bool,
    pub cpu_load: bool,
    pub cpu_clock: bool,
    pub cpu_fan: bool,
    pub gpu_temp: bool,
    pub gpu_load: bool,
    pub gpu_clock: bool,
    pub gpu_fan: bool,
    pub ram_load: bool,
    pub net_up: bool,
    pub net_down: bool,
    pub power_total: bool,
    pub ram_used: bool,
    pub gpu_power: bool,
}

impl Default for Indicators {
    fn default() -> Self {
        Indicators::from_set(SensorSet::FULL)
    }
}

impl Indicators {
    fn slot(&mut self, id: SensorId) -> &mut bool {
        match id {
            SensorId::CpuTemp => &mut self.cpu_temp,
            SensorId::CpuLoad => &mut self.cpu_load,
            SensorId::CpuClock => &mut self.cpu_clock,
            SensorId::CpuFan => &mut self.cpu_fan,
            SensorId::GpuTemp => &mut self.gpu_temp,
            SensorId::GpuLoad => &mut self.gpu_load,
            SensorId::GpuClock => &mut self.gpu_clock,
            SensorId::GpuFan => &mut self.gpu_fan,
            SensorId::RamLoad => &mut self.ram_load,
            SensorId::NetUp => &mut self.net_up,
            SensorId::NetDown => &mut self.net_down,
            SensorId::PowerTotal => &mut self.power_total,
            SensorId::RamUsed => &mut self.ram_used,
            SensorId::GpuPower => &mut self.gpu_power,
        }
    }

    pub fn get(mut self, id: SensorId) -> bool {
        *self.slot(id)
    }

    pub fn set(&mut self, id: SensorId, on: bool) {
        *self.slot(id) = on;
    }

    pub fn to_set(&self) -> SensorSet {
        SensorId::ALL.into_iter().filter(|id| self.get(*id)).collect()
    }

    pub fn from_set(set: SensorSet) -> Indicators {
        let mut out = Indicators {
            cpu_temp: false,
            cpu_load: false,
            cpu_clock: false,
            cpu_fan: false,
            gpu_temp: false,
            gpu_load: false,
            gpu_clock: false,
            gpu_fan: false,
            ram_load: false,
            net_up: false,
            net_down: false,
            power_total: false,
            ram_used: false,
            gpu_power: false,
        };
        for id in set.iter() {
            out.set(id, true);
        }
        out
    }
}

/// Clamp a float into `range`; NaN and infinities fall back to `fallback`.
fn clamp_f64(value: f64, range: (f64, f64), fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(range.0, range.1)
    } else {
        fallback
    }
}

impl Settings {
    /// Bring every value into its valid range. Returns one note per field that
    /// had to change, for the log.
    pub fn sanitize(&mut self) -> Vec<String> {
        let mut notes = Vec::new();
        let defaults = Settings::default();

        let mut fix_f64 = |name: &str, value: &mut f64, range: (f64, f64), fallback: f64| {
            let fixed = clamp_f64(*value, range, fallback);
            if fixed.to_bits() != value.to_bits() {
                notes.push(format!("{name}: {value} -> {fixed}"));
                *value = fixed;
            }
        };
        fix_f64(
            "appearance.opacity",
            &mut self.appearance.opacity,
            Appearance::OPACITY,
            defaults.appearance.opacity,
        );
        fix_f64(
            "appearance.blur",
            &mut self.appearance.blur,
            Appearance::BLUR,
            defaults.appearance.blur,
        );
        fix_f64(
            "appearance.corner_radius",
            &mut self.appearance.corner_radius,
            Appearance::CORNER_RADIUS,
            defaults.appearance.corner_radius,
        );

        let height = self.taskbar.height.clamp(Taskbar::HEIGHT.0, Taskbar::HEIGHT.1);
        if height != self.taskbar.height {
            notes.push(format!("taskbar.height: {} -> {height}", self.taskbar.height));
            self.taskbar.height = height;
        }

        let interval = self
            .sensors
            .interval_ms
            .clamp(Sensors::INTERVAL_MS.0, Sensors::INTERVAL_MS.1);
        if interval != self.sensors.interval_ms {
            notes.push(format!(
                "sensors.interval_ms: {} -> {interval}",
                self.sensors.interval_ms
            ));
            self.sensors.interval_ms = interval;
        }

        let before = self.taskbar.pinned.len();
        let mut seen = std::collections::HashSet::new();
        self.taskbar.pinned.retain_mut(|pin| {
            pin.target = pin.target.trim().to_owned();
            !pin.target.is_empty() && seen.insert(pin.target.to_lowercase())
        });
        self.taskbar.pinned.truncate(MAX_PINNED);
        if self.taskbar.pinned.len() != before {
            notes.push(format!(
                "taskbar.pinned: {before} -> {} entries",
                self.taskbar.pinned.len()
            ));
        }

        if self.schema != SCHEMA_VERSION {
            self.schema = SCHEMA_VERSION;
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_already_sane() {
        let mut s = Settings::default();
        assert!(s.sanitize().is_empty());
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn out_of_range_numbers_are_clamped() {
        let mut s = Settings::default();
        s.appearance.opacity = 3.0;
        s.appearance.blur = -5.0;
        s.taskbar.height = 4;
        s.sensors.interval_ms = 10;
        let notes = s.sanitize();
        assert_eq!(notes.len(), 4, "{notes:?}");
        assert_eq!(s.appearance.opacity, 1.0);
        assert_eq!(s.appearance.blur, 0.0);
        assert_eq!(s.taskbar.height, Taskbar::HEIGHT.0);
        assert_eq!(s.sensors.interval_ms, Sensors::INTERVAL_MS.0);
    }

    #[test]
    fn nan_falls_back_to_default() {
        let mut s = Settings::default();
        s.appearance.corner_radius = f64::NAN;
        s.sanitize();
        assert_eq!(s.appearance.corner_radius, Appearance::default().corner_radius);
    }

    #[test]
    fn pins_are_trimmed_deduplicated_and_capped() {
        let mut s = Settings::default();
        let pin = |t: &str| PinnedApp {
            target: t.into(),
            ..PinnedApp::default()
        };
        s.taskbar.pinned = vec![pin("  C:\\a.exe "), pin("c:\\A.EXE"), pin(""), pin("C:\\b.exe")];
        s.sanitize();
        let targets: Vec<_> = s.taskbar.pinned.iter().map(|p| p.target.as_str()).collect();
        assert_eq!(targets, ["C:\\a.exe", "C:\\b.exe"]);

        s.taskbar.pinned = (0..MAX_PINNED + 10)
            .map(|i| pin(&format!("C:\\{i}.exe")))
            .collect();
        s.sanitize();
        assert_eq!(s.taskbar.pinned.len(), MAX_PINNED);
    }

    #[test]
    fn indicators_round_trip_through_a_set() {
        for id in SensorId::ALL {
            let only = Indicators::from_set(SensorSet::EMPTY.with(id));
            assert!(only.get(id));
            assert_eq!(only.to_set(), SensorSet::EMPTY.with(id));
        }
        let mut all = Indicators::default();
        assert_eq!(all.to_set(), SensorSet::FULL);
        all.set(SensorId::GpuFan, false);
        assert!(!all.to_set().contains(SensorId::GpuFan));
    }

    #[test]
    fn partial_document_fills_in_defaults() {
        let s: Settings = toml::from_str("[appearance]\nopacity = 0.5\n").unwrap();
        assert_eq!(s.appearance.opacity, 0.5);
        assert_eq!(s.appearance.backdrop, Backdrop::Acrylic);
        assert_eq!(s.sensors, Sensors::default());
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let s: Settings = toml::from_str("future_key = 1\n[notch]\nmorph = true\n").unwrap();
        assert_eq!(s.notch, Notch::default());
    }

    #[test]
    fn indicator_names_match_sensor_keys() {
        let text = toml::to_string(&Indicators::default()).unwrap();
        for id in SensorId::ALL {
            assert!(
                text.contains(&format!("{} = true", id.key())),
                "{} missing in\n{text}",
                id.key()
            );
        }
    }
}
