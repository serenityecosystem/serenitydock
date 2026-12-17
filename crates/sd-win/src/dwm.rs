//! DWM window attributes and the Windows 10 accent blur.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmFlush,
    DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{s, w};
use windows_core::BOOL;

/// Round the window with DWM's own corners (`round`), or leave the corners
/// to our visuals. Windows 11; fails harmlessly on Windows 10, which does
/// not know the attribute.
pub fn set_system_corners(hwnd: HWND, round: bool) {
    let pref = if round { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    // SAFETY: `pref` is the documented 4-byte value for this attribute.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const pref).cast(),
            std::mem::size_of_val(&pref) as u32,
        )
    };
}

/// Let composition's host backdrop brush sample what is behind this window
/// (Windows 11). Without it the brush renders as plain black.
pub fn use_host_backdrop(hwnd: HWND, on: bool) -> windows::core::Result<()> {
    let value = BOOL::from(on);
    // SAFETY: BOOL is the documented type for this attribute.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&raw const value).cast(),
            std::mem::size_of::<BOOL>() as u32,
        )
    }
}

/// Wait for the next DWM composition pass. Used to pace animation frames to
/// the display without a busy loop.
pub fn wait_for_vblank() -> bool {
    // SAFETY: no arguments.
    unsafe { DwmFlush() }.is_ok()
}

// The accent API is undocumented but stable since Windows 10 1803 and used by
// many shells. Layouts below match what user32 expects.

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    gradient_abgr: u32,
    animation_id: u32,
}

#[repr(C)]
struct CompositionAttribData {
    attrib: u32,
    data: *mut core::ffi::c_void,
    size: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

type SetWindowCompositionAttribute = unsafe extern "system" fn(HWND, *mut CompositionAttribData) -> BOOL;

fn set_window_composition_attribute() -> Option<SetWindowCompositionAttribute> {
    // SAFETY: user32 is always loaded in a GUI process; the symbol, when
    // present, has the signature declared above.
    unsafe {
        let user32 = GetModuleHandleW(w!("user32.dll")).ok()?;
        let proc = GetProcAddress(user32, s!("SetWindowCompositionAttribute"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            SetWindowCompositionAttribute,
        >(proc))
    }
}

/// Turn the Windows 10 acrylic blur on with `tint_abgr`, or off with `None`.
/// Returns false if the API is missing or refused the call.
pub fn set_legacy_acrylic(hwnd: HWND, tint_abgr: Option<u32>) -> bool {
    let Some(apply) = set_window_composition_attribute() else {
        return false;
    };
    let mut policy = match tint_abgr {
        // Flag 2 tells DWM to use the gradient colour as the tint.
        Some(abgr) => AccentPolicy {
            state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            flags: 2,
            gradient_abgr: abgr,
            animation_id: 0,
        },
        None => AccentPolicy {
            state: ACCENT_DISABLED,
            flags: 0,
            gradient_abgr: 0,
            animation_id: 0,
        },
    };
    let mut data = CompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        data: (&raw mut policy).cast(),
        size: std::mem::size_of::<AccentPolicy>(),
    };
    // SAFETY: `data` points at `policy`, both live for the call.
    unsafe { apply(hwnd, &mut data) }.as_bool()
}
