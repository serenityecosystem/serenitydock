<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo.png">
  <img src="docs/assets/logo-light.png" width="120" alt="Serenity Dock logo">
</picture>

# Serenity Dock

A dynamic notch and taskbar for Windows 10 and 11, written in native Rust.

[![CI](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml/badge.svg)](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-3b82f6)](LICENSE)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9)](#-requirements)
[![Arch](https://img.shields.io/badge/arch-x64%20%7C%20ARM64-6366f1)](#-requirements)

**English** · [Bahasa Indonesia](README.id.md)

[Install](#-install) · [Usage](#-usage) · [Settings](#%EF%B8%8F-settings) · [Roadmap](docs/ROADMAP.md)

</div>

> [!NOTE]
> 🚧 Work in progress: phase 6a is being built in six steps; steps 6a.1 to 6a.3 are done. See the [roadmap](docs/ROADMAP.md).

## ✨ Features

| | Feature | Status |
|:--:|---|:--:|
| 🧭 | Bar with pinned apps and open windows, Start button centred with them; drag to reorder, drop files on an app to open them | ✅ |
| 📐 | Takes the Windows taskbar's place: maximized windows, Start and Quick Settings stop right at the dock; sizes follow Windows' taskbar settings (small buttons included) | ✅ |
| 🪟 | Windows taskbar hidden while the dock shows, always restored on exit | ✅ |
| 🫧 | Notch with clock, date and spring animation | ✅ |
| 🎨 | Mica, Acrylic, Glass or Solid backdrop with adjustable opacity and blur | ✅ |
| 🌡️ | CPU, GPU, RAM (GB and %), network and power readings, without WMI | ✅ |
| 📊 | Indicator panel in the notch with one-minute graphs (off by default, `notch.indicators`) | ✅ |
| ⚙️ | Compact settings window with sliders, tray icon, start with Windows | ✅ |
| 🫥 | Our own frosted glass on settings, the tray panel and right-click menus, like the Windows 11 menus | ✅ |
| 🔔 | Tray icons, network, volume and battery in the bar, with a chevron for hidden icons | ✅ |
| 🪶 | Mini mode: a small table of readings with warning colours, draggable onto any monitor, optionally always on top | ✅ |
| 🌐 | English or Bahasa Indonesia for every Serenity Dock text, switched instantly in settings; tooltips on tray icons | ✅ |
| 🙂 | Mascot in the notch whose face follows the readings | 🔜 6a.4 |
| 🌊 | Taskbar hover, bounce and sliding indicator animations | 🔜 6a.5 |
| 🖥️ | Bar and notch on the monitors you choose | 🔜 6a.6 |

## 💻 Requirements

- Windows 10 1803 or later, or Windows 11; x64 or ARM64.
- Mica and Glass need Windows 11. On Windows 10 they fall back to acrylic.

## 📦 Install

Ready-made builds will be published under [Releases](https://github.com/serenityecosystem/serenitydock/releases). Until then, build from source with [Rust](https://rustup.rs) (MSVC toolchain) and Visual Studio Build Tools 2022 with *Desktop development with C++*:

```powershell
git clone https://github.com/serenityecosystem/serenitydock.git
cd serenitydock
cargo build --release --workspace
```

To update a clone from a downloaded `serenitydock*.zip`, run `powershell -ExecutionPolicy Bypass -File scripts\update-from-zip.ps1`: it finds the newest zip in Downloads and stops at the first problem.

The app is `target\release\serenitydock.exe`. For ARM64, add *MSVC ARM64 build tools* and run `cargo build --release --workspace --target aarch64-pc-windows-msvc`.

### 🌡️ Hardware helper (optional)

CPU temperature, fan speeds, AMD and Intel GPUs and the power draw of a desktop PC come from a small helper built on [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor). It runs with administrator rights through Task Scheduler, so Serenity Dock itself never does.

```powershell
winget install Microsoft.DotNet.SDK.8     # once, to build the helper
winget install PawnIO                     # once, driver for CPU and motherboard sensors
powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1
target\release\serenitydock.exe --install-helper
```

`--install-helper` asks for administrator approval once. After that the app starts the helper when it needs readings and stops it when the app quits. Release builds ship the helper in the `hwhelper` folder.

> [!TIP]
> 💡 `dlltool.exe: program not found` means Rust is using the GNU toolchain. Run `rustup set default-host x86_64-pc-windows-msvc`, then `cargo clean` and build again.

## 🖱️ Usage

| Action | Result |
|---|---|
| Click an app | Open it, or bring its window to the front |
| Click the active app | Minimize it; with several windows, switch to the next one |
| Click the dot grid (first button) | Open the Start menu |
| Right-click an app | New window, pin or unpin, close |
| Right-click empty space or the notch | Settings, quit |
| Click the tray icon | Open settings |
| Right-click the tray icon | Settings, start with Windows, quit |
| Click or right-click an icon in the bar's tray area | Same as on the Windows taskbar |
| Click the chevron | Show the tray icons Windows keeps hidden |
| Click the network, volume and battery icons | Open Windows Quick Settings |
| Hover or tap the notch | Clock, date and a summary of the readings |
| Click or tap the open notch | Open the indicator panel |
| Tap a tile in the panel | Turn that indicator on or off (saved automatically) |
| Click the panel's top row, or move the pointer away | Close the panel |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | Quit and restore the Windows taskbar |

The bar and notch step aside while a fullscreen app is in front.

| Command | Purpose |
|---|---|
| `serenitydock --restore-taskbar` | Restore the Windows taskbar after a forced shutdown |
| `serenitydock --install-helper` | Register the hardware helper (administrator approval once) |
| `serenitydock --uninstall-helper` | Remove the hardware helper |
| `serenitydock --check-config` | Validate `config.toml` |
| `serenitydock --paths` | Show where settings, logs and state are stored |
| `sd-probe` | List every hardware reading this PC provides and its source |

## ⚙️ Settings

Click the Serenity Dock tray icon, or right-click it and choose **Settings** (**Pengaturan** in Indonesian). Quitting lives in the same menu: **Quit Serenity Dock**. The language is chosen under General › **Language**; the default is Bahasa Indonesia. Every change applies at once and is saved automatically to `%APPDATA%\SerenityDock\config.toml`. That file can also be edited by hand and applies within a second of saving; a few advanced options, such as pinned apps, live only there.

| Key | Values | Default |
|---|---|---|
| `appearance.backdrop` | `mica`, `acrylic`, `glass`, `solid` | `acrylic` |
| `appearance.opacity` | `0.0` to `1.0` | `0.45` |
| `appearance.blur` | `0` to `100` (Glass only) | `40` |
| `appearance.corner_radius` | `0` to `24` | `12` |
| `appearance.theme` | `system`, `light`, `dark` | `system` |
| `taskbar.edge` | `bottom`, `top` | `bottom` |
| `taskbar.alignment` | `center`, `start` | `center` |
| `general.language` | `id` (Bahasa Indonesia), `en` (English) | `id` |
| `general.start_with_windows` | `true`, `false` | `false` |
| `sensors.interval_ms` | `500` to `5000` | `1000` |
| `sensors.indicators.*` | `true`, `false` per indicator (14 in total) | all `true` |
| `sensors.use_hardware_helper` | `true`, `false` | `true` |
| `notch.indicators` | `true`, `false` (sensor rows in the notch) | `false` |
| `mini.enabled` | `true`, `false` | `false` |
| `mini.always_on_top` | `true`, `false` | `true` |
| `mini.position` | `[x, y]` in screen pixels, set by dragging | top right |

> [!IMPORTANT]
> 🔔 While the bar shows, Serenity Dock is the taskbar. At the bottom edge it sits in the Windows taskbar's own space, so Windows keeps maximized windows, Start and its flyouts right above the dock. Tray icons are received by Serenity Dock and every message is passed on to Windows, so the Windows tray stays complete; nothing in Windows is replaced or patched. Turn **Show bar** off, or quit, and the Windows taskbar returns as it was. The clock lives in the notch.

📁 Logs: `%LOCALAPPDATA%\SerenityDock\logs\`. Portable mode: put an empty file named `serenitydock.portable` next to the executable.

## 🗺️ Roadmap

| Phase | Scope | Status |
|:--:|---|:--:|
| 0–3 | Architecture, foundation, rendering, taskbar | ✅ Done |
| 4a | Built-in sensors | ✅ Done |
| 4b | LibreHardwareMonitor helper | ✅ Done |
| 5 | Indicator panel in the notch | ✅ Done |
| 6a | Settings, tray area, mini mode, mascot, animations, multiple monitors | 🚧 In progress |
| 7 | Hardening and 1.0 release | ⏳ Planned |

Details: [docs/ROADMAP.md](docs/ROADMAP.md).

## 🛠️ Development

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

| Folder | Holds |
|---|---|
| `crates/sd-core` | Logic without Windows APIs: settings, layout, animation |
| `crates/sd-sensors` | Sensor chain and the helper protocol |
| `crates/sd-win` | Every Windows API call; the only crate with `unsafe` |
| `crates/sd-app` | The executable |
| `helper/` | The .NET hardware helper (`dotnet test helper/SerenityDock.HwHelper.Tests`) |

More in [architecture](docs/ARCHITECTURE.md), [sensors](docs/SENSORS.md) and [testing](docs/TESTING.md).

## 📄 License

© 2026 Serenity Creative Labs, part of Serenity Ecosystem.

[Apache License 2.0](LICENSE). Serenity Dock is an independent project by [serenityecosystem](https://github.com/serenityecosystem), written from scratch. The hardware helper uses LibreHardwareMonitorLib under the MPL-2.0; see [NOTICE](NOTICE).
