//! Interface language. Every text the user reads lives here (or next to
//! the control it labels) in both languages, so switching is immediate and
//! a missing translation cannot happen: a [`Tr`] always holds both.
//!
//! Dates and times keep following the Windows display language.

use serde::{Deserialize, Serialize};

/// The language of Serenity Dock's own texts (`general.language`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// Bahasa Indonesia.
    #[default]
    Id,
    /// English.
    En,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::Id, Language::En];
}

/// One text in both languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tr {
    pub id: &'static str,
    pub en: &'static str,
}

/// A text in Indonesian and English.
pub const fn tr(id: &'static str, en: &'static str) -> Tr {
    Tr { id, en }
}

impl Tr {
    pub const fn get(self, lang: Language) -> &'static str {
        match lang {
            Language::Id => self.id,
            Language::En => self.en,
        }
    }
}

// ---- texts of the app ------------------------------------------------------

/// Menus of the dock and the tray icon.
pub mod menu {
    use super::{Tr, tr};

    pub const TASK_MANAGER: Tr = tr("Task Manager", "Task Manager");
    pub const SHOW_DESKTOP: Tr = tr("Tampilkan desktop", "Show desktop");
    pub const PIN: Tr = tr("Sematkan ke taskbar", "Pin to taskbar");
    pub const UNPIN: Tr = tr("Lepas dari taskbar", "Unpin from taskbar");
    pub const RESTORE: Tr = tr("Pulihkan", "Restore");
    pub const MINIMIZE: Tr = tr("Minimalkan", "Minimize");
    pub const MAXIMIZE: Tr = tr("Maksimalkan", "Maximize");
    pub const CLOSE_WINDOW: Tr = tr("Tutup jendela", "Close window");
    pub const CLOSE_ALL: Tr = tr("Tutup semua jendela", "Close all windows");
    pub const SETTINGS: Tr = tr("Pengaturan", "Settings");
    pub const MINI_MODE: Tr = tr("Mode mini", "Mini mode");
    pub const START_WITH_WINDOWS: Tr = tr("Mulai bersama Windows", "Start with Windows");
    pub const QUIT: Tr = tr("Keluar dari Serenity Dock", "Quit Serenity Dock");
    pub const ALWAYS_ON_TOP: Tr = tr("Selalu di atas", "Always on top");
    pub const CLOSE_MINI: Tr = tr("Tutup mode mini", "Close mini mode");
}

/// Tooltips of the tray area.
pub mod tip {
    use super::{Tr, tr};

    pub const SHOW_HIDDEN: Tr = tr("Tampilkan ikon tersembunyi", "Show hidden icons");
    pub const HIDE_HIDDEN: Tr = tr("Sembunyikan ikon", "Hide icons");
    pub const NETWORK: Tr = tr("Jaringan", "Network");
    pub const ONLINE_WIFI: Tr = tr("Terhubung lewat Wi-Fi", "Connected over Wi-Fi");
    pub const ONLINE_ETHERNET: Tr = tr("Terhubung lewat Ethernet", "Connected over Ethernet");
    pub const OFFLINE: Tr = tr("Tidak terhubung", "Not connected");
    pub const VOLUME: Tr = tr("Volume", "Volume");
    pub const MUTED: Tr = tr("Senyap", "Muted");
    pub const BATTERY: Tr = tr("Baterai", "Battery");
    pub const CHARGING: Tr = tr("mengisi daya", "charging");
}

/// The notch and the mini mode.
pub mod notch {
    use super::{Tr, tr};

    pub const ALL_OFF: Tr = tr(
        "Semua indikator dimatikan. Klik untuk menyalakan.",
        "All indicators are off. Click to turn them on.",
    );
    pub const READING: Tr = tr("Membaca sensor\u{2026}", "Reading sensors\u{2026}");
    pub const PANEL_HINT: Tr = tr(
        "Ketuk kotak untuk menyalakan atau mematikan",
        "Tap a tile to turn it on or off",
    );
    pub const OFF: Tr = tr("Mati", "Off");
}

/// The settings window.
pub mod settings {
    use super::{Tr, tr};

    pub const TITLE: Tr = tr("Pengaturan Serenity Dock", "Serenity Dock Settings");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_languages_are_picked() {
        let t = tr("Pengaturan", "Settings");
        assert_eq!(t.get(Language::Id), "Pengaturan");
        assert_eq!(t.get(Language::En), "Settings");
        assert_eq!(Language::default(), Language::Id);
    }

    #[test]
    fn the_setting_reads_and_writes_as_short_codes() {
        #[derive(Serialize, Deserialize)]
        struct W {
            language: Language,
        }
        let w: W = toml::from_str("language = \"en\"").unwrap();
        assert_eq!(w.language, Language::En);
        assert_eq!(
            toml::to_string(&W {
                language: Language::Id
            })
            .unwrap()
            .trim(),
            "language = \"id\""
        );
    }
}
