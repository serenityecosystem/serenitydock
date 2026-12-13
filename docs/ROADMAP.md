# Roadmap

**English** · [Bahasa Indonesia](ROADMAP.id.md)

| Status | Meaning |
|---|---|
| **Done** | Merged into `main`, CI green, manual checklist passed |
| **Next** | The phase being worked on now |
| **Planned** | Not started |

A phase's status changes inside that phase's own pull request, which is merged only after CI and the [manual checklist](TESTING.md) pass. What `main` says is therefore always true for `main`.

| Phase | Scope | Status |
|:--:|---|:--:|
| 0 | Architecture | Done |
| 1 | Foundation | Done |
| 2 | Windows and rendering | Done |
| 3 | Taskbar | Done |
| 4a | Built-in sensors | Done |
| 4b | LibreHardwareMonitor helper | Next |
| 5 | Indicator panel in the notch | Planned |
| 6 | Settings, tray, autostart, multiple monitors | Planned |
| 7 | Hardening and 1.0 release | Planned |

## 0. Architecture: Done

Native Rust stack, crate layout, threading model and the sensor design in [SENSORS.md](SENSORS.md).

## 1. Foundation: Done

- Cargo workspace with shared lint rules.
- `config.toml` with schema version, migrations, value clamping, atomic save and corrupt-file quarantine.
- Size-capped rotating log.
- CI on Windows x64, Windows ARM64 and Linux; release workflow.

## 2. Windows and rendering: Done

- Bar and notch drawn with Windows.UI.Composition and Direct2D.
- Mica, Acrylic, Glass and Solid backdrops; adjustable opacity, blur and corner radius.
- Spring animation for the notch; clock and date in the user's locale.
- `config.toml` reloads while the app runs.

## 3. Taskbar: Done

- Pinned apps and open windows, grouped per app; Windows pins imported on first start.
- Click to open, focus, minimize or cycle windows; right-click menus.
- AppBar registration so maximized windows stop above the bar.
- Windows taskbar side by side, auto-hidden or hidden, restored on quit, crash, sign-out, Explorer restart, emergency hotkey and `--restore-taskbar`.
- Bar and notch hide behind fullscreen apps.
- Primary monitor only; multiple monitors moved to phase 6.

## 4a. Built-in sensors: Done

- `sd-sensors`: provider chain, circuit breaker, polling thread, bounded channels.
- sysinfo (CPU load, RAM, network), NVML (NVIDIA temperature, load, clock, fan RPM), performance counters (CPU clock, other GPUs' load), ACPI thermal zone (CPU temperature fallback), battery (power while unplugged).
- Per-indicator switches; polling only while the notch is open.
- `sd-probe` diagnostic tool.

## 4b. LibreHardwareMonitor helper: Next

- .NET helper for CPU temperature and fans, motherboard fans, CPU power and AMD or Intel GPUs.
- Data through shared memory with a seqlock, control through a named pipe, no WMI.
- Installed once as a scheduled task with administrator consent.

## 5. Indicator panel in the notch: Planned

Indicators grouped by CPU, GPU, memory and network, and power, with small history graphs.

## 6. Settings, tray, autostart, multiple monitors: Planned

Settings window, tray icon, start with Windows, a tray area in the bar for `hidden` mode, a bar on every monitor, automatic touch detection.

## 7. Hardening and 1.0 release: Planned

24-hour soak test with flat memory, handle and GDI counts; failure injection; MSI installer and portable zip.
