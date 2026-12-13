//! Local time and dates formatted the way the user's locale wants them.

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{DATE_LONGDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::PCWSTR;

pub fn now() -> SYSTEMTIME {
    // SAFETY: GetLocalTime only writes the returned struct.
    unsafe { GetLocalTime() }
}

/// Milliseconds until the next minute boundary, plus a small margin so the
/// timer never fires a hair early and redraws the old minute.
pub fn ms_to_next_minute(t: &SYSTEMTIME) -> u32 {
    let into_minute = u32::from(t.wSecond) * 1000 + u32::from(t.wMilliseconds);
    60_000u32.saturating_sub(into_minute).max(1) + 20
}

/// Short time in the user's format, without seconds ("14:05", "2:05 PM").
pub fn short_time(t: &SYSTEMTIME) -> String {
    format_with(|buf| {
        // SAFETY: `buf` is a valid writable slice; NULL locale means the
        // user default; NULL format means the locale's own.
        unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(t), PCWSTR::null(), Some(buf)) }
    })
    .unwrap_or_else(|| format!("{:02}:{:02}", t.wHour, t.wMinute))
}

/// Long date in the user's language ("Minggu, 13 Desember 2026").
pub fn long_date(t: &SYSTEMTIME) -> String {
    format_with(|buf| {
        // SAFETY: as above; no calendar argument.
        unsafe {
            GetDateFormatEx(
                PCWSTR::null(),
                DATE_LONGDATE,
                Some(t),
                PCWSTR::null(),
                Some(buf),
                PCWSTR::null(),
            )
        }
    })
    .unwrap_or_else(|| format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay))
}

fn format_with(f: impl FnOnce(&mut [u16]) -> i32) -> Option<String> {
    let mut buf = [0u16; 128];
    let written = f(&mut buf);
    if written <= 1 {
        return None;
    }
    // `written` includes the terminating NUL.
    String::from_utf16(&buf[..(written as usize - 1).min(buf.len())]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_minute_delay() {
        let t = SYSTEMTIME {
            wSecond: 59,
            wMilliseconds: 990,
            ..Default::default()
        };
        assert_eq!(ms_to_next_minute(&t), 10 + 20);
        let t = SYSTEMTIME::default();
        assert_eq!(ms_to_next_minute(&t), 60_020);
    }

    #[test]
    fn formats_are_non_empty() {
        let t = now();
        assert!(!short_time(&t).is_empty());
        assert!(!long_date(&t).is_empty());
    }
}
