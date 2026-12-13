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
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, UnregisterClassW, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_QUERYENDSESSION, WM_QUIT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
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
}

/// Posted by the sensor thread; see [`wake`].
const WM_SENSORS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x41;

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
}

/// Message id Explorer broadcasts when its taskbar is (re)created.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

pub(crate) fn push_event(event: Event) {
    QUEUE.with(|q| {
        let Ok(mut q) = q.try_borrow_mut() else { return };
        // Change notifications come in bursts; one pending copy is enough.
        if matches!(
            event.kind,
            EventKind::TasksChanged | EventKind::ForegroundChanged | EventKind::SensorsReady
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
        crate::appbar::WM_APPBAR => {
            event(EventKind::AppBar {
                code: wparam.0 as u32,
                data: lparam.0,
            });
            return LRESULT(0);
        }
        // Clicking the bar must never steal focus from the user's window.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = lparam_point(lparam);
            event(EventKind::MouseMove { x, y });
        }
        WM_MOUSELEAVE => event(EventKind::MouseLeave),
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
    tracking_leave: bool,
    hotkeys: Vec<i32>,
    // Keeps the class registered while this window exists.
    _class: Rc<WindowClass>,
}

impl Window {
    pub fn create(class: &Rc<WindowClass>, title: &str) -> windows::core::Result<Window> {
        let title = wide(title);
        // SAFETY: as in `register`.
        let instance = unsafe { GetModuleHandleW(None)? };
        // SAFETY: class name and title are NUL-terminated and outlive the
        // call; no parent, menu or create parameter.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                class.name(),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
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

    /// Move and resize, keeping the window top-most and inactive.
    pub fn set_bounds(&self, r: Rect) {
        // SAFETY: `hwnd` is a live window owned by this value.
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                r.x,
                r.y,
                r.w,
                r.h,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        };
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
