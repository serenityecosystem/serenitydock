//! Which backdrop the running Windows build can actually draw.
//!
//! The user picks Mica, Acrylic, Glass or Solid. What we can deliver depends on
//! the OS:
//!
//! * Windows 11 (build 22000+): the composition host backdrop and the blurred
//!   wallpaper brush are available to desktop windows, so every mode is drawn
//!   by our own visual tree with smooth corners at any radius, and Glass gets
//!   an adjustable blur on top.
//! * Windows 10 1803 to 21H2: desktop windows cannot use those brushes. Blur
//!   comes from the DWM accent API, which covers the whole window rectangle, so
//!   rounded corners are cut with a window region (no anti-aliasing) and the
//!   blur strength is fixed.
//! * Transparency effects switched off in Windows settings, or anything older:
//!   solid tint only.

use crate::config::Backdrop;

pub const BUILD_WIN10_1803: u32 = 17134;
pub const BUILD_WIN11_21H2: u32 = 22000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effective {
    /// Blurred wallpaper brush (Windows 11).
    Mica,
    /// Host backdrop brush, the system acrylic source (Windows 11).
    Acrylic,
    /// Host backdrop plus our own Gaussian blur, strength in DIPs.
    Glass { blur_radius: f32 },
    /// Frosted glass for menus, the tray panel and the settings window: the
    /// DWM acrylic blur of whatever is behind, with DWM's rounded corners,
    /// like the Windows 11 menus (Windows 11).
    Frosted,
    /// DWM accent blur behind the whole window (Windows 10).
    LegacyAcrylic,
    /// Tint only.
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corners {
    /// Anti-aliased composition clip, any radius.
    Smooth,
    /// GDI window region; aliased edges.
    Region,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolved {
    pub effect: Effective,
    pub corners: Corners,
    /// True when the user's choice could not be honoured as asked.
    pub degraded: bool,
}

/// Map the `blur` setting (0–100) to a Gaussian radius. The curve is gentle at
/// the low end where small changes are most visible.
pub fn blur_radius(setting: f64) -> f32 {
    let t = if setting.is_finite() {
        (setting / 100.0).clamp(0.0, 1.0)
    } else {
        0.4
    };
    (t * t * 60.0 + t * 20.0) as f32
}

/// The look of popups (menus, the tray panel, the settings window): our
/// frosted glass where the system can draw it, otherwise the closest thing.
pub fn frosted(build: u32, transparency_enabled: bool) -> Resolved {
    match resolve(Backdrop::Acrylic, 0.0, build, transparency_enabled) {
        Resolved {
            effect: Effective::Acrylic,
            corners,
            degraded,
        } => Resolved {
            effect: Effective::Frosted,
            corners,
            degraded,
        },
        other => other,
    }
}

pub fn resolve(requested: Backdrop, blur_setting: f64, build: u32, transparency_enabled: bool) -> Resolved {
    let solid = |degraded| Resolved {
        effect: Effective::Solid,
        corners: Corners::Smooth,
        degraded,
    };

    if requested == Backdrop::Solid {
        return solid(false);
    }
    if !transparency_enabled || build < BUILD_WIN10_1803 {
        return solid(true);
    }
    if build < BUILD_WIN11_21H2 {
        return Resolved {
            effect: Effective::LegacyAcrylic,
            corners: Corners::Region,
            degraded: true,
        };
    }
    let effect = match requested {
        Backdrop::Mica => Effective::Mica,
        Backdrop::Acrylic => Effective::Acrylic,
        Backdrop::Glass => Effective::Glass {
            blur_radius: blur_radius(blur_setting),
        },
        Backdrop::Solid => Effective::Solid,
    };
    Resolved {
        effect,
        corners: Corners::Smooth,
        degraded: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popups_are_frosted_where_possible() {
        assert_eq!(frosted(26100, true).effect, Effective::Frosted);
        assert_eq!(frosted(19045, true).effect, Effective::LegacyAcrylic);
        assert_eq!(frosted(26100, false).effect, Effective::Solid);
    }

    const WIN10_22H2: u32 = 19045;
    const WIN11_24H2: u32 = 26100;

    #[test]
    fn windows_11_gets_every_mode() {
        for (req, expect) in [
            (Backdrop::Mica, Effective::Mica),
            (Backdrop::Acrylic, Effective::Acrylic),
            (Backdrop::Solid, Effective::Solid),
        ] {
            let r = resolve(req, 40.0, WIN11_24H2, true);
            assert_eq!(r.effect, expect);
            assert_eq!(r.corners, Corners::Smooth);
            assert!(!r.degraded);
        }
        assert!(matches!(
            resolve(Backdrop::Glass, 40.0, WIN11_24H2, true).effect,
            Effective::Glass { .. }
        ));
    }

    #[test]
    fn windows_10_falls_back_to_legacy_acrylic_with_region_corners() {
        for req in [Backdrop::Mica, Backdrop::Acrylic, Backdrop::Glass] {
            let r = resolve(req, 40.0, WIN10_22H2, true);
            assert_eq!(r.effect, Effective::LegacyAcrylic);
            assert_eq!(r.corners, Corners::Region);
            assert!(r.degraded);
        }
        assert_eq!(
            resolve(Backdrop::Solid, 40.0, WIN10_22H2, true).effect,
            Effective::Solid
        );
    }

    #[test]
    fn transparency_off_or_ancient_build_means_solid() {
        assert_eq!(
            resolve(Backdrop::Glass, 40.0, WIN11_24H2, false),
            solid_degraded()
        );
        assert_eq!(resolve(Backdrop::Acrylic, 40.0, 16299, true), solid_degraded());
    }

    fn solid_degraded() -> Resolved {
        Resolved {
            effect: Effective::Solid,
            corners: Corners::Smooth,
            degraded: true,
        }
    }

    #[test]
    fn blur_curve_is_monotonic_and_bounded() {
        let mut last = -1.0;
        for s in 0..=100 {
            let r = blur_radius(f64::from(s));
            assert!(r >= last, "not monotonic at {s}");
            last = r;
        }
        assert_eq!(blur_radius(0.0), 0.0);
        assert_eq!(blur_radius(100.0), 80.0);
        assert_eq!(blur_radius(1000.0), 80.0);
        assert!(blur_radius(f64::NAN) > 0.0);
    }
}
