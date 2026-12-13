//! Shell AppBar registration: reserving a band of the screen so maximized and
//! snapped windows stop at the bar instead of sliding under it.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering};

use sd_core::config::Edge;
use sd_core::geometry::Rect;
use sd_core::taskbar::{AppBarRecord, fit_band};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_WINDOWPOSCHANGED, APPBARDATA,
    SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

/// Callback message the shell uses for ABN_* notifications to our bar.
pub const WM_APPBAR: u32 = WM_APP + 0x40;

/// Handle of the registered AppBar window, readable without locks from the
/// panic hook and session-end handler.
static REGISTERED: AtomicIsize = AtomicIsize::new(0);
static RECORD_PATH: OnceLock<PathBuf> = OnceLock::new();

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    }
}

fn to_rect(r: RECT) -> Rect {
    Rect::from_ltrb(r.left, r.top, r.right, r.bottom)
}

fn to_win(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn remove_raw(hwnd: isize) {
    let mut abd = data(HWND(hwnd as *mut core::ffi::c_void));
    // SAFETY: `abd` is a correctly sized APPBARDATA. Removing an AppBar that
    // the shell does not know is a no-op.
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut abd) };
}

/// Call once at start-up with the state directory. Removes a band left over
/// from a run that was killed before it could unregister.
pub fn init(state_dir: &Path) {
    let path = state_dir.join(sd_core::taskbar::APPBAR_FILE);
    if let Some(stale) = AppBarRecord::read(&path) {
        tracing::warn!(hwnd = stale.hwnd, "removing AppBar left by a previous run");
        remove_raw(stale.hwnd as isize);
        let _ = std::fs::remove_file(&path);
    }
    let _ = RECORD_PATH.set(path);
}

/// Unregister whatever is registered. Lock-free and idempotent: safe from the
/// panic hook, console handlers and `WM_ENDSESSION`.
pub fn release_all() {
    let hwnd = REGISTERED.swap(0, Ordering::SeqCst);
    if hwnd != 0 {
        remove_raw(hwnd);
        if let Some(path) = RECORD_PATH.get() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// One AppBar, owned by the bar window.
#[derive(Debug)]
pub struct AppBar {
    hwnd: HWND,
    applied: Option<Rect>,
}

impl AppBar {
    pub fn new(hwnd: HWND) -> AppBar {
        AppBar { hwnd, applied: None }
    }

    pub fn is_registered(&self) -> bool {
        REGISTERED.load(Ordering::SeqCst) == self.hwnd.0 as isize
    }

    fn register(&mut self) -> bool {
        if self.is_registered() {
            return true;
        }
        let mut abd = data(self.hwnd);
        abd.uCallbackMessage = WM_APPBAR;
        // SAFETY: `abd` is initialised; the window lives as long as `self`.
        let ok = unsafe { SHAppBarMessage(ABM_NEW, &mut abd) } != 0;
        if ok {
            REGISTERED.store(self.hwnd.0 as isize, Ordering::SeqCst);
            self.applied = None;
            if let Some(path) = RECORD_PATH.get()
                && let Err(e) = (AppBarRecord {
                    hwnd: self.hwnd.0 as i64,
                })
                .write(path)
            {
                tracing::warn!(error = %e, "could not record AppBar handle");
            }
        }
        ok
    }

    /// Reserve `thickness` pixels at `edge` of `monitor`. Returns the band the
    /// shell granted, or `None` if registration failed.
    pub fn reserve(&mut self, monitor: Rect, edge: Edge, thickness: i32) -> Option<Rect> {
        if !self.register() {
            return None;
        }
        let mut abd = data(self.hwnd);
        abd.uEdge = match edge {
            Edge::Bottom => ABE_BOTTOM,
            Edge::Top => ABE_TOP,
        };
        abd.rc = to_win(sd_core::taskbar::proposed_band(monitor, edge, thickness));
        // SAFETY: `abd` is initialised and registered above.
        unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut abd) };
        let band = fit_band(to_rect(abd.rc), edge, thickness);
        // Every ABM_SETPOS makes Windows re-flow all maximized windows; only
        // send it when the band really changes.
        if self.applied != Some(band) {
            abd.rc = to_win(band);
            // SAFETY: as above.
            unsafe { SHAppBarMessage(ABM_SETPOS, &mut abd) };
            self.applied = Some(band);
        }
        Some(band)
    }

    /// Tell the shell our window moved (it uses this to keep z-order right).
    pub fn window_moved(&self) {
        if self.is_registered() {
            let mut abd = data(self.hwnd);
            abd.lParam = LPARAM(0);
            // SAFETY: as above.
            unsafe { SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut abd) };
        }
    }

    /// Give the space back.
    pub fn remove(&mut self) {
        if self.is_registered() {
            release_all();
        }
        self.applied = None;
    }

    /// Explorer restarted and forgot every AppBar.
    pub fn forget(&mut self) {
        let _ = REGISTERED.compare_exchange(self.hwnd.0 as isize, 0, Ordering::SeqCst, Ordering::SeqCst);
        self.applied = None;
    }
}

impl Drop for AppBar {
    fn drop(&mut self) {
        self.remove();
    }
}
