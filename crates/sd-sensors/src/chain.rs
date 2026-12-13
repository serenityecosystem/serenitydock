//! The provider chain: for every indicator, the first provider in order that
//! has a value wins.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use sd_core::sensor::{SensorId, SensorSet};

use crate::breaker::Breaker;
use crate::model::{Reading, Snapshot, Values};
use crate::provider::{Provider, ProviderError};

/// Unused providers give their OS resources back after this long.
pub const IDLE_RELEASE: Duration = Duration::from_secs(60);

struct Entry {
    provider: Box<dyn Provider>,
    breaker: Breaker,
    /// Set after `Unavailable` or a panic: never called again.
    dead: bool,
    last_used: Option<Instant>,
    released: bool,
}

pub struct Chain {
    entries: Vec<Entry>,
    scratch: Values,
    seq: u64,
}

impl std::fmt::Debug for Chain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Chain")
            .field("providers", &self.entries.len())
            .field("seq", &self.seq)
            .finish()
    }
}

impl Chain {
    /// Providers in priority order.
    pub fn new(providers: Vec<Box<dyn Provider>>) -> Chain {
        let entries = providers
            .into_iter()
            .map(|provider| Entry {
                provider,
                breaker: Breaker::default(),
                dead: false,
                last_used: None,
                released: true,
            })
            .collect();
        Chain {
            entries,
            scratch: Values::default(),
            seq: 0,
        }
    }

    /// Indicators at least one live provider might deliver.
    pub fn coverage(&self) -> SensorSet {
        self.entries
            .iter()
            .filter(|e| !e.dead)
            .fold(SensorSet::EMPTY, |acc, e| {
                SensorSet::from_bits(acc.bits() | e.provider.covers().bits())
            })
    }

    /// Take one sample of `wanted` at `now`.
    pub fn sample(&mut self, wanted: SensorSet, now: Instant) -> Snapshot {
        self.seq += 1;
        let mut snap = Snapshot {
            seq: self.seq,
            ..Snapshot::default()
        };
        let mut missing = wanted;

        for entry in &mut self.entries {
            let need = SensorSet::from_bits(missing.bits() & entry.provider.covers().bits());
            if entry.dead || need.is_empty() {
                continue;
            }
            if !entry.breaker.allows(now) {
                continue;
            }
            self.scratch.clear();
            let scratch = &mut self.scratch;
            let provider = &mut entry.provider;
            let result = catch_unwind(AssertUnwindSafe(|| provider.sample(need, scratch)));
            entry.last_used = Some(now);
            entry.released = false;

            match result {
                Ok(Ok(())) => entry.breaker.success(),
                Ok(Err(ProviderError::Unavailable(why))) => {
                    tracing::info!(source = entry.provider.source().label(), %why, "sensor source unavailable");
                    entry.dead = true;
                    entry.provider.release();
                    continue;
                }
                Ok(Err(ProviderError::Transient(why))) => {
                    if let Some(pause) = entry.breaker.failure(now) {
                        tracing::warn!(source = entry.provider.source().label(), %why, ?pause, "sensor source paused");
                    }
                    // Values written before the error are still good.
                }
                Err(_) => {
                    tracing::error!(
                        source = entry.provider.source().label(),
                        "sensor source panicked; disabled"
                    );
                    entry.dead = true;
                    continue;
                }
            }

            for id in need.iter() {
                if let Some((value, quality)) = self.scratch.get(id) {
                    snap.readings[id.index()] = Reading {
                        value: Some(value),
                        source: entry.provider.source(),
                        quality,
                    };
                    missing = missing.without(id);
                }
            }
            if missing.is_empty() {
                break;
            }
        }
        snap
    }

    /// Release providers that have not been needed for a while.
    pub fn release_idle(&mut self, now: Instant) {
        for entry in &mut self.entries {
            if !entry.released
                && entry
                    .last_used
                    .is_some_and(|t| now.duration_since(t) >= IDLE_RELEASE)
            {
                entry.provider.release();
                entry.released = true;
            }
        }
    }

    pub fn set_interval(&mut self, interval: Duration) {
        for entry in &mut self.entries {
            entry.provider.set_interval(interval);
        }
    }

    /// Release everything now (pause, shutdown).
    pub fn release_all(&mut self) {
        for entry in &mut self.entries {
            if !entry.released {
                entry.provider.release();
                entry.released = true;
            }
        }
    }
}

/// Helper for tests and for the probe tool: which ids are set in a snapshot.
pub fn filled(snapshot: &Snapshot) -> SensorSet {
    SensorId::ALL
        .into_iter()
        .filter(|id| snapshot.value(*id).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::model::{Quality, Source};
    use crate::testing::Mock;

    fn set(ids: &[SensorId]) -> SensorSet {
        ids.iter().copied().collect()
    }

    #[test]
    fn first_provider_with_a_value_wins() {
        let a = Mock::new(set(&[SensorId::CpuTemp, SensorId::CpuLoad])).value(SensorId::CpuLoad, 10.0);
        let b = Mock::new(set(&[SensorId::CpuTemp, SensorId::CpuLoad]))
            .value(SensorId::CpuLoad, 99.0)
            .value(SensorId::CpuTemp, 55.0);
        let mut chain = Chain::new(vec![Box::new(a), Box::new(b)]);
        let snap = chain.sample(SensorSet::FULL, Instant::now());
        assert_eq!(snap.value(SensorId::CpuLoad), Some(10.0), "a covers it first");
        assert_eq!(
            snap.value(SensorId::CpuTemp),
            Some(55.0),
            "a has none, b fills in"
        );
        assert_eq!(snap.value(SensorId::GpuFan), None, "nobody has it");
        assert_eq!(snap.get(SensorId::CpuLoad).source, Source::Mock);
        assert_eq!(snap.seq, 1);
    }

    #[test]
    fn disabled_indicators_are_never_read() {
        let calls = Arc::new(AtomicU32::new(0));
        let m = Mock::new(set(&[SensorId::GpuTemp]))
            .value(SensorId::GpuTemp, 60.0)
            .counting(calls.clone());
        let mut chain = Chain::new(vec![Box::new(m)]);
        let snap = chain.sample(set(&[SensorId::CpuLoad]), Instant::now());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(filled(&snap), SensorSet::EMPTY);
    }

    #[test]
    fn later_providers_are_skipped_once_everything_is_filled() {
        let calls = Arc::new(AtomicU32::new(0));
        let a = Mock::new(set(&[SensorId::RamLoad])).value(SensorId::RamLoad, 50.0);
        let b = Mock::new(set(&[SensorId::RamLoad]))
            .value(SensorId::RamLoad, 1.0)
            .counting(calls.clone());
        let mut chain = Chain::new(vec![Box::new(a), Box::new(b)]);
        chain.sample(set(&[SensorId::RamLoad]), Instant::now());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn unavailable_providers_drop_out_for_good() {
        let calls = Arc::new(AtomicU32::new(0));
        let dead = Mock::new(set(&[SensorId::GpuTemp]))
            .fail(ProviderError::Unavailable("no driver".into()))
            .counting(calls.clone());
        let backup = Mock::new(set(&[SensorId::GpuTemp])).value(SensorId::GpuTemp, 48.0);
        let mut chain = Chain::new(vec![Box::new(dead), Box::new(backup)]);
        let t0 = Instant::now();
        for i in 0..5 {
            let snap = chain.sample(SensorSet::FULL, t0 + Duration::from_secs(i));
            assert_eq!(snap.value(SensorId::GpuTemp), Some(48.0));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(!chain.coverage().is_empty());
    }

    #[test]
    fn transient_failures_open_the_breaker() {
        let calls = Arc::new(AtomicU32::new(0));
        let flaky = Mock::new(set(&[SensorId::CpuClock]))
            .fail(ProviderError::Transient("busy".into()))
            .counting(calls.clone());
        let mut chain = Chain::new(vec![Box::new(flaky)]);
        let t0 = Instant::now();
        for i in 0..10 {
            chain.sample(SensorSet::FULL, t0 + Duration::from_millis(i * 100));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 3, "paused after three failures");
        chain.sample(SensorSet::FULL, t0 + Duration::from_secs(6));
        assert_eq!(calls.load(Ordering::SeqCst), 4, "tried again after the pause");
    }

    #[test]
    fn a_panicking_provider_is_disabled_not_fatal() {
        let bad = Mock::new(set(&[SensorId::NetUp])).panics();
        let good = Mock::new(set(&[SensorId::NetUp])).value(SensorId::NetUp, 5.0);
        let mut chain = Chain::new(vec![Box::new(bad), Box::new(good)]);
        let snap = chain.sample(SensorSet::FULL, Instant::now());
        assert_eq!(snap.value(SensorId::NetUp), Some(5.0));
        let snap = chain.sample(SensorSet::FULL, Instant::now());
        assert_eq!(snap.value(SensorId::NetUp), Some(5.0));
    }

    #[test]
    fn idle_providers_are_released() {
        let releases = Arc::new(AtomicU32::new(0));
        let m = Mock::new(set(&[SensorId::GpuLoad]))
            .value(SensorId::GpuLoad, 3.0)
            .releases(releases.clone());
        let mut chain = Chain::new(vec![Box::new(m)]);
        let t0 = Instant::now();
        chain.sample(SensorSet::FULL, t0);
        chain.release_idle(t0 + Duration::from_secs(30));
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        chain.release_idle(t0 + IDLE_RELEASE);
        chain.release_idle(t0 + IDLE_RELEASE * 2);
        assert_eq!(releases.load(Ordering::SeqCst), 1, "released once");
    }

    #[test]
    fn quality_is_carried_through() {
        let m = Mock::new(set(&[SensorId::PowerTotal])).estimated(SensorId::PowerTotal, 120.0);
        let mut chain = Chain::new(vec![Box::new(m)]);
        let r = chain
            .sample(SensorSet::FULL, Instant::now())
            .get(SensorId::PowerTotal);
        assert_eq!(r.quality, Quality::Estimated);
    }
}
