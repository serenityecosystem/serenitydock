//! Embeds the application manifest on Windows targets.
//!
//! The manifest declares per-monitor DPI v2 awareness (crisp rendering on
//! mixed-DPI setups), Windows 10/11 support (so the OS stops lying about its
//! version), UTF-8 as the process code page, long-path support and
//! `asInvoker`: Serenity Dock never asks for administrator rights.

use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, ExecutionLevel, Setting, SupportedOS};
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let manifest = new_manifest("SerenityDock.SerenityDock")
        .supported_os(SupportedOS::Windows10..)
        .dpi_awareness(DpiAwareness::PerMonitorV2)
        .active_code_page(ActiveCodePage::Utf8)
        .long_path_aware(Setting::Enabled)
        .requested_execution_level(ExecutionLevel::AsInvoker);
    if let Err(e) = embed_manifest(manifest) {
        eprintln!("could not embed the application manifest: {e}");
        std::process::exit(1);
    }
}
