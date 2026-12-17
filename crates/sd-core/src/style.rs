//! Colours and sizes derived from the settings.

use crate::config::{Appearance, Theme};
use crate::geometry::BarLayout;
use crate::notch::PanelSizes;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn rgb8(r: u8, g: u8, b: u8) -> Rgba {
        Rgba {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba {
            a: if a.is_finite() { a.clamp(0.0, 1.0) } else { 1.0 },
            ..self
        }
    }

    /// 8-bit channels, rounded.
    pub fn to_u8(self) -> [u8; 4] {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [c(self.r), c(self.g), c(self.b), c(self.a)]
    }

    /// `0xAABBGGRR`, the layout the DWM accent API expects.
    pub fn to_abgr(self) -> u32 {
        let [r, g, b, a] = self.to_u8();
        u32::from(a) << 24 | u32::from(b) << 16 | u32::from(g) << 8 | u32::from(r)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Layer over the backdrop; alpha is the user's opacity.
    pub tint: Rgba,
    pub text: Rgba,
    pub text_dim: Rgba,
    /// Hairline around the shapes so they read against any wallpaper.
    pub outline: Rgba,
    /// Button background under the pointer.
    pub hover: Rgba,
    /// Button background of the app in front.
    pub active: Rgba,
    /// Running/active indicator.
    pub accent: Rgba,
}

impl Palette {
    pub fn new(dark: bool, appearance: &Appearance) -> Palette {
        let opacity = appearance.opacity as f32;
        if dark {
            Palette {
                tint: Rgba::rgb8(0x1C, 0x1D, 0x22).with_alpha(opacity),
                text: Rgba::rgb8(0xF2, 0xF3, 0xF5),
                text_dim: Rgba::rgb8(0xF2, 0xF3, 0xF5).with_alpha(0.62),
                outline: Rgba::rgb8(0xFF, 0xFF, 0xFF).with_alpha(0.10),
                hover: Rgba::rgb8(0xFF, 0xFF, 0xFF).with_alpha(0.08),
                active: Rgba::rgb8(0xFF, 0xFF, 0xFF).with_alpha(0.13),
                accent: Rgba::rgb8(0x8A, 0xC4, 0xFF),
            }
        } else {
            Palette {
                tint: Rgba::rgb8(0xF6, 0xF6, 0xF8).with_alpha(opacity),
                text: Rgba::rgb8(0x16, 0x17, 0x1A),
                text_dim: Rgba::rgb8(0x16, 0x17, 0x1A).with_alpha(0.60),
                outline: Rgba::rgb8(0x00, 0x00, 0x00).with_alpha(0.08),
                hover: Rgba::rgb8(0x00, 0x00, 0x00).with_alpha(0.06),
                active: Rgba::rgb8(0x00, 0x00, 0x00).with_alpha(0.10),
                accent: Rgba::rgb8(0x00, 0x5F, 0xB8),
            }
        }
    }
}

/// Resolve the theme setting against the system's app theme.
pub fn is_dark(theme: Theme, system_dark: bool) -> bool {
    match theme {
        Theme::System => system_dark,
        Theme::Dark => true,
        Theme::Light => false,
    }
}

/// Windows' own taskbar size choice, which the dock follows.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TaskbarSize {
    /// "Show smaller taskbar buttons".
    pub small_buttons: SmallButtons,
    /// Bar height in logical pixels from the older Small/Medium/Large
    /// setting, when Windows has one.
    pub height: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SmallButtons {
    Always,
    Never,
    /// Windows 11's default: small only when the apps no longer fit.
    #[default]
    WhenFull,
}

impl TaskbarSize {
    /// From the values under `Explorer\Advanced`: `IconSizePreference`
    /// (0 always, 1 never, 2 when full; current Windows 11) and `TaskbarSi`
    /// (0 small 32 px, 1 medium 48 px, 2 large 72 px; older builds).
    pub fn from_registry(icon_size_preference: Option<u32>, taskbar_si: Option<u32>) -> TaskbarSize {
        let small_buttons = match (icon_size_preference, taskbar_si) {
            (Some(0), _) => SmallButtons::Always,
            (Some(1), _) => SmallButtons::Never,
            (Some(_), _) => SmallButtons::WhenFull,
            // No newer choice: the old Small size means small buttons.
            (None, Some(0)) => SmallButtons::Always,
            (None, _) => SmallButtons::WhenFull,
        };
        let height = match taskbar_si {
            Some(0) => Some(32.0),
            Some(1) => Some(48.0),
            Some(2) => Some(72.0),
            _ => None,
        };
        TaskbarSize {
            small_buttons,
            height,
        }
    }
}

/// Sizes in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub bar: BarLayout,
    pub icon: f64,
    /// Smallest edge of anything clickable.
    pub hit_target: f64,
    pub icon_gap: f64,
    pub notch_collapsed: (f64, f64),
    pub notch_expanded: (f64, f64),
    /// The open notch without indicators: clock and date only.
    pub notch_clock: (f64, f64),
    /// The indicator panel, the notch's largest stage.
    pub notch_panel: (f64, f64),
}

impl Metrics {
    /// Sizes for a bar `height` logical pixels tall, with Windows' small
    /// taskbar buttons when `small`.
    pub fn new(height: f64, small: bool) -> Metrics {
        let (icon, hit_target, icon_gap) = if small {
            // Like Windows' small buttons: 16 px icons in 32 px buttons on
            // a 48 px bar; the bar itself keeps its height.
            let icon = (height / 3.0).round().clamp(16.0, 32.0);
            (icon, (icon + 16.0).min(height - 4.0).max(20.0), 4.0)
        } else {
            (
                (height * 0.5).round().clamp(16.0, 40.0),
                (height - 8.0).max(24.0),
                6.0,
            )
        };
        Metrics {
            bar: BarLayout { height, margin: 8.0 },
            icon,
            hit_target,
            icon_gap,
            notch_collapsed: (180.0, 34.0),
            notch_expanded: (520.0, 192.0),
            notch_clock: (300.0, 104.0),
            notch_panel: PanelSizes::DEFAULT.size(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;

    #[test]
    fn abgr_packing() {
        let c = Rgba {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        };
        assert_eq!(c.to_abgr(), 0x8000_00FF);
        assert_eq!(Rgba::rgb8(0x12, 0x34, 0x56).to_abgr(), 0xFF56_3412);
    }

    #[test]
    fn tint_alpha_follows_opacity() {
        let mut a = Appearance {
            opacity: 0.25,
            ..Appearance::default()
        };
        assert_eq!(Palette::new(true, &a).tint.a, 0.25);
        a.opacity = f64::NAN;
        assert_eq!(Palette::new(false, &a).tint.a, 1.0);
    }

    #[test]
    fn small_buttons_shrink_icons_not_the_bar() {
        let normal = Metrics::new(48.0, false);
        let small = Metrics::new(48.0, true);
        assert_eq!((normal.icon, normal.hit_target), (24.0, 40.0));
        assert_eq!((small.icon, small.hit_target), (16.0, 32.0));
        assert_eq!(small.bar.height, normal.bar.height);
        // Old Small taskbar: 32 px bar, still usable.
        let tiny = Metrics::new(32.0, true);
        assert!(tiny.icon >= 16.0 && tiny.hit_target <= 32.0 && tiny.hit_target >= 20.0);
    }

    #[test]
    fn windows_taskbar_size_is_read_like_windows() {
        let s = TaskbarSize::from_registry;
        assert_eq!(s(Some(0), None).small_buttons, SmallButtons::Always);
        assert_eq!(s(Some(1), Some(0)).small_buttons, SmallButtons::Never);
        assert_eq!(s(Some(2), None).small_buttons, SmallButtons::WhenFull);
        assert_eq!(
            s(None, Some(0)),
            TaskbarSize {
                small_buttons: SmallButtons::Always,
                height: Some(32.0)
            }
        );
        assert_eq!(s(None, Some(2)).height, Some(72.0));
        assert_eq!(s(None, None), TaskbarSize::default());
    }

    #[test]
    fn theme_resolution() {
        assert!(is_dark(Theme::System, true));
        assert!(!is_dark(Theme::System, false));
        assert!(is_dark(Theme::Dark, false));
        assert!(!is_dark(Theme::Light, true));
    }

    #[test]
    fn the_panel_is_the_largest_stage() {
        let m = Metrics::new(f64::from(Settings::default().taskbar.height), false);
        assert!(m.notch_panel.0 > m.notch_expanded.0 && m.notch_panel.1 > m.notch_expanded.1);
        assert!(m.notch_expanded.1 > m.notch_collapsed.1);
    }

    #[test]
    fn small_bar_still_has_usable_targets() {
        let m = Metrics::new(32.0, false);
        assert!(m.hit_target >= 24.0);
        assert!(m.icon >= 16.0);
    }
}
