//! Identifiers for the hardware indicators.
//!
//! The settings file stores one on/off switch per [`SensorId`], and the sensor
//! module (phase 4) fills one reading per id. Keeping the list here means both
//! sides agree on it without depending on each other.

use serde::{Deserialize, Serialize};

/// One indicator the user can switch on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorId {
    CpuTemp,
    CpuLoad,
    CpuClock,
    CpuFan,
    GpuTemp,
    GpuLoad,
    GpuClock,
    GpuFan,
    RamLoad,
    NetUp,
    NetDown,
    PowerTotal,
}

/// Group used to lay indicators out in the notch panel and in settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SensorCategory {
    Cpu,
    Gpu,
    Memory,
    Network,
    Power,
}

/// Unit a reading is expressed in once it leaves the sensor module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unit {
    Celsius,
    Percent,
    Megahertz,
    Rpm,
    BytesPerSecond,
    Watt,
}

impl SensorId {
    /// Every indicator, in display order.
    pub const ALL: [SensorId; 12] = [
        SensorId::CpuTemp,
        SensorId::CpuLoad,
        SensorId::CpuClock,
        SensorId::CpuFan,
        SensorId::GpuTemp,
        SensorId::GpuLoad,
        SensorId::GpuClock,
        SensorId::GpuFan,
        SensorId::RamLoad,
        SensorId::NetUp,
        SensorId::NetDown,
        SensorId::PowerTotal,
    ];

    /// Number of indicators; sizes the fixed arrays used by the sensor snapshot.
    pub const COUNT: usize = Self::ALL.len();

    /// Position in [`SensorId::ALL`], usable as an array index.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Stable key, identical to the TOML field name.
    pub const fn key(self) -> &'static str {
        match self {
            SensorId::CpuTemp => "cpu_temp",
            SensorId::CpuLoad => "cpu_load",
            SensorId::CpuClock => "cpu_clock",
            SensorId::CpuFan => "cpu_fan",
            SensorId::GpuTemp => "gpu_temp",
            SensorId::GpuLoad => "gpu_load",
            SensorId::GpuClock => "gpu_clock",
            SensorId::GpuFan => "gpu_fan",
            SensorId::RamLoad => "ram_load",
            SensorId::NetUp => "net_up",
            SensorId::NetDown => "net_down",
            SensorId::PowerTotal => "power_total",
        }
    }

    pub const fn category(self) -> SensorCategory {
        match self {
            SensorId::CpuTemp | SensorId::CpuLoad | SensorId::CpuClock | SensorId::CpuFan => {
                SensorCategory::Cpu
            }
            SensorId::GpuTemp | SensorId::GpuLoad | SensorId::GpuClock | SensorId::GpuFan => {
                SensorCategory::Gpu
            }
            SensorId::RamLoad => SensorCategory::Memory,
            SensorId::NetUp | SensorId::NetDown => SensorCategory::Network,
            SensorId::PowerTotal => SensorCategory::Power,
        }
    }

    pub const fn unit(self) -> Unit {
        match self {
            SensorId::CpuTemp | SensorId::GpuTemp => Unit::Celsius,
            SensorId::CpuLoad | SensorId::GpuLoad | SensorId::RamLoad => Unit::Percent,
            SensorId::CpuClock | SensorId::GpuClock => Unit::Megahertz,
            SensorId::CpuFan | SensorId::GpuFan => Unit::Rpm,
            SensorId::NetUp | SensorId::NetDown => Unit::BytesPerSecond,
            SensorId::PowerTotal => Unit::Watt,
        }
    }
}

/// A set of indicators packed in a `u16`; cheap to copy across threads and
/// to send over the helper's control pipe in phase 4b.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SensorSet(u16);

impl SensorSet {
    pub const EMPTY: SensorSet = SensorSet(0);
    pub const FULL: SensorSet = SensorSet((1 << SensorId::COUNT) - 1);

    pub const fn from_bits(bits: u16) -> SensorSet {
        SensorSet(bits & Self::FULL.0)
    }

    pub const fn bits(self) -> u16 {
        self.0
    }

    pub const fn contains(self, id: SensorId) -> bool {
        self.0 & (1 << id.index()) != 0
    }

    pub const fn with(self, id: SensorId) -> SensorSet {
        SensorSet(self.0 | (1 << id.index()))
    }

    pub const fn without(self, id: SensorId) -> SensorSet {
        SensorSet(self.0 & !(1 << id.index()))
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn intersects(self, other: SensorSet) -> bool {
        self.0 & other.0 != 0
    }

    pub fn iter(self) -> impl Iterator<Item = SensorId> {
        SensorId::ALL.into_iter().filter(move |id| self.contains(*id))
    }
}

impl FromIterator<SensorId> for SensorSet {
    fn from_iter<I: IntoIterator<Item = SensorId>>(iter: I) -> Self {
        iter.into_iter().fold(SensorSet::EMPTY, SensorSet::with)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_matches_position_in_all() {
        for (i, id) in SensorId::ALL.iter().enumerate() {
            assert_eq!(id.index(), i, "{id:?}");
        }
    }

    #[test]
    fn key_matches_serde_name() {
        for id in SensorId::ALL {
            let toml = toml::Value::try_from(id).unwrap();
            assert_eq!(toml.as_str(), Some(id.key()));
        }
    }

    #[test]
    fn set_operations() {
        let set = SensorSet::EMPTY.with(SensorId::CpuTemp).with(SensorId::NetDown);
        assert!(set.contains(SensorId::CpuTemp));
        assert!(set.contains(SensorId::NetDown));
        assert!(!set.contains(SensorId::GpuFan));
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            vec![SensorId::CpuTemp, SensorId::NetDown]
        );
        assert!(
            set.without(SensorId::CpuTemp)
                .without(SensorId::NetDown)
                .is_empty()
        );
        assert_eq!(SensorSet::FULL.iter().count(), SensorId::COUNT);
    }

    #[test]
    fn from_bits_drops_unknown_bits() {
        assert_eq!(SensorSet::from_bits(u16::MAX), SensorSet::FULL);
    }

    #[test]
    fn every_category_has_an_indicator() {
        for cat in [
            SensorCategory::Cpu,
            SensorCategory::Gpu,
            SensorCategory::Memory,
            SensorCategory::Network,
            SensorCategory::Power,
        ] {
            assert!(SensorId::ALL.iter().any(|id| id.category() == cat), "{cat:?}");
        }
    }
}
