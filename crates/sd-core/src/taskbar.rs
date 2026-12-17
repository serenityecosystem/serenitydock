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
    if !w.visible || w.cloaked || w.title.trim().is_empty() {
        return false;
    }
    // Our own windows: only a real app window (the settings window) gets a
    // button, so it can be restored after minimizing. The bar, notch and
    // panels are tool windows and never do.
    if w.own_process {
        return w.app_window && !w.tool_window;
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

/// Every button in the order the user left them (`previous`, which the
/// user can change by dragging), pinned or not. Buttons not in `previous`
/// come after the rest, pins first: a newly opened app always appears at
/// the right end, like the Windows taskbar.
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

    let rank = |key: &AppKey| previous.iter().position(|k| k == key).unwrap_or(usize::MAX);
    // Stable: buttons with the same rank (all new ones) keep pins-then-apps.
    items.sort_by_key(|it| rank(&it.key));

    if let Some(fg) = foreground {
        for item in &mut items {
            item.active = item.windows.contains(&fg);
        }
    }
    items
}

/// Where a dragged button lands: the slot whose centre is nearest to `x`.
pub fn drop_slot(buttons: &[Rect], x: i32) -> Option<usize> {
    buttons
        .iter()
        .enumerate()
        .min_by_key(|(_, r)| (r.x + r.w / 2 - x).abs())
        .map(|(i, _)| i)
}

/// Move the button at `from` to `to`, shifting the ones between.
pub fn move_item<T>(items: &mut [T], from: usize, to: usize) {
    if from < items.len() && to < items.len() {
        if from < to {
            items[from..=to].rotate_left(1);
        } else {
            items[to..=from].rotate_right(1);
        }
    }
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
    px(layout.height, scale).max(1)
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
/// The bar fills the band's height (flush with the screen edge) and keeps
/// the side margins.
pub fn bar_in_band(band: Rect, layout: BarLayout, scale: f64) -> Rect {
    let m = px(layout.margin, scale).max(0);
    Rect::new(band.x + m, band.y, (band.w - 2 * m).max(1), band.h.max(1))
}

/// The band between the bottom of the work area and the bottom of the
/// monitor, when the work area stops short of it. Physical pixels.
pub fn band_from_work_area(monitor: Rect, work: Rect) -> Option<Rect> {
    let top = work.bottom();
    (top > monitor.y && top < monitor.bottom())
        .then(|| Rect::new(monitor.x, top, monitor.w, monitor.bottom() - top))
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
    right_reserved: i32,
    count: usize,
    m: ItemMetrics,
    align: Alignment,
) -> (Rect, Vec<Rect>) {
    let size = m.button.min(bar_h).max(1);
    let y = (bar_h - size) / 2;
    let step = size + m.gap;
    // The launcher leads the row, with a double gap before the first app.
    let lead = size + m.gap * 2;
    // Room up to the tray area at the right.
    let usable_right = (bar_w - right_reserved.max(0) - m.padding).max(0);
    let available = (usable_right - m.padding - lead).max(0);
    let fits = ((available + m.gap) / step.max(1)).max(0) as usize;
    let shown = count.min(fits);
    let row_w = (shown as i32 * step - m.gap).max(0);
    let group_w = if shown == 0 { size } else { lead + row_w };
    // Centred on the whole bar, like the Windows 11 taskbar, whatever the
    // tray takes. Only when the group would run into the tray does it move
    // left, just enough.
    let launcher_x = match align {
        Alignment::Start => m.padding,
        Alignment::Center => ((bar_w - group_w) / 2).min(usable_right - group_w).max(m.padding),
    };
    let launcher = Rect::new(launcher_x, y, size, size);
    let start = launcher.x + lead;
    let rects = (0..shown)
        .map(|i| Rect::new(start + i as i32 * step, y, size, size))
        .collect();
    (launcher, rects)
}

pub fn hit_test(rects: &[Rect], x: i32, y: i32) -> Option<usize> {
    rects.iter().position(|r| r.contains(x, y))
}

/// A window counts as fullscreen when it covers the whole monitor.
/// Shell overlays that cover the screen while open but are not apps: Start,
/// Search, Task View, Alt+Tab, the input switcher, the lock screen.
const OVERLAY_CLASSES: &[&str] = &[
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "Shell_InputSwitchTopLevelWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "LockScreenBackstopFrame",
];

/// A fullscreen app (game, video, presentation) covers the whole monitor.
/// A maximized window is not one: its frame pokes a few pixels past the
/// work area, which equals the monitor when no space is reserved, and
/// treating it as fullscreen made the bar vanish whenever a window was
/// maximized.
pub fn is_fullscreen(window: Rect, monitor: Rect, class: &str, maximized: bool) -> bool {
    if maximized
        || SHELL_CLASSES
            .iter()
            .chain(OVERLAY_CLASSES)
            .any(|c| class.eq_ignore_ascii_case(c))
    {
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

    #[test]
    fn band_follows_the_work_area_exactly() {
        let m = Rect::new(0, 0, 1920, 1080);
        assert_eq!(
            band_from_work_area(m, Rect::new(0, 0, 1920, 1032)),
            Some(Rect::new(0, 1032, 1920, 48))
        );
        // A full-height work area has no band.
        assert_eq!(band_from_work_area(m, m), None);
        let m2 = Rect::new(1920, -200, 2560, 1440);
        assert_eq!(
            band_from_work_area(m2, Rect::new(1920, -200, 2560, 1380)),
            Some(Rect::new(1920, 1180, 2560, 60))
        );
    }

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
        let ours = WindowFacts {
            own_process: true,
            class: "SerenityDock.Surface".into(),
            ..app("Pengaturan Serenity Dock")
        };
        assert!(!is_task_window(&ours), "bar and notch never get a button");
        assert!(
            is_task_window(&WindowFacts {
                app_window: true,
                ..ours
            }),
            "the settings window does"
        );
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
    fn the_users_order_wins_and_new_apps_go_right() {
        // The user dragged "c" (running) before pin "a".
        let previous = vec![key("c"), key("a"), key("b")];
        let items = build_items(
            &[pin("a"), pin("b")],
            &[win(1, "c"), win(2, "d")],
            None,
            &previous,
        );
        let keys: Vec<_> = items.iter().map(|i| i.key.clone()).collect();
        assert_eq!(keys, vec![key("c"), key("a"), key("b"), key("d")]);
    }

    #[test]
    fn dragging_moves_one_button() {
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, vec![2, 3, 1, 4]);
        move_item(&mut v, 3, 0);
        assert_eq!(v, vec![4, 2, 3, 1]);
        move_item(&mut v, 1, 9);
        assert_eq!(v, vec![4, 2, 3, 1]);
        let r = |x| Rect::new(x, 0, 40, 40);
        let buttons = [r(0), r(44), r(88)];
        assert_eq!(drop_slot(&buttons, 70), Some(1));
        assert_eq!(drop_slot(&buttons, 500), Some(2));
        assert_eq!(drop_slot(&buttons, -50), Some(0));
        assert_eq!(drop_slot(&[], 10), None);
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
        assert_eq!(t, 48);
        assert_eq!(
            proposed_band(monitor, Edge::Bottom, t),
            Rect::new(0, 1032, 1920, 48)
        );
        assert_eq!(proposed_band(monitor, Edge::Top, t), Rect::new(0, 0, 1920, 48));
        // The shell moved our band above a 48 px Windows taskbar.
        let granted = Rect::new(0, 984, 1920, 48);
        assert_eq!(bar_in_band(granted, layout, 1.0), Rect::new(8, 984, 1904, 48));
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
        // A tray of 300 px does not pull the group off the middle.
        let (launcher, rects) = layout_buttons(1000, 48, 300, 3, M, Alignment::Center);
        assert_eq!(rects.len(), 3);
        // Launcher and apps form one group centred on the whole bar.
        assert_eq!(rects[0].x, launcher.right() + 2 * M.gap);
        assert_eq!(rects[1].x - rects[0].right(), 4);
        assert!((launcher.x + rects[2].right() - 1000).abs() <= 1);
        // With no apps the launcher alone sits in the middle.
        let (alone, none) = layout_buttons(1000, 48, 300, 0, M, Alignment::Center);
        assert!(none.is_empty());
        assert_eq!(alone.x, (1000 - 40) / 2);
        // Opening one more app keeps the group centred (it grows both ways).
        let (l4, r4) = layout_buttons(1000, 48, 300, 4, M, Alignment::Center);
        assert!((l4.x + r4[3].right() - 1000).abs() <= 1);
        assert!(l4.x < launcher.x);
    }

    #[test]
    fn a_long_row_moves_left_only_as_far_as_the_tray_needs() {
        // 12 apps: 4 + 44 + 12 * 44 = 576 wide, centred would end at 788,
        // past the tray starting at 700 - 8.
        let (launcher, rects) = layout_buttons(1000, 48, 300, 12, M, Alignment::Center);
        let end = rects.last().unwrap().right();
        assert!(end <= 1000 - 300 - M.padding, "{end}");
        assert_eq!(end, 1000 - 300 - M.padding);
        assert!(launcher.x >= M.padding);
    }

    #[test]
    fn start_aligned_buttons_follow_the_launcher() {
        let (launcher, rects) = layout_buttons(1000, 48, 0, 2, M, Alignment::Start);
        assert_eq!(rects[0].x, launcher.right() + 8);
    }

    #[test]
    fn overflow_is_dropped_not_overlapped() {
        let (launcher, rects) = layout_buttons(300, 48, 0, 50, M, Alignment::Center);
        assert!(!rects.is_empty() && rects.len() < 50);
        assert!(rects.last().unwrap().right() <= 300 - M.padding);
        assert!(rects[0].x >= launcher.right());
        let (_, none) = layout_buttons(40, 48, 0, 5, M, Alignment::Center);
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
            "UnityWndClass",
            false
        ));
        assert!(is_fullscreen(Rect::new(-8, -8, 1936, 1096), monitor, "x", false));
        assert!(!is_fullscreen(Rect::new(0, 0, 1920, 1040), monitor, "x", false));
        assert!(
            !is_fullscreen(monitor, monitor, "WorkerW", false),
            "desktop is not a fullscreen app"
        );
        assert!(
            !is_fullscreen(Rect::new(-8, -8, 1936, 1096), monitor, "Chrome_WidgetWin_1", true),
            "a maximized window with no reserved space is not fullscreen"
        );
        assert!(
            !is_fullscreen(monitor, monitor, "Windows.UI.Core.CoreWindow", false),
            "Start and Search are not fullscreen apps"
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
