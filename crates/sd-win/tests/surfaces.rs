//! Runtime checks for the composition layer on a real Windows desktop.
//!
//! These need DWM and a GPU (or WARP), so they are `#[ignore]`d in CI. Run
//! them on a development machine with:
//!
//! ```text
//! cargo test -p sd-win --test surfaces -- --ignored --test-threads=1
//! ```

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::rc::Rc;

use sd_core::backdrop;
use sd_core::config::{Appearance, Backdrop};
use sd_core::geometry::Rect;
use sd_core::style::Palette;
use sd_win::comp::{Composition, Flush, Surface};
use sd_win::text::{self, Align, Text};
use sd_win::window::{self, Window, WindowClass};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount,
};

fn counts() -> (u32, u32, u32) {
    // SAFETY: pseudo-handle for the current process; plain value out-param.
    unsafe {
        let process = GetCurrentProcess();
        let mut handles = 0u32;
        GetProcessHandleCount(process, &mut handles).unwrap();
        (
            handles,
            GetGuiResources(process, GR_GDIOBJECTS),
            GetGuiResources(process, GR_USEROBJECTS),
        )
    }
}

fn exercise(comp: &Composition, class: &Rc<WindowClass>, text: &Text) {
    let build = sd_win::os::build_number();
    let window = Window::create(class, "surface test").unwrap();
    let mut surface = Surface::new(comp, window.hwnd()).unwrap();
    window.set_bounds(Rect::new(40, 40, 320, 48));
    window.show(true);
    surface.set_size(320, 48, 12.0, Flush::Bottom).unwrap();
    let format = text.format(14.0, 600, Align::Center).unwrap();

    for mode in [
        Backdrop::Mica,
        Backdrop::Acrylic,
        Backdrop::Glass,
        Backdrop::Solid,
    ] {
        let appearance = Appearance {
            backdrop: mode,
            ..Appearance::default()
        };
        let palette = Palette::new(true, &appearance);
        let resolved = backdrop::resolve(mode, appearance.blur, build, true);
        surface
            .set_style(resolved, palette.tint, palette.outline)
            .unwrap();
        surface.set_size(360, 120, 16.0, Flush::Top).unwrap();
        surface
            .draw(|dc, (w, h)| text::draw(dc, "Serenity Dock 12:34", &format, [0.0, 0.0, w, h], palette.text))
            .unwrap();
        window::pump_pending();
    }
    drop(surface);
    drop(window);
    window::pump_pending();
}

#[test]
#[ignore = "needs an interactive Windows desktop"]
fn every_backdrop_mode_applies_and_draws() {
    let comp = Composition::new().expect("composition available");
    let class = Rc::new(WindowClass::register("SerenityDock.SurfaceTest").unwrap());
    let text = Text::new().unwrap();
    exercise(&comp, &class, &text);
}

#[test]
#[ignore = "needs an interactive Windows desktop"]
fn surfaces_do_not_leak_handles_or_gdi_objects() {
    let comp = Composition::new().expect("composition available");
    let class = Rc::new(WindowClass::register("SerenityDock.LeakTest").unwrap());
    let text = Text::new().unwrap();

    // Warm-up: first use loads DLLs and caches that legitimately stay.
    for _ in 0..3 {
        exercise(&comp, &class, &text);
    }
    let before = counts();
    for _ in 0..25 {
        exercise(&comp, &class, &text);
    }
    let after = counts();
    eprintln!("handles/gdi/user before {before:?} after {after:?}");
    assert!(
        after.0 <= before.0 + 16,
        "kernel handles grew: {before:?} -> {after:?}"
    );
    assert!(
        after.1 <= before.1 + 4,
        "GDI objects grew: {before:?} -> {after:?}"
    );
    assert!(
        after.2 <= before.2 + 4,
        "USER objects grew: {before:?} -> {after:?}"
    );
}
