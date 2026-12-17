//! The app icon, built at run time from raw pixels compiled into the binary.
//!
//! The pixels are the project logo pre-scaled to a few sizes (see
//! `assets/icon-*.bgra`, 32-bit BGRA, straight alpha, top row first), so no
//! resource compiler is needed and every size is sharp.

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, HGDIOBJ, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DI_NORMAL, DestroyIcon, DrawIconEx, HICON, ICONINFO,
};

/// White mark (for dark taskbars) and dark mark (for light ones), per size.
const SIZES: [(u32, &[u8], &[u8]); 7] = [
    (
        16,
        include_bytes!("../assets/icon-16.bgra"),
        include_bytes!("../assets/icon-dark-16.bgra"),
    ),
    (
        20,
        include_bytes!("../assets/icon-20.bgra"),
        include_bytes!("../assets/icon-dark-20.bgra"),
    ),
    (
        24,
        include_bytes!("../assets/icon-24.bgra"),
        include_bytes!("../assets/icon-dark-24.bgra"),
    ),
    (
        32,
        include_bytes!("../assets/icon-32.bgra"),
        include_bytes!("../assets/icon-dark-32.bgra"),
    ),
    (
        40,
        include_bytes!("../assets/icon-40.bgra"),
        include_bytes!("../assets/icon-dark-40.bgra"),
    ),
    (
        48,
        include_bytes!("../assets/icon-48.bgra"),
        include_bytes!("../assets/icon-dark-48.bgra"),
    ),
    (
        64,
        include_bytes!("../assets/icon-64.bgra"),
        include_bytes!("../assets/icon-dark-64.bgra"),
    ),
];

/// The smallest prepared size that is at least `px`, or the largest.
fn pick(px: u32, dark_mark: bool) -> (u32, &'static [u8]) {
    let (n, white, dark) = SIZES
        .iter()
        .copied()
        .find(|(n, ..)| *n >= px)
        .unwrap_or(SIZES[SIZES.len() - 1]);
    (n, if dark_mark { dark } else { white })
}

/// The logo as premultiplied pixels, for drawing inside our own windows.
pub fn logo_pixels(px: u32, dark_mark: bool) -> crate::shell::IconPixels {
    let (n, bgra) = pick(px, dark_mark);
    let mut out = bgra.to_vec();
    for p in out.chunks_exact_mut(4) {
        let a = u16::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    crate::shell::IconPixels {
        width: n,
        height: n,
        bgra: out,
    }
}

/// Draw any icon at `size` pixels and return premultiplied BGRA.
///
/// The icon is drawn twice, on black and on white. Where both agree the
/// pixel is opaque; how far they differ is its transparency. That recovers
/// correct alpha for every kind of icon (32-bit with alpha, or old ones with
/// a 1-bit mask), and the black render already is the premultiplied colour.
pub fn hicon_pixels(icon: HICON, size: i32) -> Option<crate::shell::IconPixels> {
    let n = size.clamp(8, 256);
    let render = |fill: u8| -> Option<Vec<u8>> {
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: n,
                biHeight: -n,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: a memory DC and a DIB section of n*n*4 bytes, both freed
        // before returning; the bits pointer is only used while the section
        // exists, and GdiFlush makes sure drawing has finished.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let Ok(dib) = CreateDIBSection(Some(dc), &header, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let len = (n * n * 4) as usize;
            let out = if bits.is_null() {
                None
            } else {
                std::ptr::write_bytes(bits.cast::<u8>(), fill, len);
                let old = SelectObject(dc, HGDIOBJ(dib.0));
                let drawn = DrawIconEx(dc, 0, 0, icon, n, n, 0, None, DI_NORMAL).is_ok();
                let _ = GdiFlush();
                let copy = drawn.then(|| std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec());
                SelectObject(dc, old);
                copy
            };
            let _ = DeleteObject(HGDIOBJ(dib.0));
            let _ = DeleteDC(dc);
            out
        }
    };
    let black = render(0)?;
    let white = render(255)?;
    let mut bgra = black;
    for (p, w) in bgra.chunks_exact_mut(4).zip(white.chunks_exact(4)) {
        // Green is the most precise channel for this.
        let alpha = 255 - (w[1].saturating_sub(p[1]));
        p[3] = alpha;
        for c in &mut p[..3] {
            *c = (*c).min(alpha);
        }
    }
    if bgra.chunks_exact(4).all(|p| p[3] == 0) {
        return None;
    }
    Some(crate::shell::IconPixels {
        width: n as u32,
        height: n as u32,
        bgra,
    })
}

/// An icon handle, destroyed on drop.
#[derive(Debug)]
pub struct Icon(HICON);

impl Icon {
    /// The logo at roughly `px` pixels square: a dark mark for light
    /// taskbars, a white one for dark taskbars.
    pub fn app(px: u32, dark_mark: bool) -> Option<Icon> {
        let (n, bgra) = pick(px, dark_mark);
        if bgra.len() != (n * n * 4) as usize {
            return None;
        }
        let mask = vec![0u8; (n.div_ceil(16) * 2 * n) as usize];
        // SAFETY: both bitmaps get buffers of the size their dimensions need
        // (checked above for the colour plane; 1-bit rows padded to 16 bits
        // for the mask). CreateIconIndirect copies them, so they are deleted
        // right after, whatever the outcome.
        unsafe {
            let color = CreateBitmap(n as i32, n as i32, 1, 32, Some(bgra.as_ptr().cast()));
            let mask_bmp = CreateBitmap(n as i32, n as i32, 1, 1, Some(mask.as_ptr().cast()));
            if color.is_invalid() || mask_bmp.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(color.0));
                let _ = DeleteObject(HGDIOBJ(mask_bmp.0));
                return None;
            }
            let info = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: color,
            };
            let icon = CreateIconIndirect(&info);
            let _ = DeleteObject(HGDIOBJ(color.0));
            let _ = DeleteObject(HGDIOBJ(mask_bmp.0));
            icon.ok().map(Icon)
        }
    }

    pub fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: created by CreateIconIndirect and destroyed once.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// The icon a running window shows, at `size` pixels: what it answers to
/// `WM_GETICON`, else its class icon. For when the shell has no icon for the
/// program (or cannot read it right then). The handles belong to the
/// window, so they are only read, never destroyed. A hung or elevated
/// window that does not answer within 50 ms falls through to the class icon,
/// which needs no message.
pub fn window_icon(window: isize, size: i32) -> Option<crate::shell::IconPixels> {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, ICON_BIG, ICON_SMALL2, SMTO_ABORTIFHUNG, SMTO_BLOCK,
        SendMessageTimeoutW, WM_GETICON,
    };
    let h = HWND(window as *mut core::ffi::c_void);
    let ask = |which: u32| -> Option<HICON> {
        let mut out = 0usize;
        // SAFETY: a query message with a short timeout; `out` is a valid
        // out-pointer.
        let ok = unsafe {
            SendMessageTimeoutW(
                h,
                WM_GETICON,
                WPARAM(which as usize),
                LPARAM(96),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                50,
                Some(&mut out),
            )
        };
        (ok.0 != 0 && out != 0).then_some(HICON(out as *mut core::ffi::c_void))
    };
    let class = |which| -> Option<HICON> {
        // SAFETY: reading a class field of a window handle.
        let v = unsafe { GetClassLongPtrW(h, which) };
        (v != 0).then_some(HICON(v as *mut core::ffi::c_void))
    };
    let small_enough = size <= 20;
    let order: [Option<HICON>; 4] = if small_enough {
        [
            ask(ICON_SMALL2),
            class(GCLP_HICONSM),
            ask(ICON_BIG),
            class(GCLP_HICON),
        ]
    } else {
        [
            ask(ICON_BIG),
            class(GCLP_HICON),
            ask(ICON_SMALL2),
            class(GCLP_HICONSM),
        ]
    };
    order
        .into_iter()
        .flatten()
        .find_map(|icon| hicon_pixels(icon, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_has_the_right_byte_count_and_builds() {
        for (n, white, dark) in SIZES {
            assert_eq!(white.len(), (n * n * 4) as usize, "{n}px");
            assert_eq!(dark.len(), (n * n * 4) as usize, "{n}px");
            assert!(Icon::app(n, false).is_some(), "{n}px");
            assert!(Icon::app(n, true).is_some(), "{n}px");
        }
        // Our own icon read back through the generic path keeps its shape.
        let ours = Icon::app(32, false).unwrap();
        let px = hicon_pixels(ours.handle(), 32).unwrap();
        assert_eq!(px.bgra.len(), 32 * 32 * 4);
        assert!(px.bgra.chunks_exact(4).any(|p| p[3] == 255));
        assert!(px.bgra.chunks_exact(4).any(|p| p[3] == 0));
        assert_eq!(pick(17, false).0, 20);
        assert_eq!(pick(500, true).0, 64);
        let px = logo_pixels(40, false);
        assert_eq!(px.bgra.len(), (px.width * px.height * 4) as usize);
        // Premultiplied: no channel exceeds its alpha.
        assert!(
            px.bgra
                .chunks_exact(4)
                .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3])
        );
    }
}
