//! What a reading is and where it came from.

use sd_core::sensor::SensorId;

/// The provider a value came from. Small and `Copy` so a whole snapshot fits
/// in a few hundred bytes and crosses threads without allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Source {
    #[default]
    None,
    Sysinfo,
    Nvml,
    Pdh,
    /// ACPI thermal zone through PDH. Often a motherboard zone rather than
    /// the CPU package, so the UI labels it as such.
    AcpiZone,
    Battery,
    /// LibreHardwareMonitor helper (phase 4b).
    Lhm,
    /// Test providers.
    Mock,
}

impl Source {
    pub const fn label(self) -> &'static str {
        match self {
            Source::None => "none",
            Source::Sysinfo => "sysinfo",
            Source::Nvml => "NVML",
            Source::Pdh => "PDH",
            Source::AcpiZone => "ACPI zone",
            Source::Battery => "battery",
            Source::Lhm => "LibreHardwareMonitor",
            Source::Mock => "mock",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    /// Read directly from a sensor or counter.
    #[default]
    Measured,
    /// Derived or approximate (e.g. CPU + GPU power as "total").
    Estimated,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    pub value: Option<f32>,
    pub source: Source,
    pub quality: Quality,
}

impl Reading {
    pub const EMPTY: Reading = Reading {
        value: None,
        source: Source::None,
        quality: Quality::Measured,
    };
}

/// One value per indicator, indexed by [`SensorId::index`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snapshot {
    /// Increases by one per sample.
    pub seq: u64,
    pub readings: [Reading; SensorId::COUNT],
}

impl Default for Snapshot {
    fn default() -> Snapshot {
        Snapshot {
            seq: 0,
            readings: [Reading::EMPTY; SensorId::COUNT],
        }
    }
}

impl Snapshot {
    pub fn get(&self, id: SensorId) -> Reading {
        self.readings[id.index()]
    }

    pub fn value(&self, id: SensorId) -> Option<f32> {
        self.get(id).value
    }

    /// This snapshot with gaps filled from `older`. Used right after the
    /// sensor thread resumes: rates and loads need two samples, so the first
    /// one lacks them and the display would jump. Values present here always
    /// win; only missing ones are borrowed.
    pub fn filled_from(&self, older: &Snapshot) -> Snapshot {
        let mut out = *self;
        for (slot, old) in out.readings.iter_mut().zip(older.readings.iter()) {
            if slot.value.is_none() && old.value.is_some() {
                *slot = *old;
            }
        }
        out
    }
}

/// Scratch space a provider writes into during one sample.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Values {
    slots: [Option<(f32, Quality)>; SensorId::COUNT],
}

impl Values {
    /// Store a value. Non-finite numbers are dropped here so no provider can
    /// push a NaN into the UI.
    pub fn set(&mut self, id: SensorId, value: f32, quality: Quality) {
        if value.is_finite() {
            self.slots[id.index()] = Some((value, quality));
        }
    }

    pub fn measured(&mut self, id: SensorId, value: f32) {
        self.set(id, value, Quality::Measured);
    }

    pub fn get(&self, id: SensorId) -> Option<(f32, Quality)> {
        self.slots[id.index()]
    }

    pub fn clear(&mut self) {
        self.slots = [None; SensorId::COUNT];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_are_filled_but_fresh_values_win() {
        let mut old = Snapshot::default();
        old.readings[SensorId::CpuLoad.index()] = Reading {
            value: Some(10.0),
            source: Source::Sysinfo,
            quality: Quality::Measured,
        };
        old.readings[SensorId::CpuTemp.index()] = Reading {
            value: Some(40.0),
            source: Source::AcpiZone,
            quality: Quality::Estimated,
        };
        let mut new = Snapshot {
            seq: 7,
            ..Snapshot::default()
        };
        new.readings[SensorId::CpuTemp.index()] = Reading {
            value: Some(55.0),
            source: Source::Lhm,
            quality: Quality::Measured,
        };
        let merged = new.filled_from(&old);
        assert_eq!(merged.seq, 7);
        assert_eq!(merged.value(SensorId::CpuLoad), Some(10.0), "gap borrowed");
        assert_eq!(
            merged.get(SensorId::CpuTemp).source,
            Source::Lhm,
            "fresh value kept"
        );
        assert_eq!(merged.value(SensorId::RamLoad), None, "nothing to borrow");
    }

    #[test]
    fn non_finite_values_are_dropped() {
        let mut v = Values::default();
        v.measured(SensorId::CpuLoad, f32::NAN);
        v.measured(SensorId::CpuTemp, f32::INFINITY);
        v.measured(SensorId::RamLoad, 42.0);
        assert_eq!(v.get(SensorId::CpuLoad), None);
        assert_eq!(v.get(SensorId::CpuTemp), None);
        assert_eq!(v.get(SensorId::RamLoad), Some((42.0, Quality::Measured)));
        v.clear();
        assert_eq!(v.get(SensorId::RamLoad), None);
    }

    #[test]
    fn snapshot_is_small_and_copy() {
        assert!(
            std::mem::size_of::<Snapshot>() <= 256,
            "{}",
            std::mem::size_of::<Snapshot>()
        );
    }
}
