//! Serenity Dock entry point.
//!
//! Phase 1 wires up the foundation only: file locations, logging, the panic
//! hook and the settings store. The shell surfaces (taskbar, notch) and their
//! message loop arrive in phase 2; until then a normal start loads and
//! normalizes the settings and exits.

mod cli;

use std::path::PathBuf;
use std::process::ExitCode;

use sd_core::config::{ConfigStore, LoadReport, Settings};
use sd_core::paths::{AppPaths, PORTABLE_MARKER, PathInputs};
use sd_core::{APP_NAME, VERSION};

fn main() -> ExitCode {
    let command = match cli::parse(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}\n\n{}", e.0, cli::USAGE);
            return ExitCode::from(2);
        }
    };
    match command {
        cli::Command::Version => {
            println!("{APP_NAME} {VERSION}");
            return ExitCode::SUCCESS;
        }
        cli::Command::Help => {
            print!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        _ => {}
    }

    let paths = match AppPaths::resolve(&path_inputs()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{APP_NAME}: {e}");
            return ExitCode::FAILURE;
        }
    };

    match command {
        cli::Command::Paths => {
            println!("config:   {}", paths.config_file().display());
            println!("logs:     {}", paths.log_dir.display());
            println!("portable: {}", paths.portable);
            ExitCode::SUCCESS
        }
        cli::Command::CheckConfig => check_config(&paths),
        _ => run(&paths),
    }
}

fn path_inputs() -> PathInputs {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));
    let portable_marker = exe_dir
        .as_ref()
        .is_some_and(|d| d.join(PORTABLE_MARKER).is_file());
    PathInputs {
        appdata: std::env::var_os("APPDATA").map(PathBuf::from),
        local_appdata: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        exe_dir,
        portable_marker,
    }
}

fn check_config(paths: &AppPaths) -> ExitCode {
    let mut store = ConfigStore::new(paths.config_file());
    let (_, report) = store.load();
    println!("{}: {}", store.path().display(), describe(&report));
    match report {
        LoadReport::Recovered { .. } | LoadReport::Unreadable { .. } => ExitCode::FAILURE,
        _ => ExitCode::SUCCESS,
    }
}

fn run(paths: &AppPaths) -> ExitCode {
    // The settings decide the log level, so they load first; the load report
    // is written to the log as soon as the logger is up.
    let mut store = ConfigStore::new(paths.config_file());
    let (settings, report) = store.load();

    match sd_log::init(&paths.log_dir, settings.general.log_level.as_str()) {
        Ok(file) => tracing::info!(log = %file.display(), "{APP_NAME} {VERSION} starting"),
        Err(e) => {
            sd_log::init_stderr_only(settings.general.log_level.as_str());
            tracing::warn!(error = %e, "file logging unavailable");
        }
    }
    install_panic_hook();

    log_report(&store, &report);
    persist_if_needed(&store, &settings, &report);

    tracing::info!(
        backdrop = ?settings.appearance.backdrop,
        native_taskbar = ?settings.taskbar.native_taskbar,
        indicators = settings.sensors.indicators.to_set().iter().count(),
        "settings ready; shell surfaces are not implemented yet (phase 2)"
    );
    ExitCode::SUCCESS
}

fn log_report(store: &ConfigStore, report: &LoadReport) {
    let path = store.path().display();
    match report {
        LoadReport::Fresh => tracing::info!(%path, "no settings file yet, using defaults"),
        LoadReport::Loaded { fixed } if fixed.is_empty() => tracing::info!(%path, "settings loaded"),
        LoadReport::Loaded { fixed } | LoadReport::Migrated { fixed, .. } => {
            for note in fixed {
                tracing::warn!(%path, "corrected setting {note}");
            }
            if let LoadReport::Migrated { from, .. } = report {
                tracing::info!(%path, from, "settings migrated");
            }
        }
        LoadReport::Recovered { reason, backup } => tracing::error!(
            %path, %reason, backup = ?backup, "settings file was broken; defaults in use"
        ),
        LoadReport::NewerSchema { found } => {
            tracing::warn!(%path, found, "settings come from a newer version; changes will not be saved")
        }
        LoadReport::Unreadable { reason } => {
            tracing::error!(%path, %reason, "settings file unreadable; defaults in use, saving disabled")
        }
    }
}

fn persist_if_needed(store: &ConfigStore, settings: &Settings, report: &LoadReport) {
    if report.wants_save()
        && let Err(e) = store.save(settings)
    {
        tracing::error!(error = %e, "could not save settings");
    }
}

fn describe(report: &LoadReport) -> String {
    match report {
        LoadReport::Fresh => "not found (defaults would be written on first start)".into(),
        LoadReport::Loaded { fixed } if fixed.is_empty() => "ok".into(),
        LoadReport::Loaded { fixed } => {
            format!("ok, {} value(s) out of range: {}", fixed.len(), fixed.join("; "))
        }
        LoadReport::Migrated { from, fixed } => {
            format!("ok, would migrate from schema {from} ({} fix(es))", fixed.len())
        }
        LoadReport::Recovered { reason, backup } => match backup {
            Some(b) => format!("invalid ({reason}); moved to {}", b.display()),
            None => format!("invalid ({reason})"),
        },
        LoadReport::NewerSchema { found } => {
            format!("written by a newer version (schema {found}); read-only")
        }
        LoadReport::Unreadable { reason } => format!("unreadable: {reason}"),
    }
}

/// Log panics before the default hook prints them. Phase 3 extends this to put
/// the Windows taskbar and AppBar state back.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".into());
        tracing::error!(%location, %message, "panic");
        previous(info);
    }));
}
