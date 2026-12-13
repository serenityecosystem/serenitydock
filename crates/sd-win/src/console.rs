//! Console output for a GUI-subsystem executable.
//!
//! Release builds link as a Windows GUI app so no console window flashes on
//! start. When the user runs a command-line option from a terminal, we attach
//! to that terminal so `println!` output shows up there.

use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::PCWSTR;

use crate::wide;

/// Attach to the parent process's console if there is one. Harmless when
/// already attached or when started from Explorer.
pub fn attach_parent() {
    // SAFETY: no pointers involved; failure only means there is no parent
    // console, which is fine.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Show a blocking error dialog. Used only for fatal start-up failures, when
/// a GUI-subsystem build has no other way to tell the user.
pub fn error_box(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let _ = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        )
    };
}
