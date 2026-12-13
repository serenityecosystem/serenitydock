//! `--install-helper` and `--uninstall-helper`: register or remove the
//! hardware helper's scheduled task. Both need administrator rights once,
//! through the normal UAC prompt; the app itself never runs elevated.

use std::path::{Path, PathBuf};

use sd_sensors::helper;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::PCWSTR;

use crate::wide;

#[derive(Debug)]
pub enum InstallError {
    HelperMissing(PathBuf),
    Io(std::io::Error),
    /// The user said no to the UAC prompt, or it could not be shown.
    NotElevated(windows::core::Error),
    /// schtasks.exe ran and failed with this exit code.
    Schtasks(u32),
    Timeout,
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallError::HelperMissing(p) => write!(f, "helper not found at {}", p.display()),
            InstallError::Io(e) => write!(f, "{e}"),
            InstallError::NotElevated(e) => write!(f, "administrator approval was not given ({e})"),
            InstallError::Schtasks(code) => write!(f, "schtasks.exe failed with exit code {code}"),
            InstallError::Timeout => write!(f, "schtasks.exe did not finish within a minute"),
        }
    }
}

/// Where the helper is expected: `hwhelper\SerenityDock.HwHelper.exe` next
/// to the app.
pub fn helper_path(app_dir: &Path) -> PathBuf {
    app_dir.join(helper::HELPER_DIR).join(helper::HELPER_EXE)
}

/// Run `schtasks.exe` with `args` through UAC and return its exit code.
fn schtasks_elevated(args: &str) -> Result<u32, InstallError> {
    let (verb, file, params) = (wide("runas"), wide("schtasks.exe"), wide(args));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: all strings are NUL-terminated and outlive the call; with
    // NOCLOSEPROCESS we own `hProcess` and close it below.
    unsafe { ShellExecuteExW(&mut info) }.map_err(InstallError::NotElevated)?;
    let process = info.hProcess;
    if process.is_invalid() {
        return Ok(0);
    }
    // SAFETY: waiting on and querying the process handle we own, then closing it.
    unsafe {
        let waited = WaitForSingleObject(process, 60_000);
        let mut code = 0u32;
        let got = GetExitCodeProcess(process, &mut code);
        let _ = CloseHandle(process);
        if waited != WAIT_OBJECT_0 {
            return Err(InstallError::Timeout);
        }
        got.map_err(InstallError::NotElevated)?;
        Ok(code)
    }
}

/// Task Scheduler wants the XML in UTF-16 with a byte order mark.
fn write_utf16(path: &Path, text: &str) -> std::io::Result<()> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(path, bytes)
}

fn current_user() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    match std::env::var("USERDOMAIN") {
        Ok(domain) if !domain.is_empty() => format!("{domain}\\{user}"),
        _ => user,
    }
}

pub fn install(app_dir: &Path) -> Result<(), InstallError> {
    let exe = helper_path(app_dir);
    if !exe.is_file() {
        return Err(InstallError::HelperMissing(exe));
    }
    let xml = helper::task_xml(&current_user(), &exe.to_string_lossy());
    let file = std::env::temp_dir().join(format!("serenitydock-hwhelper-{}.xml", std::process::id()));
    write_utf16(&file, &xml).map_err(InstallError::Io)?;
    let args = format!(
        "/Create /TN \"{}\" /XML \"{}\" /F",
        helper::TASK_NAME,
        file.display()
    );
    let result = schtasks_elevated(&args);
    let _ = std::fs::remove_file(&file);
    match result? {
        0 => Ok(()),
        code => Err(InstallError::Schtasks(code)),
    }
}

pub fn uninstall() -> Result<(), InstallError> {
    match schtasks_elevated(&format!("/Delete /TN \"{}\" /F", helper::TASK_NAME))? {
        0 => Ok(()),
        code => Err(InstallError::Schtasks(code)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_file_has_a_bom() {
        let dir = std::env::temp_dir().join(format!("sd-utf16-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.xml");
        write_utf16(&p, "<a/>").unwrap();
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[..4], &[0xFF, 0xFE, b'<', 0]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn helper_lives_in_a_subfolder() {
        let p = helper_path(Path::new(r"C:\Apps\SerenityDock"));
        assert!(p.ends_with(r"hwhelper\SerenityDock.HwHelper.exe"));
    }
}
