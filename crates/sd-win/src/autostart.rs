//! "Start with Windows": a value under the current user's `Run` key. No admin
//! rights, nothing outside the user's own registry hive.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::PCWSTR;

use crate::wide;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "SerenityDock";

struct RunKey(HKEY);

impl RunKey {
    fn open() -> Result<RunKey, WIN32_ERROR> {
        let path = wide(RUN);
        let mut key = HKEY::default();
        // SAFETY: `path` outlives the call; `key` is a valid out-pointer.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                Some(0),
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                &mut key,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(RunKey(key))
        } else {
            Err(status)
        }
    }

    fn read(&self) -> Option<String> {
        let name = wide(VALUE);
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let mut kind = REG_VALUE_TYPE::default();
        // SAFETY: `buf` has `len` writable bytes; other pointers are valid.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                PCWSTR(name.as_ptr()),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr().cast()),
                Some(&mut len),
            )
        };
        if status != ERROR_SUCCESS || kind != REG_SZ {
            return None;
        }
        let units = &buf[..(len as usize / 2).min(buf.len())];
        let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
        String::from_utf16(&units[..end]).ok()
    }
}

impl Drop for RunKey {
    fn drop(&mut self) {
        // SAFETY: opened above and closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// The command line stored for `exe`: quoted, because paths have spaces.
pub fn command_for(exe: &std::path::Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Make the registry match `enabled` for `exe`. Only writes when something
/// differs, so calling it on every settings change is cheap.
pub fn sync(enabled: bool, exe: &std::path::Path) -> Result<(), String> {
    let key = RunKey::open().map_err(|e| format!("open Run key: {e:?}"))?;
    let want = command_for(exe);
    let have = key.read();
    let name = wide(VALUE);
    match (enabled, have) {
        (true, Some(h)) if h == want => Ok(()),
        (true, _) => {
            let data: Vec<u8> = wide(&want).iter().flat_map(|u| u.to_le_bytes()).collect();
            // SAFETY: REG_SZ data with its terminating NUL, `name` outlives the call.
            let status =
                unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(&data)) };
            if status == ERROR_SUCCESS {
                tracing::info!(command = %want, "start with Windows: on");
                Ok(())
            } else {
                Err(format!("write Run value: {status:?}"))
            }
        }
        (false, None) => Ok(()),
        (false, Some(_)) => {
            // SAFETY: deleting our own value from a key we opened.
            let status = unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) };
            if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
                tracing::info!("start with Windows: off");
                Ok(())
            } else {
                Err(format!("delete Run value: {status:?}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_quoted() {
        let p = std::path::Path::new(r"C:\Program Files\Serenity Dock\serenitydock.exe");
        assert_eq!(
            command_for(p),
            r#""C:\Program Files\Serenity Dock\serenitydock.exe""#
        );
    }
}
