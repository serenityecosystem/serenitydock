//! Running windows: enumeration, identity, change notifications and the
//! actions a taskbar button performs on them.

use std::collections::HashMap;

use sd_core::geometry::Rect;
use sd_core::taskbar::{AppKey, TaskWindow, WindowFacts, is_task_window};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostMessageW, SC_CLOSE, SC_MINIMIZE, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_SYSCOMMAND,
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

use crate::window::{Event, EventKind, WindowId, push_event};

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut core::ffi::c_void)
}

fn text(h: HWND) -> String {
    // SAFETY: valid or stale HWND; both calls tolerate a destroyed window.
    unsafe {
        let len = GetWindowTextLengthW(h).clamp(0, 1024) as usize;
        if len == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(h, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..n.min(len)])
    }
}

pub fn class_name(h: isize) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is a valid writable slice.
    let n = unsafe { GetClassNameW(hwnd(h), &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

fn cloaked(h: HWND) -> bool {
    let mut value = 0u32;
    // SAFETY: DWMWA_CLOAKED writes a DWORD into `value`.
    let ok = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            (&raw mut value).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    }
    .is_ok();
    ok && value != 0
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out-pointer.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

fn facts(h: HWND, own_pid: u32) -> WindowFacts {
    // SAFETY: read-only queries on a window handle from EnumWindows.
    let (visible, owner, ex) = unsafe {
        (
            IsWindowVisible(h).as_bool(),
            GetWindow(h, GW_OWNER).ok().is_some_and(|o| !o.is_invalid()),
            GetWindowLongPtrW(h, GWL_EXSTYLE) as u32,
        )
    };
    WindowFacts {
        visible,
        cloaked: visible && cloaked(h),
        has_owner: owner,
        tool_window: ex & WS_EX_TOOLWINDOW.0 != 0,
        app_window: ex & WS_EX_APPWINDOW.0 != 0,
        no_activate: ex & WS_EX_NOACTIVATE.0 != 0,
        title: if visible { text(h) } else { String::new() },
        class: class_name(h.0 as isize),
        own_process: pid_of(h) == own_pid,
    }
}

/// Full path of the executable that owns `h`.
pub fn exe_path(h: isize) -> Option<String> {
    let pid = pid_of(hwnd(h));
    if pid == 0 {
        return None;
    }
    // SAFETY: limited query rights are enough for the image name; the handle
    // is closed before returning.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .is_ok();
        let _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]))
    }
}

/// When the process that owns window `h` started (100 ns since 1601), for
/// ordering things by "opened most recently". `None` if unreadable.
pub fn process_start(h: isize) -> Option<u64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetProcessTimes;
    let pid = pid_of(hwnd(h));
    if pid == 0 {
        return None;
    }
    // SAFETY: limited query rights suffice for the times; the handle is
    // closed before returning.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let ok = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user).is_ok();
        let _ = CloseHandle(process);
        ok.then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}

/// Read `System.AppUserModel.ID`, freeing every intermediate allocation.
pub(crate) fn aumid_property(store: &IPropertyStore) -> Option<String> {
    // SAFETY: GetValue returns an owned PROPVARIANT that we clear; the
    // converted string is freed with CoTaskMemFree.
    unsafe {
        let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let text = PropVariantToStringAlloc(&value).ok();
        let _ = PropVariantClear(&mut value);
        let text = text?;
        let s = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const core::ffi::c_void));
        s.filter(|s| !s.is_empty())
    }
}

/// Explicit AppUserModelID of a window (packaged apps, Chrome profiles, ...).
pub fn window_aumid(h: isize) -> Option<String> {
    // SAFETY: the property store is a COM object released on drop.
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd(h)) }.ok()?;
    aumid_property(&store)
}

/// Identity and launch target of a window. Cached by the caller per HWND:
/// both lookups cross process boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub key: AppKey,
    pub launch: Option<String>,
}

pub fn identity(h: isize) -> Option<Identity> {
    let aumid = window_aumid(h);
    let exe = exe_path(h);
    let key = AppKey::new(aumid.as_deref(), exe.as_deref())?;
    let launch = match &aumid {
        Some(id) => Some(format!("shell:AppsFolder\\{id}")),
        None => exe,
    };
    Some(Identity { key, launch })
}

struct EnumState {
    own_pid: u32,
    out: Vec<(isize, WindowFacts)>,
}

unsafe extern "system" fn enum_proc(h: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `EnumState` passed by `enumerate`, alive for the
    // whole EnumWindows call, and only touched on this thread.
    let state = unsafe { &mut *(lparam.0 as *mut EnumState) };
    // Hundreds of windows is normal; thousands means something is wrong.
    if state.out.len() >= 4096 {
        return false.into();
    }
    let f = facts(h, state.own_pid);
    if is_task_window(&f) {
        state.out.push((h.0 as isize, f));
    }
    true.into()
}

/// Top-level windows that deserve a taskbar button, in z-order (front first).
pub fn enumerate() -> Vec<(isize, WindowFacts)> {
    // SAFETY: no pointers.
    let own_pid = unsafe { GetCurrentProcessId() };
    let mut state = EnumState {
        own_pid,
        out: Vec::new(),
    };
    // SAFETY: the callback only uses `state` through the LPARAM during the call.
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(&raw mut state as isize)) };
    state.out
}

/// Caches identities per window handle; entries for closed windows are
/// dropped on every refresh, so the map never outgrows the window list.
#[derive(Debug, Default)]
pub struct Tracker {
    identities: HashMap<isize, Option<Identity>>,
}

impl Tracker {
    pub fn refresh(&mut self) -> Vec<TaskWindow> {
        let windows = enumerate();
        self.identities.retain(|h, _| windows.iter().any(|(w, _)| w == h));
        windows
            .into_iter()
            .filter_map(|(h, f)| {
                let id = self.identities.entry(h).or_insert_with(|| identity(h)).clone()?;
                Some(TaskWindow {
                    hwnd: h,
                    key: id.key,
                    title: f.title,
                    launch: id.launch,
                })
            })
            .collect()
    }
}

pub fn foreground() -> Option<isize> {
    // SAFETY: no arguments.
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then_some(h.0 as isize)
}

pub fn window_rect(h: isize) -> Option<Rect> {
    let mut r = RECT::default();
    // SAFETY: `r` is a valid out-pointer.
    unsafe { GetWindowRect(hwnd(h), &mut r) }.ok()?;
    Some(Rect::from_ltrb(r.left, r.top, r.right, r.bottom))
}

/// Whether the process that owns window `h` runs elevated ("Run as
/// administrator"). Our input cannot reach such a window (UIPI). A token we
/// are not allowed to open is itself the sign of a higher integrity level.
pub fn is_elevated(h: isize) -> bool {
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::OpenProcessToken;
    let pid = pid_of(hwnd(h));
    // SAFETY: plain id query.
    if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return false;
    }
    // SAFETY: handles are closed before returning; `elevation` is a valid
    // out-buffer of the size passed.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut token = windows::Win32::Foundation::HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok();
        let _ = CloseHandle(process);
        if !opened {
            return true;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Whether the foreground window is an elevated one (see [`is_elevated`]).
pub fn foreground_is_elevated() -> bool {
    foreground().is_some_and(is_elevated)
}

/// Whether Start, Search or another shell overlay is open in front.
pub fn shell_overlay_open() -> bool {
    foreground().is_some_and(|fg| OVERLAY_CLASSES.contains(&class_name(fg).as_str()))
}

/// Classes of shell overlays that sit in front while open (Start, Search).
const OVERLAY_CLASSES: &[&str] = &["Windows.UI.Core.CoreWindow"];

/// Bring a window to the front with keyboard focus. Start or Search, if
/// open, is closed first; when Windows still refuses the switch (its
/// foreground lock), one Alt tap lifts the lock and we try once more.
pub fn activate(h: isize) {
    use windows::Win32::UI::WindowsAndMessaging::SwitchToThisWindow;
    let w = hwnd(h);
    // SAFETY: plain window-management calls on a handle we listed.
    unsafe {
        if !IsWindow(Some(w)).as_bool() {
            return;
        }
        if let Some(fg) = foreground()
            && OVERLAY_CLASSES.contains(&class_name(fg).as_str())
        {
            crate::input::dismiss_shell_overlay();
        }
        // An elevated ("Run as administrator") window ignores our restore
        // (UIPI drops it without an error) yet still accepts becoming the
        // foreground, so it would end up active but minimized: invisible.
        // The shell's own switch, the one Alt+Tab uses, restores and
        // activates it in one step and is not blocked.
        if is_elevated(h) {
            SwitchToThisWindow(w, true);
            return;
        }
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        let switched = SetForegroundWindow(w).as_bool() && foreground() == Some(h);
        if !switched {
            // The Alt tap cannot reach an elevated foreground window (UIPI);
            // then the shell's own switch is the way that still works.
            if foreground_is_elevated() {
                SwitchToThisWindow(w, true);
            } else {
                crate::input::release_foreground_lock();
                let _ = SetForegroundWindow(w);
                let _ = BringWindowToTop(w);
            }
        }
        // Whatever refused the restore on the way, a window must not be
        // left active but minimized.
        if IsIconic(w).as_bool() {
            SwitchToThisWindow(w, true);
        }
    }
}

/// Whether `h` is maximized (it then covers the work area, not the screen).
pub fn is_maximized(h: isize) -> bool {
    // SAFETY: IsZoomed accepts any handle.
    unsafe { IsZoomed(hwnd(h)) }.as_bool()
}

/// WM_SYSCOMMAND goes through UIPI, so elevated windows obey too.
fn syscommand(h: isize, command: u32) {
    // SAFETY: posting to a window; no pointers.
    let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0)) };
}

pub fn minimize(h: isize) {
    syscommand(h, SC_MINIMIZE);
}

pub fn maximize(h: isize) {
    syscommand(h, windows::Win32::UI::WindowsAndMessaging::SC_MAXIMIZE);
}

/// Restore a window. An elevated one ignores our restore command (UIPI);
/// when it is minimized the shell's switch brings it back instead.
pub fn restore(h: isize) {
    if is_elevated(h) && is_minimized(h) {
        activate(h);
        return;
    }
    syscommand(h, windows::Win32::UI::WindowsAndMessaging::SC_RESTORE);
}

pub fn is_minimized(h: isize) -> bool {
    // SAFETY: IsIconic accepts any handle.
    unsafe { IsIconic(hwnd(h)) }.as_bool()
}

/// Ask the window to close, the same way its title-bar button would.
pub fn close(h: isize) {
    syscommand(h, SC_CLOSE);
}

// WinEvent constants (winuser.h).
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const EVENT_SYSTEM_MINIMIZESTART: u32 = 0x0016;
const EVENT_SYSTEM_MINIMIZEEND: u32 = 0x0017;
const EVENT_OBJECT_CREATE: u32 = 0x8000;
const EVENT_OBJECT_SHOW: u32 = 0x8002;
const EVENT_OBJECT_HIDE: u32 = 0x8003;
const EVENT_OBJECT_NAMECHANGE: u32 = 0x800C;
const EVENT_OBJECT_CLOAKED: u32 = 0x8017;
const EVENT_OBJECT_UNCLOAKED: u32 = 0x8018;
const OBJID_WINDOW: i32 = 0;

unsafe extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Only whole windows matter, not their child objects (carets, scroll bars).
    if id_object != OBJID_WINDOW || id_child != 0 || h.is_invalid() {
        return;
    }
    // Explorer shows its taskbar again whenever Start opens (Windows key, our
    // Start button). In hidden mode it is put straight back.
    if event == EVENT_OBJECT_SHOW && crate::taskbar::shown(h) {
        push_event(Event {
            window: WindowId(0),
            kind: EventKind::NativeTaskbarShown,
        });
        return;
    }
    let kind = if event == EVENT_SYSTEM_FOREGROUND {
        EventKind::ForegroundChanged
    } else {
        EventKind::TasksChanged
    };
    push_event(Event {
        window: WindowId(0),
        kind,
    });
}

/// Out-of-context WinEvent hooks; callbacks arrive through this thread's
/// message loop. Unhooked on drop.
#[derive(Debug)]
pub struct Hooks(Vec<HWINEVENTHOOK>);

impl Hooks {
    pub fn install() -> Hooks {
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        let hooks = ranges
            .iter()
            .filter_map(|&(min, max)| {
                // SAFETY: out-of-context hook with a 'static callback; no module.
                let h = unsafe {
                    SetWinEventHook(
                        min,
                        max,
                        None,
                        Some(win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                (!h.is_invalid()).then_some(h)
            })
            .collect::<Vec<_>>();
        if hooks.len() < ranges.len() {
            tracing::warn!(
                installed = hooks.len(),
                "some window event hooks failed; the bar may update late"
            );
        }
        Hooks(hooks)
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        for h in self.0.drain(..) {
            // SAFETY: each handle came from SetWinEventHook and is unhooked once.
            let _ = unsafe { UnhookWinEvent(h) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumeration_and_refresh_are_stable() {
        let mut tracker = Tracker::default();
        let first = tracker.refresh();
        let second = tracker.refresh();
        // Windows may come and go between calls on a busy desktop, but the
        // cache never holds more entries than there are task windows.
        assert!(tracker.identities.len() <= second.len().max(first.len()) + 64);
        for w in &second {
            assert!(!w.title.trim().is_empty());
        }
    }

    #[test]
    fn foreground_query_does_not_fail() {
        let _ = foreground();
    }
}
