//! Our own notification-area host.
//!
//! `Shell_NotifyIcon` sends its data to the first top-level window of class
//! `Shell_TrayWnd`. While the host runs, that is a hidden window of ours: it
//! receives every tray message, hands a copy to the app, and forwards the
//! original unchanged to Explorer's taskbar, so the Windows tray stays
//! complete behind the scenes. Nothing is injected anywhere and no system
//! setting changes; when the host goes away (quit, crash), Windows simply
//! finds Explorer's window again.
//!
//! Safety rules this file keeps:
//! * the window procedure never blocks for long: forwarding uses
//!   `SendMessageTimeout` with `SMTO_ABORTIFHUNG` and a short timeout;
//! * nothing from the sender is trusted: payload sizes are checked and
//!   parsing (`sd_core::tray::parse`) returns errors instead of panicking;
//! * the sender's icon is copied at once (`CopyIcon`) into an [`OwnedIcon`]
//!   that destroys it on drop, so no handle outlives its use;
//! * the update queue is bounded.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use sd_core::tray::{self, Notify};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CopyIcon, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    EnumWindows, FindWindowExW, FindWindowW, GetWindowThreadProcessId, HICON, HWND_MESSAGE, HWND_TOPMOST,
    IsWindow, PostMessageW, RegisterClassExW, RegisterWindowMessageW, SMTO_ABORTIFHUNG, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SendMessageTimeoutW, SendNotifyMessageW, SetWindowPos, UnregisterClassW,
    WM_COPYDATA, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::shell::IconPixels;
use crate::window::{Event, EventKind, WindowId, push_event};

const CLASS: PCWSTR = w!("Shell_TrayWnd");
/// How long a tray message may wait for Explorer before we answer alone.
const FORWARD_TIMEOUT_MS: u32 = 1500;
/// Updates kept between two drains; older ones are dropped past this.
const QUEUE_CAP: usize = 512;
/// Largest payload read from a sender. A full SHELLTRAYDATA is under 1 KB.
const MAX_PAYLOAD: usize = 16 * 1024;

/// An icon handle copied from a sender, destroyed on drop.
#[derive(Debug)]
pub struct OwnedIcon(HICON);

impl OwnedIcon {
    /// The icon drawn at `size` pixels, premultiplied BGRA.
    pub fn pixels(&self, size: i32) -> Option<IconPixels> {
        crate::icon::hicon_pixels(self.0, size)
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: the handle came from CopyIcon and is destroyed once.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// One tray message, with the icon already copied.
#[derive(Debug)]
pub struct Update {
    pub notify: Notify,
    pub icon: Option<OwnedIcon>,
}

thread_local! {
    static UPDATES: RefCell<VecDeque<Update>> = const { RefCell::new(VecDeque::new()) };
    /// Explorer's own tray window, looked up lazily.
    static EXPLORER: Cell<isize> = const { Cell::new(0) };
}

/// Take every queued tray message, oldest first.
pub fn drain() -> Vec<Update> {
    UPDATES.with(|q| {
        q.try_borrow_mut()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    })
}

fn queue(update: Update) {
    UPDATES.with(|q| {
        let Ok(mut q) = q.try_borrow_mut() else { return };
        if q.len() >= QUEUE_CAP {
            q.pop_front();
        }
        q.push_back(update);
    });
}

fn hwnd(v: isize) -> HWND {
    HWND(v as *mut core::ffi::c_void)
}

/// Explorer's `Shell_TrayWnd`: the first window of that class owned by
/// another process. Shared with `taskbar`, which must never mistake our host
/// for the Windows taskbar.
pub(crate) fn explorer_taskbar() -> Option<HWND> {
    // SAFETY: plain process id query.
    let me = unsafe { GetCurrentProcessId() };
    let mut after: Option<HWND> = None;
    for _ in 0..16 {
        // SAFETY: searching top-level windows by class; no pointers kept.
        let found = unsafe { FindWindowExW(None, after, CLASS, PCWSTR::null()) }.ok()?;
        if found.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        // SAFETY: owner lookup of a window handle we were just given.
        unsafe { GetWindowThreadProcessId(found, Some(&mut pid)) };
        if pid != me {
            return Some(found);
        }
        after = Some(found);
    }
    None
}

fn explorer_tray() -> Option<HWND> {
    let cached = EXPLORER.with(Cell::get);
    // SAFETY: IsWindow accepts any value.
    if cached != 0 && unsafe { IsWindow(Some(hwnd(cached))) }.as_bool() {
        return Some(hwnd(cached));
    }
    let found = explorer_taskbar()?;
    EXPLORER.with(|c| c.set(found.0 as isize));
    Some(found)
}

extern "system" fn host_proc(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg != WM_COPYDATA || lparam.0 == 0 {
        // SAFETY: default handling for everything else.
        return unsafe { DefWindowProcW(h, msg, wparam, lparam) };
    }
    // Forward first, unchanged, so Explorer's state (and AppBar answers,
    // which also arrive here as WM_COPYDATA) stay exactly as without us.
    let mut answer = 0usize;
    let forwarded = explorer_tray().is_some_and(|explorer| {
        // SAFETY: re-sending the WM_COPYDATA we are handling; the system
        // marshals the data again for the target process. The timeout and
        // SMTO_ABORTIFHUNG keep a hung Explorer from hanging us.
        unsafe {
            SendMessageTimeoutW(
                explorer,
                WM_COPYDATA,
                wparam,
                lparam,
                SMTO_ABORTIFHUNG,
                FORWARD_TIMEOUT_MS,
                Some(&mut answer),
            )
        }
        .0 != 0
    });

    // SAFETY: for WM_COPYDATA, lParam points to a COPYDATASTRUCT that is
    // valid for the duration of this call.
    let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
    if cds.dwData != tray::COPYDATA_TRAY {
        return LRESULT(answer as isize);
    }
    let len = cds.cbData as usize;
    if cds.lpData.is_null() || len == 0 || len > MAX_PAYLOAD {
        return LRESULT(if forwarded { answer as isize } else { 0 });
    }
    // SAFETY: the system guarantees `cbData` readable bytes at `lpData`
    // while the message is being handled; we copy them out immediately.
    let payload = unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, len) }.to_vec();
    match tray::parse(&payload) {
        Ok(notify) => {
            let icon = notify.icon.filter(|v| *v != 0).and_then(|v| {
                // SAFETY: copying a handle that is valid system-wide while
                // the sender keeps it; a stale handle makes CopyIcon fail.
                unsafe { CopyIcon(HICON(v as usize as *mut core::ffi::c_void)) }
                    .ok()
                    .map(OwnedIcon)
            });
            queue(Update { notify, icon });
            push_event(Event {
                window: WindowId(h.0 as isize),
                kind: EventKind::TrayIconsChanged,
            });
        }
        Err(e) => tracing::debug!(?e, "ignored a malformed tray message"),
    }
    // We are the tray the user sees, so tray messages succeed here even when
    // Explorer refuses one (a duplicate add after our "re-add" request);
    // a FALSE would make some apps retry in a loop or give up.
    let _ = forwarded;
    LRESULT(1)
}

/// Our `Shell_TrayWnd`. Dropping it hands the tray back to Explorer.
#[derive(Debug)]
pub struct TrayHost {
    hwnd: HWND,
}

impl TrayHost {
    /// Register the class, create the hidden window and ask every app to
    /// add its icons again so they reach us.
    pub fn start() -> windows::core::Result<TrayHost> {
        // SAFETY: NULL asks for the current module.
        let instance = unsafe { GetModuleHandleW(None)? };
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(host_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // SAFETY: a fully initialised class with a static name. Registering
        // twice in one process fails harmlessly; the class then exists.
        unsafe { RegisterClassExW(&class) };
        // SAFETY: a hidden, zero-sized, non-activating tool window.
        let h = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        EXPLORER.with(|c| c.set(0));
        let host = TrayHost { hwnd: h };
        host.raise();
        if !host.is_receiving() {
            tracing::warn!("tray host created but Windows still routes tray messages elsewhere");
        }
        ask_apps_to_readd();
        tracing::info!("tray host started");
        Ok(host)
    }

    /// Keep our window ahead of Explorer's, so `FindWindow` picks ours.
    pub fn raise(&self) {
        // SAFETY: z-order change of our own hidden window only.
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }

    /// Whether tray messages currently reach us.
    pub fn is_receiving(&self) -> bool {
        // SAFETY: plain lookup by class name.
        unsafe { FindWindowW(CLASS, PCWSTR::null()) }.is_ok_and(|w| w == self.hwnd)
    }

    /// Explorer restarted: forget the old window, take the lead again and
    /// let apps re-add (Explorer has already asked them, but our window may
    /// have been behind the new one).
    pub fn explorer_restarted(&self) {
        EXPLORER.with(|c| c.set(0));
        self.raise();
    }
}

impl Drop for TrayHost {
    fn drop(&mut self) {
        // SAFETY: our own window and class, destroyed once.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            if let Ok(instance) = GetModuleHandleW(None) {
                let _ = UnregisterClassW(CLASS, Some(instance.into()));
            }
        }
        // Icons copied but not yet drawn are released here.
        drop(drain());
        // Apps re-add their icons, which now reach Explorer again.
        ask_apps_to_readd();
        tracing::info!("tray host stopped");
    }
}

/// Post `TaskbarCreated` to every top-level window of other processes: the
/// documented signal for "add your tray icons again". Our own windows are
/// skipped, so the app does not mistake it for an Explorer restart.
pub fn ask_apps_to_readd() {
    extern "system" fn each(h: HWND, msg: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: reading the owner of a window handed to us by EnumWindows.
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        // SAFETY: as above.
        if pid != unsafe { GetCurrentProcessId() } {
            // SAFETY: a parameterless notification; failures are harmless.
            let _ = unsafe { PostMessageW(Some(h), msg.0 as u32, WPARAM(0), LPARAM(0)) };
        }
        true.into()
    }
    // SAFETY: static message name.
    let msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    if msg == 0 {
        return;
    }
    // SAFETY: the callback only posts messages; no state is shared.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(msg as isize)) };
    // Many tray apps (Qt ones, for instance) keep their icon on a
    // message-only window, which EnumWindows and broadcasts never reach.
    // Explorer's own broadcast misses them too, but they registered with
    // Explorer at sign-in; for us they must be asked directly.
    let mut after: Option<HWND> = None;
    // Bounded: a session has a few hundred of these at most.
    for _ in 0..4096 {
        // SAFETY: walking the message-only windows; handles are only used
        // to post a notification.
        let next = unsafe { FindWindowExW(Some(HWND_MESSAGE), after, PCWSTR::null(), PCWSTR::null()) };
        match next {
            Ok(h) if !h.is_invalid() => {
                let _ = each(h, LPARAM(msg as isize));
                after = Some(h);
            }
            _ => break,
        }
    }
}

/// Whether the window that owns an icon still exists.
pub fn owner_alive(hwnd32: u32) -> bool {
    // SAFETY: IsWindow accepts any value.
    unsafe { IsWindow(Some(hwnd(hwnd32 as isize))) }.as_bool()
}

/// Deliver a click to the app that owns an icon: let it take the
/// foreground (it usually opens a window or a menu), then post the messages
/// its notify version expects, in order.
pub fn click(owner: u32, callback: u32, messages: &[(usize, isize)]) {
    if callback == 0 {
        return;
    }
    let target = hwnd(owner as isize);
    let mut pid = 0u32;
    // SAFETY: owner lookup on a window handle; checked before use.
    unsafe { GetWindowThreadProcessId(target, Some(&mut pid)) };
    // SAFETY: we just received the user's click, so we may pass on the
    // right to come to the front. Apps such as Java (AWT/JavaFX) ones open
    // their window from a helper; ASFW_ANY covers that as well.
    unsafe {
        if pid != 0 {
            let _ = AllowSetForegroundWindow(pid);
        }
        let _ = AllowSetForegroundWindow(u32::MAX);
    }
    for (wparam, lparam) in messages {
        // SAFETY: plain values to the app's own callback message. Like
        // Explorer, SendNotifyMessage: in order, without waiting for a reply.
        let _ = unsafe { SendNotifyMessageW(target, callback, WPARAM(*wparam), LPARAM(*lparam)) };
    }
}
