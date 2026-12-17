//! Windows.UI.Composition setup and the visual tree behind each window.
//!
//! One [`Composition`] per UI thread owns the dispatcher queue, the compositor
//! and the Direct2D device used to draw text and icons. Each window gets a
//! [`Surface`]:
//!
//! ```text
//! root (container, rounded clip)
//! ├── backdrop  sprite: wallpaper / host backdrop / blur effect brush
//! ├── tint      sprite: colour at the user's opacity
//! ├── content   sprite: Direct2D drawing surface
//! └── outline   shape:  1 px hairline along the rounded edge
//! ```
//!
//! Composition runs on the DWM thread: once the tree is set up, showing it
//! costs this process nothing until something changes.

use sd_core::backdrop::{Corners, Effective, Resolved};
use sd_core::style::Rgba;
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionColorBrush, CompositionDrawingSurface, CompositionGraphicsDevice,
    CompositionRoundedRectangleGeometry, CompositionSpriteShape, Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{HMODULE, HWND, POINT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::core::{HSTRING, Interface};
use windows_numerics::{Matrix3x2, Vector2};

use crate::{dwm, effect};

/// Backdrops DWM draws itself with its acrylic accent: the Windows 10 path,
/// and our frosted popups on Windows 11. DWM renders that blur for every
/// window, also ones that never become active (menus, the tray panel),
/// where composition's host backdrop stays black.
fn dwm_blurs(effect: Effective) -> bool {
    matches!(effect, Effective::LegacyAcrylic | Effective::Frosted)
}

/// Per-thread composition state.
#[derive(Debug)]

pub struct Composition {
    // Must outlive every composition object created on this thread.
    _queue: DispatcherQueueController,
    compositor: Compositor,
    graphics: CompositionGraphicsDevice,
    _d2d: ID2D1Device,
}

fn d3d_device(driver: D3D_DRIVER_TYPE) -> windows::core::Result<ID3D11Device> {
    let mut device = None;
    // SAFETY: out-pointer is valid; BGRA support is required for Direct2D
    // interop.
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    device.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_POINTER))
}

impl Composition {
    /// Must be called on the UI thread before any window gets a surface.
    pub fn new() -> windows::core::Result<Composition> {
        let options = DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        };
        // SAFETY: `options` is fully initialised. The queue also initialises
        // COM (STA) for this thread.
        let queue = unsafe { CreateDispatcherQueueController(options)? };
        let compositor = Compositor::new()?;

        // Hardware first; WARP keeps us running in VMs and remote sessions.
        let d3d = d3d_device(D3D_DRIVER_TYPE_HARDWARE).or_else(|e| {
            tracing::warn!(error = %e, "no hardware D3D11 device, using WARP");
            d3d_device(D3D_DRIVER_TYPE_WARP)
        })?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        // SAFETY: plain factory creation; no options.
        let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        // SAFETY: `dxgi` is a live device from above.
        let d2d = unsafe { factory.CreateDevice(&dxgi)? };
        let interop: ICompositorInterop = compositor.cast()?;
        // SAFETY: `d2d` is a valid Direct2D device.
        let graphics = unsafe { interop.CreateGraphicsDevice(&d2d)? };

        Ok(Composition {
            _queue: queue,
            compositor,
            graphics,
            _d2d: d2d,
        })
    }

    pub fn compositor(&self) -> &Compositor {
        &self.compositor
    }
}

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn ui_color(c: Rgba) -> Color {
    let [r, g, b, a] = c.to_u8();
    Color {
        A: a,
        R: r,
        G: g,
        B: b,
    }
}

/// The visual tree for one window.
#[derive(Debug)]
pub struct Surface {
    hwnd: HWND,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    backdrop: SpriteVisual,
    tint_brush: CompositionColorBrush,
    drawing: CompositionDrawingSurface,
    clip: CompositionRoundedRectangleGeometry,
    outline: CompositionRoundedRectangleGeometry,
    outline_shape: CompositionSpriteShape,
    size: (i32, i32),
    radius: f32,
    flush: Flush,
    applied: Option<Resolved>,
}

impl Surface {
    pub fn new(comp: &Composition, hwnd: HWND) -> windows::core::Result<Surface> {
        let c = comp.compositor.clone();
        let desktop: ICompositorDesktopInterop = c.cast()?;
        // SAFETY: `hwnd` is a live window owned by the caller, created on this
        // thread; the target is dropped before the window (see app shell).
        let target = unsafe { desktop.CreateDesktopWindowTarget(hwnd, false)? };

        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;

        let full = v2(1.0, 1.0);
        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetRelativeSizeAdjustment(full)?;
        let tint = c.CreateSpriteVisual()?;
        tint.SetRelativeSizeAdjustment(full)?;
        let tint_brush = c.CreateColorBrush()?;
        tint.SetBrush(&tint_brush)?;

        let drawing = comp.graphics.CreateDrawingSurface(
            Size {
                Width: 1.0,
                Height: 1.0,
            },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let surface_brush = c.CreateSurfaceBrush()?;
        surface_brush.SetSurface(&drawing)?;
        let content = c.CreateSpriteVisual()?;
        content.SetRelativeSizeAdjustment(full)?;
        content.SetBrush(&surface_brush)?;

        let clip = c.CreateRoundedRectangleGeometry()?;
        root.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;

        let outline = c.CreateRoundedRectangleGeometry()?;
        let outline_shape = c.CreateSpriteShapeWithGeometry(&outline)?;
        outline_shape.SetStrokeThickness(1.0)?;
        let outline_visual = c.CreateShapeVisual()?;
        outline_visual.SetRelativeSizeAdjustment(full)?;
        outline_visual.Shapes()?.Append(&outline_shape)?;

        let children = root.Children()?;
        children.InsertAtTop(&backdrop)?;
        children.InsertAtTop(&tint)?;
        children.InsertAtTop(&content)?;
        children.InsertAtTop(&outline_visual)?;

        dwm::set_system_corners(hwnd, false);

        Ok(Surface {
            hwnd,
            compositor: c,
            _target: target,
            root,
            backdrop,
            tint_brush,
            drawing,
            clip,
            outline,
            outline_shape,
            size: (0, 0),
            radius: 0.0,
            flush: Flush::None,
            applied: None,
        })
    }

    pub fn size(&self) -> (i32, i32) {
        self.size
    }

    /// Resize the tree to the window's new size (physical pixels). `flush`
    /// names the side that touches the screen edge: its corners stay square
    /// and it gets no outline, by extending the rounded shape past the
    /// window on that side.
    pub fn set_size(&mut self, w: i32, h: i32, radius: f32, flush: Flush) -> windows::core::Result<()> {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h) == self.size && radius == self.radius && flush == self.flush {
            return Ok(());
        }
        let (fw, fh) = (w as f32, h as f32);
        let extra = radius + 2.0;
        let (top, height) = match flush {
            Flush::None => (0.0, fh),
            Flush::Top => (-extra, fh + extra),
            Flush::Bottom => (0.0, fh + extra),
        };
        self.root.SetSize(v2(fw, fh))?;
        self.clip.SetOffset(v2(0.0, top))?;
        self.clip.SetSize(v2(fw, height))?;
        self.clip.SetCornerRadius(v2(radius, radius))?;
        // The hairline sits half a pixel inside so it is not clipped.
        self.outline.SetOffset(v2(0.5, top + 0.5))?;
        self.outline.SetSize(v2(fw - 1.0, height - 1.0))?;
        self.outline
            .SetCornerRadius(v2((radius - 0.5).max(0.0), (radius - 0.5).max(0.0)))?;

        if (w, h) != self.size {
            let interop: ICompositionDrawingSurfaceInterop = self.drawing.cast()?;
            // SAFETY: a positive size; the surface is ours.
            unsafe { interop.Resize(SIZE { cx: w, cy: h })? };
        }
        self.size = (w, h);
        self.radius = radius;
        self.flush = flush;
        if let Some(r) = self.applied
            && r.corners == Corners::Region
        {
            self.apply_region();
        }
        Ok(())
    }

    fn apply_region(&self) {
        let window = WindowRef(self.hwnd);
        window.set_round_region(self.size.0, self.size.1, self.radius.round() as i32, self.flush);
    }

    /// Apply the backdrop and colours. Cheap to call repeatedly: the brush is
    /// only rebuilt when the resolved backdrop changes.
    pub fn set_style(&mut self, resolved: Resolved, tint: Rgba, outline: Rgba) -> windows::core::Result<()> {
        if self.applied != Some(resolved) {
            self.rebuild_backdrop(resolved, tint)?;
            self.applied = Some(resolved);
        } else if dwm_blurs(resolved.effect) {
            dwm::set_legacy_acrylic(self.hwnd, Some(tint.to_abgr()));
        }
        // When DWM blurs, it draws the tint as part of its blur.
        let composition_tint = if dwm_blurs(resolved.effect) {
            tint.with_alpha(0.0)
        } else {
            tint
        };
        self.tint_brush.SetColor(ui_color(composition_tint))?;
        let stroke = self.compositor.CreateColorBrushWithColor(ui_color(outline))?;
        self.outline_shape.SetStrokeBrush(&stroke)?;
        Ok(())
    }

    fn rebuild_backdrop(&mut self, resolved: Resolved, tint: Rgba) -> windows::core::Result<()> {
        let c = &self.compositor;
        let host = matches!(resolved.effect, Effective::Acrylic | Effective::Glass { .. });
        if let Err(e) = dwm::use_host_backdrop(self.hwnd, host)
            && host
        {
            tracing::warn!(error = %e, "DWMWA_USE_HOSTBACKDROPBRUSH refused");
        }

        let brush: Option<CompositionBrush> = match resolved.effect {
            Effective::Mica => match c.TryCreateBlurredWallpaperBackdropBrush() {
                Ok(b) => Some(b.cast()?),
                Err(e) => {
                    tracing::warn!(error = %e, "wallpaper backdrop unavailable, using host backdrop");
                    dwm::use_host_backdrop(self.hwnd, true).ok();
                    Some(c.CreateHostBackdropBrush()?.cast()?)
                }
            },
            Effective::Acrylic => Some(c.CreateHostBackdropBrush()?.cast()?),
            Effective::Glass { blur_radius } => {
                let effect = effect::gaussian_blur(blur_radius)?;
                let factory = c.CreateEffectFactory(&effect)?;
                let brush = factory.CreateBrush()?;
                brush
                    .SetSourceParameter(&HSTRING::from(effect::SOURCE_NAME), &c.CreateHostBackdropBrush()?)?;
                Some(brush.cast()?)
            }
            // DWM draws these blurs itself, behind our visuals.
            Effective::LegacyAcrylic | Effective::Frosted | Effective::Solid => None,
        };
        match &brush {
            Some(b) => self.backdrop.SetBrush(b)?,
            None => self.backdrop.SetBrush(None::<&CompositionBrush>)?,
        }

        let dwm_blur = dwm_blurs(resolved.effect);
        dwm::set_legacy_acrylic(self.hwnd, dwm_blur.then(|| tint.to_abgr()));
        // Frosted popups: DWM rounds the window, and its blur with it.
        dwm::set_system_corners(self.hwnd, resolved.effect == Effective::Frosted);
        if resolved.corners == Corners::Region {
            self.apply_region();
        } else {
            WindowRef(self.hwnd).clear_region();
        }
        Ok(())
    }

    /// Redraw the content layer. `f` receives a device context already
    /// cleared to transparent, in physical pixels with the origin at the
    /// window's top-left corner, and the surface size.
    pub fn draw(&self, f: impl FnOnce(&ID2D1DeviceContext, (f32, f32))) -> windows::core::Result<()> {
        let interop: ICompositionDrawingSurfaceInterop = self.drawing.cast()?;
        let mut offset = POINT::default();
        // SAFETY: draws the whole surface; `offset` is a valid out-pointer.
        let dc: ID2D1DeviceContext = unsafe { interop.BeginDraw(None, &mut offset)? };
        // SAFETY: `dc` stays valid until EndDraw, which runs below whatever
        // `f` does (it cannot unwind across this frame: panics are denied by
        // lint and drawing errors are swallowed in `text::draw`).
        unsafe {
            dc.SetDpi(96.0, 96.0);
            dc.SetTransform(&Matrix3x2::translation(offset.x as f32, offset.y as f32));
            dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
        f(&dc, (self.size.0 as f32, self.size.1 as f32));
        // SAFETY: matches the BeginDraw above.
        unsafe { interop.EndDraw() }
    }
}

/// The side of a surface that touches the screen edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flush {
    None,
    Top,
    Bottom,
}

/// Region helpers that do not need the owning `Window` value.
struct WindowRef(HWND);

impl WindowRef {
    fn set_round_region(&self, w: i32, h: i32, radius: i32, flush: Flush) {
        use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, HGDIOBJ, SetWindowRgn};
        let d = (radius * 2).max(0);
        // SAFETY: the region is handed to the window (which then owns it) or
        // deleted here on failure.
        unsafe {
            let (top, bottom) = match flush {
                Flush::None => (0, h + 1),
                Flush::Top => (-d, h + 1),
                Flush::Bottom => (0, h + 1 + d),
            };
            let region = CreateRoundRectRgn(0, top, w + 1, bottom, d, d);
            if region.is_invalid() {
                return;
            }
            if SetWindowRgn(self.0, Some(region), true) == 0 {
                let _ = DeleteObject(HGDIOBJ(region.0));
            }
        }
    }

    fn clear_region(&self) {
        use windows::Win32::Graphics::Gdi::SetWindowRgn;
        // SAFETY: a NULL region removes any clip; the window is live.
        let _ = unsafe { SetWindowRgn(self.0, None, true) };
    }
}
