//! The tray area at the right end of the bar, and the panel behind its
//! chevron. Active only while the Windows taskbar is out of sight; the
//! protocol work happens in `sd_win::trayhost` and `sd_core::tray`.

use sd_core::i18n::Language;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use sd_core::backdrop::Resolved;
use sd_core::geometry::{Rect, px};
use sd_core::style::Palette;
use sd_core::tray::{self, Button, IconKey, Placement, TrayModel};
use sd_win::comp::{Composition, Flush};
use sd_win::gfx::{self, DeviceContext};
use sd_win::shell::IconPixels;
use sd_win::text::{self, TextFormat};
use sd_win::trayhost::{self, OwnedIcon, TrayHost};
use sd_win::window::{WindowClass, WindowId};
use sd_win::{OsResult, tasks};

use crate::shell::Pane;

/// Asking apps to re-register their icons at most this often.
const READD_SPACING: Duration = Duration::from_secs(120);
/// Two clicks on one icon closer than this are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(450);

/// An app's icon: our copy of its handle (kept so it can be redrawn at
/// another size, destroyed with this value) and the pixels drawn now.
pub struct TrayImage {
    icon: OwnedIcon,
    pixels: Rc<IconPixels>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayHit {
    Chevron,
    Icon(IconKey),
    /// Network, volume and battery: opens Windows' Quick Settings.
    System,
}

/// The panel with the icons that are not shown on the bar. Its pane (and
/// with it the window) goes away whenever the panel closes.
struct Overflow {
    // Dropped first: the hook goes before the window it guards.
    _watch: Option<sd_win::clickwatch::ClickWatch>,
    pane: Pane,
    cells: Vec<(IconKey, Rect)>,
    hover: Option<IconKey>,
    /// The panel and its chevron on screen: a press there keeps it open.
    keep: Vec<Rect>,
    /// An icon here was right-clicked. From then on the panel stays until a
    /// press lands somewhere else: the app's menu (which may appear late,
    /// may overlap the panel, or may not exist) never makes it close by the
    /// pointer leaving, whichever way the pointer moves.
    right_clicked: bool,
}

pub struct TrayArea {
    overflow: Option<Overflow>,
    host: Option<TrayHost>,
    model: TrayModel<TrayImage>,
    /// Executable per owner window, for Windows' "show on taskbar" choices.
    exe: HashMap<u32, String>,
    /// When each owner's process started, for a stable left-to-right order.
    started: HashMap<u32, Option<u64>>,
    /// Last time apps were asked to register their icons again.
    last_readd: Option<Instant>,
    promotions: Vec<(String, bool)>,
    /// Bar-relative rectangles, from the last layout.
    chevron: Option<Rect>,
    buttons: Vec<(IconKey, Rect)>,
    system: Option<Rect>,
    status: sd_win::system_status::Status,
    pub hover: Option<TrayHit>,
    last_click: Option<(IconKey, Instant)>,
    icon_px: i32,
    /// Windows' small taskbar buttons: tighter cells on the bar and panel.
    compact: bool,
}

impl TrayArea {
    pub fn new() -> TrayArea {
        TrayArea {
            overflow: None,
            host: None,
            model: TrayModel::default(),
            exe: HashMap::new(),
            promotions: Vec::new(),
            started: HashMap::new(),
            last_readd: None,
            chevron: None,
            buttons: Vec::new(),
            system: None,
            status: Default::default(),
            hover: None,
            last_click: None,
            icon_px: 16,
            compact: false,
        }
    }

    pub fn active(&self) -> bool {
        self.host.is_some()
    }

    pub fn overflow_id(&self) -> Option<WindowId> {
        self.overflow.as_ref().map(|o| o.pane.window.id())
    }

    /// Start or stop hosting. Returns true when that changed, so the caller
    /// can re-add its own tray icon to whichever host is now in charge.
    pub fn set_enabled(&mut self, on: bool) -> bool {
        match (on, self.host.is_some()) {
            (true, false) => match TrayHost::start() {
                Ok(host) => {
                    self.host = Some(host);
                    self.status = sd_win::system_status::read();
                    true
                }
                Err(e) => {
                    tracing::warn!(error = %e, "tray host could not start; tray area disabled");
                    false
                }
            },
            (false, true) => {
                self.overflow = None;
                self.model.clear();
                self.exe.clear();
                self.started.clear();
                self.buttons.clear();
                self.chevron = None;
                self.system = None;
                self.hover = None;
                // Dropping the host hands the tray back to Explorer.
                self.host = None;
                true
            }
            _ => false,
        }
    }

    /// Apply queued messages from the host.
    pub fn drain(&mut self) -> bool {
        let updates = trayhost::drain();
        if updates.is_empty() || self.host.is_none() {
            return false;
        }
        let size = self.icon_px;
        for u in updates {
            let image = u.icon.and_then(|icon| {
                let pixels = Rc::new(icon.pixels(size)?);
                Some(TrayImage { icon, pixels })
            });
            let key = u.notify.key();
            let new = self.model.get(key).is_none();
            let applied = self.model.apply(&u.notify, image);
            if new && applied == tray::Applied::Changed {
                // One line per icon, so a misplaced one can be identified.
                let id = match key {
                    IconKey::Guid(g) => tray::guid_text(&g),
                    IconKey::Window(_, uid) => format!("uid {uid}"),
                };
                let exe = tasks::exe_path(u.notify.hwnd as isize).unwrap_or_default();
                let exe = exe.rsplit(['\\', '/']).next().unwrap_or_default().to_owned();
                tracing::info!(%id, %exe, placement = ?tray::placement(key), "tray icon added");
            }
            if applied == tray::Applied::Full {
                tracing::warn!("tray icon limit reached; ignoring new icons");
            }
        }
        self.refresh_promotions();
        true
    }

    /// Follow Windows' small taskbar buttons. Returns true when it changed.
    pub fn set_compact(&mut self, compact: bool) -> bool {
        let changed = self.compact != compact;
        self.compact = compact;
        changed
    }

    /// Room around an icon in a bar cell and a panel cell, and the gap
    /// between panel cells, logical pixels.
    fn spacing(&self) -> (f64, f64, f64) {
        if self.compact {
            (8.0, 12.0, 2.0)
        } else {
            (12.0, 16.0, 4.0)
        }
    }

    /// Icon size changed (DPI or bar height): redraw every icon from its handle.
    pub fn set_icon_px(&mut self, size: i32) {
        if size == self.icon_px {
            return;
        }
        self.icon_px = size;
        for image in self.model.images_mut() {
            if let Some(img) = image.as_mut()
                && let Some(p) = img.icon.pixels(size)
            {
                img.pixels = Rc::new(p);
            }
        }
    }

    /// Drop icons of apps that are gone and re-read Windows' choices.
    pub fn housekeeping(&mut self) -> bool {
        let Some(host) = &self.host else { return false };
        // Explorer got in front of our host since the last check: icons
        // added in between went to Explorer alone. Take the lead back and
        // ask apps to register again (not more than once every 30 s).
        let lost_lead = !host.is_receiving();
        host.raise();
        // Never while the panel is open: apps answer by removing and adding
        // their icons, which would shuffle the panel under the pointer.
        if lost_lead
            && self.overflow.is_none()
            && self.last_readd.is_none_or(|t| t.elapsed() >= READD_SPACING)
        {
            tracing::info!("tray host was behind Explorer; asking apps to re-register their icons");
            self.last_readd = Some(Instant::now());
            trayhost::ask_apps_to_readd();
        }
        let status = sd_win::system_status::read();
        let status_changed = status != self.status;
        self.status = status;
        let removed = self.model.sweep(trayhost::owner_alive);
        self.exe.retain(|hwnd, _| trayhost::owner_alive(*hwnd));
        self.started.retain(|hwnd, _| trayhost::owner_alive(*hwnd));
        let promoted = self.refresh_promotions();
        removed > 0 || promoted || status_changed
    }

    /// Explorer moved its taskbar ahead of our host; take the lead again.
    pub fn raise(&self) {
        if let Some(h) = &self.host {
            h.raise();
        }
    }

    pub fn explorer_restarted(&self) {
        if let Some(h) = &self.host {
            h.explorer_restarted();
        }
    }

    fn refresh_promotions(&mut self) -> bool {
        self.promotions = sd_win::os::tray_promotions();
        let exe = &mut self.exe;
        let started = &mut self.started;
        for icon in self.model.icons() {
            exe.entry(icon.hwnd)
                .or_insert_with(|| tasks::exe_path(icon.hwnd as isize).unwrap_or_default());
            started
                .entry(icon.hwnd)
                .or_insert_with(|| tasks::process_start(icon.hwnd as isize));
        }
        let promotions = &self.promotions;
        let exe = &self.exe;
        // Without Windows 11's list there is nothing to go by: show all.
        self.model.promote(|icon| match tray::placement(icon.key) {
            Placement::Bar => true,
            Placement::Hidden => false,
            Placement::Normal => {
                promotions.is_empty()
                    || tray::is_promoted(exe.get(&icon.hwnd).map_or("", String::as_str), promotions)
            }
        })
    }

    /// Icons to draw anywhere: shown by their app and not one the dock
    /// already draws itself (volume, network, power), in a fixed order:
    /// the app opened earliest first, the newest last.
    fn visible(&self) -> Vec<&tray::TrayIcon<TrayImage>> {
        let mut order: Vec<(Option<u64>, IconKey)> = self
            .model
            .shown()
            .filter(|i| tray::placement(i.key) != Placement::Hidden)
            .map(|i| (self.started.get(&i.hwnd).copied().flatten(), i.key))
            .collect();
        tray::order_by_start(&mut order);
        order.iter().filter_map(|(_, k)| self.model.get(*k)).collect()
    }

    fn overflow_keys(&self) -> Vec<IconKey> {
        self.visible()
            .into_iter()
            .filter(|i| !i.promoted)
            .map(|i| i.key)
            .collect()
    }

    /// Lay the area out at the right end of a bar `w` × `h`. Returns the
    /// width it takes, so the app buttons stay clear of it.
    pub fn layout(&mut self, w: i32, h: i32, scale: f64) -> i32 {
        self.buttons.clear();
        self.chevron = None;
        self.system = None;
        if self.host.is_none() {
            return 0;
        }
        let cell = self.icon_px + px(self.spacing().0, scale);
        let pad = px(8.0, scale);
        let y = (h - cell) / 2;
        let mut x = w - pad;
        // Rightmost: the system button, one glyph slot each, like Windows.
        let glyphs = sd_win::system_status::glyphs(&self.status).len() as i32;
        let system_w = glyphs * (self.icon_px + px(6.0, scale)) + px(10.0, scale);
        x -= system_w;
        self.system = Some(Rect::new(x, y, system_w, cell));
        x -= px(4.0, scale);
        let promoted: Vec<IconKey> = self
            .visible()
            .into_iter()
            .filter(|i| i.promoted)
            .map(|i| i.key)
            .collect();
        for key in promoted.iter().rev() {
            x -= cell;
            self.buttons.push((*key, Rect::new(x, y, cell, cell)));
        }
        self.buttons.reverse();
        if !self.overflow_keys().is_empty() {
            x -= cell;
            self.chevron = Some(Rect::new(x, y, cell, cell));
        }
        if x == w - pad { 0 } else { w - x + pad }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<TrayHit> {
        if self.chevron.is_some_and(|r| r.contains(x, y)) {
            return Some(TrayHit::Chevron);
        }
        if self.system.is_some_and(|r| r.contains(x, y)) {
            return Some(TrayHit::System);
        }
        self.buttons
            .iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(k, _)| TrayHit::Icon(*k))
    }

    fn draw_icon(&self, dc: &DeviceContext, key: IconKey, r: Rect, hovered: bool, p: &Palette, scale: f32) {
        if hovered {
            gfx::fill_rounded(dc, r, 4.0 * scale, p.hover);
        }
        if let Some(img) = self.model.get(key).and_then(|i| i.image.as_ref()) {
            // Windows' own indicators (the microphone in use) are drawn the
            // size of the network and volume glyphs beside them, as Windows
            // does, not the size of an app icon.
            let side = if tray::placement(key) == Placement::Bar {
                (self.icon_px * 3 / 4).max(10)
            } else {
                self.icon_px
            };
            let icon = r.resized_around_center(side, side);
            gfx::draw_icon(dc, &img.pixels, icon, 1.0);
        }
    }

    /// Draw onto the bar.
    pub fn draw(&self, dc: &DeviceContext, p: &Palette, icon_font: &TextFormat, scale: f32) {
        if let Some(r) = self.chevron {
            let open = self.overflow.is_some();
            if open {
                gfx::fill_rounded(dc, r, 6.0 * scale, p.active);
            } else if self.hover == Some(TrayHit::Chevron) {
                gfx::fill_rounded(dc, r, 6.0 * scale, p.hover);
            }
            // A thin chevron: up when closed, down when the panel is open.
            let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
            let (dx, dy) = (4.5 * scale, 2.5 * scale);
            let dir = if open { 1.0 } else { -1.0 };
            let points = [
                (cx - dx, cy - dir * dy),
                (cx, cy + dir * dy),
                (cx + dx, cy - dir * dy),
            ];
            gfx::polyline(dc, &points, 1.6 * scale, p.text);
        }
        if let Some(r) = self.system {
            if self.hover == Some(TrayHit::System) {
                gfx::fill_rounded(dc, r, 6.0 * scale, p.hover);
            }
            let glyphs = sd_win::system_status::glyphs(&self.status);
            let slot = (r.w as f32 - 10.0 * scale) / glyphs.len().max(1) as f32;
            for (i, g) in glyphs.iter().enumerate() {
                let x = r.x as f32 + 5.0 * scale + i as f32 * slot;
                text::draw(
                    dc,
                    g,
                    icon_font,
                    [x, r.y as f32, x + slot, r.bottom() as f32],
                    p.text,
                );
            }
        }
        for (key, r) in &self.buttons {
            self.draw_icon(dc, *key, *r, self.hover == Some(TrayHit::Icon(*key)), p, scale);
        }
    }

    /// Send a click to the icon's app. `anchor` is the icon's centre on screen.
    pub fn click(&mut self, key: IconKey, right: bool, anchor: (i32, i32)) {
        let Some(icon) = self.model.get(key) else { return };
        let button = if right {
            Button::Right
        } else if self
            .last_click
            .is_some_and(|(k, t)| k == key && t.elapsed() < DOUBLE_CLICK)
        {
            Button::Double
        } else {
            Button::Left
        };
        self.last_click = (!right && button == Button::Left).then(|| (key, Instant::now()));
        let messages = tray::click_messages(icon.version, icon.uid, button, anchor.0, anchor.1);
        trayhost::click(icon.hwnd, icon.callback, &messages);
    }

    /// Let the app know the pointer is over its icon (some show a popup).
    pub fn hover(&self, key: IconKey, anchor: (i32, i32)) {
        if let Some(icon) = self.model.get(key) {
            let m = tray::hover_message(icon.version, icon.uid, anchor.0, anchor.1);
            trayhost::click(icon.hwnd, icon.callback, &[m]);
        }
    }

    /// Bar-relative rectangle of a shown icon.
    pub fn button_rect(&self, key: IconKey) -> Option<Rect> {
        self.buttons.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)
    }

    pub fn chevron_rect(&self) -> Option<Rect> {
        self.chevron
    }

    pub fn system_rect(&self) -> Option<Rect> {
        self.system
    }

    // ---- tooltips ----------------------------------------------------------

    /// What an icon's tooltip says: the app's own text (in the app's own
    /// language), else its program's name.
    pub fn tip_text(&self, key: IconKey) -> Option<String> {
        let icon = self.model.get(key)?;
        let program = self
            .exe
            .get(&icon.hwnd)
            .and_then(|p| std::path::Path::new(p).file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = sd_core::tooltip::app_text(&icon.tip, &program);
        (!text.is_empty()).then_some(text)
    }

    /// The network, volume and battery tooltip, one line each, in `lang`.
    pub fn system_tip(&self, lang: Language) -> String {
        use sd_core::i18n::tip;
        use sd_win::system_status::Network;
        let net = match self.status.network {
            Network::Wifi => tip::ONLINE_WIFI,
            Network::Ethernet => tip::ONLINE_ETHERNET,
            Network::Offline => tip::OFFLINE,
        };
        let mut lines = vec![format!("{}: {}", tip::NETWORK.get(lang), net.get(lang))];
        if let Some((level, muted)) = self.status.volume {
            let v = if muted {
                tip::MUTED.get(lang).to_owned()
            } else {
                format!("{}%", (level * 100.0).round() as i32)
            };
            lines.push(format!("{}: {v}", tip::VOLUME.get(lang)));
        }
        if let Some((charge, charging)) = self.status.battery {
            let extra = if charging {
                format!(" ({})", tip::CHARGING.get(lang))
            } else {
                String::new()
            };
            lines.push(format!("{}: {charge}%{extra}", tip::BATTERY.get(lang)));
        }
        lines.join("\n")
    }

    /// An icon's cell in the open panel, in screen pixels.
    pub fn overflow_cell_screen(&self, key: IconKey) -> Option<Rect> {
        let o = self.overflow.as_ref()?;
        let r = o.cells.iter().find(|(k, _)| *k == key)?.1;
        let origin = tasks::window_rect(o.pane.window.hwnd().0 as isize)?;
        Some(Rect::new(origin.x + r.x, origin.y + r.y, r.w, r.h))
    }

    pub fn overflow_is_open(&self) -> bool {
        self.overflow.is_some()
    }

    // ---- overflow panel ----------------------------------------------------

    pub fn close_overflow(&mut self) -> bool {
        self.overflow.take().is_some()
    }

    /// Open the panel above (or below) `chevron`, given in screen pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn open_overflow(
        &mut self,
        comp: &Composition,
        class: &Rc<WindowClass>,
        chevron: Rect,
        bar_at_bottom: bool,
        monitor: Rect,
        scale: f64,
        resolved: Resolved,
        palette: &Palette,
    ) -> OsResult<()> {
        self.refresh_promotions();
        let keys = self.overflow_keys();
        if keys.is_empty() {
            return Ok(());
        }
        // Like Windows: a near-square grid of 32 px cells, 4 px apart
        // (28 px, 2 px apart with small taskbar buttons).
        let (_, room, gap) = self.spacing();
        let cell = self.icon_px + px(room, scale);
        let gap = px(gap, scale);
        let pad = px(10.0, scale);
        let columns = tray::overflow_columns(keys.len());
        let cols = keys.len().min(columns) as i32;
        let rows = keys.len().div_ceil(columns) as i32;
        let span = |n: i32| n * cell + (n - 1).max(0) * gap;
        let (w, h) = (2 * pad + span(cols), 2 * pad + span(rows));
        let x = (chevron.x + chevron.w / 2 - w / 2).clamp(monitor.x, monitor.right() - w);
        let lift = px(8.0, scale);
        let y = if bar_at_bottom {
            chevron.y - lift - h
        } else {
            chevron.bottom() + lift
        };
        let cells = keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let (c, r) = ((i % columns) as i32, (i / columns) as i32);
                (
                    *k,
                    Rect::new(pad + c * (cell + gap), pad + r * (cell + gap), cell, cell),
                )
            })
            .collect();
        let mut pane = Pane::new(comp, class, "Serenity Dock tray")?;
        if let Err(e) = pane.surface.set_style(resolved, palette.tint, palette.outline) {
            tracing::warn!(error = %e, "tray panel backdrop failed");
        }
        let rect = Rect::new(x, y, w, h);
        pane.place(rect, 8.0 * scale, Flush::None);
        pane.window.show(true);
        // A press anywhere but the panel and its chevron closes it.
        let watch = sd_win::clickwatch::ClickWatch::start(vec![rect, chevron]);
        if watch.is_none() {
            tracing::warn!("click watch unavailable; the tray panel closes on leave only");
        }
        self.overflow = Some(Overflow {
            _watch: watch,
            pane,
            cells,
            hover: None,
            keep: vec![rect, chevron],
            right_clicked: false,
        });
        Ok(())
    }

    pub fn overflow_hit(&self, x: i32, y: i32) -> Option<IconKey> {
        let o = self.overflow.as_ref()?;
        o.cells.iter().find(|(_, r)| r.contains(x, y)).map(|(k, _)| *k)
    }

    /// Screen centre of an icon in the open panel.
    pub fn overflow_anchor(&self, key: IconKey) -> Option<(i32, i32)> {
        let o = self.overflow.as_ref()?;
        let r = o.cells.iter().find(|(k, _)| *k == key)?.1;
        let origin = tasks::window_rect(o.pane.window.hwnd().0 as isize)?;
        Some((origin.x + r.x + r.w / 2, origin.y + r.y + r.h / 2))
    }

    /// A click on an icon in the panel: after a right click the panel stays
    /// open until a press elsewhere, whatever the app does next.
    pub fn overflow_clicked(&mut self, right: bool) {
        if let Some(o) = self.overflow.as_mut() {
            o.right_clicked |= right;
        }
    }

    /// The pointer left the panel. Returns true when that closes it.
    pub fn overflow_left(&mut self) -> bool {
        let Some(o) = self.overflow.as_mut() else {
            return false;
        };
        o.pane.window.leave_delivered();
        !o.right_clicked
    }

    /// Whether a press at this screen point keeps the panel open (it is on
    /// the panel or its chevron). True when no panel is open.
    pub fn overflow_keeps(&self, x: i32, y: i32) -> bool {
        self.overflow
            .as_ref()
            .is_none_or(|o| o.keep.iter().any(|r| r.contains(x, y)))
    }

    pub fn overflow_hover(&mut self, key: Option<IconKey>) -> bool {
        match self.overflow.as_mut() {
            Some(o) if o.hover != key => {
                o.hover = key;
                true
            }
            _ => false,
        }
    }

    pub fn overflow_track_leave(&mut self) {
        if let Some(o) = self.overflow.as_mut() {
            o.pane.window.track_leave();
        }
    }

    pub fn draw_overflow(&self, p: &Palette, scale: f32) {
        let Some(o) = &self.overflow else { return };
        let _ = o.pane.surface.draw(|dc, _| {
            for (key, r) in &o.cells {
                self.draw_icon(dc, *key, *r, o.hover == Some(*key), p, scale);
            }
        });
    }
}
