//! Human-readable values, shared by the notch and `sd-probe`.

use sd_core::i18n::{Language, tr};
use sd_core::sensor::{SensorId, Unit};

/// Short label for an indicator.
pub fn label(id: SensorId) -> &'static str {
    match id {
        SensorId::CpuTemp => "CPU temp",
        SensorId::CpuLoad => "CPU load",
        SensorId::CpuClock => "CPU clock",
        SensorId::CpuFan => "CPU fan",
        SensorId::GpuTemp => "GPU temp",
        SensorId::GpuLoad => "GPU load",
        SensorId::GpuClock => "GPU clock",
        SensorId::GpuFan => "GPU fan",
        SensorId::RamLoad => "RAM",
        SensorId::NetUp => "Upload",
        SensorId::NetDown => "Download",
        SensorId::PowerTotal => "Power",
        SensorId::RamUsed => "RAM used",
        SensorId::GpuPower => "GPU power",
    }
}

/// Label inside a panel tile. The row already names the device, so this
/// says only what is measured.
pub fn tile_label(id: SensorId, lang: Language) -> &'static str {
    match id {
        SensorId::CpuLoad | SensorId::GpuLoad => tr("Beban", "Load"),
        SensorId::CpuTemp | SensorId::GpuTemp => tr("Suhu", "Temp"),
        SensorId::CpuClock | SensorId::GpuClock => tr("Clock", "Clock"),
        SensorId::CpuFan | SensorId::GpuFan => tr("Kipas", "Fan"),
        SensorId::RamLoad => tr("Beban RAM", "RAM load"),
        SensorId::RamUsed => tr("RAM terpakai", "RAM used"),
        SensorId::NetDown => tr("Unduh", "Download"),
        SensorId::NetUp => tr("Unggah", "Upload"),
        SensorId::PowerTotal => tr("Total", "Total"),
        SensorId::GpuPower => tr("GPU", "GPU"),
    }
    .get(lang)
}

/// Bottom and usual top of a history graph. Values above the top stretch
/// the graph, so these only keep small readings from looking dramatic.
pub fn graph_range(id: SensorId) -> (f32, f32) {
    match id.unit() {
        Unit::Percent => (0.0, 100.0),
        Unit::Celsius => (20.0, 90.0),
        Unit::Megahertz => (0.0, 5000.0),
        Unit::Rpm => (0.0, 3000.0),
        Unit::BytesPerSecond => (0.0, 1024.0 * 1024.0),
        Unit::Bytes => (0.0, 16.0 * 1024.0 * 1024.0 * 1024.0),
        Unit::Watt => (0.0, 300.0),
    }
}

/// Format a value in the unit of `id`; `None` shows as an en dash.
pub fn value(id: SensorId, v: Option<f32>) -> String {
    let Some(v) = v.filter(|v| v.is_finite()) else {
        return "–".into();
    };
    match id.unit() {
        Unit::Celsius => format!("{v:.0} °C"),
        Unit::Percent => format!("{v:.0}%"),
        Unit::Megahertz if v >= 1000.0 => format!("{:.2} GHz", v / 1000.0),
        Unit::Megahertz => format!("{v:.0} MHz"),
        Unit::Rpm => format!("{v:.0} RPM"),
        Unit::Watt => format!("{v:.0} W"),
        Unit::BytesPerSecond => rate(v),
        Unit::Bytes => size(v),
    }
}

/// Memory size: "512 MB", "2 GB", "5.5 GB". Whole gigabytes drop the ".0".
fn size(bytes: f32) -> String {
    const MB: f32 = 1024.0 * 1024.0;
    const GB: f32 = MB * 1024.0;
    if bytes < GB {
        return format!("{:.0} MB", bytes / MB);
    }
    let gb = (bytes / GB * 10.0).round() / 10.0;
    if gb.fract() == 0.0 {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}

fn rate(bytes: f32) -> String {
    const K: f32 = 1024.0;
    if bytes < K {
        format!("{bytes:.0} B/s")
    } else if bytes < K * K {
        format!("{:.0} KB/s", bytes / K)
    } else if bytes < K * K * K {
        format!("{:.1} MB/s", bytes / (K * K))
    } else {
        format!("{:.2} GB/s", bytes / (K * K * K))
    }
}

/// Compact rows for the open notch: one row per group (CPU, GPU, memory and
/// network with power), each starting with the group name once, values
/// separated by a middle dot. Groups with nothing to show are left out, so
/// the notch never has to fit more than three short lines.
pub fn notch_rows(snap: &crate::Snapshot, enabled: sd_core::sensor::SensorSet) -> Vec<String> {
    use SensorId::*;
    let groups: [(&str, &[SensorId]); 3] = [
        ("CPU", &[CpuLoad, CpuTemp, CpuClock, CpuFan]),
        ("GPU", &[GpuLoad, GpuTemp, GpuClock, GpuFan, GpuPower]),
        ("", &[RamUsed, RamLoad, NetDown, NetUp, PowerTotal]),
    ];
    groups
        .iter()
        .filter_map(|(name, ids)| {
            let shown = |id: SensorId| enabled.contains(id) && snap.value(id).is_some();
            let parts: Vec<String> = ids
                .iter()
                .filter(|id| enabled.contains(**id))
                .filter_map(|id| {
                    let v = snap.value(*id)?;
                    let text = value(*id, Some(v));
                    Some(match id {
                        // Size and share of RAM read as one item: "RAM 5.5 GB (62%)".
                        RamUsed if shown(RamLoad) => {
                            format!("RAM {text} ({})", value(RamLoad, snap.value(RamLoad)))
                        }
                        RamUsed => format!("RAM {text}"),
                        RamLoad if shown(RamUsed) => return None,
                        RamLoad => format!("RAM {text}"),
                        NetDown => format!("\u{2193} {text}"),
                        NetUp => format!("\u{2191} {text}"),
                        _ => text,
                    })
                })
                .collect();
            if parts.is_empty() {
                return None;
            }
            let joined = parts.join("  \u{00B7}  ");
            Some(if name.is_empty() {
                joined
            } else {
                format!("{name}   {joined}")
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_labels_are_short_and_ranges_are_sane() {
        for id in SensorId::ALL {
            for lang in Language::ALL {
                assert!(!tile_label(id, lang).is_empty() && tile_label(id, lang).chars().count() <= 14);
            }
            let (lo, hi) = graph_range(id);
            assert!(lo < hi);
        }
    }
    use crate::{Reading, Snapshot};
    use sd_core::sensor::SensorSet;

    fn snap(values: &[(SensorId, f32)]) -> Snapshot {
        let mut s = Snapshot::default();
        for (id, v) in values {
            s.readings[id.index()] = Reading {
                value: Some(*v),
                ..Reading::EMPTY
            };
        }
        s
    }

    #[test]
    fn ram_size_and_share_read_as_one_item() {
        let gb = 1024.0 * 1024.0 * 1024.0;
        let s = snap(&[(SensorId::RamLoad, 62.0), (SensorId::RamUsed, 5.5 * gb)]);
        assert_eq!(
            notch_rows(&s, SensorSet::FULL),
            vec!["RAM 5.5 GB (62%)".to_string()]
        );
        let only_share = SensorSet::FULL.without(SensorId::RamUsed);
        assert_eq!(notch_rows(&s, only_share), vec!["RAM 62%".to_string()]);
        let only_size = SensorSet::FULL.without(SensorId::RamLoad);
        assert_eq!(notch_rows(&s, only_size), vec!["RAM 5.5 GB".to_string()]);
    }

    #[test]
    fn notch_rows_group_by_category_and_skip_empty_groups() {
        let s = snap(&[
            (SensorId::CpuLoad, 20.0),
            (SensorId::CpuTemp, 28.0),
            (SensorId::CpuClock, 4600.0),
            (SensorId::RamLoad, 61.0),
            (SensorId::NetDown, 43.0 * 1024.0),
        ]);
        let rows = notch_rows(&s, SensorSet::FULL);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0], "CPU   20%  \u{00B7}  28 °C  \u{00B7}  4.60 GHz");
        assert_eq!(rows[1], "RAM 61%  \u{00B7}  \u{2193} 43 KB/s");
    }

    #[test]
    fn disabled_indicators_are_left_out() {
        let s = snap(&[(SensorId::CpuLoad, 20.0), (SensorId::CpuTemp, 28.0)]);
        let rows = notch_rows(&s, SensorSet::EMPTY.with(SensorId::CpuTemp));
        assert_eq!(rows, vec!["CPU   28 °C".to_string()]);
        assert!(notch_rows(&s, SensorSet::EMPTY).is_empty());
    }

    #[test]
    fn rows_stay_short_enough_for_the_notch() {
        let s = snap(&[
            (SensorId::GpuLoad, 100.0),
            (SensorId::GpuTemp, 100.0),
            (SensorId::GpuClock, 2850.0),
            (SensorId::GpuFan, 3160.0),
            (SensorId::GpuPower, 450.0),
            (SensorId::RamLoad, 100.0),
            (SensorId::RamUsed, 127.9 * 1024.0 * 1024.0 * 1024.0),
            (SensorId::NetDown, 999.0 * 1024.0 * 1024.0),
            (SensorId::NetUp, 999.0 * 1024.0 * 1024.0),
            (SensorId::PowerTotal, 450.0),
        ]);
        for row in notch_rows(&s, SensorSet::FULL) {
            assert!(
                row.chars().count() <= 64,
                "{row} is {} chars",
                row.chars().count()
            );
        }
    }

    #[test]
    fn units() {
        assert_eq!(value(SensorId::CpuTemp, Some(54.4)), "54 °C");
        assert_eq!(value(SensorId::CpuLoad, Some(7.6)), "8%");
        assert_eq!(value(SensorId::CpuClock, Some(3612.0)), "3.61 GHz");
        assert_eq!(value(SensorId::GpuClock, Some(810.0)), "810 MHz");
        assert_eq!(value(SensorId::GpuFan, Some(1450.2)), "1450 RPM");
        assert_eq!(value(SensorId::PowerTotal, Some(87.6)), "88 W");
        assert_eq!(value(SensorId::NetDown, Some(512.0)), "512 B/s");
        let gb = 1024.0 * 1024.0 * 1024.0;
        assert_eq!(value(SensorId::RamUsed, Some(2.0 * gb)), "2 GB");
        assert_eq!(value(SensorId::RamUsed, Some(5.5 * gb)), "5.5 GB");
        assert_eq!(value(SensorId::RamUsed, Some(5.02 * gb)), "5 GB");
        assert_eq!(value(SensorId::RamUsed, Some(700.0 * 1024.0 * 1024.0)), "700 MB");
        assert_eq!(value(SensorId::GpuPower, Some(212.4)), "212 W");
        assert_eq!(value(SensorId::NetDown, Some(2048.0)), "2 KB/s");
        assert_eq!(value(SensorId::NetUp, Some(3.5 * 1024.0 * 1024.0)), "3.5 MB/s");
        assert_eq!(value(SensorId::NetUp, None), "–");
        assert_eq!(value(SensorId::NetUp, Some(f32::NAN)), "–");
    }

    #[test]
    fn every_indicator_has_a_label() {
        for id in SensorId::ALL {
            assert!(!label(id).is_empty());
        }
    }
}
