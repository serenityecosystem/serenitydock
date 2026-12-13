//! Logging setup.
//!
//! One global `tracing` subscriber writes plain-text lines to a size-capped,
//! rotating file in the log directory. In debug builds it also writes to
//! stderr. The level comes from the settings file and can be overridden with
//! the `SERENITY_DOCK_LOG` environment variable (standard `EnvFilter` syntax).
//!
//! Logging must never take the app down: a poisoned lock is recovered, write
//! errors are swallowed by `tracing`, and if the file cannot be opened the
//! caller can carry on without it.

#![forbid(unsafe_code)]

mod rotate;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use thiserror::Error;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

pub use rotate::RotatingFile;

pub const LOG_FILE: &str = "serenitydock.log";
/// 2 MB per file, three rotated copies: at most 8 MB on disk.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
pub const KEEP: usize = 3;
pub const ENV_VAR: &str = "SERENITY_DOCK_LOG";

#[derive(Debug, Error)]
pub enum LogError {
    #[error("could not open log file in {dir}: {source}")]
    Open { dir: PathBuf, source: io::Error },
    #[error("a global logger is already installed")]
    AlreadySet,
}

/// Cloneable handle that `tracing-subscriber` asks for a writer per event.
#[derive(Debug, Clone)]
pub struct SharedFile(Arc<Mutex<RotatingFile>>);

/// Writer for one event; holds the lock for the duration of a single line.
#[derive(Debug)]
pub struct SharedFileGuard<'a>(MutexGuard<'a, RotatingFile>);

impl SharedFile {
    pub fn new(file: RotatingFile) -> SharedFile {
        SharedFile(Arc::new(Mutex::new(file)))
    }

    fn lock(&self) -> MutexGuard<'_, RotatingFile> {
        // A panic while logging must not disable logging for the rest of the run.
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl<'a> MakeWriter<'a> for SharedFile {
    type Writer = SharedFileGuard<'a>;
    fn make_writer(&'a self) -> Self::Writer {
        SharedFileGuard(self.lock())
    }
}

impl Write for SharedFileGuard<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Build the filter: environment override first, then the configured level.
pub fn filter(level: &str) -> EnvFilter {
    EnvFilter::try_from_env(ENV_VAR)
        .or_else(|_| EnvFilter::try_new(level))
        .unwrap_or_else(|_| EnvFilter::new("info"))
}

/// Install the global subscriber. Returns the log file path on success.
pub fn init(dir: &Path, level: &str) -> Result<PathBuf, LogError> {
    let file = RotatingFile::open(dir, LOG_FILE, MAX_BYTES, KEEP).map_err(|source| LogError::Open {
        dir: dir.to_path_buf(),
        source,
    })?;
    let path = file.path().to_path_buf();
    let shared = SharedFile::new(file);

    let file_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_target(true)
        .with_writer(shared);
    let stderr_layer = cfg!(debug_assertions).then(|| {
        tracing_subscriber::fmt::layer()
            .with_writer(io::stderr)
            .with_target(false)
    });

    tracing_subscriber::registry()
        .with(filter(level))
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(|_| LogError::AlreadySet)?;
    Ok(path)
}

/// Fallback when the file cannot be opened: stderr only (visible in debug
/// builds and when started from a console).
pub fn init_stderr_only(level: &str) {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter(level))
        .with_writer(io::stderr)
        .try_init();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_file_survives_a_poisoned_lock() {
        let dir = tempfile::tempdir().unwrap();
        let shared = SharedFile::new(RotatingFile::open(dir.path(), "t.log", 4096, 1).unwrap());
        let clone = shared.clone();
        let _ = std::thread::spawn(move || {
            let _guard = clone.lock();
            panic!("poison it");
        })
        .join();
        let mut w = shared.make_writer();
        w.write_all(b"still alive\n").unwrap();
        drop(w);
        let text = std::fs::read_to_string(dir.path().join("t.log")).unwrap();
        assert_eq!(text, "still alive\n");
    }

    #[test]
    fn bad_level_falls_back_to_info() {
        // Must not panic on garbage from a hand-edited config.
        let f = filter("not a level ===");
        assert!(!f.to_string().is_empty());
    }
}
