//! The Windows taskbar: auto-hide, hide, and always putting it back.
//!
//! Safety rules:
//! * The original AppBar state is read once, before the first change, and
//!   written to `taskbar-backup.toml` in the state directory. The file only
//!   exists while we hold the taskbar changed.
//! * [`restore`] is idempotent and lock-free, so the panic hook, the
//!   session-end message and the emergency hotkey can all call it.
//! * At start-up a backup left on disk means the last run died without
//!   restoring; [`init`] repairs that before anything else.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use sd_core::config::NativeTaskbar;
use sd_core::taskbar::{BACKUP_FILE, TaskbarBackup};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, SW_HIDE, SW_SHOWNA, ShowWindow};
use windows::core::w;

const NOT_CAPTURED: u32 = u32::MAX;

static ORIGINAL: AtomicU32 = AtomicU32::new(NOT_CAPTURED);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static BACKUP_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Primary taskbar followed by the taskbars on other monitors.
fn taskbars() -> Vec<HWND> {
    let mut out = Vec::new();
    // SAFETY: class-name lookups with static strings; handles need no release.
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), None) {
            out.push(h);
        }
        let mut after: Option<HWND> = None;
        // Bounded: nobody has more than a few dozen monitors.
        for _ in 0..32 {
            match FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), None) {
                Ok(h) if !h.is_invalid() => {
                    out.push(h);
                    after = Some(h);
                }
                _ => break,
            }
        }
    }
    out
}

fn appbar_data() -> APPBARDATA {
    // SAFETY: as in `taskbars`.
    let hwnd = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.unwrap_or_default();
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    }
}

fn get_state() -> u32 {
    let mut abd = appbar_data();
    // SAFETY: `abd` is a correctly sized APPBARDATA.
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) as u32 }
}

fn set_state(state: u32) {
    if get_state() == state {
        return;
    }
    let mut abd = appbar_data();
    abd.lParam = LPARAM(state as isize);
    // SAFETY: as above.
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut abd) };
}

fn show_all(visible: bool) {
    for hwnd in taskbars() {
        // SAFETY: shell-owned windows; ShowWindow is safe on any valid HWND.
        let _ = unsafe { ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE }) };
    }
}

fn backup_path() -> Option<&'static Path> {
    BACKUP_PATH.get().map(PathBuf::as_path)
}

/// Remember the state dir and repair a taskbar the previous run left changed.
/// Returns true when a repair happened.
pub fn init(state_dir: &Path) -> bool {
    let path = state_dir.join(BACKUP_FILE);
    let repaired = match TaskbarBackup::read(&path) {
        Some(backup) => {
            tracing::warn!(
                state = backup.appbar_state,
                "previous run left the Windows taskbar changed; restoring"
            );
            show_all(true);
            set_state(backup.appbar_state);
            TaskbarBackup::remove(&path);
            true
        }
        None => false,
    };
    let _ = BACKUP_PATH.set(path);
    repaired
}

fn capture_original() -> bool {
    if ORIGINAL.load(Ordering::SeqCst) != NOT_CAPTURED {
        return true;
    }
    let state = get_state();
    // Persist before changing anything, so a crash between here and the
    // change still leaves enough on disk to undo it.
    if let Some(path) = backup_path()
        && let Err(e) = (TaskbarBackup { appbar_state: state }).write(path)
    {
        tracing::error!(error = %e, "cannot write taskbar backup; leaving the taskbar alone");
        return false;
    }
    ORIGINAL.store(state, Ordering::SeqCst);
    true
}

/// Put the Windows taskbar into `mode`.
pub fn apply(mode: NativeTaskbar) {
    match mode {
        NativeTaskbar::Coexist => restore(),
        NativeTaskbar::AutoHide | NativeTaskbar::Hidden => {
            if !capture_original() {
                return;
            }
            let original = ORIGINAL.load(Ordering::SeqCst);
            set_state(original | ABS_AUTOHIDE);
            let hide = mode == NativeTaskbar::Hidden;
            show_all(!hide);
            HIDDEN.store(hide, Ordering::SeqCst);
        }
    }
}

/// Explorer restarted: its new taskbar has the user's settings again, so the
/// change must be applied once more (the backup on disk is still valid).
pub fn reapply(mode: NativeTaskbar) {
    if ORIGINAL.load(Ordering::SeqCst) != NOT_CAPTURED {
        apply(mode);
    }
}

/// Put the taskbar back exactly as it was. Idempotent and lock-free.
pub fn restore() {
    let original = ORIGINAL.swap(NOT_CAPTURED, Ordering::SeqCst);
    if original == NOT_CAPTURED {
        return;
    }
    if HIDDEN.swap(false, Ordering::SeqCst) {
        show_all(true);
    }
    set_state(original);
    if let Some(path) = backup_path() {
        TaskbarBackup::remove(path);
    }
}

/// Everything that must be undone before the process goes away.
pub fn restore_all() {
    crate::appbar::release_all();
    restore();
}

/// `serenitydock --restore-taskbar`: undo a change from a run that can no
/// longer do it itself.
pub fn restore_from_backup(state_dir: &Path) -> bool {
    crate::appbar::init(state_dir);
    let repaired = init(state_dir);
    show_all(true);
    repaired
}
