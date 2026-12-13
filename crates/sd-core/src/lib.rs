//! Platform-independent core of Serenity Dock.
//!
//! Nothing in here talks to Win32. That keeps the settings schema, its
//! persistence and the shared sensor identifiers testable on any host, and it
//! is why this crate forbids `unsafe` outright.

#![forbid(unsafe_code)]

pub mod backdrop;
pub mod config;
pub mod debounce;
pub mod geometry;
pub mod notch;
pub mod paths;
pub mod sensor;
pub mod spring;
pub mod style;
pub mod taskbar;

/// Product name as shown to users.
pub const APP_NAME: &str = "Serenity Dock";
/// Folder name under `%APPDATA%` / `%LOCALAPPDATA%`.
pub const APP_DIR_NAME: &str = "SerenityDock";
/// Crate version, shared by every workspace member.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
