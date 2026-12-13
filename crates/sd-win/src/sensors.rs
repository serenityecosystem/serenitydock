//! Windows-only sensor providers: performance counters (PDH) and the battery.

use sd_core::sensor::{SensorId, SensorSet};
use sd_sensors::{Platform, Provider, ProviderError, Quality, Source, Values};
use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT, PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::Power::{CallNtPowerInformation, SYSTEM_BATTERY_STATE, SystemBatteryState};
use windows::core::PCWSTR;

use crate::wide;

/// Values above 100 % are real for "% Processor Performance" (turbo).
const PDH_FMT_NOCAP100: u32 = 0x8000;
/// Most counter instances we read from one wildcard counter.
const MAX_INSTANCES: usize = 1024;

/// A PDH query and its counters, closed on drop.
struct Query {
    handle: PDH_HQUERY,
    counters: Vec<Option<PDH_HCOUNTER>>,
}

// SAFETY: PDH handles are plain process-wide handles with no thread
// affinity. The query is only ever used by the provider that owns it, on the
// sensor thread, never concurrently.
unsafe impl Send for Query {}

impl Query {
    fn open(paths: &[&str]) -> Result<Query, ProviderError> {
        let mut handle = PDH_HQUERY::default();
        // SAFETY: NULL data source means live data; `handle` is an out-param.
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) };
        if status != 0 {
            return Err(ProviderError::Unavailable(format!(
                "PdhOpenQuery failed: 0x{status:08x}"
            )));
        }
        let mut query = Query {
            handle,
            counters: Vec::with_capacity(paths.len()),
        };
        for path in paths {
            let path_w = wide(path);
            let mut counter = PDH_HCOUNTER::default();
            // SAFETY: the query is open; the path is NUL-terminated and
            // outlives the call. English names work on every UI language.
            let status =
                unsafe { PdhAddEnglishCounterW(query.handle, PCWSTR(path_w.as_ptr()), 0, &mut counter) };
            query.counters.push((status == 0).then_some(counter));
        }
        Ok(query)
    }

    fn collect(&self) -> Result<(), ProviderError> {
        // SAFETY: the query is open.
        let status = unsafe { PdhCollectQueryData(self.handle) };
        if status == 0 {
            Ok(())
        } else {
            Err(ProviderError::Transient(format!(
                "PdhCollectQueryData: 0x{status:08x}"
            )))
        }
    }

    fn value(&self, i: usize, format: u32) -> Option<f64> {
        let counter = (*self.counters.get(i)?)?;
        let mut v = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: valid counter of this query; `v` is an out-param.
        let status = unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT(format), None, &mut v) };
        if status != 0 || (v.CStatus != PDH_CSTATUS_VALID_DATA && v.CStatus != PDH_CSTATUS_NEW_DATA) {
            return None;
        }
        // SAFETY: PDH_FMT_DOUBLE was requested, so the double member is set.
        let d = unsafe { v.Anonymous.doubleValue };
        d.is_finite().then_some(d)
    }

    /// Every instance of a wildcard counter.
    fn array(&self, i: usize) -> Vec<f64> {
        let Some(Some(counter)) = self.counters.get(i).copied() else {
            return Vec::new();
        };
        let (mut bytes, mut count) = (0u32, 0u32);
        // SAFETY: size query with no buffer.
        let status =
            unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None) };
        if status != PDH_MORE_DATA || bytes == 0 {
            return Vec::new();
        }
        // u64 storage keeps the items 8-byte aligned.
        let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
        let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // SAFETY: `buf` holds `bytes` bytes, as PDH asked for.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items))
        };
        if status != 0 {
            return Vec::new();
        }
        (0..(count as usize).min(MAX_INSTANCES))
            .filter_map(|k| {
                // SAFETY: PDH wrote `count` items at the start of `buf`.
                let item = unsafe { &*items.add(k) };
                let ok = item.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA
                    || item.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA;
                // SAFETY: doubles were requested.
                let d = unsafe { item.FmtValue.Anonymous.doubleValue };
                (ok && d.is_finite()).then_some(d)
            })
            .collect()
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: opened by PdhOpenQueryW and closed once; closing the query
        // also frees its counters.
        unsafe { PdhCloseQuery(self.handle) };
    }
}

const PERF: usize = 0;
const FREQ: usize = 1;
const GPU: usize = 2;
const COUNTER_PATHS: &[&str] = &[
    r"\Processor Information(_Total)\% Processor Performance",
    r"\Processor Information(_Total)\Processor Frequency",
    r"\GPU Engine(*engtype_3D)\Utilization Percentage",
];

/// CPU effective clock (the figure Task Manager shows) and 3D engine load for
/// GPUs NVML does not cover.
#[derive(Default)]
pub struct CounterProvider {
    query: Option<Query>,
    primed: bool,
}

impl std::fmt::Debug for CounterProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CounterProvider")
            .field("open", &self.query.is_some())
            .finish()
    }
}

impl Provider for CounterProvider {
    fn source(&self) -> Source {
        Source::Pdh
    }

    fn covers(&self) -> SensorSet {
        SensorSet::EMPTY.with(SensorId::CpuClock).with(SensorId::GpuLoad)
    }

    fn sample(&mut self, wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError> {
        if self.query.is_none() {
            self.query = Some(Query::open(COUNTER_PATHS)?);
            self.primed = false;
        }
        let Some(q) = self.query.as_ref() else {
            return Ok(());
        };
        q.collect()?;
        // Rate counters need two collections before they mean anything.
        if !self.primed {
            self.primed = true;
            return Ok(());
        }
        if wanted.contains(SensorId::CpuClock)
            && let (Some(perf), Some(freq)) = (
                q.value(PERF, PDH_FMT_DOUBLE.0 | PDH_FMT_NOCAP100),
                q.value(FREQ, PDH_FMT_DOUBLE.0),
            )
            && freq > 0.0
        {
            out.measured(SensorId::CpuClock, (perf / 100.0 * freq) as f32);
        }
        if wanted.contains(SensorId::GpuLoad) {
            let engines = q.array(GPU);
            if !engines.is_empty() {
                out.measured(
                    SensorId::GpuLoad,
                    engines.iter().sum::<f64>().clamp(0.0, 100.0) as f32,
                );
            }
        }
        Ok(())
    }

    fn release(&mut self) {
        self.query = None;
        self.primed = false;
    }
}

const ZONE_TENTHS: usize = 0;
const ZONE_KELVIN: usize = 1;
const ZONE_PATHS: &[&str] = &[
    r"\Thermal Zone Information(*)\High Precision Temperature",
    r"\Thermal Zone Information(*)\Temperature",
];

/// Hottest ACPI thermal zone. Only used for CPU temperature when nothing
/// better is available: on many boards the zone is near the CPU, not in it.
#[derive(Default)]
pub struct ThermalZoneProvider {
    query: Option<Query>,
}

impl std::fmt::Debug for ThermalZoneProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThermalZoneProvider")
            .field("open", &self.query.is_some())
            .finish()
    }
}

/// Convert zone readings to °C and keep the plausible ones.
fn hottest_zone(tenths_kelvin: &[f64], kelvin: &[f64]) -> Option<f64> {
    let from_tenths = tenths_kelvin.iter().map(|t| t / 10.0 - 273.15);
    let from_kelvin = kelvin.iter().map(|k| k - 273.15);
    let readings: Vec<f64> = if tenths_kelvin.is_empty() {
        from_kelvin.collect()
    } else {
        from_tenths.collect()
    };
    readings
        .into_iter()
        .filter(|c| (5.0..=125.0).contains(c))
        .reduce(f64::max)
}

impl Provider for ThermalZoneProvider {
    fn source(&self) -> Source {
        Source::AcpiZone
    }

    fn covers(&self) -> SensorSet {
        SensorSet::EMPTY.with(SensorId::CpuTemp)
    }

    fn sample(&mut self, _wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError> {
        if self.query.is_none() {
            let q = Query::open(ZONE_PATHS)?;
            if q.counters.iter().all(Option::is_none) {
                return Err(ProviderError::Unavailable("no ACPI thermal zones".into()));
            }
            self.query = Some(q);
        }
        let Some(q) = self.query.as_ref() else {
            return Ok(());
        };
        q.collect()?;
        if let Some(c) = hottest_zone(&q.array(ZONE_TENTHS), &q.array(ZONE_KELVIN)) {
            out.set(SensorId::CpuTemp, c as f32, Quality::Estimated);
        }
        Ok(())
    }

    fn release(&mut self) {
        self.query = None;
    }
}

/// Discharge rate of a laptop battery: the real power draw of the whole
/// system while unplugged. On AC power there is nothing to report here.
#[derive(Debug, Default)]
pub struct BatteryProvider;

/// Watts drawn from the battery, if it is discharging and the rate is known.
fn discharge_watts(state: &SYSTEM_BATTERY_STATE) -> Option<f32> {
    // `Rate` is a signed value in mW stored in a u32; negative means
    // discharging, 0x80000000 means unknown.
    let rate = state.Rate as i32;
    (state.Discharging && rate < 0 && rate != i32::MIN).then(|| rate.unsigned_abs() as f32 / 1000.0)
}

impl Provider for BatteryProvider {
    fn source(&self) -> Source {
        Source::Battery
    }

    fn covers(&self) -> SensorSet {
        SensorSet::EMPTY.with(SensorId::PowerTotal)
    }

    fn sample(&mut self, _wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError> {
        let mut state = SYSTEM_BATTERY_STATE::default();
        // SAFETY: the output buffer is a SYSTEM_BATTERY_STATE of the size given.
        let status = unsafe {
            CallNtPowerInformation(
                SystemBatteryState,
                None,
                0,
                Some((&raw mut state).cast()),
                std::mem::size_of::<SYSTEM_BATTERY_STATE>() as u32,
            )
        };
        if status.is_err() {
            return Err(ProviderError::Transient(format!(
                "CallNtPowerInformation: 0x{:08x}",
                status.0
            )));
        }
        if !state.BatteryPresent {
            return Err(ProviderError::Unavailable("no battery".into()));
        }
        if let Some(w) = discharge_watts(&state) {
            out.measured(SensorId::PowerTotal, w);
        }
        Ok(())
    }
}

/// The Windows providers for the chain in `sd_sensors::providers`.
/// `use_helper` follows `sensors.use_hardware_helper` in the settings.
pub fn platform(use_helper: bool) -> Platform {
    Platform {
        battery: Some(Box::new(BatteryProvider)),
        helper: use_helper.then(|| Box::new(crate::hwhelper::HelperBridge::new()) as Box<dyn Provider>),
        counters: Some(Box::new(CounterProvider::default())),
        thermal_zone: Some(Box::new(ThermalZoneProvider::default())),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    use super::*;

    fn handles() -> u32 {
        let mut n = 0;
        // SAFETY: pseudo-handle for this process; `n` is an out-param.
        unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) }.ok();
        n
    }

    #[test]
    fn counters_open_and_close_without_leaking_handles() {
        // Warm up: the first query loads pdh.dll and its caches.
        let mut p = CounterProvider::default();
        let mut out = Values::default();
        let _ = p.sample(SensorSet::FULL, &mut out);
        p.release();

        let before = handles();
        for _ in 0..1000 {
            let _ = p.sample(SensorSet::FULL, &mut out);
            p.release();
        }
        let after = handles();
        assert!(after <= before + 16, "handles grew from {before} to {after}");
    }

    #[test]
    fn cpu_clock_appears_on_the_second_sample() {
        let mut p = CounterProvider::default();
        let mut out = Values::default();
        p.sample(SensorSet::FULL, &mut out).unwrap();
        assert_eq!(out.get(SensorId::CpuClock), None);
        std::thread::sleep(Duration::from_millis(300));
        p.sample(SensorSet::FULL, &mut out).unwrap();
        let mhz = out.get(SensorId::CpuClock).map(|(v, _)| v);
        // CI VMs sometimes report no frequency; when they do, it must be sane.
        assert!(mhz.is_none_or(|v| (100.0..20_000.0).contains(&v)), "{mhz:?}");
    }

    #[test]
    fn zone_conversion_and_filtering() {
        assert_eq!(
            hottest_zone(&[3231.5, 3331.5], &[]).map(|c| c.round()),
            Some(60.0)
        );
        assert_eq!(hottest_zone(&[], &[323.15]).map(|c| c.round()), Some(50.0));
        assert_eq!(
            hottest_zone(&[0.0], &[]),
            None,
            "absolute zero is a broken sensor"
        );
        assert_eq!(hottest_zone(&[], &[]), None);
    }

    #[test]
    fn discharge_rate_sign() {
        let mut s = SYSTEM_BATTERY_STATE {
            Discharging: true,
            Rate: (-15_500i32) as u32,
            ..Default::default()
        };
        assert_eq!(discharge_watts(&s), Some(15.5));
        s.Rate = 9_000;
        assert_eq!(discharge_watts(&s), None, "charging");
        s.Rate = 0x8000_0000;
        assert_eq!(discharge_watts(&s), None, "unknown");
        s = SYSTEM_BATTERY_STATE {
            Discharging: false,
            Rate: (-15_500i32) as u32,
            ..Default::default()
        };
        assert_eq!(discharge_watts(&s), None);
    }

    #[test]
    fn battery_provider_never_errors_fatally() {
        let mut out = Values::default();
        match BatteryProvider.sample(SensorSet::FULL, &mut out) {
            Ok(()) | Err(ProviderError::Unavailable(_)) => {}
            Err(e) => panic!("unexpected {e}"),
        }
    }
}
