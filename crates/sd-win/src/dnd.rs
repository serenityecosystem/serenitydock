//! Files dragged onto the dock, like onto the Windows taskbar: hovering over
//! an app's button brings it forward, dropping on a button opens the files
//! with that app.
//!
//! The bar registers an OLE drop target. Its callbacks must answer at once
//! whether a drop is welcome, so the app publishes where its buttons are
//! (`set_targets`); everything else is queued as events. Registration and
//! OLE are undone when the returned value is dropped.

use std::cell::{Cell, RefCell};

use sd_core::geometry::Rect;
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize,
    OleUninitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows_core::{Ref, implement};

use crate::window::{Event, EventKind, WindowId, push_event};

/// CF_HDROP: a list of file paths.
const CF_HDROP: u16 = 15;
/// More files than this in one drop are left out (a command line has limits).
const MAX_FILES: u32 = 64;

thread_local! {
    /// Screen rectangles of the buttons, and whether each opens files.
    static TARGETS: RefCell<Vec<(Rect, bool)>> = const { RefCell::new(Vec::new()) };
    /// Paths of the last drop, taken by the app with [`take_files`].
    static DROPPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Where the buttons are on screen, and which of them can open files.
pub fn set_targets(targets: Vec<(Rect, bool)>) {
    TARGETS.with(|t| {
        if let Ok(mut t) = t.try_borrow_mut() {
            *t = targets;
        }
    });
}

/// The files of the last [`EventKind::FilesDropped`].
pub fn take_files() -> Vec<String> {
    DROPPED.with(|d| {
        d.try_borrow_mut()
            .map(|mut d| std::mem::take(&mut *d))
            .unwrap_or_default()
    })
}

fn accepts(x: i32, y: i32) -> bool {
    TARGETS.with(|t| {
        t.try_borrow()
            .is_ok_and(|t| t.iter().any(|(r, open)| *open && r.contains(x, y)))
    })
}

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// The paths in `data`, if it carries files.
fn files(data: &IDataObject) -> Vec<String> {
    let format = hdrop_format();
    // SAFETY: a valid FORMATETC; the medium is released below.
    let Ok(mut medium) = (unsafe { data.GetData(&format) }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // SAFETY: for TYMED_HGLOBAL with CF_HDROP the union holds an HGLOBAL
    // that is an HDROP; it stays valid until ReleaseStgMedium.
    unsafe {
        let hdrop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None).min(MAX_FILES);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            if len == 0 {
                continue;
            }
            let mut buf = vec![0u16; len + 1];
            let got = DragQueryFileW(hdrop, i, Some(&mut buf)) as usize;
            out.push(String::from_utf16_lossy(&buf[..got.min(len)]));
        }
        ReleaseStgMedium(&mut medium);
    }
    out
}

fn has_files(data: &IDataObject) -> bool {
    let format = hdrop_format();
    // SAFETY: a valid FORMATETC; nothing is transferred.
    unsafe { data.QueryGetData(&format) }.is_ok()
}

#[implement(IDropTarget)]
struct Target {
    window: WindowId,
    /// The drag in progress carries files.
    files: Cell<bool>,
}

impl Target {
    fn report(&self, pt: &POINTL) -> DROPEFFECT {
        push_event(Event {
            window: self.window,
            kind: EventKind::DragHover { x: pt.x, y: pt.y },
        });
        if self.files.get() && accepts(pt.x, pt.y) {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        self.files.set(data.as_ref().is_some_and(has_files));
        let e = self.report(pt);
        if !effect.is_null() {
            // SAFETY: OLE passes a valid in/out pointer.
            unsafe { *effect = e };
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let e = self.report(pt);
        if !effect.is_null() {
            // SAFETY: as above.
            unsafe { *effect = e };
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        push_event(Event {
            window: self.window,
            kind: EventKind::DragLeave,
        });
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let open = self.files.get() && accepts(pt.x, pt.y);
        let paths = if open {
            data.as_ref().map(files).unwrap_or_default()
        } else {
            Vec::new()
        };
        let e = if paths.is_empty() {
            DROPEFFECT_NONE
        } else {
            DROPEFFECT_COPY
        };
        if !effect.is_null() {
            // SAFETY: as above.
            unsafe { *effect = e };
        }
        push_event(Event {
            window: self.window,
            kind: EventKind::DragLeave,
        });
        if !paths.is_empty() {
            DROPPED.with(|d| {
                if let Ok(mut d) = d.try_borrow_mut() {
                    *d = paths;
                }
            });
            push_event(Event {
                window: self.window,
                kind: EventKind::FilesDropped { x: pt.x, y: pt.y },
            });
        }
        Ok(())
    }
}

/// The bar as a drop target. Revoked, and OLE released, on drop.
#[derive(Debug)]
pub struct DropTarget {
    hwnd: HWND,
    registered: bool,
    ole: bool,
}

impl DropTarget {
    /// Register `hwnd` (whose events carry `window`). Failure only means
    /// files cannot be dropped on the dock; it is logged, not fatal.
    pub fn register(hwnd: HWND, window: WindowId) -> DropTarget {
        // SAFETY: on the UI thread, which is a single-threaded apartment;
        // S_FALSE (already initialised) also needs the matching uninit.
        let ole = unsafe { OleInitialize(None) }.is_ok();
        let target: IDropTarget = Target {
            window,
            files: Cell::new(false),
        }
        .into();
        // SAFETY: our own live window; OLE keeps its own reference to the
        // target until RevokeDragDrop.
        let registered = ole && unsafe { RegisterDragDrop(hwnd, &target) }.is_ok();
        if !registered {
            tracing::warn!("dock is not a drop target; files cannot be dropped on it");
        }
        DropTarget {
            hwnd,
            registered,
            ole,
        }
    }
}

impl Drop for DropTarget {
    fn drop(&mut self) {
        // SAFETY: undoing exactly what `register` did, once, on its thread.
        unsafe {
            if self.registered {
                let _ = RevokeDragDrop(self.hwnd);
            }
            if self.ole {
                OleUninitialize();
            }
        }
    }
}
