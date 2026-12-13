//! Colours and touch-aware sizes derived from the settings.

use crate::config::{Appearance, Settings, Theme, TouchMode};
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

/// Sizes that change between mouse and touch use, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub touch: bool,
    pub bar: BarLayout,
    pub icon: f64,
    /// Smallest edge of anything clickable.
    pub hit_target: f64,
    pub icon_gap: f64,
    pub notch_collapsed: (f64, f64),
    pub notch_expanded: (f64, f64),
    /// The indicator panel, the notch's largest stage.
    pub notch_panel: (f64, f64),
    pub notch_top_margin: f64,
}

/// Touch scaling. Microsoft's guidance puts comfortable touch targets at about
/// 40–48 epx; 44 is the floor we use.
const TOUCH_SCALE: f64 = 1.25;
const TOUCH_MIN_TARGET: f64 = 44.0;

impl Metrics {
    pub fn new(settings: &Settings, touch_detected: bool) -> Metrics {
        let touch = match settings.touch.mode {
            TouchMode::Always => true,
            TouchMode::Never => false,
            TouchMode::Auto => touch_detected,
        };
        let base_height = f64::from(settings.taskbar.height);
        if touch {
            let height = (base_height * TOUCH_SCALE).max(TOUCH_MIN_TARGET + 12.0);
            Metrics {
                touch,
                bar: BarLayout { height, margin: 8.0 },
                icon: 32.0,
                hit_target: TOUCH_MIN_TARGET.max(height - 12.0),
                icon_gap: 12.0,
                notch_collapsed: (220.0, 44.0),
                notch_expanded: (520.0, 228.0),
                notch_panel: PanelSizes::TOUCH.size(),
                notch_top_margin: 6.0,
            }
        } else {
            Metrics {
                touch,
                bar: BarLayout {
                    height: base_height,
                    margin: 8.0,
                },
                icon: (base_height * 0.5).round().clamp(16.0, 40.0),
                hit_target: (base_height - 8.0).max(24.0),
                icon_gap: 6.0,
                notch_collapsed: (180.0, 34.0),
                notch_expanded: (460.0, 192.0),
                notch_panel: PanelSizes::MOUSE.size(),
                notch_top_margin: 6.0,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn theme_resolution() {
        assert!(is_dark(Theme::System, true));
        assert!(!is_dark(Theme::System, false));
        assert!(is_dark(Theme::Dark, false));
        assert!(!is_dark(Theme::Light, true));
    }

    #[test]
    fn touch_mode_grows_targets() {
        let mut s = Settings::default();
        let mouse = Metrics::new(&s, true);
        assert!(mouse.touch, "auto + detected");
        s.touch.mode = TouchMode::Never;
        let mouse = Metrics::new(&s, true);
        s.touch.mode = TouchMode::Always;
        let touch = Metrics::new(&s, false);
        assert!(!mouse.touch && touch.touch);
        assert!(touch.bar.height > mouse.bar.height);
        assert!(touch.hit_target >= TOUCH_MIN_TARGET);
        assert!(touch.icon > mouse.icon);
        assert!(touch.icon_gap > mouse.icon_gap);
        assert!(touch.notch_collapsed.1 >= TOUCH_MIN_TARGET);
        for m in [touch, Metrics::new(&Settings::default(), false)] {
            assert!(m.notch_panel.0 > m.notch_expanded.0 && m.notch_panel.1 > m.notch_expanded.1);
        }
    }

    #[test]
    fn small_bar_still_has_usable_targets() {
        let mut s = Settings::default();
        s.taskbar.height = 32;
        s.touch.mode = TouchMode::Never;
        let m = Metrics::new(&s, false);
        assert!(m.hit_target >= 24.0);
        assert!(m.icon >= 16.0);
    }
}
