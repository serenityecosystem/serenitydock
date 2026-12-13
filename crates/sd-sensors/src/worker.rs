//! The sensor thread.
//!
//! Commands come in on a channel of 8; snapshots go out on a channel of 1.
//! When the UI has not taken the previous snapshot yet, the new one is
//! dropped instead of queued: the UI only ever wants the latest values, and
//! memory stays flat however long the UI is busy.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use sd_core::config::Sensors as SensorSettings;
use sd_core::sensor::SensorSet;

use crate::chain::Chain;
use crate::model::Snapshot;
use crate::provider::Provider;

/// Name of the sensor thread. The app's panic hook uses it to tell a
/// contained provider panic from a real crash.
pub const THREAD_NAME: &str = "sd-sensors";
const COMMAND_CAPACITY: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    SetEnabled(SensorSet),
    SetInterval(Duration),
    Pause,
    Resume,
    Shutdown,
}

/// Clamp an interval to what `config.toml` allows.
pub fn clamp_interval(ms: u32) -> Duration {
    Duration::from_millis(u64::from(
        ms.clamp(SensorSettings::INTERVAL_MS.0, SensorSettings::INTERVAL_MS.1),
    ))
}

/// Called on the sensor thread after a snapshot was sent, to wake the UI.
pub type Waker = Box<dyn Fn() + Send>;

#[derive(Debug)]
pub struct Sensors {
    commands: SyncSender<Command>,
    snapshots: Receiver<Snapshot>,
    thread: Option<JoinHandle<()>>,
}

impl Sensors {
    /// Start the thread. It begins paused; call [`Sensors::send`] with
    /// `Resume` when something is on screen to show the values.
    pub fn spawn(
        providers: Vec<Box<dyn Provider>>,
        enabled: SensorSet,
        interval_ms: u32,
        waker: Waker,
    ) -> std::io::Result<Sensors> {
        let (commands, command_rx) = mpsc::sync_channel(COMMAND_CAPACITY);
        let (snapshot_tx, snapshots) = mpsc::sync_channel(1);
        let interval = clamp_interval(interval_ms);
        let thread = std::thread::Builder::new()
            .name(THREAD_NAME.into())
            .spawn(move || {
                let mut chain = Chain::new(providers);
                chain.set_interval(interval);
                run(chain, enabled, interval, command_rx, snapshot_tx, waker)
            })?;
        Ok(Sensors {
            commands,
            snapshots,
            thread: Some(thread),
        })
    }

    /// Send a command without blocking. A full queue drops the command,
    /// which only happens if the thread is stuck; the next one will do.
    pub fn send(&self, command: Command) {
        if let Err(TrySendError::Full(c)) = self.commands.try_send(command) {
            tracing::warn!(?c, "sensor command queue full; dropped");
        }
    }

    /// The newest snapshot waiting, if any.
    pub fn latest(&self) -> Option<Snapshot> {
        self.snapshots.try_iter().last()
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        // Blocking send is fine here: the thread checks commands at least
        // once per interval (5 s at most).
        let _ = self.commands.send(Command::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(
    mut chain: Chain,
    mut enabled: SensorSet,
    mut interval: Duration,
    commands: Receiver<Command>,
    snapshots: SyncSender<Snapshot>,
    waker: Waker,
) {
    let mut paused = true;
    let mut next = Instant::now();
    loop {
        let wait = if paused {
            Duration::from_secs(3600)
        } else {
            next.saturating_duration_since(Instant::now())
        };
        match commands.recv_timeout(wait) {
            Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Command::SetEnabled(set)) => {
                enabled = set;
                next = Instant::now();
                continue;
            }
            Ok(Command::SetInterval(d)) => {
                interval = d.clamp(clamp_interval(0), clamp_interval(u32::MAX));
                chain.set_interval(interval);
                continue;
            }
            Ok(Command::Pause) => {
                paused = true;
                chain.release_all();
                continue;
            }
            Ok(Command::Resume) => {
                if paused {
                    paused = false;
                    next = Instant::now();
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if paused {
            continue;
        }

        let now = Instant::now();
        let snapshot = chain.sample(enabled, now);
        chain.release_idle(now);
        match snapshots.try_send(snapshot) {
            Ok(()) => waker(),
            Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => break,
        }
        // Schedule from the previous deadline so the cadence does not drift,
        // but never try to catch up after a stall.
        next = (next + interval).max(now);
    }
    chain.release_all();
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use sd_core::sensor::SensorId;

    use super::*;
    use crate::testing::Mock;

    fn mock() -> Box<dyn Provider> {
        Box::new(
            Mock::new(SensorSet::FULL)
                .value(SensorId::CpuLoad, 12.0)
                .value(SensorId::RamLoad, 40.0),
        )
    }

    fn wait_for(sensors: &Sensors, timeout: Duration) -> Option<Snapshot> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Some(s) = sensors.latest() {
                return Some(s);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    #[test]
    fn starts_paused_and_samples_after_resume() {
        let wakes = Arc::new(AtomicU32::new(0));
        let w = wakes.clone();
        let sensors = Sensors::spawn(
            vec![mock()],
            SensorSet::FULL,
            500,
            Box::new(move || {
                w.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap();
        assert!(
            wait_for(&sensors, Duration::from_millis(200)).is_none(),
            "paused at start"
        );
        sensors.send(Command::Resume);
        let snap = wait_for(&sensors, Duration::from_secs(2)).expect("a snapshot");
        assert_eq!(snap.value(SensorId::CpuLoad), Some(12.0));
        assert!(wakes.load(Ordering::SeqCst) >= 1);
    }

    #[test]
    fn enabled_set_filters_values() {
        let sensors = Sensors::spawn(
            vec![mock()],
            SensorSet::EMPTY.with(SensorId::RamLoad),
            500,
            Box::new(|| {}),
        )
        .unwrap();
        sensors.send(Command::Resume);
        let snap = wait_for(&sensors, Duration::from_secs(2)).unwrap();
        assert_eq!(snap.value(SensorId::RamLoad), Some(40.0));
        assert_eq!(snap.value(SensorId::CpuLoad), None);
    }

    #[test]
    fn unread_snapshots_do_not_pile_up() {
        let sensors = Sensors::spawn(vec![mock()], SensorSet::FULL, 500, Box::new(|| {})).unwrap();
        sensors.send(Command::Resume);
        std::thread::sleep(Duration::from_millis(1300));
        let pending: Vec<_> = sensors.snapshots.try_iter().collect();
        assert_eq!(pending.len(), 1, "channel holds one snapshot at most");
    }

    #[test]
    fn drop_stops_the_thread_promptly() {
        let sensors = Sensors::spawn(vec![mock()], SensorSet::FULL, 5000, Box::new(|| {})).unwrap();
        sensors.send(Command::Resume);
        let t = Instant::now();
        drop(sensors);
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn pause_releases_sources_at_once() {
        let releases = Arc::new(AtomicU32::new(0));
        let provider = Mock::new(SensorSet::FULL)
            .value(SensorId::CpuLoad, 12.0)
            .releases(releases.clone());
        let sensors =
            Sensors::spawn(vec![Box::new(provider)], SensorSet::FULL, 500, Box::new(|| {})).unwrap();
        sensors.send(Command::Resume);
        wait_for(&sensors, Duration::from_secs(2)).expect("a snapshot");
        assert_eq!(releases.load(Ordering::SeqCst), 0);

        sensors.send(Command::Pause);
        let deadline = Instant::now() + Duration::from_secs(2);
        while releases.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            releases.load(Ordering::SeqCst),
            1,
            "released right after pausing, not after the idle timeout"
        );
    }

    #[test]
    fn intervals_are_clamped() {
        assert_eq!(clamp_interval(1), Duration::from_millis(500));
        assert_eq!(clamp_interval(60_000), Duration::from_millis(5000));
        assert_eq!(clamp_interval(1000), Duration::from_millis(1000));
    }
}
