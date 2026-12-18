//! Serenity Dock entry point.
//!
//! Start-up order: resolve file locations, load settings, open the log,
//! install the panic hook, then hand over to the shell (Windows) or exit
//! (`--headless`, non-Windows hosts).

// Release builds are GUI apps: no console window on start. Command-line
// options re-attach to the terminal they were started from.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod cli;
#[cfg(windows)]
mod mini_window;
#[cfg(windows)]
mod popup_menu;
#[cfg(windows)]
mod settings_window;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod tooltip_window;
#[cfg(windows)]
mod tray_area;

use std::path::PathBuf;
use std::process::ExitCode;

use sd_core::config::{ConfigStore, LoadReport, Settings};
use sd_core::paths::{AppPaths, PORTABLE_MARKER, PathInputs};
use sd_core::{APP_NAME, VERSION};

fn main() -> ExitCode {
    let command = cli::parse(std::env::args().skip(1));
    #[cfg(windows)]
    if !matches!(command, Ok(cli::Command::Run)) {
        sd_win::console::attach_parent();
    }
    let command = match command {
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
        cli::Command::RestoreTaskbar => restore_taskbar(&paths),
        cli::Command::InstallHelper => install_helper(),
        cli::Command::UninstallHelper => uninstall_helper(),
        cli::Command::Headless => {
            let _ = startup(&paths);
            tracing::info!("headless start finished");
            ExitCode::SUCCESS
        }
        _ => run(&paths),
    }
}

#[cfg(windows)]
fn run(paths: &AppPaths) -> ExitCode {
    let (store, settings) = startup(paths);
    shell::run(store, settings, paths.state_dir.clone())
}

#[cfg(windows)]
fn restore_taskbar(paths: &AppPaths) -> ExitCode {
    if sd_win::taskbar::restore_from_backup(&paths.state_dir) {
        println!("Windows taskbar restored to its saved state.");
    } else {
        println!("No saved taskbar state; made sure the Windows taskbar is visible.");
    }
    ExitCode::SUCCESS
}

#[cfg(windows)]
fn install_helper() -> ExitCode {
    let Some(app_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
    else {
        eprintln!("Cannot tell where serenitydock.exe is.");
        return ExitCode::FAILURE;
    };
    println!("Registering the hardware helper. Windows will ask for administrator approval once.");
    match sd_win::helper_install::install(&app_dir) {
        Ok(()) => {
            println!("Done. Serenity Dock starts the helper by itself when the notch opens.");
            println!();
            println!("CPU temperature, fan speeds and CPU power also need the PawnIO driver.");
            println!("If it is not installed yet:  winget install PawnIO");
            ExitCode::SUCCESS
        }
        Err(e @ sd_win::helper_install::InstallError::HelperMissing(_)) => {
            eprintln!("{e}.");
            eprintln!(
                "Build it first with:  powershell -ExecutionPolicy Bypass -File scripts\\build-helper.ps1"
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("Could not register the helper: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn uninstall_helper() -> ExitCode {
    match sd_win::helper_install::uninstall() {
        Ok(()) => {
            println!("Hardware helper removed.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Could not remove the helper: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn install_helper() -> ExitCode {
    eprintln!("--install-helper only applies on Windows.");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn uninstall_helper() -> ExitCode {
    eprintln!("--uninstall-helper only applies on Windows.");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn restore_taskbar(_paths: &AppPaths) -> ExitCode {
    eprintln!("--restore-taskbar only applies on Windows.");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run(paths: &AppPaths) -> ExitCode {
    let _ = startup(paths);
    eprintln!("{APP_NAME} only runs its interface on Windows. Use --headless to test start-up.");
    ExitCode::FAILURE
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

/// Load settings, open the log, install the panic hook, write back defaults
/// or corrections. Never fails: every problem is logged and worked around.
fn startup(paths: &AppPaths) -> (ConfigStore, Settings) {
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
    if report.wants_save()
        && let Err(e) = store.save(&settings)
    {
        tracing::error!(error = %e, "could not save settings");
    }
    tracing::info!(
        backdrop = ?settings.appearance.backdrop,
        edge = ?settings.taskbar.edge,
        indicators = settings.sensors.indicators.to_set().iter().count(),
        "settings ready"
    );
    (store, settings)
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

/// On panic: give the screen space back and restore the Windows taskbar
/// first (lock-free, cannot fail), then log, then run the default hook.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // A panic on the sensor thread is caught and the provider disabled;
        // the app keeps running, so the taskbar must stay as it is.
        let contained = std::thread::current().name() == Some(sd_sensors::worker::THREAD_NAME);
        #[cfg(windows)]
        if !contained {
            sd_win::taskbar::restore_all();
        }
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
        tracing::error!(%location, %message, contained, "panic");
        previous(info);
    }));
}
