//! One running instance per user session.

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::PCWSTR;

use crate::wide;

const NAME: &str = r"Local\SerenityDock.Instance";

/// Holds the named mutex for as long as it lives.
#[derive(Debug)]
pub struct InstanceGuard(HANDLE);

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateMutexW and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[derive(Debug)]
pub enum Acquire {
    First(InstanceGuard),
    AlreadyRunning,
}

pub fn acquire() -> windows::core::Result<Acquire> {
    let name = wide(NAME);
    // SAFETY: `name` is NUL-terminated and outlives the call. The returned
    // handle is owned by `InstanceGuard` or closed below.
    let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr()))? };
    // SAFETY: reads the calling thread's last-error value set by CreateMutexW.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: we own this handle and do not keep it.
        let _ = unsafe { CloseHandle(handle) };
        return Ok(Acquire::AlreadyRunning);
    }
    Ok(Acquire::First(InstanceGuard(handle)))
}
