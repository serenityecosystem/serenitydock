//! Monitor geometry and DPI awareness.

use sd_core::geometry::{MonitorGeometry, Rect};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};

/// Opt in to per-monitor DPI v2. The manifest already declares it; this call
/// covers the case where the binary runs without its manifest (e.g. under a
/// test harness). Failure is expected when the manifest already set it.
pub fn enable_per_monitor_dpi() {
    // SAFETY: no pointers; the context constant is a documented sentinel.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn rect(r: RECT) -> Rect {
    Rect::from_ltrb(r.left, r.top, r.right, r.bottom)
}

/// Geometry of the primary monitor, or `None` if Windows will not tell us
/// (no display attached, session switching).
pub fn primary() -> Option<MonitorGeometry> {
    // SAFETY: plain value arguments; the primary monitor always exists while
    // a desktop does, and the handle needs no release.
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    geometry(monitor)
}

/// The monitor that holds most of `r`, or the nearest one when `r` is off
/// every screen. For windows the user can move between monitors.
pub fn nearest(r: Rect) -> Option<MonitorGeometry> {
    let rc = RECT {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    };
    // SAFETY: `rc` is a valid rectangle; the handle needs no release.
    let monitor = unsafe { MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST) };
    geometry(monitor)
}

fn geometry(monitor: HMONITOR) -> Option<MonitorGeometry> {
    if monitor.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a properly sized MONITORINFO the call fills in.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    // SAFETY: both out-pointers are valid; on failure we keep 96.
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    Some(MonitorGeometry {
        bounds: rect(info.rcMonitor),
        work: rect(info.rcWork),
        dpi: dpi_x.max(1),
    })
}
