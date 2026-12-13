//! End-to-end checks against the built binary with a throwaway profile.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::process::{Command, Output};

fn run(appdata: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_serenitydock"))
        .args(args)
        .env("APPDATA", appdata.join("Roaming"))
        .env("LOCALAPPDATA", appdata.join("Local"))
        .env_remove("SERENITY_DOCK_LOG")
        .output()
        .expect("binary runs")
}

fn config(appdata: &Path) -> std::path::PathBuf {
    appdata.join("Roaming").join("SerenityDock").join("config.toml")
}

#[test]
fn first_start_writes_defaults_and_a_log() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["--headless"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(config(dir.path()).is_file());
    let log = dir
        .path()
        .join("Local")
        .join("SerenityDock")
        .join("logs")
        .join("serenitydock.log");
    let text = std::fs::read_to_string(log).unwrap();
    assert!(text.contains("starting"), "{text}");
    assert!(text.contains("no settings file yet"), "{text}");
}

#[test]
fn check_config_reports_ok_then_broken() {
    let dir = tempfile::tempdir().unwrap();
    assert!(run(dir.path(), &["--headless"]).status.success());

    let out = run(dir.path(), &["--check-config"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).trim_end().ends_with(": ok"));

    std::fs::write(config(dir.path()), "[[[").unwrap();
    let out = run(dir.path(), &["--check-config"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("invalid"));
}

#[test]
fn hand_edited_values_are_clamped_on_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = config(dir.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "[appearance]\nopacity = 7.5\n").unwrap();
    assert!(run(dir.path(), &["--headless"]).status.success());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("opacity = 1.0"), "{text}");
}

#[test]
fn unknown_option_exits_with_usage() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["--nope"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Usage"));
}
