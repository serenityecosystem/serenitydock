//! Borderless tool windows that host composition content, and the event queue
//! that carries their messages to the app.
//!
//! The window procedure does not call back into application code. It turns
//! the messages we care about into [`Event`]s on a bounded per-thread queue
//! and returns the default result. The app drains the queue after each
//! message. That avoids re-entrancy (e.g. `SetWindowPos` inside a handler
//! synchronously sending `WM_WINDOWPOSCHANGED`) and keeps `RefCell` borrows
//! simple on the app side.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use sd_core::geometry::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    UnregisterHotKey,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, MA_NOACTIVATE, MSG, PM_REMOVE,
    PeekMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOOWNERZORDER, SetTimer, SetWindowPos, ShowWindow, TranslateMessage,
    UnregisterClassW, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_QUERYENDSESSION, WM_QUIT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetClientRect, GetWindowLongPtrW, HTCAPTION, ICON_BIG, ICON_SMALL, IsIconic, SW_MINIMIZE,
    SW_RESTORE, SW_SHOWNORMAL, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetForegroundWindow,
    WINDOW_EX_STYLE, WM_CONTEXTMENU, WM_KEYDOWN, WM_NCHITTEST, WM_SETICON, WS_EX_APPWINDOW, WS_MINIMIZEBOX,
    WS_SYSMENU,
};
use windows::core::PCWSTR;

use crate::wide;

pub use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};

/// Most events kept between two drains. Mouse moves are coalesced, so this is
/// only reached if the app stops draining; older events are then dropped.
const QUEUE_CAP: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub isize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    MouseMove {
        x: i32,
        y: i32,
    },
    MouseLeave,
    Click {
        x: i32,
        y: i32,
    },
    RightClick {
        x: i32,
        y: i32,
    },
    Timer(usize),
    /// Theme, transparency or work-area change (`WM_SETTINGCHANGE`).
    SettingChange,
    /// Resolution or monitor layout changed.
    DisplayChange,
    DpiChanged,
    CloseRequested,
    /// A window appeared, vanished, changed title, was minimized or cloaked.
    TasksChanged,
    ForegroundChanged,
    /// ABN_* notification for our AppBar.
    AppBar {
        code: u32,
        data: isize,
    },
    Hotkey(i32),
    /// Explorer restarted; AppBars and taskbar changes must be redone.
    ExplorerRestarted,
    /// The sensor thread has a new snapshot.
    SensorsReady,
    /// The tray icon was clicked (or chosen with the keyboard).
    TrayOpen,
    /// The tray icon was right-clicked.
    TrayMenu,
    /// A key was pressed in an activatable window (virtual-key code).
    Key(u32),
    /// Left button pressed (the click follows on release).
    MouseDown {
        x: i32,
        y: i32,
    },
    /// The mouse capture went elsewhere (a drag ends here too).
    CaptureLost,
    /// Something is dragged over the window; screen coordinates.
    DragHover {
        x: i32,
        y: i32,
    },
    /// The drag left the window or ended.
    DragLeave,
    /// Files were dropped (see `dnd::take_files`); screen coordinates.
    FilesDropped {
        x: i32,
        y: i32,
    },
    /// The tray host queued icon updates; see `trayhost::drain`.
    TrayIconsChanged,
    /// Explorer showed its taskbar (Start opened); it was hidden again.
    NativeTaskbarShown,
    /// A mouse press outside the rectangles a `ClickWatch` guards.
    /// A press outside an open popup; screen coordinates.
    ClickOutside {
        x: i32,
        y: i32,
    },
}

/// Posted by the sensor thread; see [`wake`].
const WM_SENSORS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x41;
/// Posted when an event is queued from a callback that runs inside
/// `GetMessage` (hooks, sent messages): without it the loop would sleep on
/// until some unrelated message arrived.
const WM_WAKE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x44;

thread_local! {
    static WAKE_WINDOW: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

/// The window that receives wake-ups for this thread's event queue.
pub fn set_wake_window(hwnd: isize) {
    WAKE_WINDOW.with(|w| w.set(hwnd));
}

/// Wake the UI thread from another thread. `hwnd` is a window of ours,
/// passed as an integer so the closure holding it can be `Send`.
pub fn wake(hwnd: isize) {
    // SAFETY: posting to a window of this process; the message carries no
    // pointers. Fails harmlessly if the window is already gone.
    let _ = unsafe {
        windows::Win32::UI::WindowsAndMessaging::PostMessageW(
            Some(HWND(hwnd as *mut core::ffi::c_void)),
            WM_SENSORS,
            WPARAM(0),
            LPARAM(0),
        )
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub window: WindowId,
    pub kind: EventKind,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    /// Windows with a draggable caption: hwnd -> (caption height, width
    /// excluded on the right for buttons), both in client pixels.
    static DRAG: RefCell<Vec<(isize, i32, i32)>> = const { RefCell::new(Vec::new()) };
}

fn drag_region(hwnd: isize) -> Option<(i32, i32)> {
    DRAG.with(|d| {
        d.try_borrow()
            .ok()?
            .iter()
            .find(|(h, ..)| *h == hwnd)
            .map(|(_, height, exclude)| (*height, *exclude))
    })
}

/// Message id Explorer broadcasts when its taskbar is (re)created.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

pub(crate) fn push_event(event: Event) {
    let was_empty = QUEUE.with(|q| q.try_borrow().map(|q| q.is_empty()).unwrap_or(false));
    queue_event(event);
    if was_empty {
        let target = WAKE_WINDOW.with(std::cell::Cell::get);
        if target != 0 {
            // SAFETY: a parameterless message to our own window; failure
            // only means the window is gone.
            let _ = unsafe {
                windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    Some(HWND(target as *mut core::ffi::c_void)),
                    WM_WAKE,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    }
}

fn queue_event(event: Event) {
    QUEUE.with(|q| {
        let Ok(mut q) = q.try_borrow_mut() else { return };
        // Change notifications come in bursts; one pending copy is enough.
        if matches!(
            event.kind,
            EventKind::TasksChanged
                | EventKind::ForegroundChanged
                | EventKind::SensorsReady
                | EventKind::TrayIconsChanged
        ) && q.iter().any(|e| *e == event)
        {
            return;
        }
        if let EventKind::MouseMove { .. } = event.kind
            && let Some(last) = q.back_mut()
            && last.window == event.window
            && matches!(last.kind, EventKind::MouseMove { .. })
        {
            *last = event;
            return;
        }
        if q.len() >= QUEUE_CAP {
            q.pop_front();
        }
        q.push_back(event);
    });
}

/// Take every queued event, oldest first.
pub fn drain_events() -> Vec<Event> {
    QUEUE.with(|q| {
        q.try_borrow_mut()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    })
}

fn lparam_point(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let id = WindowId(hwnd.0 as isize);
    let event = |kind| push_event(Event { window: id, kind });
    let taskbar_created = TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar_created != 0 && msg == taskbar_created {
        event(EventKind::ExplorerRestarted);
        return LRESULT(0);
    }
    match msg {
        // Logoff or shutdown: put the Windows taskbar back right here. The
        // process may be terminated as soon as this returns, so it cannot
        // wait for the event queue.
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                crate::taskbar::restore_all();
            }
            return LRESULT(0);
        }
        WM_HOTKEY => event(EventKind::Hotkey(wparam.0 as i32)),
        WM_SENSORS => {
            event(EventKind::SensorsReady);
            return LRESULT(0);
        }
        WM_WAKE => return LRESULT(0),
        crate::appbar::WM_APPBAR => {
            event(EventKind::AppBar {
                code: wparam.0 as u32,
                data: lparam.0,
            });
            return LRESULT(0);
        }
        // Clicking the bar must never steal focus from the user's window.
        // The settings window is the exception: it is a normal window.
        WM_MOUSEACTIVATE => {
            // SAFETY: reading a style bit of our own window.
            let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
            if ex & WS_EX_NOACTIVATE.0 != 0 {
                return LRESULT(MA_NOACTIVATE as isize);
            }
        }
        WM_NCHITTEST => {
            if let Some((height, exclude)) = drag_region(hwnd.0 as isize) {
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as u16 as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
                };
                let mut client = RECT::default();
                // SAFETY: converting a point for our own window; out-pointers valid.
                let ok = unsafe {
                    ScreenToClient(hwnd, &mut pt).as_bool() && GetClientRect(hwnd, &mut client).is_ok()
                };
                if ok && pt.y >= 0 && pt.y < height && pt.x < client.right - exclude {
                    return LRESULT(HTCAPTION as isize);
                }
            }
        }
        WM_KEYDOWN => event(EventKind::Key(wparam.0 as u32)),
        crate::tray::WM_TRAY => {
            // NOTIFYICON_VERSION_4: the low word of lParam is the event.
            match (lparam.0 & 0xFFFF) as u32 {
                crate::tray::NIN_SELECT | crate::tray::NIN_KEYSELECT => event(EventKind::TrayOpen),
                WM_CONTEXTMENU => event(EventKind::TrayMenu),
                _ => {}
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_point(lparam);
            event(EventKind::MouseMove { x, y });
        }
        WM_MOUSELEAVE => event(EventKind::MouseLeave),
        WM_CAPTURECHANGED => event(EventKind::CaptureLost),
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            event(EventKind::MouseDown { x, y });
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_point(lparam);
            event(EventKind::Click { x, y });
        }
        WM_RBUTTONUP => {
            let (x, y) = lparam_point(lparam);
            event(EventKind::RightClick { x, y });
            // Swallow it so no system context menu appears.
            return LRESULT(0);
        }
        WM_TIMER => event(EventKind::Timer(wparam.0)),
        WM_SETTINGCHANGE => event(EventKind::SettingChange),
        WM_DISPLAYCHANGE => event(EventKind::DisplayChange),
        WM_DPICHANGED => {
            // We position ourselves from monitor geometry; ignore the
            // suggested rectangle and let the app relayout.
            event(EventKind::DpiChanged);
            return LRESULT(0);
        }
        WM_CLOSE => {
            event(EventKind::CloseRequested);
            return LRESULT(0);
        }
        WM_DESTROY => return LRESULT(0),
        _ => {}
    }
    // SAFETY: forwarding the unmodified message to the default procedure.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A registered window class, unregistered on drop.
#[derive(Debug)]
pub struct WindowClass {
    name: Vec<u16>,
}

impl WindowClass {
    pub fn register(name: &str) -> windows::core::Result<WindowClass> {
        let name = wide(name);
        // SAFETY: NULL asks for the current module, which is always loaded.
        let instance = unsafe { GetModuleHandleW(None)? };
        // SAFETY: IDC_ARROW is a predefined system cursor.
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: cursor,
            lpszClassName: PCWSTR(name.as_ptr()),
            ..Default::default()
        };
        // SAFETY: `class` is fully initialised and `name` outlives the class
        // (it is stored in the returned value and unregistered on drop).
        if unsafe { RegisterClassExW(&class) } == 0 {
            return Err(windows::core::Error::from_thread());
        }
        // SAFETY: static, NUL-terminated message name.
        let id = unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) };
        TASKBAR_CREATED.store(id, Ordering::Relaxed);
        Ok(WindowClass { name })
    }

    fn name(&self) -> PCWSTR {
        PCWSTR(self.name.as_ptr())
    }
}

impl Drop for WindowClass {
    fn drop(&mut self) {
        // SAFETY: the class was registered by us with this module; every
        // window holds an `Rc` to the class, so none is left when this runs.
        unsafe {
            if let Ok(instance) = GetModuleHandleW(None) {
                let _ = UnregisterClassW(self.name(), Some(instance.into()));
            }
        }
    }
}

/// A top-most, non-activating popup without a redirection surface: what it
/// shows comes entirely from a composition visual tree.
#[derive(Debug)]
pub struct Window {
    hwnd: HWND,
    topmost: bool,
    tracking_leave: bool,
    hotkeys: Vec<i32>,
    // Keeps the class registered while this window exists.
    _class: Rc<WindowClass>,
}

impl Window {
    pub fn create(class: &Rc<WindowClass>, title: &str) -> windows::core::Result<Window> {
        Window::create_with(
            class,
            title,
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            true,
        )
    }

    /// An ordinary window that takes focus and has a taskbar button, still
    /// drawn entirely by composition. Used for the settings window.
    pub fn create_app(class: &Rc<WindowClass>, title: &str) -> windows::core::Result<Window> {
        Window::create_with(class, title, WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP, false)
    }

    fn create_with(
        class: &Rc<WindowClass>,
        title: &str,
        ex_style: WINDOW_EX_STYLE,
        topmost: bool,
    ) -> windows::core::Result<Window> {
        let title = wide(title);
        // SAFETY: as in `register`.
        let instance = unsafe { GetModuleHandleW(None)? };
        // SAFETY: class name and title are NUL-terminated and outlive the
        // call; no parent, menu or create parameter.
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class.name(),
                PCWSTR(title.as_ptr()),
                if topmost {
                    WS_POPUP
                } else {
                    WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX
                },
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        Ok(Window {
            hwnd,
            topmost,
            tracking_leave: false,
            hotkeys: Vec::new(),
            _class: Rc::clone(class),
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn id(&self) -> WindowId {
        WindowId(self.hwnd.0 as isize)
    }

    /// Move and resize without activating; shell windows stay top-most.
    pub fn set_bounds(&self, r: Rect) {
        let (after, flags) = if self.topmost {
            (Some(HWND_TOPMOST), SWP_NOACTIVATE | SWP_NOOWNERZORDER)
        } else {
            (None, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER)
        };
        // SAFETY: `hwnd` is a live window owned by this value.
        let _ = unsafe { SetWindowPos(self.hwnd, after, r.x, r.y, r.w, r.h, flags) };
    }

    /// Show and bring to the front with keyboard focus, restoring it first
    /// when it is minimized.
    pub fn show_active(&self) {
        // SAFETY: as above.
        unsafe {
            let restore = if IsIconic(self.hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOWNORMAL
            };
            let _ = ShowWindow(self.hwnd, restore);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    /// Keep receiving mouse moves while the button is held outside the
    /// window (slider drags).
    pub fn capture(&self) {
        // SAFETY: capture for our own window.
        unsafe { SetCapture(self.hwnd) };
    }

    pub fn release_capture() {
        // SAFETY: releases whatever capture this thread holds.
        let _ = unsafe { ReleaseCapture() };
    }

    /// Change the window's title (what taskbars and Alt+Tab show).
    pub fn set_title(&self, title: &str) {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call.
        let _ = unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
                self.hwnd,
                windows::core::PCWSTR(wide.as_ptr()),
            )
        };
    }

    pub fn minimize(&self) {
        // SAFETY: as above.
        let _ = unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
    }

    /// Join or leave the always-on-top band, without moving or activating.
    pub fn set_topmost(&mut self, on: bool) {
        self.topmost = on;
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // SAFETY: z-order change of our own window.
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        };
    }

    /// Back to the top of the always-on-top band, without moving, resizing
    /// or activating. Only for shell windows.
    pub fn raise_topmost(&self) {
        if !self.topmost {
            return;
        }
        // SAFETY: z-order change of our own window.
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        };
    }

    /// The top `height` pixels move the window when dragged, except the
    /// `exclude_right` pixels at the right end (the close button).
    pub fn set_drag_region(&self, height: i32, exclude_right: i32) {
        let me = self.hwnd.0 as isize;
        DRAG.with(|d| {
            if let Ok(mut d) = d.try_borrow_mut() {
                d.retain(|(h, ..)| *h != me);
                d.push((me, height, exclude_right));
            }
        });
    }

    /// Taskbar and Alt+Tab icons. Windows keeps its own copy reference, so
    /// the icons must outlive the window (the caller owns them).
    pub fn set_icons(&self, small: Option<&crate::icon::Icon>, big: Option<&crate::icon::Icon>) {
        for (kind, icon) in [(ICON_SMALL, small), (ICON_BIG, big)] {
            if let Some(icon) = icon {
                // SAFETY: WM_SETICON with a valid HICON owned by the caller.
                let _ = unsafe {
                    SendMessageW(
                        self.hwnd,
                        WM_SETICON,
                        Some(WPARAM(kind as usize)),
                        Some(LPARAM(icon.handle().0 as isize)),
                    )
                };
            }
        }
    }

    pub fn show(&self, visible: bool) {
        // SAFETY: as above. The return value is the previous visibility.
        let _ = unsafe { ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }

    /// Ask for one `WM_MOUSELEAVE` the next time the cursor leaves.
    pub fn track_leave(&mut self) {
        if self.tracking_leave {
            return;
        }
        let mut tme = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `tme` is initialised and lives for the call.
        self.tracking_leave = unsafe { TrackMouseEvent(&mut tme) }.is_ok();
    }

    /// Windows cancels leave tracking after it delivers `WM_MOUSELEAVE`.
    pub fn leave_delivered(&mut self) {
        self.tracking_leave = false;
    }

    /// Start (or restart) timer `id`.
    pub fn set_timer(&self, id: usize, ms: u32) {
        // SAFETY: timer bound to our own window; no callback.
        let _ = unsafe { SetTimer(Some(self.hwnd), id, ms.max(10), None) };
    }

    pub fn kill_timer(&self, id: usize) {
        // SAFETY: as above; killing a timer that does not exist is harmless.
        let _ = unsafe { KillTimer(Some(self.hwnd), id) };
    }

    /// System-wide hotkey delivered as `EventKind::Hotkey(id)`. Returns false
    /// if another program already owns the combination.
    pub fn register_hotkey(&mut self, id: i32, modifiers: HOT_KEY_MODIFIERS, vk: u32) -> bool {
        // SAFETY: bound to our window; released in Drop.
        let ok = unsafe { RegisterHotKey(Some(self.hwnd), id, modifiers | MOD_NOREPEAT, vk) }.is_ok();
        if ok {
            self.hotkeys.push(id);
        }
        ok
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let me = self.hwnd.0 as isize;
        DRAG.with(|d| {
            if let Ok(mut d) = d.try_borrow_mut() {
                d.retain(|(h, ..)| *h != me);
            }
        });
        for id in self.hotkeys.drain(..) {
            // SAFETY: registered by `register_hotkey` on this window.
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), id) };
        }
        // SAFETY: we created this window on this thread and destroy it once.
        // Timers bound to it go away with it.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Block until a message arrives and dispatch it. Returns false on `WM_QUIT`
/// or if the message queue is broken.
pub fn pump_wait() -> bool {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid out-pointer; NULL HWND reads all messages for
    // this thread.
    let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
    if r.0 <= 0 {
        return false;
    }
    // SAFETY: dispatching a message we just received.
    unsafe {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    true
}

/// Dispatch everything already queued without waiting. Returns false once
/// `WM_QUIT` has been seen.
pub fn pump_pending() -> bool {
    let mut msg = MSG::default();
    // SAFETY: as in `pump_wait`.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        if msg.message == WM_QUIT {
            return false;
        }
        // SAFETY: as in `pump_wait`.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

/// End the message loop.
pub fn quit() {
    // SAFETY: posts WM_QUIT to the calling thread's queue.
    unsafe { PostQuitMessage(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(window: isize, kind: EventKind) -> Event {
        Event {
            window: WindowId(window),
            kind,
        }
    }

    #[test]
    fn mouse_moves_coalesce_per_window() {
        drain_events();
        push_event(ev(1, EventKind::MouseMove { x: 1, y: 1 }));
        push_event(ev(1, EventKind::MouseMove { x: 2, y: 2 }));
        push_event(ev(2, EventKind::MouseMove { x: 3, y: 3 }));
        push_event(ev(2, EventKind::MouseLeave));
        let events = drain_events();
        assert_eq!(
            events,
            vec![
                ev(1, EventKind::MouseMove { x: 2, y: 2 }),
                ev(2, EventKind::MouseMove { x: 3, y: 3 }),
                ev(2, EventKind::MouseLeave)
            ]
        );
        assert!(drain_events().is_empty());
    }

    #[test]
    fn queue_is_bounded() {
        drain_events();
        for i in 0..(QUEUE_CAP + 50) {
            push_event(ev(1, EventKind::Timer(i)));
        }
        let events = drain_events();
        assert_eq!(events.len(), QUEUE_CAP);
        assert_eq!(events[0].kind, EventKind::Timer(50), "oldest dropped first");
    }

    #[test]
    fn signed_coordinates() {
        let lp = LPARAM(((-5i16 as u16 as isize) << 16) | (-3i16 as u16 as isize));
        assert_eq!(lparam_point(lp), (-3, -5));
    }

    #[test]
    fn create_and_destroy_windows_without_leaking() {
        let class = Rc::new(WindowClass::register("SerenityDockTestClass").unwrap());
        for _ in 0..50 {
            let w = Window::create(&class, "test").unwrap();
            w.set_bounds(Rect::new(-100, -100, 10, 10));
            w.set_timer(1, 1000);
        }
        drop(class);
    }
}
