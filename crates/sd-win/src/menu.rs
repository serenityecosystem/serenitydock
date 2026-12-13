//! Native popup menus for right-clicks on the bar and the notch.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HMENU, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    PostMessageW, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_TOPALIGN,
    TrackPopupMenuEx, WM_NULL,
};
use windows::core::{PCSTR, PCWSTR, w};

use crate::wide;

// uxtheme exports these by ordinal only. They have been stable since
// Windows 10 1903 and are what Explorer uses for its own dark menus.
type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
type FlushMenuThemes = unsafe extern "system" fn();
const ORD_SET_PREFERRED_APP_MODE: usize = 135;
const ORD_FLUSH_MENU_THEMES: usize = 136;
const MODE_FORCE_DARK: i32 = 2;
const MODE_FORCE_LIGHT: i32 = 3;

/// Make popup menus of this process follow the app theme. Does nothing on
/// builds without the exports.
pub fn set_dark_menus(dark: bool) {
    // SAFETY: uxtheme is a system DLL that stays loaded for the life of a GUI
    // process; the ordinals resolve to functions with the signatures above
    // on every build that exports them, and we check for absence.
    unsafe {
        let module = match GetModuleHandleW(w!("uxtheme.dll")) {
            Ok(m) => m,
            Err(_) => match LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
                Ok(m) => m,
                Err(_) => return,
            },
        };
        let Some(set_mode) = GetProcAddress(module, PCSTR(ORD_SET_PREFERRED_APP_MODE as *const u8)) else {
            return;
        };
        let set_mode: SetPreferredAppMode = std::mem::transmute(set_mode);
        set_mode(if dark { MODE_FORCE_DARK } else { MODE_FORCE_LIGHT });
        if let Some(flush) = GetProcAddress(module, PCSTR(ORD_FLUSH_MENU_THEMES as *const u8)) {
            let flush: FlushMenuThemes = std::mem::transmute(flush);
            flush();
        }
    }
}

/// A popup menu, destroyed on drop.
#[derive(Debug)]
pub struct Menu(HMENU);

impl Menu {
    pub fn new() -> windows::core::Result<Menu> {
        // SAFETY: no arguments; the handle is owned by the returned value.
        Ok(Menu(unsafe { CreatePopupMenu()? }))
    }

    /// Add an item. `id` must be non-zero: zero means "dismissed".
    pub fn item(&self, id: u32, label: &str, enabled: bool) -> &Menu {
        let label = wide(label);
        let flags = if enabled { MF_STRING } else { MF_STRING | MF_GRAYED };
        // SAFETY: the menu is ours; Windows copies the label.
        let _ = unsafe { AppendMenuW(self.0, flags, id as usize, PCWSTR(label.as_ptr())) };
        self
    }

    pub fn separator(&self) -> &Menu {
        // SAFETY: as above; separators take no label.
        let _ = unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, PCWSTR::null()) };
        self
    }

    /// Show at the cursor and wait for a choice. `above` opens the menu
    /// upward, for a bar docked at the bottom.
    pub fn show(&self, owner: HWND, above: bool) -> Option<u32> {
        let mut pt = POINT::default();
        // SAFETY: valid out-pointer.
        unsafe { GetCursorPos(&mut pt) }.ok()?;
        let align = if above { TPM_BOTTOMALIGN } else { TPM_TOPALIGN };
        // SAFETY: the documented pattern for popup menus from tray-like
        // windows: make the owner foreground so the menu closes when the user
        // clicks elsewhere, then post WM_NULL after it returns.
        let cmd = unsafe {
            let _ = SetForegroundWindow(owner);
            let cmd = TrackPopupMenuEx(
                self.0,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON | align).0,
                pt.x,
                pt.y,
                owner,
                None,
            );
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            cmd
        };
        let id = cmd.0 as u32;
        (id != 0).then_some(id)
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: created by CreatePopupMenu and destroyed once.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}
