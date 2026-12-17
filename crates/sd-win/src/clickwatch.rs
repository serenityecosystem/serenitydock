//! Notices a mouse press outside a set of screen rectangles, so a popup
//! that never takes focus (the tray panel, a menu) can close like a menu.
//!
//! Several popups can be open at once (an app's menu over the tray panel,
//! our own menu from an icon in it), so each watch keeps its own areas. One
//! low-level mouse hook serves them all and lives only while a watch
//! exists. The callback only compares a point and queues an event with it;
//! the app decides which popup the press was outside of. It never swallows
//! or delays a click.

use std::cell::{Cell, RefCell};

use sd_core::geometry::Rect;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, MSLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN,
};

use crate::window::{Event, EventKind, WindowId, push_event};

thread_local! {
    /// Every live watch: its id and the areas a press may land in.
    static WATCHES: RefCell<Vec<(u32, Vec<Rect>)>> = const { RefCell::new(Vec::new()) };
    /// The shared hook while any watch lives.
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static NEXT_ID: Cell<u32> = const { Cell::new(1) };
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(wparam.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
    {
        // SAFETY: for WH_MOUSE_LL with HC_ACTION, lParam is an MSLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let (x, y) = (info.pt.x, info.pt.y);
        // Outside at least one popup: report the point once; the app checks
        // each popup against it.
        let outside_any = WATCHES.with(|w| {
            w.try_borrow()
                .map(|w| w.iter().any(|(_, areas)| !areas.iter().any(|r| r.contains(x, y))))
                .unwrap_or(false)
        });
        if outside_any {
            push_event(Event {
                window: WindowId(0),
                kind: EventKind::ClickOutside { x, y },
            });
        }
    }
    // SAFETY: always hand the input on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// One popup's watch, removed on drop (the hook with the last one).
#[derive(Debug)]
pub struct ClickWatch(u32);

impl ClickWatch {
    /// Watch for presses outside `inside` (screen pixels).
    pub fn start(inside: Vec<Rect>) -> Option<ClickWatch> {
        if HOOK.with(Cell::get).is_none() {
            // SAFETY: a thread-wide low-level hook with a 'static callback;
            // the callback runs on this thread's message loop.
            let h = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0) }.ok()?;
            HOOK.with(|c| c.set(Some(h)));
        }
        let id = NEXT_ID.with(|n| {
            let id = n.get();
            n.set(id.wrapping_add(1).max(1));
            id
        });
        WATCHES.with(|w| {
            if let Ok(mut w) = w.try_borrow_mut() {
                w.push((id, inside));
            }
        });
        Some(ClickWatch(id))
    }
}

impl Drop for ClickWatch {
    fn drop(&mut self) {
        let empty = WATCHES.with(|w| {
            w.try_borrow_mut().is_ok_and(|mut w| {
                w.retain(|(id, _)| *id != self.0);
                w.is_empty()
            })
        });
        if empty && let Some(h) = HOOK.with(|c| c.take()) {
            // SAFETY: our own hook, removed once, when no watch needs it.
            let _ = unsafe { UnhookWindowsHookEx(h) };
        }
    }
}
