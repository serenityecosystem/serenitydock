//! Hardware readings for Serenity Dock.
//!
//! Providers are tried in priority order for every indicator the user has
//! switched on; the first one with a value wins. Missing values stay `None`.
//! A provider that is not available on this machine drops out, one that fails
//! now and then is paused by a circuit breaker, and one that panics is
//! disabled without taking the app down. See `docs/SENSORS.md`.

#![forbid(unsafe_code)]

pub mod breaker;
pub mod chain;
pub mod format;
pub mod helper;
pub mod history;
pub mod model;
pub mod provider;
pub mod providers;
pub mod testing;
pub mod worker;

pub use model::{Quality, Reading, Snapshot, Source, Values};
pub use provider::{Provider, ProviderError};
pub use worker::{Command, Sensors};

/// Providers only a platform crate can build.
#[derive(Default)]
pub struct Platform {
    /// Battery discharge rate (laptops).
    pub battery: Option<Box<dyn Provider>>,
    /// LibreHardwareMonitor helper (phase 4b).
    pub helper: Option<Box<dyn Provider>>,
    /// Windows performance counters: CPU clock, non-NVIDIA GPU load.
    pub counters: Option<Box<dyn Provider>>,
    /// ACPI thermal zone, the last resort for CPU temperature.
    pub thermal_zone: Option<Box<dyn Provider>>,
}

impl std::fmt::Debug for Platform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Platform")
            .field("battery", &self.battery.is_some())
            .field("helper", &self.helper.is_some())
            .field("counters", &self.counters.is_some())
            .field("thermal_zone", &self.thermal_zone.is_some())
            .finish()
    }
}

/// The full chain in priority order:
/// NVML, sysinfo, battery, hardware helper, performance counters, thermal zone.
pub fn providers(platform: Platform) -> Vec<Box<dyn Provider>> {
    let mut list: Vec<Box<dyn Provider>> = vec![
        Box::new(providers::NvmlProvider::default()),
        Box::new(providers::SysinfoProvider::default()),
    ];
    list.extend(platform.battery);
    list.extend(platform.helper);
    list.extend(platform.counters);
    list.extend(platform.thermal_zone);
    list
}
