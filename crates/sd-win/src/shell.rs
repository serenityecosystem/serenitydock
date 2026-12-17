//! Shell integration: Windows' own pins, shortcut resolution, launching and
//! icon extraction.

use std::path::{Path, PathBuf};

use sd_core::config::PinnedApp;
use sd_core::taskbar::{AppKey, ResolvedPin};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, IShellLinkW, SEE_MASK_NOASYNC, SHCreateItemFromParsingName, SHELLEXECUTEINFOW,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, ShellExecuteExW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Interface, PCWSTR};

use crate::wide;

/// Where Windows keeps the shortcuts of apps pinned to its taskbar.
fn windows_pins_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
}

/// The Windows taskbar's pinned shortcuts, oldest first (the order they were
/// pinned in, as far as file times tell).
pub fn windows_pins() -> Vec<PinnedApp> {
    let Some(dir) = windows_pins_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut links: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .map(|p| {
            (
                std::fs::metadata(&p)
                    .and_then(|m| m.created())
                    .unwrap_or(std::time::UNIX_EPOCH),
                p,
            )
        })
        .collect();
    links.sort();
    links
        .into_iter()
        .take(sd_core::config::MAX_PINNED)
        .map(|(_, p)| PinnedApp {
            name: p.file_stem().map(|s| s.to_string_lossy().into_owned()),
            target: p.to_string_lossy().into_owned(),
            args: None,
        })
        .collect()
}

/// What a `.lnk` points at: its executable and, for packaged or explicitly
/// identified apps, its AppUserModelID.
fn read_shortcut(path: &Path) -> Option<(Option<String>, Option<String>)> {
    let path_w = wide(&path.to_string_lossy());
    // SAFETY: COM is initialised (STA) on the UI thread; every interface is
    // released on drop; `path_w` outlives the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(path_w.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        let exe = link
            .GetPath(&mut buf, std::ptr::null_mut(), 0)
            .ok()
            .map(|()| String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)]))
            .filter(|s| !s.is_empty());
        let aumid = link
            .cast::<IPropertyStore>()
            .ok()
            .and_then(|store| crate::tasks::aumid_property(&store));
        Some((exe, aumid))
    }
}

/// Work out which running windows belong to a pin.
pub fn resolve_pin(pin: &PinnedApp) -> Option<ResolvedPin> {
    let target = pin.target.trim();
    let key = if let Some(aumid) = target
        .strip_prefix("shell:AppsFolder\\")
        .or_else(|| target.strip_prefix("shell:appsfolder\\"))
    {
        AppKey::new(Some(aumid), None)
    } else if target.to_ascii_lowercase().ends_with(".lnk") {
        let (exe, aumid) = read_shortcut(Path::new(target))?;
        AppKey::new(aumid.as_deref(), exe.as_deref())
    } else {
        AppKey::new(None, Some(target))
    }?;
    Some(ResolvedPin {
        pin: pin.clone(),
        key,
    })
}

/// Open `target` (a file, shortcut, executable or `shell:` URI) the way
/// Explorer would.
pub fn open(target: &str, args: Option<&str>) -> windows::core::Result<()> {
    let file = wide(target);
    let params = args.map(wide);
    let verb = wide("open");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: params.as_ref().map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: every string is NUL-terminated and outlives the call.
    unsafe { ShellExecuteExW(&mut info) }
}

/// Premultiplied BGRA pixels, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconPixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// The icon Explorer shows for `target`, at roughly `size` pixels.
pub fn icon(target: &str, size: i32) -> Option<IconPixels> {
    let path = wide(target);
    // SAFETY: COM objects are released on drop; each bitmap is deleted below.
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        // Icon only first; some apps (packaged ones, some shortcuts) only
        // answer when a thumbnail is allowed too.
        for flags in [SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK, SIIGBF_BIGGERSIZEOK] {
            if let Ok(bitmap) = factory.GetImage(SIZE { cx: size, cy: size }, flags) {
                let pixels = bitmap_pixels(bitmap);
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                if pixels.is_some() {
                    return pixels;
                }
            }
        }
        None
    }
}

/// Copy a 32-bit bitmap's pixels out and premultiply them.
///
/// # Safety
/// `bitmap` must be a valid HBITMAP; the caller keeps ownership.
unsafe fn bitmap_pixels(bitmap: HBITMAP) -> Option<IconPixels> {
    let mut info = BITMAP::default();
    // SAFETY: `info` is a correctly sized BITMAP for this object.
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        )
    };
    if got == 0 || info.bmWidth <= 0 || info.bmHeight <= 0 || info.bmWidth > 512 || info.bmHeight > 512 {
        return None;
    }
    let (w, h) = (info.bmWidth as u32, info.bmHeight as u32);
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            // Negative height asks for top-down rows.
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    // SAFETY: a memory DC for the copy, deleted below; `bgra` is exactly
    // w*h*4 bytes, matching the 32-bit top-down format requested.
    let rows = unsafe {
        let dc = CreateCompatibleDC(None);
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            h,
            Some(bgra.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        rows
    };
    if rows <= 0 {
        return None;
    }
    premultiply(&mut bgra);
    Some(IconPixels {
        width: w,
        height: h,
        bgra,
    })
}

/// Icons from the shell come with straight alpha; Direct2D wants it
/// premultiplied. An image with no alpha at all is treated as opaque.
fn premultiply(bgra: &mut [u8]) {
    if bgra.chunks_exact(4).all(|p| p[3] == 0) {
        for p in bgra.chunks_exact_mut(4) {
            p[3] = 255;
        }
        return;
    }
    for p in bgra.chunks_exact_mut(4) {
        let a = u16::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplies_and_handles_missing_alpha() {
        let mut px = vec![200, 100, 50, 128];
        premultiply(&mut px);
        assert_eq!(px, vec![100, 50, 25, 128]);
        let mut opaque = vec![1, 2, 3, 0, 4, 5, 6, 0];
        premultiply(&mut opaque);
        assert_eq!(opaque, vec![1, 2, 3, 255, 4, 5, 6, 255]);
    }

    #[test]
    fn reading_windows_pins_never_fails() {
        let pins = windows_pins();
        assert!(pins.len() <= sd_core::config::MAX_PINNED);
        assert!(
            pins.iter()
                .all(|p| p.target.to_ascii_lowercase().ends_with(".lnk"))
        );
    }

    #[test]
    fn shell_uri_pins_resolve_without_com() {
        let pin = PinnedApp {
            target: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
            ..Default::default()
        };
        let r = resolve_pin(&pin).unwrap();
        assert_eq!(
            r.key,
            AppKey::Aumid("microsoft.windowscalculator_8wekyb3d8bbwe!app".into())
        );
    }
}
