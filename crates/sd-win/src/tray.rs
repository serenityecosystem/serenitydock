//! The notification-area (tray) icon.
//!
//! Clicks arrive as [`EventKind::TrayOpen`](crate::window::EventKind) and
//! [`EventKind::TrayMenu`](crate::window::EventKind) on the owner window.
//! Explorer forgets tray icons when it restarts, so the app calls
//! [`Tray::add`] again on `ExplorerRestarted`.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;

use crate::icon::Icon;

/// Callback message for the icon; handled in `window::wndproc`.
pub const WM_TRAY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x42;
const ID: u32 = 1;
/// `NIN_SELECT` (WM_USER) and `NIN_KEYSELECT` (WM_USER + 1) from shellapi.h.
pub const NIN_SELECT: u32 = 0x0400;
pub const NIN_KEYSELECT: u32 = 0x0401;

#[derive(Debug)]
pub struct Tray {
    owner: HWND,
    tip: String,
    icon: Option<Icon>,
    added: bool,
    /// Taskbar theme the current icon was made for.
    light_taskbar: bool,
}

impl Tray {
    pub fn new(owner: HWND, tip: &str) -> Tray {
        Tray {
            owner,
            tip: tip.to_string(),
            icon: None,
            added: false,
            light_taskbar: false,
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.owner,
            uID: ID,
            ..Default::default()
        };
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        nid
    }

    /// Show the icon (again). Returns false if the shell refused, for example
    /// while Explorer is still starting; the next `TaskbarCreated` retries.
    pub fn add(&mut self) -> bool {
        // SAFETY: `owner` is our live window.
        let dpi = unsafe { GetDpiForWindow(self.owner) }.max(96);
        // SAFETY: plain metric query.
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }.max(16) as u32;
        self.light_taskbar = crate::os::system_uses_light_theme();
        self.icon = Icon::app(size, self.light_taskbar);
        let mut nid = self.data();
        nid.uFlags = NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        nid.uCallbackMessage = WM_TRAY;
        if let Some(icon) = &self.icon {
            nid.uFlags |= NIF_ICON;
            nid.hIcon = icon.handle();
        }
        let tip: Vec<u16> = self.tip.encode_utf16().take(nid.szTip.len() - 1).collect();
        nid.szTip[..tip.len()].copy_from_slice(&tip);
        // SAFETY: `nid` is fully initialised; the shell copies what it needs.
        // A stale icon from before an Explorer restart is removed first so
        // NIM_ADD does not fail on a duplicate id.
        unsafe {
            if self.added {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            }
            self.added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
            if self.added {
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
            }
        }
        if !self.added {
            tracing::warn!("could not add the tray icon");
        }
        self.added
    }
}

impl Tray {
    /// Swap to the white or dark mark when the taskbar theme changed.
    pub fn refresh_theme(&mut self) {
        if self.added && crate::os::system_uses_light_theme() != self.light_taskbar {
            self.add();
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if self.added {
            // SAFETY: removing the icon this value added, before its HICON
            // (dropped after this) goes away.
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
        }
    }
}
