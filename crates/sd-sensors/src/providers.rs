//! Portable providers: sysinfo (CPU load, RAM, network) and NVML (NVIDIA GPUs).
//! Windows-only providers (PDH, battery) live in `sd-win`.

use std::time::Instant;

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use sd_core::sensor::{SensorId, SensorSet};
use sysinfo::{Networks, System};

use crate::model::{Source, Values};
use crate::provider::{Provider, ProviderError};

/// sysinfo with only the parts we read refreshed: no process list, no disks,
/// and no components (which go through WMI on Windows).
#[derive(Default)]
pub struct SysinfoProvider {
    system: Option<System>,
    /// CPU usage is a delta; the first refresh only sets the baseline.
    cpu_primed: bool,
    networks: Option<Networks>,
    last_net: Option<Instant>,
}

impl std::fmt::Debug for SysinfoProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SysinfoProvider")
            .field("open", &self.system.is_some())
            .finish()
    }
}

const SYSINFO: SensorSet = SensorSet::EMPTY
    .with(SensorId::CpuLoad)
    .with(SensorId::RamLoad)
    .with(SensorId::RamUsed)
    .with(SensorId::NetUp)
    .with(SensorId::NetDown);

fn is_loopback(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "lo" || n.contains("loopback")
}

impl Provider for SysinfoProvider {
    fn source(&self) -> Source {
        Source::Sysinfo
    }

    fn covers(&self) -> SensorSet {
        SYSINFO
    }

    fn sample(&mut self, wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError> {
        let memory = wanted.contains(SensorId::RamLoad) || wanted.contains(SensorId::RamUsed);
        if wanted.contains(SensorId::CpuLoad) || memory {
            if self.system.is_none() {
                self.system = Some(System::new().map_err(|e| ProviderError::Unavailable(e.to_string()))?);
                self.cpu_primed = false;
            }
            if let Some(sys) = self.system.as_mut() {
                if wanted.contains(SensorId::CpuLoad) {
                    sys.refresh_cpu_usage();
                    if self.cpu_primed {
                        out.measured(SensorId::CpuLoad, sys.global_cpu_usage().clamp(0.0, 100.0));
                    }
                    self.cpu_primed = true;
                }
                if memory {
                    sys.refresh_memory();
                    let total = sys.total_memory();
                    let used = sys.used_memory();
                    if total > 0 && wanted.contains(SensorId::RamLoad) {
                        out.measured(SensorId::RamLoad, (used as f64 / total as f64 * 100.0) as f32);
                    }
                    if total > 0 && wanted.contains(SensorId::RamUsed) {
                        out.measured(SensorId::RamUsed, used as f32);
                    }
                }
            }
        }

        if wanted.contains(SensorId::NetUp) || wanted.contains(SensorId::NetDown) {
            let now = Instant::now();
            match self.networks.as_mut() {
                None => {
                    self.networks = Some(
                        Networks::new_with_refreshed_list()
                            .map_err(|e| ProviderError::Unavailable(e.to_string()))?,
                    );
                }
                Some(nets) => {
                    nets.refresh(true);
                    if let Some(last) = self.last_net {
                        let secs = now.duration_since(last).as_secs_f64().max(0.05);
                        let (mut rx, mut tx) = (0u64, 0u64);
                        for (name, data) in nets.iter() {
                            if !is_loopback(&name.to_string_lossy()) {
                                rx = rx.saturating_add(data.received());
                                tx = tx.saturating_add(data.transmitted());
                            }
                        }
                        out.measured(SensorId::NetDown, (rx as f64 / secs) as f32);
                        out.measured(SensorId::NetUp, (tx as f64 / secs) as f32);
                    }
                }
            }
            self.last_net = Some(now);
        }
        Ok(())
    }

    fn release(&mut self) {
        self.system = None;
        self.networks = None;
        self.last_net = None;
        self.cpu_primed = false;
    }
}

/// NVIDIA Management Library. `nvml.dll` ships with the driver; without it
/// the provider reports `Unavailable` once and is skipped from then on.
#[derive(Default)]
pub struct NvmlProvider {
    nvml: Option<Nvml>,
}

impl std::fmt::Debug for NvmlProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NvmlProvider")
            .field("open", &self.nvml.is_some())
            .finish()
    }
}

const NVML: SensorSet = SensorSet::EMPTY
    .with(SensorId::GpuTemp)
    .with(SensorId::GpuLoad)
    .with(SensorId::GpuClock)
    .with(SensorId::GpuFan)
    .with(SensorId::GpuPower);

impl Provider for NvmlProvider {
    fn source(&self) -> Source {
        Source::Nvml
    }

    fn covers(&self) -> SensorSet {
        NVML
    }

    fn sample(&mut self, wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError> {
        if self.nvml.is_none() {
            let nvml = Nvml::init().map_err(|e| ProviderError::Unavailable(e.to_string()))?;
            if nvml.device_count().unwrap_or(0) == 0 {
                return Err(ProviderError::Unavailable("no NVIDIA GPU".into()));
            }
            self.nvml = Some(nvml);
        }
        let Some(nvml) = self.nvml.as_ref() else {
            return Ok(());
        };
        // The first GPU. Systems with several NVIDIA cards are rare on the
        // desktop; picking one by load is a later refinement.
        let device = nvml
            .device_by_index(0)
            .map_err(|e| ProviderError::Transient(e.to_string()))?;

        if wanted.contains(SensorId::GpuTemp)
            && let Ok(t) = device.temperature(TemperatureSensor::Gpu)
        {
            out.measured(SensorId::GpuTemp, t as f32);
        }
        if wanted.contains(SensorId::GpuLoad)
            && let Ok(u) = device.utilization_rates()
        {
            out.measured(SensorId::GpuLoad, u.gpu.min(100) as f32);
        }
        if wanted.contains(SensorId::GpuClock)
            && let Ok(mhz) = device.clock_info(Clock::Graphics)
        {
            out.measured(SensorId::GpuClock, mhz as f32);
        }
        // RPM needs driver 535 or newer. Older drivers only report percent,
        // which we do not pass off as RPM.
        if wanted.contains(SensorId::GpuFan)
            && device.num_fans().unwrap_or(0) > 0
            && let Ok(rpm) = device.fan_speed_rpm(0)
        {
            out.measured(SensorId::GpuFan, rpm as f32);
        }
        // Board power in milliwatts; some laptop GPUs do not report it.
        if wanted.contains(SensorId::GpuPower)
            && let Ok(mw) = device.power_usage()
        {
            out.measured(SensorId::GpuPower, mw as f32 / 1000.0);
        }
        Ok(())
    }

    fn release(&mut self) {
        // Dropping `Nvml` calls nvmlShutdown.
        self.nvml = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysinfo_reads_ram_now_and_cpu_from_the_second_sample() {
        let mut p = SysinfoProvider::default();
        let mut out = Values::default();
        p.sample(SYSINFO, &mut out).unwrap();
        let ram = out.get(SensorId::RamLoad).map(|(v, _)| v);
        assert!(ram.is_some_and(|v| v > 0.0 && v <= 100.0), "{ram:?}");
        assert_eq!(out.get(SensorId::CpuLoad), None, "no baseline yet");
        assert_eq!(out.get(SensorId::NetDown), None, "no baseline yet");

        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        out.clear();
        p.sample(SYSINFO, &mut out).unwrap();
        let cpu = out.get(SensorId::CpuLoad).map(|(v, _)| v);
        assert!(cpu.is_some_and(|v| (0.0..=100.0).contains(&v)), "{cpu:?}");
        assert!(out.get(SensorId::NetDown).is_some());

        p.release();
        out.clear();
        p.sample(SensorSet::EMPTY.with(SensorId::CpuLoad), &mut out)
            .unwrap();
        assert_eq!(out.get(SensorId::CpuLoad), None, "baseline reset after release");
    }

    #[test]
    fn nvml_without_a_driver_is_unavailable_not_a_crash() {
        let mut p = NvmlProvider::default();
        let mut out = Values::default();
        match p.sample(NVML, &mut out) {
            Ok(()) => {} // a machine with an NVIDIA GPU
            Err(e) => assert!(matches!(e, ProviderError::Unavailable(_)), "{e}"),
        }
    }

    #[test]
    fn loopback_names() {
        assert!(is_loopback("lo"));
        assert!(is_loopback("Loopback Pseudo-Interface 1"));
        assert!(!is_loopback("Ethernet"));
    }
}
