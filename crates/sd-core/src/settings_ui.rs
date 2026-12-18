//! What the settings window shows and how a click changes [`Settings`].
//!
//! The window is drawn by the app; this module owns the pages, the controls
//! and their mapping to settings fields, the layout in physical pixels and
//! hit testing. All of it is plain data so it can be tested without a window.

use crate::config::{Alignment, Backdrop, Edge, Settings, Theme};
use crate::geometry::{Rect, px};
use crate::i18n::{Language, Tr, tr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Appearance,
    Taskbar,
    Notch,
    Sensors,
    General,
}

impl Page {
    pub const ALL: [Page; 5] = [
        Page::Appearance,
        Page::Taskbar,
        Page::Notch,
        Page::Sensors,
        Page::General,
    ];

    pub const fn title(self) -> Tr {
        match self {
            Page::Appearance => tr("Tampilan", "Appearance"),
            Page::Taskbar => tr("Taskbar", "Taskbar"),
            Page::Notch => tr("Notch", "Notch"),
            Page::Sensors => tr("Sensor", "Sensors"),
            Page::General => tr("Umum", "General"),
        }
    }

    pub fn controls(self) -> &'static [Control] {
        match self {
            Page::Appearance => &APPEARANCE,
            Page::Taskbar => &TASKBAR,
            Page::Notch => &NOTCH,
            Page::Sensors => &SENSORS,
            Page::General => &GENERAL,
        }
    }
}

/// Something a button asks the app to do outside the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    OpenConfigFile,
}

#[derive(Clone, Copy)]
pub enum Kind {
    Toggle {
        get: fn(&Settings) -> bool,
        set: fn(&mut Settings, bool),
    },
    Choice {
        options: &'static [Tr],
        get: fn(&Settings) -> usize,
        set: fn(&mut Settings, usize),
    },
    /// A value dragged along a track, snapped to `step`.
    Slider {
        get: fn(&Settings) -> f64,
        set: fn(&mut Settings, f64),
        min: f64,
        max: f64,
        step: f64,
        format: fn(f64) -> String,
    },
    Button {
        label: Tr,
        action: Action,
    },
}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kind::Toggle { .. } => f.write_str("Toggle"),
            Kind::Choice { options, .. } => write!(f, "Choice{options:?}"),
            Kind::Slider { min, max, step, .. } => write!(f, "Slider({min}..{max} by {step})"),
            Kind::Button { label, .. } => write!(f, "Button({})", label.en),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Control {
    pub label: Tr,
    /// One short line under the label; empty for none.
    pub hint: Tr,
    pub kind: Kind,
}

impl Kind {
    /// Text shown for the current value of a slider.
    pub fn display(&self, s: &Settings) -> String {
        match self {
            Kind::Slider { get, format, .. } => format(get(s)),
            _ => String::new(),
        }
    }
}

// ---- pages -------------------------------------------------------------------

const APPEARANCE: [Control; 5] = [
    Control {
        label: tr("Tema", "Theme"),
        hint: tr(
            "Sistem mengikuti mode terang atau gelap Windows",
            "System follows Windows' light or dark mode",
        ),
        kind: Kind::Choice {
            options: &[tr("Sistem", "System"), tr("Terang", "Light"), tr("Gelap", "Dark")],
            get: |s| match s.appearance.theme {
                Theme::System => 0,
                Theme::Light => 1,
                Theme::Dark => 2,
            },
            set: |s, i| {
                s.appearance.theme = match i {
                    1 => Theme::Light,
                    2 => Theme::Dark,
                    _ => Theme::System,
                }
            },
        },
    },
    Control {
        label: tr("Latar", "Background"),
        hint: tr("Mica butuh Windows 11", "Mica needs Windows 11"),
        kind: Kind::Choice {
            options: &[
                tr("Mica", "Mica"),
                tr("Acrylic", "Acrylic"),
                tr("Glass", "Glass"),
                tr("Solid", "Solid"),
            ],
            get: |s| match s.appearance.backdrop {
                Backdrop::Mica => 0,
                Backdrop::Acrylic => 1,
                Backdrop::Glass => 2,
                Backdrop::Solid => 3,
            },
            set: |s, i| {
                s.appearance.backdrop = match i {
                    0 => Backdrop::Mica,
                    2 => Backdrop::Glass,
                    3 => Backdrop::Solid,
                    _ => Backdrop::Acrylic,
                }
            },
        },
    },
    Control {
        label: tr("Opasitas", "Opacity"),
        hint: tr(
            "Kepekatan warna di atas efek latar",
            "How strong the colour is over the background effect",
        ),
        kind: Kind::Slider {
            get: |s| s.appearance.opacity,
            set: |s, v| s.appearance.opacity = v,
            min: 0.0,
            max: 1.0,
            step: 0.05,
            format: |v| format!("{:.0}%", v * 100.0),
        },
    },
    Control {
        label: tr("Blur", "Blur"),
        hint: tr("Hanya untuk latar Glass", "Only for the Glass background"),
        kind: Kind::Slider {
            get: |s| s.appearance.blur,
            set: |s, v| s.appearance.blur = v,
            min: 0.0,
            max: 100.0,
            step: 5.0,
            format: |v| format!("{v:.0}"),
        },
    },
    Control {
        label: tr("Sudut", "Corners"),
        hint: tr(
            "Kelengkungan sudut bar dan notch",
            "Roundness of the bar and notch corners",
        ),
        kind: Kind::Slider {
            get: |s| s.appearance.corner_radius,
            set: |s, v| s.appearance.corner_radius = v,
            min: 0.0,
            max: 24.0,
            step: 2.0,
            format: |v| format!("{v:.0} px"),
        },
    },
];

const TASKBAR: [Control; 3] = [
    Control {
        label: tr("Tampilkan bar", "Show bar"),
        hint: tr(
            "Kalau dimatikan, taskbar Windows kembali seperti semula",
            "When off, the Windows taskbar comes back as it was",
        ),
        kind: Kind::Toggle {
            get: |s| s.taskbar.enabled,
            set: |s, v| s.taskbar.enabled = v,
        },
    },
    Control {
        label: tr("Posisi", "Position"),
        hint: tr("", ""),
        kind: Kind::Choice {
            options: &[tr("Bawah", "Bottom"), tr("Atas", "Top")],
            get: |s| usize::from(s.taskbar.edge == Edge::Top),
            set: |s, i| s.taskbar.edge = if i == 1 { Edge::Top } else { Edge::Bottom },
        },
    },
    Control {
        label: tr("Perataan ikon", "Icon alignment"),
        hint: tr("", ""),
        kind: Kind::Choice {
            options: &[tr("Tengah", "Center"), tr("Kiri", "Left")],
            get: |s| usize::from(s.taskbar.alignment == Alignment::Start),
            set: |s, i| {
                s.taskbar.alignment = if i == 1 {
                    Alignment::Start
                } else {
                    Alignment::Center
                }
            },
        },
    },
];

const NOTCH: [Control; 3] = [
    Control {
        label: tr("Tampilkan notch", "Show notch"),
        hint: tr("", ""),
        kind: Kind::Toggle {
            get: |s| s.notch.enabled,
            set: |s, v| s.notch.enabled = v,
        },
    },
    Control {
        label: tr("Buka saat disorot", "Open on hover"),
        hint: tr(
            "Kalau mati, notch dibuka dengan klik atau ketuk",
            "When off, the notch opens with a click or tap",
        ),
        kind: Kind::Toggle {
            get: |s| s.notch.expand_on_hover,
            set: |s, v| s.notch.expand_on_hover = v,
        },
    },
    Control {
        label: tr("Indikator di notch", "Indicators in the notch"),
        hint: tr(
            "Bacaan sensor dan panel indikator; kini utamanya ada di mode mini",
            "Sensor rows and the indicator panel; readings now live mainly in mini mode",
        ),
        kind: Kind::Toggle {
            get: |s| s.notch.indicators,
            set: |s, v| s.notch.indicators = v,
        },
    },
];

/// Polling intervals offered in the window; the file accepts any value in range.
const INTERVALS: [u32; 4] = [500, 1000, 2000, 5000];

const SENSORS: [Control; 4] = [
    Control {
        label: tr("Interval baca", "Read interval"),
        hint: tr("Seberapa sering sensor dibaca", "How often sensors are read"),
        kind: Kind::Choice {
            options: &[
                tr("0,5 dtk", "0.5 s"),
                tr("1 dtk", "1 s"),
                tr("2 dtk", "2 s"),
                tr("5 dtk", "5 s"),
            ],
            get: |s| {
                let ms = s.sensors.interval_ms;
                (0..INTERVALS.len())
                    .min_by_key(|i| INTERVALS[*i].abs_diff(ms))
                    .unwrap_or(1)
            },
            set: |s, i| s.sensors.interval_ms = INTERVALS[i.min(INTERVALS.len() - 1)],
        },
    },
    Control {
        label: tr("Helper perangkat keras", "Hardware helper"),
        hint: tr(
            "Suhu CPU, kipas, dan daya. Berlaku setelah dijalankan ulang",
            "CPU temperature, fans and power. Takes effect after a restart",
        ),
        kind: Kind::Toggle {
            get: |s| s.sensors.use_hardware_helper,
            set: |s, v| s.sensors.use_hardware_helper = v,
        },
    },
    Control {
        label: tr("Mode mini", "Mini mode"),
        hint: tr(
            "Jendela kecil berisi CPU, GPU, RAM, jaringan, dan daya; geser ke mana saja",
            "A small window with CPU, GPU, RAM, network and power; drag it anywhere",
        ),
        kind: Kind::Toggle {
            get: |s| s.mini.enabled,
            set: |s, v| s.mini.enabled = v,
        },
    },
    Control {
        label: tr("Mode mini selalu di atas", "Mini mode always on top"),
        hint: tr(
            "Tetap terlihat di atas jendela lain",
            "Stays visible above other windows",
        ),
        kind: Kind::Toggle {
            get: |s| s.mini.always_on_top,
            set: |s, v| s.mini.always_on_top = v,
        },
    },
];

const GENERAL: [Control; 3] = [
    Control {
        label: tr("Bahasa", "Language"),
        hint: tr("Bahasa teks Serenity Dock", "Language of Serenity Dock's texts"),
        kind: Kind::Choice {
            options: &[tr("Indonesia", "Indonesia"), tr("English", "English")],
            get: |s| {
                Language::ALL
                    .iter()
                    .position(|l| *l == s.general.language)
                    .unwrap_or(0)
            },
            set: |s, i| s.general.language = Language::ALL[i.min(Language::ALL.len() - 1)],
        },
    },
    Control {
        label: tr("Mulai bersama Windows", "Start with Windows"),
        hint: tr(
            "Serenity Dock berjalan setiap kali kamu masuk ke Windows",
            "Serenity Dock runs every time you sign in to Windows",
        ),
        kind: Kind::Toggle {
            get: |s| s.general.start_with_windows,
            set: |s, v| s.general.start_with_windows = v,
        },
    },
    Control {
        label: tr("File pengaturan", "Settings file"),
        hint: tr(
            "config.toml, untuk opsi lanjutan seperti aplikasi tersemat",
            "config.toml, for advanced options such as pinned apps",
        ),
        kind: Kind::Button {
            label: tr("Buka", "Open"),
            action: Action::OpenConfigFile,
        },
    },
];

// ---- layout ------------------------------------------------------------------

/// Logical sizes of the window and its controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    pub width: f64,
    pub height: f64,
    pub caption: f64,
    pub sidebar: f64,
    pub nav_item: f64,
    pub row: f64,
    pub toggle: (f64, f64),
    pub option_h: f64,
    pub slider: f64,
    pub slider_value: f64,
    pub button: (f64, f64),
}

impl Sizes {
    /// Compact, close to the size of Windows' own small settings dialogs.
    pub const WINDOW: Sizes = Sizes {
        width: 660.0,
        height: 440.0,
        caption: 40.0,
        sidebar: 168.0,
        nav_item: 36.0,
        row: 52.0,
        toggle: (40.0, 20.0),
        option_h: 30.0,
        slider: 180.0,
        slider_value: 52.0,
        button: (84.0, 30.0),
    };

    /// Width of one segment of a choice with `n` options.
    fn option_w(n: usize) -> f64 {
        if n >= 4 { 74.0 } else { 92.0 }
    }
}

/// Where a control's parts are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parts {
    Toggle(Rect),
    Choice(Vec<Rect>),
    /// `track` is the draggable line (its full height is the target);
    /// `value` shows the number to its left.
    Slider {
        track: Rect,
        value: Rect,
    },
    Button(Rect),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowLayout {
    pub label: Rect,
    pub hint: Rect,
    pub parts: Parts,
}

/// The whole window for one page, in physical pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub size: (i32, i32),
    pub caption: Rect,
    pub minimize: Rect,
    pub close: Rect,
    pub nav: Vec<Rect>,
    pub title: Rect,
    pub rows: Vec<RowLayout>,
    /// The app logo, just above the version line.
    pub logo: Rect,
    pub footer: Rect,
}

/// What a point in the window is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Close,
    Minimize,
    Page(Page),
    Toggle(usize),
    Option(usize, usize),
    Slider(usize),
    Button(usize),
}

impl Layout {
    /// Rows for `page` starting at `top`; also returns the bottom of the last row.
    fn rows(
        page: Page,
        sizes: Sizes,
        scale: f64,
        content_x: i32,
        content_right: i32,
        top: i32,
    ) -> (Vec<RowLayout>, i32) {
        let p = |v: f64| px(v, scale);
        let label_h = p(20.0);
        let hint_h = p(17.0);
        let mut y = top;
        let rows = page
            .controls()
            .iter()
            .map(|c| {
                let has_hint = !c.hint.id.is_empty();
                // No hint, no hint box: an empty rect never overlaps anything.
                let hint_h = if has_hint { hint_h } else { 0 };
                let text_h = label_h + hint_h;
                match &c.kind {
                    // Segmented choices get their own line under the text, so
                    // a long hint never runs into them.
                    Kind::Choice { options, .. } => {
                        let ow = p(Sizes::option_w(options.len()));
                        let oh = p(sizes.option_h);
                        let gap = p(4.0);
                        let line = y + p(4.0) + text_h + p(6.0);
                        let rects: Vec<Rect> = (0..options.len() as i32)
                            .map(|k| Rect::new(content_x + k * (ow + gap), line, ow, oh))
                            .collect();
                        let row = RowLayout {
                            label: Rect::new(content_x, y + p(4.0), content_right - content_x, label_h),
                            hint: Rect::new(
                                content_x,
                                y + p(4.0) + label_h,
                                content_right - content_x,
                                hint_h,
                            ),
                            parts: Parts::Choice(rects),
                        };
                        y = line + oh + p(10.0);
                        row
                    }
                    kind => {
                        let row_h = p(sizes.row);
                        let mid = y + row_h / 2;
                        let right = content_right;
                        let parts = match kind {
                            Kind::Toggle { .. } => {
                                let (tw, th) = (p(sizes.toggle.0), p(sizes.toggle.1));
                                Parts::Toggle(Rect::new(right - tw, mid - th / 2, tw, th))
                            }
                            Kind::Slider { .. } => {
                                let tw = p(sizes.slider);
                                let th = p(28.0);
                                let track = Rect::new(right - tw, mid - th / 2, tw, th);
                                let vw = p(sizes.slider_value);
                                let value = Rect::new(track.x - p(8.0) - vw, mid - th / 2, vw, th);
                                Parts::Slider { track, value }
                            }
                            _ => {
                                let (bw, bh) = (p(sizes.button.0), p(sizes.button.1));
                                Parts::Button(Rect::new(right - bw, mid - bh / 2, bw, bh))
                            }
                        };
                        let left_of_control = match &parts {
                            Parts::Toggle(r) | Parts::Button(r) => r.x,
                            Parts::Slider { value, .. } => value.x,
                            Parts::Choice(_) => right,
                        };
                        let text_w = (left_of_control - p(16.0) - content_x).max(0);
                        let text_top = mid - text_h / 2;
                        let row = RowLayout {
                            label: Rect::new(content_x, text_top, text_w, label_h),
                            hint: Rect::new(content_x, text_top + label_h, text_w, hint_h),
                            parts,
                        };
                        y += row_h;
                        row
                    }
                }
            })
            .collect();
        (rows, y)
    }

    pub fn new(page: Page, sizes: Sizes, scale: f64) -> Layout {
        let p = |v: f64| px(v, scale);
        let margin = p(14.0);
        let w = p(sizes.width);
        let caption = Rect::new(0, 0, w, p(sizes.caption));
        let close = Rect::new(w - p(46.0), 0, p(46.0), caption.h);
        let minimize = Rect::new(close.x - close.w, 0, close.w, caption.h);
        let nav_top = caption.bottom() + p(6.0);
        let content_x = p(sizes.sidebar) + margin;
        let content_right = w - margin - p(8.0);
        let title = Rect::new(content_x, nav_top, content_right - content_x, p(30.0));
        let rows_top = title.bottom() + p(4.0);

        // One height for every page, so switching pages never resizes the window.
        let tallest = Page::ALL
            .iter()
            .map(|pg| Layout::rows(*pg, sizes, scale, content_x, content_right, rows_top).1)
            .max()
            .unwrap_or(rows_top);
        let h = p(sizes.height).max(tallest + p(44.0));

        let nav = Page::ALL
            .iter()
            .enumerate()
            .map(|(i, _)| {
                Rect::new(
                    p(10.0),
                    nav_top + i as i32 * (p(sizes.nav_item) + p(4.0)),
                    p(sizes.sidebar) - p(20.0),
                    p(sizes.nav_item),
                )
            })
            .collect();
        let footer = Rect::new(p(10.0), h - p(34.0), p(sizes.sidebar) - p(20.0), p(24.0));
        let logo_side = p(28.0);
        let logo = Rect::new(
            footer.x + p(4.0),
            footer.y - logo_side - p(4.0),
            logo_side,
            logo_side,
        );
        let (rows, _) = Layout::rows(page, sizes, scale, content_x, content_right, rows_top);

        Layout {
            size: (w, h),
            caption,
            minimize,
            close,
            nav,
            title,
            rows,
            logo,
            footer,
        }
    }

    /// Height from the top that drags the window.
    pub fn drag_height(&self) -> i32 {
        self.caption.h
    }

    /// Width at the right of the caption kept for its buttons.
    pub fn caption_buttons_width(&self) -> i32 {
        self.close.w + self.minimize.w
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if self.close.contains(x, y) {
            return Some(Hit::Close);
        }
        if self.minimize.contains(x, y) {
            return Some(Hit::Minimize);
        }
        if let Some(i) = self.nav.iter().position(|r| r.contains(x, y)) {
            return Some(Hit::Page(Page::ALL[i]));
        }
        for (i, row) in self.rows.iter().enumerate() {
            match &row.parts {
                Parts::Toggle(r) => {
                    // The label is part of the target, like most switches.
                    if r.contains(x, y) || row.label.contains(x, y) {
                        return Some(Hit::Toggle(i));
                    }
                }
                Parts::Choice(rects) => {
                    if let Some(k) = rects.iter().position(|r| r.contains(x, y)) {
                        return Some(Hit::Option(i, k));
                    }
                }
                Parts::Slider { track, .. } => {
                    // A little slack at the ends so the extremes are easy to reach.
                    if track.resized_around_center(track.w + 12, track.h).contains(x, y) {
                        return Some(Hit::Slider(i));
                    }
                }
                Parts::Button(r) => {
                    if r.contains(x, y) {
                        return Some(Hit::Button(i));
                    }
                }
            }
        }
        None
    }
}

/// The value of slider row `row` for a pointer at `x`: the position along
/// the track, snapped to the step and kept in range. `None` when the row is
/// not a slider.
pub fn slider_value(page: Page, layout: &Layout, row: usize, x: i32) -> Option<f64> {
    let Some(Kind::Slider { min, max, step, .. }) = page.controls().get(row).map(|c| c.kind) else {
        return None;
    };
    let Parts::Slider { track, .. } = layout.rows.get(row)?.parts else {
        return None;
    };
    let frac = (f64::from(x - track.x) / f64::from(track.w.max(1))).clamp(0.0, 1.0);
    let raw = min + frac * (max - min);
    let snapped = ((raw - min) / step).round() * step + min;
    Some((snapped.clamp(min, max) * 1000.0).round() / 1000.0)
}

/// Where the knob of a slider sits, 0..=1 along the track.
pub fn slider_fraction(kind: &Kind, settings: &Settings) -> f64 {
    match kind {
        Kind::Slider { get, min, max, .. } if max > min => {
            ((get(settings) - min) / (max - min)).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

/// Set slider `row` to `value`. `Changed` only when the value moved.
pub fn set_slider(page: Page, row: usize, value: f64, settings: &mut Settings) -> Outcome {
    match page.controls().get(row).map(|c| c.kind) {
        Some(Kind::Slider { get, set, .. }) if (get(settings) - value).abs() > 1e-9 => {
            set(settings, value);
            Outcome::Changed
        }
        _ => Outcome::Nothing,
    }
}

/// What a click did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// `settings` changed; apply and save.
    Changed,
    ShowPage(Page),
    Close,
    Minimize,
    Run(Action),
}

/// Apply a click on `hit` while `page` is shown.
pub fn apply(page: Page, hit: Hit, settings: &mut Settings) -> Outcome {
    let control = |i: usize| page.controls().get(i).map(|c| c.kind);
    match hit {
        Hit::Close => Outcome::Close,
        Hit::Minimize => Outcome::Minimize,
        Hit::Page(p) if p == page => Outcome::Nothing,
        Hit::Page(p) => Outcome::ShowPage(p),
        Hit::Toggle(i) => match control(i) {
            Some(Kind::Toggle { get, set }) => {
                let v = !get(settings);
                set(settings, v);
                Outcome::Changed
            }
            _ => Outcome::Nothing,
        },
        Hit::Option(i, k) => match control(i) {
            Some(Kind::Choice { options, get, set }) if k < options.len() && get(settings) != k => {
                set(settings, k);
                Outcome::Changed
            }
            _ => Outcome::Nothing,
        },
        // Sliders change while dragged, through `set_slider`.
        Hit::Slider(_) => Outcome::Nothing,
        Hit::Button(i) => match control(i) {
            Some(Kind::Button { action, .. }) => Outcome::Run(action),
            _ => Outcome::Nothing,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_round_trips() {
        for page in Page::ALL {
            for c in page.controls() {
                if let Kind::Choice { options, get, set } = c.kind {
                    for k in 0..options.len() {
                        let mut s = Settings::default();
                        set(&mut s, k);
                        assert_eq!(get(&s), k, "{} option {k}", c.label.en);
                        // Whatever the window sets, the file stays valid.
                        let before = s.clone();
                        assert!(s.sanitize().is_empty(), "{} option {k}", c.label.en);
                        assert_eq!(s, before);
                    }
                }
            }
        }
    }

    #[test]
    fn toggles_flip_and_flip_back() {
        for page in Page::ALL {
            for (i, c) in page.controls().iter().enumerate() {
                if let Kind::Toggle { get, .. } = c.kind {
                    let mut s = Settings::default();
                    let start = get(&s);
                    assert_eq!(apply(page, Hit::Toggle(i), &mut s), Outcome::Changed);
                    assert_eq!(get(&s), !start, "{}", c.label.en);
                    apply(page, Hit::Toggle(i), &mut s);
                    assert_eq!(get(&s), start);
                }
            }
        }
    }

    #[test]
    fn sliders_snap_and_stay_in_range() {
        for (sizes, scale) in [(Sizes::WINDOW, 1.0), (Sizes::WINDOW, 1.5)] {
            for page in Page::ALL {
                let l = Layout::new(page, sizes, scale);
                for (i, c) in page.controls().iter().enumerate() {
                    let Kind::Slider {
                        get, min, max, step, ..
                    } = c.kind
                    else {
                        continue;
                    };
                    let Parts::Slider { track, .. } = l.rows[i].parts else {
                        panic!("{} has no track", c.label.en)
                    };
                    // Far past either end clamps to the limits.
                    assert_eq!(slider_value(page, &l, i, track.x - 500), Some(min));
                    assert_eq!(slider_value(page, &l, i, track.right() + 500), Some(max));
                    let mut s = Settings::default();
                    for x in (track.x..=track.right()).step_by(7) {
                        let v = slider_value(page, &l, i, x).unwrap();
                        assert!((min..=max).contains(&v), "{} at {x}", c.label.en);
                        let on_grid = (v - min) / step;
                        assert!((on_grid - on_grid.round()).abs() < 1e-6, "{} {v}", c.label.en);
                        set_slider(page, i, v, &mut s);
                        assert_eq!(get(&s), v);
                        let before = s.clone();
                        assert!(s.sanitize().is_empty(), "{} {v}", c.label.en);
                        assert_eq!(s, before);
                    }
                    // Setting the same value again is not a change.
                    let v = get(&s);
                    assert_eq!(set_slider(page, i, v, &mut s), Outcome::Nothing);
                }
            }
        }
    }

    #[test]
    fn opacity_slider_reads_cleanly() {
        let mut s = Settings::default();
        assert_eq!(s.appearance.opacity, 0.45);
        assert_eq!(set_slider(Page::Appearance, 2, 0.5, &mut s), Outcome::Changed);
        assert_eq!(APPEARANCE[2].kind.display(&s), "50%");
        assert!((slider_fraction(&APPEARANCE[2].kind, &s) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn the_window_is_compact() {
        let l = Layout::new(Page::Appearance, Sizes::WINDOW, 1.0);
        assert!(l.size.0 <= 680 && l.size.1 <= 480, "{:?}", l.size);
    }

    #[test]
    fn interval_choice_picks_the_nearest_offer() {
        let mut s = Settings::default();
        let Kind::Choice { get, .. } = SENSORS[0].kind else {
            panic!()
        };
        s.sensors.interval_ms = 1200;
        assert_eq!(get(&s), 1);
        s.sensors.interval_ms = 4000;
        assert_eq!(get(&s), 3);
    }

    #[test]
    fn layouts_fit_and_every_control_can_be_hit() {
        for (sizes, scale) in [(Sizes::WINDOW, 1.0), (Sizes::WINDOW, 1.5), (Sizes::WINDOW, 1.25)] {
            for page in Page::ALL {
                let l = Layout::new(page, sizes, scale);
                let bounds = Rect::new(0, 0, l.size.0, l.size.1);
                let inside =
                    |r: &Rect| r.x >= 0 && r.y >= 0 && r.right() <= bounds.w && r.bottom() <= bounds.h;
                let mut previous_bottom = 0;
                for (i, row) in l.rows.iter().enumerate() {
                    assert!(row.label.w > 40, "{page:?} row {i} label squeezed at {scale}");
                    assert!(
                        row.label.y >= previous_bottom,
                        "{page:?} row {i} overlaps the row above"
                    );
                    let control_rects: Vec<Rect> = match &row.parts {
                        Parts::Toggle(r) | Parts::Button(r) => vec![*r],
                        Parts::Choice(rs) => rs.clone(),
                        Parts::Slider { track, value } => vec![*track, *value],
                    };
                    for c in &control_rects {
                        for t in [row.label, row.hint] {
                            let apart = t.right() <= c.x
                                || c.right() <= t.x
                                || t.bottom() <= c.y
                                || c.bottom() <= t.y;
                            assert!(
                                apart,
                                "{page:?} row {i}: text {t:?} under control {c:?} at {scale}"
                            );
                        }
                        assert!(c.right() <= l.size.0 && c.bottom() < l.footer.y.max(c.bottom()) + 1);
                        previous_bottom = previous_bottom.max(c.bottom());
                    }
                    previous_bottom = previous_bottom.max(row.hint.bottom());
                    assert!(row.label.bottom() < l.footer.y || row.label.x > l.footer.right());
                    let targets: Vec<(Rect, Hit)> = match &row.parts {
                        Parts::Toggle(r) => vec![(*r, Hit::Toggle(i))],
                        Parts::Choice(rs) => rs
                            .iter()
                            .enumerate()
                            .map(|(k, r)| (*r, Hit::Option(i, k)))
                            .collect(),
                        Parts::Slider { track, .. } => vec![(*track, Hit::Slider(i))],
                        Parts::Button(r) => vec![(*r, Hit::Button(i))],
                    };
                    for (r, hit) in targets {
                        assert!(inside(&r), "{page:?} {hit:?} outside at {scale}");
                        let c = r.resized_around_center(2, 2);
                        assert_eq!(l.hit(c.x, c.y), Some(hit), "{page:?} at {scale}");
                        // Compact, but still comfortable for a mouse.
                        assert!(r.h as f64 >= 20.0 * scale * 0.95, "{page:?} {hit:?} too small");
                    }
                }
                for (i, r) in l.nav.iter().enumerate() {
                    let c = r.resized_around_center(2, 2);
                    assert_eq!(l.hit(c.x, c.y), Some(Hit::Page(Page::ALL[i])));
                }
                let c = l.close.resized_around_center(2, 2);
                assert_eq!(l.hit(c.x, c.y), Some(Hit::Close));
                let m = l.minimize.resized_around_center(2, 2);
                assert_eq!(l.hit(m.x, m.y), Some(Hit::Minimize));
                assert!(l.minimize.right() <= l.close.x);
                let last_nav = l.nav.last().map_or(0, Rect::bottom);
                assert!(
                    l.logo.y > last_nav && l.logo.bottom() <= l.footer.y,
                    "{page:?} logo at {scale}"
                );
            }
        }
    }

    #[test]
    fn language_choice_switches_and_every_text_has_both() {
        let mut s = Settings::default();
        assert_eq!(apply(Page::General, Hit::Option(0, 1), &mut s), Outcome::Changed);
        assert_eq!(s.general.language, Language::En);
        assert_eq!(apply(Page::General, Hit::Option(0, 0), &mut s), Outcome::Changed);
        assert_eq!(s.general.language, Language::Id);
        for page in Page::ALL {
            assert!(!page.title().en.is_empty() && !page.title().id.is_empty());
            for c in page.controls() {
                assert!(!c.label.en.is_empty() && !c.label.id.is_empty());
                // A hint is either missing in both languages or present in both.
                assert_eq!(c.hint.id.is_empty(), c.hint.en.is_empty(), "{}", c.label.en);
                if let Kind::Choice { options, .. } = c.kind {
                    assert!(options.iter().all(|o| !o.id.is_empty() && !o.en.is_empty()));
                }
            }
        }
    }

    #[test]
    fn page_and_close_outcomes() {
        let mut s = Settings::default();
        assert_eq!(
            apply(Page::Notch, Hit::Page(Page::Notch), &mut s),
            Outcome::Nothing
        );
        assert_eq!(
            apply(Page::Notch, Hit::Page(Page::General), &mut s),
            Outcome::ShowPage(Page::General)
        );
        assert_eq!(apply(Page::Notch, Hit::Close, &mut s), Outcome::Close);
        assert_eq!(
            apply(Page::General, Hit::Button(2), &mut s),
            Outcome::Run(Action::OpenConfigFile)
        );
        // Picking the option that is already selected changes nothing.
        assert_eq!(apply(Page::Taskbar, Hit::Option(1, 0), &mut s), Outcome::Nothing);
        assert_eq!(s, Settings::default());
    }
}
