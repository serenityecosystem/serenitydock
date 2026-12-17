//! Synthesised input.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    VK_A, VK_ESCAPE, VK_LWIN, VK_MENU,
};

fn key(up: bool) -> INPUT {
    key_of(VK_LWIN, up)
}

fn key_of(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Ask Explorer's taskbar window directly. Works whatever window is in
/// front: a message to Explorer (same integrity as us) is never blocked,
/// while synthesised keys are dropped silently when an elevated window has
/// the focus (UIPI). Returns false when Explorer's taskbar is not there.
fn tell_explorer(msg: u32, wparam: usize) -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
    let Some(taskbar) = crate::trayhost::explorer_taskbar() else {
        return false;
    };
    // SAFETY: posting a command to Explorer's taskbar; no pointers.
    unsafe { PostMessageW(Some(taskbar), msg, WPARAM(wparam), LPARAM(0)) }.is_ok()
}

/// Open the Start menu. Only ever called from a user click on the launcher
/// button. With an elevated window in front, the Windows key would be
/// dropped, so Explorer is asked instead (the system command Start answers
/// to); otherwise the key is tapped, exactly like the user would.
pub fn open_start_menu() {
    use windows::Win32::UI::WindowsAndMessaging::{SC_TASKLIST, WM_SYSCOMMAND};
    if crate::tasks::foreground_is_elevated() && tell_explorer(WM_SYSCOMMAND, SC_TASKLIST as usize) {
        return;
    }
    let inputs = [key(false), key(true)];
    // SAFETY: a valid slice of fully initialised INPUT records.
    let _ = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Open Quick Settings (network, volume, battery) with Windows+A. Only ever
/// called from a user click on the bar's system button.
pub fn open_quick_settings() {
    let inputs = [
        key_of(VK_LWIN, false),
        key_of(VK_A, false),
        key_of(VK_A, true),
        key_of(VK_LWIN, true),
    ];
    // SAFETY: a valid slice of fully initialised INPUT records.
    let _ = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Press and release one key.
fn tap(vk: VIRTUAL_KEY) {
    let inputs = [key_of(vk, false), key_of(vk, true)];
    // SAFETY: a valid slice of fully initialised INPUT records.
    let _ = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Close Start or Search the way the user would, with Escape.
pub fn dismiss_shell_overlay() {
    tap(VK_ESCAPE);
}

/// A lone Alt tap: Windows then lets the process that sent it move another
/// window to the foreground (the documented foreground-lock rules count it
/// as fresh user input).
pub fn release_foreground_lock() {
    tap(VK_MENU);
}

/// Explorer's own "Show desktop" command (its taskbar button).
const EXPLORER_TOGGLE_DESKTOP: usize = 407;

/// Show the desktop. Only from a user's menu pick. Windows+D, like the
/// user would press it; with an elevated window in front (where the keys
/// would be dropped) Explorer's own command instead.
pub fn show_desktop() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_D;
    use windows::Win32::UI::WindowsAndMessaging::WM_COMMAND;
    if crate::tasks::foreground_is_elevated() && tell_explorer(WM_COMMAND, EXPLORER_TOGGLE_DESKTOP) {
        return;
    }
    let inputs = [
        key_of(VK_LWIN, false),
        key_of(VK_D, false),
        key_of(VK_D, true),
        key_of(VK_LWIN, true),
    ];
    // SAFETY: a valid slice of fully initialised INPUT records.
    let _ = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// The pointer position in screen pixels; (0, 0) if it cannot be read.
pub fn cursor_pos() -> (i32, i32) {
    let mut p = windows::Win32::Foundation::POINT::default();
    // SAFETY: `p` is a valid out-pointer.
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) };
    (p.x, p.y)
}
