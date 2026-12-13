//! Loading and saving `config.toml`.
//!
//! Rules:
//! * Loading never fails. A missing file gives defaults; a broken file is moved
//!   aside as `config.corrupt-<unix-time>.toml` (the newest few are kept) and
//!   defaults are used.
//! * Saving is atomic: the document goes to `config.toml.tmp`, is flushed to
//!   disk, then renamed over the real file. A crash mid-write leaves the old
//!   file intact.
//! * A file written by a newer build, or one we could not read for a reason
//!   other than "not found", puts the store in read-only mode so we never
//!   overwrite settings we did not understand.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use thiserror::Error;

use super::migrate::{self, Migration};
use super::schema::Settings;

/// Corrupt copies kept next to the config.
const KEEP_CORRUPT: usize = 3;
/// Biggest config file we agree to parse. A real one is a few KB.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Attempts for the final rename; another process (an editor, an antivirus
/// scan) can hold the file open for a moment on Windows.
const RENAME_ATTEMPTS: u32 = 5;
const RENAME_BACKOFF: Duration = Duration::from_millis(40);

const HEADER: &str = "# Serenity Dock settings.\n\
# The app rewrites this file when settings change. Manual edits are kept as long\n\
# as they are valid; values out of range are clamped on load.\n\n";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("settings are read-only for this session: {0}")]
    ReadOnly(String),
    #[error("could not serialize settings: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("could not write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
}

/// What happened during [`ConfigStore::load`], for the log and for the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadReport {
    /// No file yet; defaults in use.
    Fresh,
    /// Loaded. `fixed` lists values that had to be clamped or dropped.
    Loaded { fixed: Vec<String> },
    /// Loaded after a schema upgrade.
    Migrated { from: u32, fixed: Vec<String> },
    /// The file was unreadable as TOML; it was moved to `backup`.
    Recovered { reason: String, backup: Option<PathBuf> },
    /// Written by a newer build. Loaded best-effort, saving disabled.
    NewerSchema { found: u32 },
    /// The file exists but could not be read (permissions, too large, I/O).
    Unreadable { reason: String },
}

impl LoadReport {
    /// Whether the in-memory settings differ from the file and should be saved.
    pub fn wants_save(&self) -> bool {
        match self {
            LoadReport::Fresh | LoadReport::Migrated { .. } | LoadReport::Recovered { .. } => true,
            LoadReport::Loaded { fixed } => !fixed.is_empty(),
            LoadReport::NewerSchema { .. } | LoadReport::Unreadable { .. } => false,
        }
    }
}

#[derive(Debug)]
pub struct ConfigStore {
    path: PathBuf,
    read_only: Option<String>,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>) -> ConfigStore {
        ConfigStore {
            path: path.into(),
            read_only: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only.is_some()
    }

    pub fn load(&mut self) -> (Settings, LoadReport) {
        self.read_only = None;
        let text = match read_limited(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Settings::default(), LoadReport::Fresh),
            Err(e) => {
                let reason = e.to_string();
                self.read_only = Some(format!("{} could not be read: {reason}", self.path.display()));
                return (Settings::default(), LoadReport::Unreadable { reason });
            }
        };

        let mut table = match text.parse::<toml::Table>() {
            Ok(table) => table,
            Err(e) => return (Settings::default(), self.quarantine(e.to_string())),
        };

        let migration = migrate::migrate(&mut table);
        let mut settings = match Settings::deserialize_table(table) {
            Ok(s) => s,
            // A type error (e.g. `opacity = "high"`) also lands here.
            Err(e) => return (Settings::default(), self.quarantine(e.to_string())),
        };
        let fixed = settings.sanitize();

        let report = match migration {
            Migration::Current => LoadReport::Loaded { fixed },
            Migration::Upgraded { from } => LoadReport::Migrated { from, fixed },
            Migration::Newer { found } => {
                self.read_only = Some(format!("config schema {found} is newer than this build"));
                LoadReport::NewerSchema { found }
            }
        };
        (settings, report)
    }

    pub fn save(&self, settings: &Settings) -> Result<(), ConfigError> {
        if let Some(reason) = &self.read_only {
            return Err(ConfigError::ReadOnly(reason.clone()));
        }
        let mut document = String::from(HEADER);
        document.push_str(&toml::to_string_pretty(settings)?);
        write_atomic(&self.path, document.as_bytes()).map_err(|source| ConfigError::Write {
            path: self.path.clone(),
            source,
        })
    }

    /// Move a broken file aside so the next save does not destroy it.
    fn quarantine(&self, reason: String) -> LoadReport {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let backup = self.sibling(&format!("config.corrupt-{stamp}.toml"));
        let backup = match fs::rename(&self.path, &backup) {
            Ok(()) => {
                prune_corrupt(&self.path);
                Some(backup)
            }
            Err(e) => {
                tracing::warn!(error = %e, "could not move corrupt config aside");
                None
            }
        };
        LoadReport::Recovered { reason, backup }
    }

    fn sibling(&self, name: &str) -> PathBuf {
        self.path.with_file_name(name)
    }
}

impl Settings {
    fn deserialize_table(table: toml::Table) -> Result<Settings, toml::de::Error> {
        toml::Value::Table(table).try_into()
    }
}

fn read_limited(path: &Path) -> io::Result<String> {
    let len = fs::metadata(path)?.len();
    if len > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("file is {len} bytes"),
        ));
    }
    fs::read_to_string(path)
}

/// Write `bytes` to `path` through a temporary file in the same directory.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp_name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);

    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        rename_with_retry(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < RENAME_ATTEMPTS && e.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(RENAME_BACKOFF * attempt);
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

fn prune_corrupt(config: &Path) {
    let Some(dir) = config.parent() else { return };
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut corrupt: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("config.corrupt-") && n.ends_with(".toml"))
        })
        .collect();
    // Names embed the unix time, so lexical order is age order for equal widths;
    // sort by the number to be safe.
    corrupt.sort_by_key(|p| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("config.corrupt-"))
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(0)
    });
    let excess = corrupt.len().saturating_sub(KEEP_CORRUPT);
    for old in corrupt.into_iter().take(excess) {
        let _ = fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::schema::{Backdrop, SCHEMA_VERSION};

    fn store() -> (tempfile::TempDir, ConfigStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().join("config.toml"));
        (dir, store)
    }

    #[test]
    fn missing_file_gives_defaults() {
        let (_dir, mut store) = store();
        let (settings, report) = store.load();
        assert_eq!(settings, Settings::default());
        assert_eq!(report, LoadReport::Fresh);
        assert!(report.wants_save());
    }

    #[test]
    fn save_then_load_round_trips() {
        let (_dir, mut store) = store();
        let mut s = Settings::default();
        s.appearance.backdrop = Backdrop::Glass;
        s.appearance.opacity = 0.35;
        s.sensors.indicators.set(crate::sensor::SensorId::CpuFan, false);
        store.save(&s).unwrap();

        let (loaded, report) = store.load();
        assert_eq!(loaded, s);
        assert_eq!(report, LoadReport::Loaded { fixed: vec![] });
        assert!(!report.wants_save());
    }

    #[test]
    fn saved_file_is_readable_toml_with_header() {
        let (_dir, store) = store();
        store.save(&Settings::default()).unwrap();
        let text = fs::read_to_string(store.path()).unwrap();
        assert!(text.starts_with("# Serenity Dock settings."));
        assert!(text.contains("[sensors.indicators]"));
        assert!(text.contains(&format!("schema = {SCHEMA_VERSION}")));
        assert!(!store.path().with_file_name("config.toml.tmp").exists());
    }

    #[test]
    fn corrupt_file_is_moved_aside_and_defaults_used() {
        let (dir, mut store) = store();
        fs::write(store.path(), "this is = = not toml").unwrap();
        let (settings, report) = store.load();
        assert_eq!(settings, Settings::default());
        let LoadReport::Recovered {
            backup: Some(backup), ..
        } = &report
        else {
            panic!("unexpected report {report:?}");
        };
        assert!(backup.exists());
        assert!(!store.path().exists());
        assert!(!store.is_read_only());
        store.save(&settings).unwrap();
        assert!(dir.path().join("config.toml").exists());
    }

    #[test]
    fn wrong_types_count_as_corrupt() {
        let (_dir, mut store) = store();
        fs::write(store.path(), "[appearance]\nopacity = \"very\"\n").unwrap();
        assert!(matches!(store.load().1, LoadReport::Recovered { .. }));
    }

    #[test]
    fn only_the_newest_corrupt_copies_are_kept() {
        let (dir, store) = store();
        for stamp in [10u64, 20, 30, 40, 50] {
            fs::write(dir.path().join(format!("config.corrupt-{stamp}.toml")), "x").unwrap();
        }
        prune_corrupt(store.path());
        let mut left: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "config.corrupt-30.toml",
                "config.corrupt-40.toml",
                "config.corrupt-50.toml"
            ]
        );
    }

    #[test]
    fn newer_schema_is_loaded_but_never_overwritten() {
        let (_dir, mut store) = store();
        let original = "schema = 999\n[notch]\nenabled = false\n";
        fs::write(store.path(), original).unwrap();
        let (settings, report) = store.load();
        assert_eq!(report, LoadReport::NewerSchema { found: 999 });
        assert!(!settings.notch.enabled, "known fields still load");
        assert!(store.is_read_only());
        assert!(matches!(store.save(&settings), Err(ConfigError::ReadOnly(_))));
        assert_eq!(fs::read_to_string(store.path()).unwrap(), original);
    }

    #[test]
    fn out_of_range_values_are_fixed_and_flagged_for_save() {
        let (_dir, mut store) = store();
        fs::write(store.path(), "[sensors]\ninterval_ms = 1\n").unwrap();
        let (settings, report) = store.load();
        assert_eq!(settings.sensors.interval_ms, 500);
        assert!(report.wants_save());
    }

    #[test]
    fn oversized_file_is_unreadable_and_left_alone() {
        let (_dir, mut store) = store();
        let big = "#".repeat((MAX_FILE_BYTES + 1) as usize);
        fs::write(store.path(), &big).unwrap();
        let (_, report) = store.load();
        assert!(matches!(report, LoadReport::Unreadable { .. }), "{report:?}");
        assert!(store.is_read_only());
        assert_eq!(fs::metadata(store.path()).unwrap().len(), big.len() as u64);
    }

    #[test]
    fn save_creates_missing_directories() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().join("a").join("b").join("config.toml"));
        store.save(&Settings::default()).unwrap();
        assert!(store.path().exists());
    }
}
