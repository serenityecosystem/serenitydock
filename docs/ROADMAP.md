# Roadmap

**English** · [Bahasa Indonesia](ROADMAP.id.md)

| Status | Meaning |
|---|---|
| ✅ **Done** | Merged into `main`, CI green, manual checklist passed |
| 🚧 **In progress** | Being built now; its steps are tested one by one before the pull request |
| ⏳ **Planned** | Not started |

A phase's status changes inside that phase's own pull request, which is merged only after CI and the [manual checklist](TESTING.md) pass. What `main` says is therefore always true for `main`.

| Phase | Scope | Status |
|:--:|---|:--:|
| 0 | 🧱 Architecture | ✅ Done |
| 1 | 🧰 Foundation | ✅ Done |
| 2 | 🎨 Windows and rendering | ✅ Done |
| 3 | 🧭 Taskbar | ✅ Done |
| 4a | 🌡️ Built-in sensors | ✅ Done |
| 4b | 🔌 LibreHardwareMonitor helper | ✅ Done |
| 5 | 📊 Indicator panel in the notch | ✅ Done |
| 6a | ⚙️ Settings, tray area, mini mode, mascot, animations, multiple monitors | 🚧 In progress |
| 7 | 🛡️ Hardening and 1.0 release | ⏳ Planned |

## 🧱 0. Architecture: ✅ Done

Native Rust stack, crate layout and threading model in [ARCHITECTURE.md](ARCHITECTURE.md); the sensor design in [SENSORS.md](SENSORS.md).

## 🧰 1. Foundation: ✅ Done

- Cargo workspace with shared lint rules.
- `config.toml` with schema version, migrations, value clamping, atomic save and corrupt-file quarantine.
- Size-capped rotating log.
- CI on Windows x64, Windows ARM64 and Linux; release workflow.

## 🎨 2. Windows and rendering: ✅ Done

- Bar and notch drawn with Windows.UI.Composition and Direct2D.
- Mica, Acrylic, Glass and Solid backdrops; adjustable opacity, blur and corner radius.
- Spring animation for the notch; clock and date in the user's locale.
- `config.toml` reloads while the app runs.

## 🧭 3. Taskbar: ✅ Done

- Pinned apps and open windows, grouped per app; Windows pins imported on first start.
- Click to open, focus, minimize or cycle windows; right-click menus.
- AppBar registration so maximized windows stop above the bar.
- Windows taskbar side by side, auto-hidden or hidden, restored on quit, crash, sign-out, Explorer restart, emergency hotkey and `--restore-taskbar`.
- Bar and notch hide behind fullscreen apps.
- Primary monitor only; multiple monitors come in step 6a.5.

## 🌡️ 4a. Built-in sensors: ✅ Done

- `sd-sensors`: provider chain, circuit breaker, polling thread, bounded channels.
- sysinfo (CPU load, RAM, network), NVML (NVIDIA temperature, load, clock, fan RPM), performance counters (CPU clock, other GPUs' load), ACPI thermal zone (CPU temperature fallback), battery (power while unplugged).
- Per-indicator switches; polling only while the notch is open.
- `sd-probe` diagnostic tool.

## 🔌 4b. LibreHardwareMonitor helper: ✅ Done

- .NET 8 helper on LibreHardwareMonitorLib 0.9.6: CPU temperature, CPU fan, AMD and Intel GPUs, total power (PSU if monitored, otherwise CPU plus GPU as an estimate).
- The app owns the shared memory (seqlock) and the control pipe; the helper connects, checks that the pipe belongs to `serenitydock.exe` next to it, and exits when the app closes. No WMI on this path.
- `--install-helper` registers a scheduled task with administrator approval once; the app starts it on demand.
- Needs the PawnIO driver for CPU and motherboard sensors.

## 📊 5. Indicator panel in the notch: ✅ Done

- Three stages: pill (clock), compact (clock, date, summary rows), panel (every indicator).
- The panel groups tiles by CPU, GPU, memory and network, and power. Each tile shows the value, a one-minute graph and a switch.
- Tapping a tile turns that indicator on or off; the change applies at once and is saved to `config.toml` shortly after.
- Estimates are marked with ≈.

## ⚙️ 6a. Settings, tray area, mini mode, mascot, animations, multiple monitors: 🚧 In progress

Built in six steps. Each step is tested on a real PC before the next one starts; the pull request comes after the last.

| Step | Scope | Status |
|:--:|---|:--:|
| 6a.1 | Settings window, tray icon, start with Windows, centred Start button, new logo, RAM in GB, NVIDIA GPU power, unused code and touch sizing removed (one size everywhere) | ✅ Built |
| 6a.2 | 🔔 Tray area: tray icons in the bar while the Windows taskbar is hidden, chevron for hidden icons; our own tray host that forwards everything to Windows. Dock takes the Windows taskbar's band, acrylic menus and panels, compact settings with sliders | ✅ Built |
| 6a.3 | 🪶 Mini mode: a small floating window with CPU, GPU, RAM, network and power; draggable, optionally always on top | ✅ Built |
| 6a.4 | 🙂 Mascot: eyes and mouth in the notch, eight expressions driven by the readings, on/off switch | ⏳ |
| 6a.5 | 🌊 Taskbar animations: hover fade, launch bounce, sliding active indicator; nothing runs while idle | ⏳ |
| 6a.6 | 🖥️ Multiple monitors: choose where the bar and notch appear, one AppBar per monitor | ⏳ |

## 🛡️ 7. Hardening and 1.0 release: ⏳ Planned

24-hour soak test with flat memory, handle and GDI counts; failure injection; MSI installer and portable zip.
