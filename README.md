<div align="center">

<img src="docs/assets/logo.png" width="120" alt="Serenity Dock logo">

# Serenity Dock (PENDING/ON HOLD)

A dynamic notch and taskbar for Windows 10 and 11, written in native Rust.

[![CI](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml/badge.svg)](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-3b82f6)](LICENSE)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9)](#requirements)
[![Arch](https://img.shields.io/badge/arch-x64%20%7C%20ARM64-6366f1)](#requirements)

**English** · [Bahasa Indonesia](README.id.md)

[Install](#install) · [Usage](#usage) · [Settings](#settings) · [Roadmap](docs/ROADMAP.md)

</div>

> [!NOTE]
> Work in progress: phase 5 of 7 is done. See the [roadmap](docs/ROADMAP.md).

## Features

| Feature | Status |
|---|---|
| Bar with pinned apps and open windows | Available |
| Reserves screen space so maximized windows stop above the bar | Available |
| Windows taskbar: side by side, auto-hide, or hidden, always restored on exit | Available |
| Notch with clock, date and spring animation | Available |
| Mica, Acrylic, Glass or Solid backdrop with adjustable opacity and blur | Available |
| Touch sizing | Available |
| CPU load and clock, GPU (NVIDIA), RAM, network, battery power | Available |
| CPU temperature and fans, AMD and Intel GPUs, desktop power draw (hardware helper) | Available |
| Indicator panel in the notch: grouped tiles, one-minute graphs, tap to turn each indicator on or off | Available |
| Settings window, tray icon, start with Windows, multiple monitors | Phase 6 |

## Requirements

- Windows 10 1803 or later, or Windows 11; x64 or ARM64.
- Mica and Glass need Windows 11. On Windows 10 they fall back to the DWM acrylic.

## Install

Ready-made builds will be published under [Releases](https://github.com/serenityecosystem/serenitydock/releases). Until then, build from source with [Rust](https://rustup.rs) (MSVC toolchain) and Visual Studio Build Tools 2022 with *Desktop development with C++*:

```powershell
git clone https://github.com/serenityecosystem/serenitydock.git
cd serenitydock
cargo build --release --workspace
```

The binary is `target\release\serenitydock.exe`. For ARM64, add *MSVC ARM64 build tools* and run `cargo build --release --workspace --target aarch64-pc-windows-msvc`.

### Hardware helper (optional)

CPU temperature, fan speeds, AMD and Intel GPUs and the power draw of a desktop PC come from a small helper built on [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor). It runs with administrator rights through Task Scheduler, so Serenity Dock itself never does.

```powershell
winget install Microsoft.DotNet.SDK.8     # once, to build the helper
winget install PawnIO                     # once, driver for CPU and motherboard sensors
powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1
target\release\serenitydock.exe --install-helper
```

`--install-helper` asks for administrator approval once. After that the app starts the helper when the notch opens and stops it when the app quits. Release builds ship the helper in the `hwhelper` folder.

> [!TIP]
> `dlltool.exe: program not found` means Rust is using the GNU toolchain. Run `rustup set default-host x86_64-pc-windows-msvc`, then `cargo clean` and build again.

## Usage

| Action | Result |
|---|---|
| Click an app | Open it, or bring its window to the front |
| Click the active app | Minimize it; with several windows, switch to the next one |
| Click the dot grid on the left | Open the Start menu |
| Right-click an app | New window, pin or unpin, close |
| Right-click empty space or the notch | Open settings, quit |
| Hover or tap the notch | Show clock, date and a summary of the readings |
| Click or tap the open notch | Open the indicator panel |
| Tap a tile in the panel | Turn that indicator on or off (saved automatically) |
| Click the panel's top row, or move the pointer away | Close the panel |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | Quit and restore the Windows taskbar |

The bar and notch hide while a fullscreen app is in front.

| Command | Purpose |
|---|---|
| `serenitydock --restore-taskbar` | Restore the Windows taskbar after a forced shutdown |
| `serenitydock --install-helper` | Register the hardware helper (asks for administrator approval once) |
| `serenitydock --uninstall-helper` | Remove the hardware helper |
| `serenitydock --check-config` | Validate `config.toml` |
| `serenitydock --paths` | Show where settings, logs and state are stored |
| `sd-probe` | List every hardware reading this PC provides and its source |

## Settings

Settings live in `%APPDATA%\SerenityDock\config.toml` and apply within a second of saving. Right-click the bar and choose **Open settings**.

| Key | Values | Default |
|---|---|---|
| `appearance.backdrop` | `mica`, `acrylic`, `glass`, `solid` | `acrylic` |
| `appearance.opacity` | `0.0` to `1.0` | `0.45` |
| `appearance.blur` | `0` to `100` (Glass only) | `40` |
| `appearance.corner_radius` | `0` to `24` | `12` |
| `appearance.theme` | `system`, `light`, `dark` | `system` |
| `taskbar.native_taskbar` | `coexist`, `auto_hide`, `hidden` | `coexist` |
| `taskbar.reserve_space` | `true`, `false` | `true` |
| `taskbar.edge` | `bottom`, `top` | `bottom` |
| `taskbar.alignment` | `center`, `start` | `center` |
| `touch.mode` | `auto`, `always`, `never` | `auto` |
| `sensors.interval_ms` | `500` to `5000` | `1000` |
| `sensors.indicators.*` | `true`, `false` per indicator | all `true` |
| `sensors.use_hardware_helper` | `true`, `false` | `true` |

> [!IMPORTANT]
> With `native_taskbar = "hidden"`, the Windows tray icons and clock are hidden too. A tray area in the bar is planned for phase 6.

Logs: `%LOCALAPPDATA%\SerenityDock\logs\`. Portable mode: put an empty file named `serenitydock.portable` next to the executable.

## Roadmap

| Phase | Scope | Status |
|:--:|---|:--:|
| 0–3 | Architecture, foundation, rendering, taskbar | Done |
| 4a | Built-in sensors | Done |
| 4b | LibreHardwareMonitor helper | Done |
| 5 | Indicator panel in the notch | Done |
| 6 | Settings, tray, autostart, multiple monitors | Next |
| 7 | Hardening and 1.0 release | Planned |

Details: [docs/ROADMAP.md](docs/ROADMAP.md).

## Development

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`crates/sd-core` holds the OS-independent logic, `crates/sd-sensors` the sensor chain and helper protocol, `crates/sd-win` all Windows API code (the only crate with `unsafe`), `crates/sd-app` the executable, and `helper/` the .NET hardware helper (`dotnet test helper/SerenityDock.HwHelper.Tests`). See [architecture](docs/ARCHITECTURE.md), [sensors](docs/SENSORS.md) and [testing](docs/TESTING.md).

## License

© 2026 Serenity Creative Labs, part of Serenity Ecosystem.

[Apache License 2.0](LICENSE). Serenity Dock is an independent project by [serenityecosystem](https://github.com/serenityecosystem), written from scratch. The hardware helper uses LibreHardwareMonitorLib under the MPL-2.0; see [NOTICE](NOTICE).
