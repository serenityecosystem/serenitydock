//! Notification-area (tray) icons: the wire format apps use and the model of
//! what is shown.
//!
//! Apps call `Shell_NotifyIcon`, which sends `WM_COPYDATA` to the window of
//! class `Shell_TrayWnd`. With `dwData == 1` the payload is a
//! `SHELLTRAYDATA`: a signature, the `NIM_*` command and a
//! `NOTIFYICONDATAW` in its 32-bit layout (handles are 32 bits wide on the
//! wire, whatever the sender's bitness). Everything here is plain data so the
//! parser and the model are tested without Windows. Malformed input is an
//! error, never a panic.

/// `COPYDATASTRUCT::dwData` for tray messages.
pub const COPYDATA_TRAY: usize = 1;
const SIGNATURE: u32 = 0x3475_3423;

// NOTIFYICONDATAW, 32-bit layout, byte offsets.
const OFF_HWND: usize = 4;
const OFF_UID: usize = 8;
const OFF_FLAGS: usize = 12;
const OFF_CALLBACK: usize = 16;
const OFF_ICON: usize = 20;
const OFF_TIP: usize = 24;
const OFF_STATE: usize = 280;
const OFF_STATE_MASK: usize = 284;
const OFF_VERSION: usize = 800;
const OFF_GUID: usize = 936;
/// Size of the full structure (Vista and later).
pub const NID_SIZE: usize = 956;
/// Before Windows 2000 the tip held 64 characters, not 128.
const NID_V1_SIZE: usize = 152;

const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_STATE: u32 = 0x08;
const NIF_GUID: u32 = 0x20;
const NIF_SHOWTIP: u32 = 0x80;
const NIS_HIDDEN: u32 = 0x01;

/// Most icons kept. A misbehaving app adding icons in a loop must not grow
/// memory without bound.
pub const MAX_ICONS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Add,
    Modify,
    Delete,
    SetFocus,
    SetVersion,
}

/// One decoded `Shell_NotifyIcon` call. Optional fields are only `Some` when
/// the matching `NIF_*` flag was set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notify {
    pub command: Command,
    pub hwnd: u32,
    pub uid: u32,
    pub callback: Option<u32>,
    /// The sender's icon handle; valid system-wide, but only as long as the
    /// sender keeps it, so the host copies it straight away.
    pub icon: Option<u32>,
    pub tip: Option<String>,
    /// `Some(true)` when the app asked for the icon to be hidden.
    pub hidden: Option<bool>,
    pub guid: Option<[u8; 16]>,
    /// For `SetVersion`.
    pub version: u32,
    /// `NIF_SHOWTIP`: only meaningful to version-4 apps, so a sure sign of one.
    pub show_tip: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    TooShort,
    BadSignature,
    UnknownCommand(u32),
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn wide_at(b: &[u8], off: usize, max_chars: usize) -> String {
    let end = (off + max_chars * 2).min(b.len());
    let units: Vec<u16> = b
        .get(off..end)
        .unwrap_or_default()
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decode a `SHELLTRAYDATA` payload.
pub fn parse(payload: &[u8]) -> Result<Notify, ParseError> {
    let sig = u32_at(payload, 0).ok_or(ParseError::TooShort)?;
    if sig != SIGNATURE {
        return Err(ParseError::BadSignature);
    }
    let raw = u32_at(payload, 4).ok_or(ParseError::TooShort)?;
    let command = match raw {
        0 => Command::Add,
        1 => Command::Modify,
        2 => Command::Delete,
        3 => Command::SetFocus,
        4 => Command::SetVersion,
        other => return Err(ParseError::UnknownCommand(other)),
    };
    let nid = &payload[8..];
    // cbSize, hWnd and uID identify the icon; without them nothing is usable.
    let size = u32_at(nid, 0).ok_or(ParseError::TooShort)? as usize;
    let hwnd = u32_at(nid, OFF_HWND).ok_or(ParseError::TooShort)?;
    let uid = u32_at(nid, OFF_UID).ok_or(ParseError::TooShort)?;
    let flags = u32_at(nid, OFF_FLAGS).unwrap_or(0);
    // Never read past what the sender declared or what actually arrived.
    let usable = &nid[..size.clamp(OFF_FLAGS + 4, NID_SIZE).min(nid.len())];

    let field = |flag: u32, off: usize| {
        if flags & flag != 0 {
            u32_at(usable, off)
        } else {
            None
        }
    };
    let tip_chars = if size <= NID_V1_SIZE { 64 } else { 128 };
    let tip = (flags & NIF_TIP != 0 && usable.len() > OFF_TIP).then(|| wide_at(usable, OFF_TIP, tip_chars));
    let hidden = if flags & NIF_STATE != 0 {
        match (u32_at(usable, OFF_STATE), u32_at(usable, OFF_STATE_MASK)) {
            (Some(state), Some(mask)) if mask & NIS_HIDDEN != 0 => Some(state & NIS_HIDDEN != 0),
            _ => None,
        }
    } else {
        None
    };
    let guid = if flags & NIF_GUID != 0 {
        usable.get(OFF_GUID..OFF_GUID + 16).map(|g| {
            let mut out = [0u8; 16];
            out.copy_from_slice(g);
            out
        })
    } else {
        None
    };
    Ok(Notify {
        command,
        hwnd,
        uid,
        callback: field(NIF_MESSAGE, OFF_CALLBACK),
        icon: field(NIF_ICON, OFF_ICON),
        tip,
        hidden,
        guid,
        version: u32_at(usable, OFF_VERSION).unwrap_or(0),
        show_tip: flags & NIF_SHOWTIP != 0,
    })
}

/// Which icon a message is about: the GUID when the app uses one, otherwise
/// its window and id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IconKey {
    Guid([u8; 16]),
    Window(u32, u32),
}

impl Notify {
    pub fn key(&self) -> IconKey {
        match self.guid {
            Some(g) => IconKey::Guid(g),
            None => IconKey::Window(self.hwnd, self.uid),
        }
    }
}

/// One icon as the bar knows it. `I` is the drawable image (pixels on
/// Windows, anything in tests).
#[derive(Debug, Clone, PartialEq)]
pub struct TrayIcon<I> {
    pub key: IconKey,
    pub hwnd: u32,
    pub uid: u32,
    pub callback: u32,
    pub version: u32,
    pub tip: String,
    pub hidden: bool,
    pub image: Option<I>,
    /// Shown on the bar itself rather than behind the chevron.
    pub promoted: bool,
}

/// What [`TrayModel::apply`] did, so the host can answer the sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Changed,
    Unchanged,
    /// Modify, delete or set-version for an icon we do not know.
    Unknown,
    /// Add refused because the model is full.
    Full,
}

/// Versions set for icons not added yet (the order of an app's messages
/// is not guaranteed to survive the handover from Explorer). Bounded.
const MAX_PENDING_VERSIONS: usize = 64;

/// All icons, in the order apps added them.
#[derive(Debug, Clone, PartialEq)]
pub struct TrayModel<I> {
    icons: Vec<TrayIcon<I>>,
    pending_versions: Vec<(IconKey, u32)>,
}

impl<I> Default for TrayModel<I> {
    fn default() -> Self {
        TrayModel {
            icons: Vec::new(),
            pending_versions: Vec::new(),
        }
    }
}

impl<I> TrayModel<I> {
    pub fn icons(&self) -> &[TrayIcon<I>] {
        &self.icons
    }

    fn find(&self, key: IconKey) -> Option<usize> {
        self.icons.iter().position(|i| i.key == key)
    }

    /// Apply one message. `image` is the already-converted icon when the
    /// message carried one.
    pub fn apply(&mut self, n: &Notify, image: Option<I>) -> Applied {
        let key = n.key();
        match n.command {
            Command::Add | Command::Modify => {
                let index = match (self.find(key), n.command) {
                    (Some(i), _) => i,
                    // An app that already had its icon with Explorer often
                    // only sends "modify" when asked to re-add. With an
                    // image it is as good as an add; without, unknown.
                    (None, Command::Modify) if n.icon.is_none() => return Applied::Unknown,
                    (None, _) => {
                        if self.icons.len() >= MAX_ICONS {
                            return Applied::Full;
                        }
                        let version = self
                            .pending_versions
                            .iter()
                            .position(|(k, _)| *k == key)
                            .map_or(0, |i| self.pending_versions.swap_remove(i).1);
                        self.icons.push(TrayIcon {
                            key,
                            hwnd: n.hwnd,
                            uid: n.uid,
                            callback: 0,
                            version,
                            tip: String::new(),
                            hidden: false,
                            image: None,
                            promoted: false,
                        });
                        self.icons.len() - 1
                    }
                };
                let icon = &mut self.icons[index];
                // A GUID icon can move to another window; keep the latest.
                icon.hwnd = n.hwnd;
                icon.uid = n.uid;
                if let Some(cb) = n.callback {
                    icon.callback = cb;
                }
                if let Some(tip) = &n.tip {
                    icon.tip = tip.clone();
                }
                if let Some(h) = n.hidden {
                    icon.hidden = h;
                }
                if n.icon.is_some() {
                    icon.image = image;
                }
                if icon.version == 0 && n.show_tip {
                    icon.version = 4;
                }
                Applied::Changed
            }
            Command::Delete => match self.find(key) {
                Some(i) => {
                    self.icons.remove(i);
                    Applied::Changed
                }
                None => Applied::Unknown,
            },
            Command::SetVersion => match self.find(key) {
                Some(i) => {
                    self.icons[i].version = n.version;
                    Applied::Changed
                }
                None => {
                    // Remember it for when the icon arrives.
                    self.pending_versions.retain(|(k, _)| *k != key);
                    if self.pending_versions.len() >= MAX_PENDING_VERSIONS {
                        self.pending_versions.remove(0);
                    }
                    self.pending_versions.push((key, n.version));
                    Applied::Unknown
                }
            },
            Command::SetFocus => Applied::Unchanged,
        }
    }

    /// Drop icons whose window is gone (the app crashed or forgot to remove
    /// them). Returns how many were removed.
    pub fn sweep(&mut self, alive: impl Fn(u32) -> bool) -> usize {
        let before = self.icons.len();
        self.icons.retain(|i| alive(i.hwnd));
        before - self.icons.len()
    }

    /// Set `promoted` from a decision per icon (Windows' own "show on the
    /// taskbar" choice). Returns true when anything changed.
    pub fn promote(&mut self, decide: impl Fn(&TrayIcon<I>) -> bool) -> bool {
        let mut changed = false;
        for icon in &mut self.icons {
            let p = decide(icon);
            changed |= p != icon.promoted;
            icon.promoted = p;
        }
        changed
    }

    /// Icons that can be drawn: not hidden by the app and with an image.
    pub fn shown(&self) -> impl Iterator<Item = &TrayIcon<I>> {
        self.icons.iter().filter(|i| !i.hidden && i.image.is_some())
    }

    /// Every icon's image, to redraw them all at a new size.
    pub fn images_mut(&mut self) -> impl Iterator<Item = &mut Option<I>> {
        self.icons.iter_mut().map(|i| &mut i.image)
    }

    pub fn clear(&mut self) {
        self.icons.clear();
        self.pending_versions.clear();
    }

    pub fn get(&self, key: IconKey) -> Option<&TrayIcon<I>> {
        self.find(key).map(|i| &self.icons[i])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Double,
}

// Window messages sent to the app's callback.
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const NIN_SELECT: u32 = 0x0400;

/// The (wParam, lParam) pairs to post to an icon's callback message for a
/// click, in order, following the icon's `NOTIFYICON_VERSION`. `(x, y)` is
/// the screen point the app should anchor its menu or flyout to.
pub fn click_messages(version: u32, uid: u32, button: Button, x: i32, y: i32) -> Vec<(usize, isize)> {
    let mouse: &[u32] = match (button, version >= 3) {
        (Button::Left, true) => &[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT],
        (Button::Left, false) => &[WM_LBUTTONDOWN, WM_LBUTTONUP],
        (Button::Right, true) => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        (Button::Right, false) => &[WM_RBUTTONDOWN, WM_RBUTTONUP],
        (Button::Double, _) => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
    };
    mouse.iter().map(|m| encode(version, uid, *m, x, y)).collect()
}

/// A hover, so apps that show their own popup on hover can do so.
pub fn hover_message(version: u32, uid: u32, x: i32, y: i32) -> (usize, isize) {
    encode(version, uid, WM_MOUSEMOVE, x, y)
}

fn encode(version: u32, uid: u32, msg: u32, x: i32, y: i32) -> (usize, isize) {
    if version >= 4 {
        // wParam: anchor point; lParam: low word message, high word id.
        let wparam = (x as u16 as usize) | ((y as u16 as usize) << 16);
        let lparam = (msg & 0xFFFF) as isize | (((uid & 0xFFFF) as isize) << 16);
        (wparam, lparam)
    } else {
        (uid as usize, msg as isize)
    }
}

/// Windows remembers per app whether its icon is shown on the taskbar. On
/// Windows 11 that is a list of (executable path, promoted) entries in the
/// Put icons in a fixed order: the app opened earliest first, the newest
/// last (right). `started` is when the owning process started; icons whose
/// start time cannot be read go after the rest. The key breaks ties, so the
/// order never changes between refreshes, re-adds or relayouts.
pub fn order_by_start(icons: &mut [(Option<u64>, IconKey)]) {
    icons.sort_by_key(|(started, key)| (started.unwrap_or(u64::MAX), *key));
}

/// Columns of the hidden-icons panel: a near-square grid, as Windows lays
/// it out (4 icons in 2 × 2, 9 in 3 × 3, 10 in 4 columns).
pub fn overflow_columns(count: usize) -> usize {
    let mut c = 1;
    while c * c < count {
        c += 1;
    }
    c
}

/// Where an icon belongs, apart from the user's own choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Windows' own clock, volume, network, power and notification icons:
    /// the dock draws those itself, so they are not shown twice.
    Hidden,
    /// Windows' other system indicators (such as "microphone in use"):
    /// on the bar, never behind the chevron, as Windows shows them.
    Bar,
    /// Any app: on the bar or in the panel as Windows decides.
    Normal,
}

/// Windows' system icons share one GUID family,
/// `7820AE7x-23E3-4229-82C1-E41CB67D5B9C`; the last byte of the first group
/// tells them apart (72 clock, 73 volume, 74 network, 75 power, 76 action
/// centre). Raw bytes as `NOTIFYICONDATA` stores them (first group little-endian).
const SYSTEM_FAMILY_TAIL: [u8; 15] = [
    0xAE, 0x20, 0x78, 0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C,
];

pub fn placement(key: IconKey) -> Placement {
    match key {
        IconKey::Guid(g) if g[1..] == SYSTEM_FAMILY_TAIL => match g[0] {
            0x72..=0x76 => Placement::Hidden,
            _ => Placement::Bar,
        },
        _ => Placement::Normal,
    }
}

/// A GUID key in its usual text form, for the log.
pub fn guid_text(g: &[u8; 16]) -> String {
    format!(
        "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        g[3], g[2], g[1], g[0], g[5], g[4], g[7], g[6], g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15]
    )
}

/// registry; this matches an icon's executable against it by file name,
/// which is how the paths there differ least (they may start with a
/// known-folder GUID instead of a drive).
pub fn is_promoted(exe: &str, entries: &[(String, bool)]) -> bool {
    let name = |p: &str| {
        p.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let wanted = name(exe);
    !wanted.is_empty()
        && entries
            .iter()
            .any(|(path, promoted)| *promoted && name(path) == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system_guid(first: u8) -> IconKey {
        let mut g = [0u8; 16];
        g[0] = first;
        g[1..].copy_from_slice(&SYSTEM_FAMILY_TAIL);
        IconKey::Guid(g)
    }

    #[test]
    fn icons_are_ordered_by_when_their_app_started() {
        let k = |n| IconKey::Window(n, 1);
        let mut icons = vec![(Some(30), k(1)), (None, k(2)), (Some(10), k(3)), (Some(30), k(0))];
        order_by_start(&mut icons);
        let keys: Vec<_> = icons.iter().map(|i| i.1).collect();
        // Oldest first, equal times by key, unknown last.
        assert_eq!(keys, vec![k(3), k(0), k(1), k(2)]);
        // Sorting again (a refresh, a re-add) changes nothing.
        let before = icons.clone();
        icons.reverse();
        order_by_start(&mut icons);
        assert_eq!(icons, before);
    }

    #[test]
    fn overflow_grid_is_near_square() {
        for (n, c) in [
            (0, 1),
            (1, 1),
            (2, 2),
            (4, 2),
            (5, 3),
            (9, 3),
            (10, 4),
            (15, 4),
            (16, 4),
            (17, 5),
        ] {
            assert_eq!(overflow_columns(n), c, "{n} icons");
        }
    }

    #[test]
    fn windows_system_icons_are_placed() {
        assert_eq!(
            guid_text(&match system_guid(0x73) {
                IconKey::Guid(g) => g,
                IconKey::Window(..) => unreachable!(),
            }),
            "7820AE73-23E3-4229-82C1-E41CB67D5B9C"
        );
        for volume_network_power in [0x72, 0x73, 0x74, 0x75, 0x76] {
            assert_eq!(placement(system_guid(volume_network_power)), Placement::Hidden);
        }
        assert_eq!(placement(system_guid(0x78)), Placement::Bar);
        assert_eq!(placement(IconKey::Window(0x1234, 1)), Placement::Normal);
        let mut other = [7u8; 16];
        other[0] = 0x73;
        assert_eq!(placement(IconKey::Guid(other)), Placement::Normal);
    }

    /// A `SHELLTRAYDATA` as `Shell_NotifyIcon` builds it.
    fn payload(command: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 8 + NID_SIZE];
        b[0..4].copy_from_slice(&SIGNATURE.to_le_bytes());
        b[4..8].copy_from_slice(&command.to_le_bytes());
        let n = &mut b[8..];
        n[0..4].copy_from_slice(&(NID_SIZE as u32).to_le_bytes());
        n[OFF_HWND..OFF_HWND + 4].copy_from_slice(&0x0001_0ABCu32.to_le_bytes());
        n[OFF_UID..OFF_UID + 4].copy_from_slice(&7u32.to_le_bytes());
        n[OFF_FLAGS..OFF_FLAGS + 4].copy_from_slice(&flags.to_le_bytes());
        n[OFF_CALLBACK..OFF_CALLBACK + 4].copy_from_slice(&0x8001u32.to_le_bytes());
        n[OFF_ICON..OFF_ICON + 4].copy_from_slice(&0x0042_0042u32.to_le_bytes());
        for (i, u) in tip.encode_utf16().enumerate() {
            n[OFF_TIP + i * 2..OFF_TIP + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        b
    }

    #[test]
    fn a_full_add_is_decoded() {
        let p = payload(0, NIF_MESSAGE | NIF_ICON | NIF_TIP, "Discord");
        let n = parse(&p).unwrap();
        assert_eq!(n.command, Command::Add);
        assert_eq!((n.hwnd, n.uid), (0x0001_0ABC, 7));
        assert_eq!(n.callback, Some(0x8001));
        assert_eq!(n.icon, Some(0x0042_0042));
        assert_eq!(n.tip.as_deref(), Some("Discord"));
        assert_eq!(n.hidden, None);
        assert_eq!(n.key(), IconKey::Window(0x0001_0ABC, 7));
    }

    #[test]
    fn fields_without_their_flag_are_ignored() {
        let n = parse(&payload(1, NIF_TIP, "x")).unwrap();
        assert_eq!(n.callback, None);
        assert_eq!(n.icon, None);
        assert_eq!(n.tip.as_deref(), Some("x"));
    }

    #[test]
    fn state_and_guid_are_read_with_their_masks() {
        let mut p = payload(1, NIF_STATE | NIF_GUID, "");
        let n = &mut p[8..];
        n[OFF_STATE..OFF_STATE + 4].copy_from_slice(&NIS_HIDDEN.to_le_bytes());
        n[OFF_STATE_MASK..OFF_STATE_MASK + 4].copy_from_slice(&NIS_HIDDEN.to_le_bytes());
        n[OFF_GUID..OFF_GUID + 16].copy_from_slice(&[9u8; 16]);
        let n = parse(&p).unwrap();
        assert_eq!(n.hidden, Some(true));
        assert_eq!(n.key(), IconKey::Guid([9; 16]));
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert_eq!(parse(&[]), Err(ParseError::TooShort));
        assert_eq!(parse(&[1, 2, 3, 4, 5, 6, 7, 8]), Err(ParseError::BadSignature));
        let mut p = payload(9, 0, "");
        assert_eq!(parse(&p), Err(ParseError::UnknownCommand(9)));
        // Truncated right after the id: still usable, nothing else read.
        p = payload(0, NIF_TIP | NIF_ICON | NIF_GUID | NIF_STATE, "long tip");
        p.truncate(8 + 16);
        let n = parse(&p).unwrap();
        assert_eq!(n.icon, None);
        assert_eq!(n.tip, None);
        assert_eq!(n.guid, None);
        // A size field larger than the buffer is clamped, not trusted.
        let mut p = payload(0, NIF_TIP, "ok");
        p[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&p).unwrap().tip.as_deref(), Some("ok"));
        // Random bytes never panic.
        let mut seed = 0x2545_F491u32;
        for len in 0..1200 {
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as u8
                })
                .collect();
            let _ = parse(&bytes);
        }
    }

    #[test]
    fn old_style_tips_are_64_characters() {
        let mut p = payload(0, NIF_TIP, &"a".repeat(100));
        p[8..12].copy_from_slice(&(NID_V1_SIZE as u32).to_le_bytes());
        assert_eq!(parse(&p).unwrap().tip.unwrap().len(), 64);
    }

    #[test]
    fn model_add_modify_delete() {
        let mut m = TrayModel::<u8>::default();
        let add = parse(&payload(0, NIF_MESSAGE | NIF_ICON | NIF_TIP, "A")).unwrap();
        assert_eq!(m.apply(&add, Some(1)), Applied::Changed);
        assert_eq!(m.shown().count(), 1);
        // Re-adding the same icon updates it instead of duplicating.
        assert_eq!(m.apply(&add, Some(2)), Applied::Changed);
        assert_eq!(m.icons().len(), 1);
        assert_eq!(m.icons()[0].image, Some(2));

        let tip = parse(&payload(1, NIF_TIP, "B")).unwrap();
        m.apply(&tip, None);
        assert_eq!(m.icons()[0].tip, "B");
        assert_eq!(m.icons()[0].image, Some(2), "image kept when not sent");

        let mut version = parse(&payload(4, 0, "")).unwrap();
        version.version = 4;
        m.apply(&version, None);
        assert_eq!(m.icons()[0].version, 4);

        let del = parse(&payload(2, 0, "")).unwrap();
        assert_eq!(m.apply(&del, None), Applied::Changed);
        assert_eq!(m.apply(&del, None), Applied::Unknown);
        assert_eq!(m.apply(&tip, None), Applied::Unknown, "modify of unknown icon");
        // A modify that carries an icon adds it.
        let modify = parse(&payload(1, NIF_MESSAGE | NIF_ICON, "")).unwrap();
        assert_eq!(m.apply(&modify, Some(3)), Applied::Changed);
        assert_eq!(m.shown().count(), 1);
    }

    #[test]
    fn versions_survive_any_message_order() {
        let mut m = TrayModel::<u8>::default();
        // SetVersion before the icon exists: kept for later.
        let mut v = parse(&payload(4, 0, "")).unwrap();
        v.version = 4;
        assert_eq!(m.apply(&v, None), Applied::Unknown);
        m.apply(&parse(&payload(0, NIF_MESSAGE | NIF_ICON, "")).unwrap(), Some(1));
        assert_eq!(m.icons()[0].version, 4);
        // NIF_SHOWTIP alone marks a version-4 app.
        let mut m = TrayModel::<u8>::default();
        let mut add = parse(&payload(0, NIF_MESSAGE | NIF_ICON | NIF_SHOWTIP, "")).unwrap();
        add.uid = 9;
        m.apply(&add, Some(1));
        assert_eq!(m.icons()[0].version, 4);
    }

    #[test]
    fn hidden_and_imageless_icons_are_not_shown() {
        let mut m = TrayModel::<u8>::default();
        let add = parse(&payload(0, NIF_MESSAGE, "")).unwrap();
        m.apply(&add, None);
        assert_eq!(m.shown().count(), 0, "no image yet");
        let mut p = payload(1, NIF_ICON | NIF_STATE, "");
        p[8 + OFF_STATE..8 + OFF_STATE + 4].copy_from_slice(&1u32.to_le_bytes());
        p[8 + OFF_STATE_MASK..8 + OFF_STATE_MASK + 4].copy_from_slice(&1u32.to_le_bytes());
        m.apply(&parse(&p).unwrap(), Some(5));
        assert_eq!(m.shown().count(), 0, "hidden by the app");
    }

    #[test]
    fn the_model_is_bounded_and_dead_icons_are_swept() {
        let mut m = TrayModel::<u8>::default();
        for i in 0..(MAX_ICONS + 10) as u32 {
            let mut n = parse(&payload(0, NIF_ICON, "")).unwrap();
            n.uid = i;
            let r = m.apply(&n, Some(0));
            assert_eq!(
                r,
                if (i as usize) < MAX_ICONS {
                    Applied::Changed
                } else {
                    Applied::Full
                }
            );
        }
        assert_eq!(m.icons().len(), MAX_ICONS);
        assert_eq!(m.sweep(|_| false), MAX_ICONS);
        assert!(m.icons().is_empty());
    }

    #[test]
    fn click_messages_follow_the_version() {
        // Version 0: wParam = id, lParam = mouse message.
        assert_eq!(
            click_messages(0, 7, Button::Left, 10, 20),
            vec![(7, 0x0201), (7, 0x0202)]
        );
        // Version 4: anchor point in wParam, message and id in lParam.
        let v4 = click_messages(4, 7, Button::Right, 100, 1050);
        assert_eq!(v4.len(), 3);
        assert_eq!(v4[2], (100 | (1050 << 16), 0x007B | (7 << 16)));
        assert_eq!(
            click_messages(3, 2, Button::Left, 0, 0).last(),
            Some(&(2, 0x0400))
        );
        assert_eq!(hover_message(0, 1, 0, 0), (1, 0x0200));
    }

    #[test]
    fn promotion_matches_by_file_name() {
        let entries = vec![
            (
                r"{6D809377-6AF0-444B-8957-A3773F02200E}\Steam\steam.exe".to_string(),
                true,
            ),
            (r"C:\Apps\quiet.exe".to_string(), false),
        ];
        assert!(is_promoted(r"C:\Program Files\Steam\Steam.exe", &entries));
        assert!(!is_promoted(r"D:\quiet.exe", &entries));
        assert!(!is_promoted("", &entries));
        let mut m = TrayModel::<u8>::default();
        m.apply(&parse(&payload(0, NIF_ICON, "")).unwrap(), Some(1));
        assert!(m.promote(|_| true));
        assert!(!m.promote(|_| true), "no change the second time");
    }
}
