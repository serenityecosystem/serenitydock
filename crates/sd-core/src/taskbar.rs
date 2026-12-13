//! Taskbar logic that does not need the OS: which windows belong on the bar,
//! how they group into apps, where each item is drawn, and the backup of the
//! Windows taskbar state.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::{Alignment, Edge, PinnedApp};
use crate::geometry::{BarLayout, Rect, px};

/// What the OS told us about one top-level window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowFacts {
    pub visible: bool,
    /// Hidden by DWM (other virtual desktop, suspended UWP frame).
    pub cloaked: bool,
    pub has_owner: bool,
    pub tool_window: bool,
    /// `WS_EX_APPWINDOW`: forces a taskbar button even for owned windows.
    pub app_window: bool,
    pub no_activate: bool,
    pub title: String,
    pub class: String,
    pub own_process: bool,
}

/// Classes that are part of the shell and never get a button.
const SHELL_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Progman",
    "WorkerW",
    "SerenityDock.Surface",
];

/// The rule Windows itself roughly follows for taskbar buttons.
pub fn is_task_window(w: &WindowFacts) -> bool {
    if !w.visible || w.cloaked || w.own_process || w.title.trim().is_empty() {
        return false;
    }
    if SHELL_CLASSES.iter().any(|c| w.class.eq_ignore_ascii_case(c)) {
        return false;
    }
    if w.app_window {
        return true;
    }
    !(w.tool_window || w.has_owner || w.no_activate)
}

/// Identity used to group windows and match them with pins. Packaged apps
/// and apps that set an explicit AppUserModelID group by that ID, everything
/// else by executable path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AppKey {
    Aumid(String),
    Path(String),
}

impl AppKey {
    pub fn new(aumid: Option<&str>, exe: Option<&str>) -> Option<AppKey> {
        if let Some(id) = aumid.map(str::trim).filter(|s| !s.is_empty()) {
            return Some(AppKey::Aumid(id.to_lowercase()));
        }
        exe.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|p| AppKey::Path(p.replace('/', "\\").to_lowercase()))
    }
}

/// A running window as the bar sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskWindow {
    pub hwnd: isize,
    pub key: AppKey,
    pub title: String,
    /// What to hand to the shell to start another instance: an executable
    /// path or `shell:AppsFolder\<AUMID>`, in its original letter case.
    pub launch: Option<String>,
}

/// A pin together with the identity it resolves to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPin {
    pub pin: PinnedApp,
    pub key: AppKey,
}

/// One button on the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskItem {
    pub key: AppKey,
    /// Index into the resolved pin list, if pinned.
    pub pin: Option<usize>,
    /// Windows in z-order, most recently active first.
    pub windows: Vec<isize>,
    pub title: String,
    pub launch: Option<String>,
    pub active: bool,
}

impl TaskItem {
    pub fn is_running(&self) -> bool {
        !self.windows.is_empty()
    }
}

/// Pins first, in pin order, then unpinned running apps. Running apps keep
/// their position from `previous` so buttons do not jump around when focus
/// changes; new apps go to the end.
pub fn build_items(
    pins: &[ResolvedPin],
    windows: &[TaskWindow],
    foreground: Option<isize>,
    previous: &[AppKey],
) -> Vec<TaskItem> {
    let mut items: Vec<TaskItem> = pins
        .iter()
        .enumerate()
        .map(|(i, p)| TaskItem {
            key: p.key.clone(),
            pin: Some(i),
            windows: Vec::new(),
            title: p.pin.name.clone().unwrap_or_default(),
            launch: Some(p.pin.target.clone()),
            active: false,
        })
        .collect();

    for w in windows {
        match items.iter_mut().find(|it| it.key == w.key) {
            Some(item) => {
                item.windows.push(w.hwnd);
                if item.launch.is_none() {
                    item.launch = w.launch.clone();
                }
                if item.title.is_empty() {
                    item.title = w.title.clone();
                }
            }
            None => items.push(TaskItem {
                key: w.key.clone(),
                pin: None,
                windows: vec![w.hwnd],
                title: w.title.clone(),
                launch: w.launch.clone(),
                active: false,
            }),
        }
    }

    let pinned = pins.len();
    let rank = |key: &AppKey| previous.iter().position(|k| k == key).unwrap_or(usize::MAX);
    items[pinned..].sort_by_key(|it| rank(&it.key));

    if let Some(fg) = foreground {
        for item in &mut items {
            item.active = item.windows.contains(&fg);
        }
    }
    items
}

/// What a click on a running item should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickAction {
    Launch,
    Activate(isize),
    Minimize(isize),
}

/// Not running: launch. Running but not in front: bring the most recent
/// window forward. In front with one window: minimize it. In front with
/// several: cycle to the next one.
pub fn click_action(item: &TaskItem, foreground: Option<isize>) -> ClickAction {
    let Some(&first) = item.windows.first() else {
        return ClickAction::Launch;
    };
    match foreground.and_then(|fg| item.windows.iter().position(|w| *w == fg)) {
        None => ClickAction::Activate(first),
        Some(_) if item.windows.len() == 1 => ClickAction::Minimize(first),
        Some(i) => ClickAction::Activate(item.windows[(i + 1) % item.windows.len()]),
    }
}

/// Space reserved at the screen edge: the bar plus its margins.
pub fn band_thickness(layout: BarLayout, scale: f64) -> i32 {
    px(layout.height + 2.0 * layout.margin, scale).max(1)
}

/// The band we ask the shell for, flush with the monitor edge.
pub fn proposed_band(monitor: Rect, edge: Edge, thickness: i32) -> Rect {
    match edge {
        Edge::Bottom => Rect::new(monitor.x, monitor.bottom() - thickness, monitor.w, thickness),
        Edge::Top => Rect::new(monitor.x, monitor.y, monitor.w, thickness),
    }
}

/// After `ABM_QUERYPOS` the shell may have moved the band (e.g. above a
/// visible Windows taskbar on the same edge). Keep the edge it settled on and
/// restore our thickness from there.
pub fn fit_band(queried: Rect, edge: Edge, thickness: i32) -> Rect {
    match edge {
        Edge::Bottom => Rect::new(queried.x, queried.bottom() - thickness, queried.w, thickness),
        Edge::Top => Rect::new(queried.x, queried.y, queried.w, thickness),
    }
}

/// The bar inside the band the shell granted, inset by the margin.
pub fn bar_in_band(band: Rect, layout: BarLayout, scale: f64) -> Rect {
    let m = px(layout.margin, scale).max(0);
    Rect::new(
        band.x + m,
        band.y + m,
        (band.w - 2 * m).max(1),
        (band.h - 2 * m).max(1),
    )
}

/// Sizes for laying out the buttons, physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemMetrics {
    pub button: i32,
    pub gap: i32,
    pub padding: i32,
}

/// Rectangles for the leading launcher button and `count` item buttons.
/// Centered layouts centre the whole row; start layouts begin after the
/// padding. Buttons that do not fit are dropped from the end.
pub fn layout_buttons(
    bar_w: i32,
    bar_h: i32,
    count: usize,
    m: ItemMetrics,
    align: Alignment,
) -> (Rect, Vec<Rect>) {
    let size = m.button.min(bar_h).max(1);
    let y = (bar_h - size) / 2;
    let step = size + m.gap;
    let launcher = Rect::new(m.padding, y, size, size);

    let first_free = launcher.right() + m.gap * 2;
    let available = (bar_w - m.padding - first_free).max(0);
    let fits = ((available + m.gap) / step.max(1)).max(0) as usize;
    let shown = count.min(fits);
    let row_w = (shown as i32 * step - m.gap).max(0);
    let start = match align {
        Alignment::Start => first_free,
        Alignment::Center => ((bar_w - row_w) / 2).max(first_free),
    };
    let rects = (0..shown)
        .map(|i| Rect::new(start + i as i32 * step, y, size, size))
        .collect();
    (launcher, rects)
}

pub fn hit_test(rects: &[Rect], x: i32, y: i32) -> Option<usize> {
    rects.iter().position(|r| r.contains(x, y))
}

/// A window counts as fullscreen when it covers the whole monitor.
pub fn is_fullscreen(window: Rect, monitor: Rect, class: &str) -> bool {
    if SHELL_CLASSES.iter().any(|c| class.eq_ignore_ascii_case(c)) {
        return false;
    }
    window.x <= monitor.x
        && window.y <= monitor.y
        && window.right() >= monitor.right()
        && window.bottom() >= monitor.bottom()
}

/// The Windows taskbar state from before we touched it. Written before the
/// first change and removed after a successful restore, so a file left on
/// disk means the previous run did not get to put things back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarBackup {
    /// `ABM_GETSTATE` result (auto-hide and always-on-top bits).
    pub appbar_state: u32,
}

pub const BACKUP_FILE: &str = "taskbar-backup.toml";

impl TaskbarBackup {
    pub fn read(path: &Path) -> Option<TaskbarBackup> {
        let text = std::fs::read_to_string(path).ok()?;
        toml::from_str(&text).ok()
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        crate::config::write_atomic(path, text.as_bytes())
    }

    pub fn remove(path: &Path) {
        let _ = std::fs::remove_file(path);
    }
}

/// The window handle of our AppBar, recorded so the next start can remove a
/// band left behind by a run that was killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppBarRecord {
    pub hwnd: i64,
}

pub const APPBAR_FILE: &str = "appbar.toml";

impl AppBarRecord {
    pub fn read(path: &Path) -> Option<AppBarRecord> {
        toml::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        crate::config::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(title: &str) -> WindowFacts {
        WindowFacts {
            visible: true,
            title: title.into(),
            class: "Chrome_WidgetWin_1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn task_window_rules() {
        assert!(is_task_window(&app("Docs")));
        assert!(!is_task_window(&WindowFacts {
            visible: false,
            ..app("x")
        }));
        assert!(!is_task_window(&WindowFacts {
            cloaked: true,
            ..app("x")
        }));
        assert!(!is_task_window(&app("   ")));
        assert!(!is_task_window(&WindowFacts {
            tool_window: true,
            ..app("x")
        }));
        assert!(!is_task_window(&WindowFacts {
            has_owner: true,
            ..app("dialog")
        }));
        assert!(is_task_window(&WindowFacts {
            has_owner: true,
            app_window: true,
            ..app("x")
        }));
        assert!(!is_task_window(&WindowFacts {
            class: "Shell_TrayWnd".into(),
            ..app("x")
        }));
        assert!(!is_task_window(&WindowFacts {
            own_process: true,
            ..app("x")
        }));
    }

    #[test]
    fn app_key_prefers_aumid_and_normalises_paths() {
        assert_eq!(
            AppKey::new(
                Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
                Some("C:\\x.exe")
            ),
            Some(AppKey::Aumid(
                "microsoft.windowsterminal_8wekyb3d8bbwe!app".into()
            ))
        );
        assert_eq!(
            AppKey::new(Some(" "), Some("C:/Apps/Tool.EXE")),
            Some(AppKey::Path("c:\\apps\\tool.exe".into()))
        );
        assert_eq!(AppKey::new(None, None), None);
    }

    fn key(p: &str) -> AppKey {
        AppKey::Path(p.into())
    }

    fn win(hwnd: isize, k: &str) -> TaskWindow {
        TaskWindow {
            hwnd,
            key: key(k),
            title: format!("w{hwnd}"),
            launch: Some(k.into()),
        }
    }

    fn pin(k: &str) -> ResolvedPin {
        ResolvedPin {
            pin: PinnedApp {
                target: k.into(),
                name: Some(k.to_uppercase()),
                args: None,
            },
            key: key(k),
        }
    }

    #[test]
    fn pins_come_first_and_absorb_their_windows() {
        let items = build_items(
            &[pin("a"), pin("b")],
            &[win(1, "c"), win(2, "a"), win(3, "a")],
            Some(3),
            &[],
        );
        let keys: Vec<_> = items.iter().map(|i| i.key.clone()).collect();
        assert_eq!(keys, vec![key("a"), key("b"), key("c")]);
        assert_eq!(items[0].windows, vec![2, 3]);
        assert!(items[0].active && !items[2].active);
        assert!(!items[1].is_running());
        assert_eq!(items[0].title, "A");
    }

    #[test]
    fn unpinned_order_is_stable() {
        let previous = vec![key("y"), key("x")];
        let items = build_items(&[], &[win(1, "x"), win(2, "y"), win(3, "z")], None, &previous);
        let keys: Vec<_> = items.iter().map(|i| i.key.clone()).collect();
        assert_eq!(keys, vec![key("y"), key("x"), key("z")]);
    }

    #[test]
    fn click_actions() {
        let item = |windows: Vec<isize>| TaskItem {
            key: key("a"),
            pin: None,
            windows,
            title: String::new(),
            launch: None,
            active: false,
        };
        assert_eq!(click_action(&item(vec![]), None), ClickAction::Launch);
        assert_eq!(click_action(&item(vec![5]), Some(9)), ClickAction::Activate(5));
        assert_eq!(click_action(&item(vec![5]), Some(5)), ClickAction::Minimize(5));
        assert_eq!(
            click_action(&item(vec![5, 6, 7]), Some(6)),
            ClickAction::Activate(7)
        );
        assert_eq!(
            click_action(&item(vec![5, 6, 7]), Some(7)),
            ClickAction::Activate(5)
        );
    }

    #[test]
    fn band_and_bar() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        let layout = BarLayout {
            height: 48.0,
            margin: 8.0,
        };
        let t = band_thickness(layout, 1.0);
        assert_eq!(t, 64);
        assert_eq!(
            proposed_band(monitor, Edge::Bottom, t),
            Rect::new(0, 1016, 1920, 64)
        );
        assert_eq!(proposed_band(monitor, Edge::Top, t), Rect::new(0, 0, 1920, 64));
        // The shell moved our band above a 48 px Windows taskbar.
        let granted = Rect::new(0, 968, 1920, 64);
        assert_eq!(bar_in_band(granted, layout, 1.0), Rect::new(8, 976, 1904, 48));
    }

    #[test]
    fn fitting_a_queried_band() {
        // Shell moved the bottom of our proposed band up to 1032 (taskbar below).
        let queried = Rect::from_ltrb(0, 1016, 1920, 1032);
        assert_eq!(fit_band(queried, Edge::Bottom, 64), Rect::new(0, 968, 1920, 64));
        let top = Rect::from_ltrb(0, 40, 1920, 104);
        assert_eq!(fit_band(top, Edge::Top, 64), Rect::new(0, 40, 1920, 64));
    }

    const M: ItemMetrics = ItemMetrics {
        button: 40,
        gap: 4,
        padding: 8,
    };

    #[test]
    fn centred_buttons() {
        let (launcher, rects) = layout_buttons(1000, 48, 3, M, Alignment::Center);
        assert_eq!(launcher, Rect::new(8, 4, 40, 40));
        assert_eq!(rects.len(), 3);
        let row = rects[2].right() - rects[0].x;
        assert_eq!(row, 3 * 40 + 2 * 4);
        assert_eq!(rects[0].x, (1000 - row) / 2);
        assert_eq!(rects[1].x - rects[0].right(), 4);
    }

    #[test]
    fn start_aligned_buttons_follow_the_launcher() {
        let (launcher, rects) = layout_buttons(1000, 48, 2, M, Alignment::Start);
        assert_eq!(rects[0].x, launcher.right() + 8);
    }

    #[test]
    fn overflow_is_dropped_not_overlapped() {
        let (launcher, rects) = layout_buttons(300, 48, 50, M, Alignment::Center);
        assert!(!rects.is_empty() && rects.len() < 50);
        assert!(rects.last().unwrap().right() <= 300 - M.padding);
        assert!(rects[0].x >= launcher.right());
        let (_, none) = layout_buttons(40, 48, 5, M, Alignment::Center);
        assert!(none.is_empty());
    }

    #[test]
    fn hit_testing() {
        let rects = [Rect::new(0, 0, 10, 10), Rect::new(20, 0, 10, 10)];
        assert_eq!(hit_test(&rects, 25, 5), Some(1));
        assert_eq!(hit_test(&rects, 15, 5), None);
    }

    #[test]
    fn fullscreen_detection() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        assert!(is_fullscreen(
            Rect::new(0, 0, 1920, 1080),
            monitor,
            "UnityWndClass"
        ));
        assert!(is_fullscreen(Rect::new(-8, -8, 1936, 1096), monitor, "x"));
        assert!(!is_fullscreen(Rect::new(0, 0, 1920, 1040), monitor, "x"));
        assert!(
            !is_fullscreen(monitor, monitor, "WorkerW"),
            "desktop is not a fullscreen app"
        );
    }

    #[test]
    fn backup_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(BACKUP_FILE);
        assert_eq!(TaskbarBackup::read(&path), None);
        let backup = TaskbarBackup { appbar_state: 2 };
        backup.write(&path).unwrap();
        assert_eq!(TaskbarBackup::read(&path), Some(backup));
        TaskbarBackup::remove(&path);
        assert!(!path.exists());
    }
}
