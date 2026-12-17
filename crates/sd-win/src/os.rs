//! OS facts read from the registry: build number, app theme, transparency.
//!
//! The registry is used instead of `GetVersionEx`, which lies about the build
//! for compatibility, and instead of WinRT `UISettings`, which needs a
//! dispatcher. Every read has a sane fallback.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows::core::PCWSTR;

use crate::wide;

const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// An open registry key, closed on drop.
struct Key(HKEY);

impl Key {
    fn open(root: HKEY, path: &str) -> Option<Key> {
        let path = wide(path);
        let mut key = HKEY::default();
        // SAFETY: `path` is NUL-terminated and outlives the call; `key` is a
        // valid out-pointer.
        let status = unsafe { RegOpenKeyExW(root, PCWSTR(path.as_ptr()), Some(0), KEY_READ, &mut key) };
        (status == ERROR_SUCCESS).then_some(Key(key))
    }

    /// Raw bytes of a value, at most `N` of them.
    fn read<const N: usize>(&self, name: &str) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
        let name = wide(name);
        let mut buf = [0u8; N];
        let mut len = N as u32;
        let mut kind = REG_VALUE_TYPE::default();
        // SAFETY: the key is open; `buf` has `len` writable bytes and the
        // other pointers are valid for the duration of the call.
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                PCWSTR(name.as_ptr()),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr()),
                Some(&mut len),
            )
        };
        (status == ERROR_SUCCESS).then(|| (kind, buf[..(len as usize).min(N)].to_vec()))
    }

    fn dword(&self, name: &str) -> Option<u32> {
        let (_, bytes) = self.read::<4>(name)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    fn string(&self, name: &str) -> Option<String> {
        self.string_n::<128>(name)
    }

    fn string_n<const N: usize>(&self, name: &str) -> Option<String> {
        let (_, bytes) = self.read::<N>(name)?;
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|u| *u != 0)
            .collect();
        String::from_utf16(&units).ok()
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful RegOpenKeyExW and is
        // closed exactly once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Windows build number, e.g. 19045 or 26100. 0 if it cannot be read, which
/// makes every capability check choose the safest path.
pub fn build_number() -> u32 {
    Key::open(HKEY_LOCAL_MACHINE, CURRENT_VERSION)
        .and_then(|k| k.string("CurrentBuildNumber"))
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// Apps use the dark theme. Defaults to dark when the value is missing.
pub fn apps_use_dark_theme() -> bool {
    Key::open(HKEY_CURRENT_USER, PERSONALIZE)
        .and_then(|k| k.dword("AppsUseLightTheme"))
        .is_none_or(|v| v == 0)
}

/// The taskbar and Start use the light theme ("Choose your default Windows
/// mode"). Defaults to dark when the value is missing.
pub fn system_uses_light_theme() -> bool {
    Key::open(HKEY_CURRENT_USER, PERSONALIZE)
        .and_then(|k| k.dword("SystemUsesLightTheme"))
        .is_some_and(|v| v != 0)
}

/// Windows' taskbar size choices (see `sd_core::style::TaskbarSize`).
pub fn taskbar_size() -> sd_core::style::TaskbarSize {
    let key = Key::open(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
    );
    let read = |name: &str| key.as_ref().and_then(|k| k.dword(name));
    sd_core::style::TaskbarSize::from_registry(read("IconSizePreference"), read("TaskbarSi"))
}

/// Windows 11's per-app "show icon on the taskbar" choices from Settings ›
/// Personalization › Taskbar › Other system tray icons, as (executable path,
/// promoted) pairs. Empty on Windows 10 or when unreadable; at most 512.
pub fn tray_promotions() -> Vec<(String, bool)> {
    use windows::Win32::System::Registry::RegEnumKeyExW;
    use windows::core::PWSTR;
    const ROOT: &str = r"Control Panel\NotifyIconSettings";
    let Some(root) = Key::open(HKEY_CURRENT_USER, ROOT) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for index in 0..512u32 {
        let mut name = [0u16; 64];
        let mut len = name.len() as u32;
        // SAFETY: `name` holds `len` characters; the key is open.
        let status = unsafe {
            RegEnumKeyExW(
                root.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        let sub = String::from_utf16_lossy(&name[..(len as usize).min(name.len())]);
        let Some(key) = Key::open(HKEY_CURRENT_USER, &format!("{ROOT}\\{sub}")) else {
            continue;
        };
        if let Some(path) = key.string_n::<2048>("ExecutablePath") {
            out.push((path, key.dword("IsPromoted").is_some_and(|v| v != 0)));
        }
    }
    out
}

/// "Transparency effects" in Settings › Personalization › Colors.
pub fn transparency_enabled() -> bool {
    Key::open(HKEY_CURRENT_USER, PERSONALIZE)
        .and_then(|k| k.dword("EnableTransparency"))
        .is_none_or(|v| v != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_number_is_plausible() {
        let build = build_number();
        assert!(build >= 10240, "build {build}");
    }

    #[test]
    fn missing_key_is_none() {
        assert!(Key::open(HKEY_CURRENT_USER, r"Software\SerenityDock\DoesNotExist\Really").is_none());
    }
}
