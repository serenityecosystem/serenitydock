//! Win32 and WinRT plumbing for Serenity Dock.
//!
//! This crate is where `unsafe` lives. Rules for everything in it:
//! * every `unsafe` block carries a `// SAFETY:` note;
//! * every OS resource is owned by a Rust value that releases it in `Drop`;
//! * OS failures become `Result`s with context, never panics.
//!
//! On non-Windows hosts the crate is empty so the workspace still builds and
//! the platform-independent tests run in Linux CI.

#[cfg(windows)]
pub mod appbar;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod clickwatch;
#[cfg(windows)]
pub mod comp;
#[cfg(windows)]
pub mod console;
#[cfg(windows)]
pub mod dnd;
#[cfg(windows)]
pub mod dwm;
#[cfg(windows)]
mod effect;
#[cfg(windows)]
pub mod gfx;
#[cfg(windows)]
pub mod helper_install;
#[cfg(windows)]
pub mod hwhelper;
#[cfg(windows)]
pub mod icon;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
#[cfg(windows)]
pub mod monitor;
#[cfg(windows)]
pub mod os;
#[cfg(windows)]
pub mod sensors;
#[cfg(windows)]
pub mod shell;
#[cfg(windows)]
pub mod single_instance;
#[cfg(windows)]
pub mod system_status;
#[cfg(windows)]
pub mod taskbar;
#[cfg(windows)]
pub mod tasks;
#[cfg(windows)]
pub mod text;
#[cfg(windows)]
pub mod time;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod trayhost;
#[cfg(windows)]
pub mod window;

#[cfg(windows)]
pub use windows::core::Error as OsError;
#[cfg(windows)]
pub type OsResult<T> = windows::core::Result<T>;

/// UTF-16, NUL-terminated, for `PCWSTR` arguments.
#[cfg(windows)]
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
