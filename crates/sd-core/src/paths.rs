//! Where Serenity Dock keeps its files.
//!
//! * Installed: settings in `%APPDATA%\SerenityDock`, logs in
//!   `%LOCALAPPDATA%\SerenityDock\logs` (logs should not roam with the profile).
//! * Portable: a file named [`PORTABLE_MARKER`] next to the executable switches
//!   both to `<exe dir>\data`.
//!
//! Resolution is a pure function over its inputs; gathering them from the
//! environment happens in the app crate.

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::APP_DIR_NAME;

pub const PORTABLE_MARKER: &str = "serenitydock.portable";
pub const CONFIG_FILE: &str = "config.toml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub log_dir: PathBuf,
    /// Machine-local runtime state, such as the Windows taskbar backup.
    pub state_dir: PathBuf,
    pub portable: bool,
}

/// Raw inputs, as read from the environment.
#[derive(Debug, Clone, Default)]
pub struct PathInputs {
    pub appdata: Option<PathBuf>,
    pub local_appdata: Option<PathBuf>,
    pub exe_dir: Option<PathBuf>,
    /// The portable marker exists next to the executable.
    pub portable_marker: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PathError {
    #[error("portable mode needs the executable's directory")]
    NoExeDir,
    #[error("%APPDATA% is not set")]
    NoAppData,
}

impl AppPaths {
    pub fn resolve(inputs: &PathInputs) -> Result<AppPaths, PathError> {
        if inputs.portable_marker {
            let data = inputs.exe_dir.as_deref().ok_or(PathError::NoExeDir)?.join("data");
            return Ok(AppPaths {
                config_dir: data.clone(),
                log_dir: data.join("logs"),
                state_dir: data.join("state"),
                portable: true,
            });
        }
        let appdata = usable(inputs.appdata.as_deref()).ok_or(PathError::NoAppData)?;
        let config_dir = appdata.join(APP_DIR_NAME);
        let local = usable(inputs.local_appdata.as_deref())
            .map(|local| local.join(APP_DIR_NAME))
            .unwrap_or_else(|| config_dir.clone());
        Ok(AppPaths {
            config_dir,
            log_dir: local.join("logs"),
            state_dir: local.join("state"),
            portable: false,
        })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join(CONFIG_FILE)
    }
}

/// An environment path is only used when it is non-empty and absolute; a
/// relative value would resolve against whatever the working directory is.
fn usable(path: Option<&Path>) -> Option<&Path> {
    path.filter(|p| !p.as_os_str().is_empty() && p.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abs(p: &str) -> PathBuf {
        // Absolute on both Windows and Unix test hosts.
        if cfg!(windows) {
            PathBuf::from(format!("C:\\{p}"))
        } else {
            PathBuf::from(format!("/{p}"))
        }
    }

    #[test]
    fn installed_layout() {
        let paths = AppPaths::resolve(&PathInputs {
            appdata: Some(abs("roaming")),
            local_appdata: Some(abs("local")),
            ..PathInputs::default()
        })
        .unwrap();
        assert_eq!(paths.config_dir, abs("roaming").join(APP_DIR_NAME));
        assert_eq!(paths.log_dir, abs("local").join(APP_DIR_NAME).join("logs"));
        assert_eq!(paths.state_dir, abs("local").join(APP_DIR_NAME).join("state"));
        assert_eq!(
            paths.config_file(),
            abs("roaming").join(APP_DIR_NAME).join(CONFIG_FILE)
        );
        assert!(!paths.portable);
    }

    #[test]
    fn logs_fall_back_to_roaming_without_local_appdata() {
        let paths = AppPaths::resolve(&PathInputs {
            appdata: Some(abs("roaming")),
            local_appdata: Some(PathBuf::from("relative")),
            ..PathInputs::default()
        })
        .unwrap();
        assert_eq!(paths.log_dir, abs("roaming").join(APP_DIR_NAME).join("logs"));
    }

    #[test]
    fn portable_marker_wins() {
        let paths = AppPaths::resolve(&PathInputs {
            appdata: Some(abs("roaming")),
            exe_dir: Some(abs("tools/sd")),
            portable_marker: true,
            ..PathInputs::default()
        })
        .unwrap();
        assert!(paths.portable);
        assert_eq!(paths.config_dir, abs("tools/sd").join("data"));
    }

    #[test]
    fn errors_are_reported() {
        assert_eq!(
            AppPaths::resolve(&PathInputs::default()),
            Err(PathError::NoAppData)
        );
        assert_eq!(
            AppPaths::resolve(&PathInputs {
                appdata: Some(PathBuf::new()),
                ..PathInputs::default()
            }),
            Err(PathError::NoAppData)
        );
        assert_eq!(
            AppPaths::resolve(&PathInputs {
                portable_marker: true,
                ..PathInputs::default()
            }),
            Err(PathError::NoExeDir)
        );
    }
}
