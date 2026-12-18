# 🌡️ Sensor module

**English** · [Bahasa Indonesia](SENSORS.id.md)

Status: Priority 1 done in Phase 4a (`crates/sd-sensors`, `crates/sd-win/src/sensors.rs`). Priority 2 done in Phase 4b (`crates/sd-sensors/src/helper.rs`, `crates/sd-win/src/hwhelper.rs`, `helper/`).

## 🧭 Principles

- Every indicator can be turned on or off on its own (`[sensors.indicators]` in `config.toml`). A sensor that is off is not read at all.
- A value that is not available is `None`. No guessed value is ever shown as a real number.
- The failure of one source must not disturb other sources, let alone the app.
- No WMI.

## 📋 Indicators and source order

| Indicator | Priority 1 (native, in process) | Priority 2 (LHM helper) | Last resort |
|---|---|---|---|
| CPU load | sysinfo → PDH `% Processor Utility` | | `None` |
| CPU clock | PDH `% Processor Performance` × `Processor Frequency` | LHM | `None` |
| CPU temp | | LHM (package/Tctl) | PDH Thermal Zone (source "ACPI zone", marked as an estimate) → `None` |
| CPU fan | | LHM (motherboard Super I/O) | `None` |
| GPU temp / load / clock / fan | NVML (NVIDIA) | LHM (AMD, Intel) | PDH GPU Engine for load → `None` |
| GPU power | NVML `power_usage` (NVIDIA) | | `None` |
| RAM load (%) and RAM used (GB) | sysinfo | | |
| Net up/down | sysinfo `Networks` | | |
| Total power | battery while discharging (laptop) | LHM: CPU package + GPU board (estimate) | `None` |

sysinfo is used only for `refresh_cpu_usage`, `refresh_memory` and `Networks::refresh`. `Components` is not used because on Windows it reads through WMI.

NVML is loaded at runtime (`nvml.dll` from the driver) and reads the first GPU. If the driver reports fan speed only as a percentage, RPM stays `None`; the percentage is not converted into a made-up RPM.

## 🧩 Data model

```rust
pub struct Reading { value: Option<f32>, source: SourceId, quality: Quality } // Measured | Estimated
pub struct Snapshot { seq: u64, at_ms: u64, readings: [Reading; SensorId::COUNT] } // Copy, no heap

pub trait Provider: Send {
    fn covers(&self) -> SensorSet;
    fn sample(&mut self, wanted: SensorSet, out: &mut Snapshot) -> Result<(), ProviderError>;
}
```

`SensorId` and `SensorSet` live in `sd-core::sensor`.

## 🛟 Resolver and resilience

- Per indicator: the first source in the order that fills in `Some` is used, and its name is recorded in `Reading::source`.
- A provider that covers none of the active indicators is not called. After 60 seconds idle, its resources are released (`nvmlShutdown`, `PdhCloseQuery`).
- `ProviderError::Unavailable`: the provider is taken out of the chain until the app restarts.
- `ProviderError::Transient`: after 3 failures in a row, the provider gets a 5 s pause, which then doubles up to at most 5 minutes. One success resets the count.
- `sample()` is wrapped in `catch_unwind`. A panic disables the provider for that session and is logged.

Chain order in the code: NVML, sysinfo, battery, LHM helper, performance counters, ACPI thermal zone.

## 🧵 Thread and channels

- Default interval 1000 ms, limited to 500 to 5000 ms.
- **To the UI:** `sync_channel(1)` + `try_send`. If the UI has not taken the previous snapshot yet, the new one is dropped; once one is sent, a single `PostMessageW` wakes the UI thread.
- **From the UI:** a `bounded(8)` channel for `SetEnabled(SensorSet)`, `SetInterval`, `Pause`, `Resume` and `Shutdown`.
- The thread starts paused. Polling runs only while something shows the values: the notch is open with **Indicators in the notch** on, or mini mode is on. While paused, every provider releases its resources.
- History for sparklines: a ring buffer of 120 samples per indicator on the UI side, fixed in size.

## 🔌 Priority 2: LibreHardwareMonitor helper

A separate .NET 8 process (`helper/`) that uses LibreHardwareMonitorLib 0.9.6 (MPL-2.0). CPU and motherboard sensors need the PawnIO driver (`winget install PawnIO`).

**Who owns what.** The app (without admin rights) creates the shared memory and the pipe; the helper (with admin rights) connects to both. That way these objects carry the user's default security, and a helper run as the same user may still open them. No SDDL or special integrity label is needed.

**Data: shared memory**
- Name `Local\SerenityDock.Hw.v1`, 4096 bytes, written by the helper and read by the app.
- 32-byte header: `magic` (`"SDHW"`), `version`, `count`, `seq` (seqlock; odd while writing), `helper_pid`, `heartbeat_ms` (`GetTickCount64`), `flags`. Then at most 64 entries `{ sensor_id: u16, quality: u8, _: u8, value: f32 }`.
- Writer: `seq` is incremented atomically (becoming odd), the contents are written, then `seq` is incremented again (becoming even).
- Reader: read `seq`, copy the contents, read `seq` again. If they differ or it is odd, retry at most 3 times, then skip this tick.
- A heartbeat older than 3× the interval + 1 second: the helper's values count as empty.
- Golden byte vectors in `helper.rs` and `ProtocolTests.cs` make sure both sides use the same layout.

**Control: named pipe** `\\.\pipe\SerenityDock.HwHelper.<session>`
- One way, app to helper. 16-byte messages: `Config { interval_ms, wanted }` or `Bye`.
- `FILE_FLAG_FIRST_PIPE_INSTANCE` and `PIPE_REJECT_REMOTE_CLIENTS`: no other process can grab the pipe name, and connections from the network are refused.
- Through `GetNamedPipeServerProcessId`, the helper checks that the pipe's owner is `serenitydock.exe` (or `sd-probe.exe` for diagnostics) in the helper's parent folder. If not, the helper exits.

**Life cycle**
- `serenitydock --install-helper` registers the task `SerenityDock\HwHelper` (highest run level, no time limit, keeps running on battery) with a single UAC approval.
- While polling runs (see above) and some indicator can only be filled by the helper, the app runs `schtasks /Run`. If the task is not installed, the app logs it once and then retries with a growing pause (30 seconds up to 10 minutes).
- When polling pauses, the app sends `Config` with an empty set: the helper stops reading the hardware but stays connected, so values show up again right away when polling resumes.
- When the app exits, it sends `Bye` and the pipe is closed; the helper exits.

**Mapping in the helper (`SensorMap.cs`)**
- CPU temperature: `CPU Package` (Intel), `Core (Tctl/Tdie)` (AMD), then `Core Max` or `Core Average`.
- CPU fan: the header named "CPU". If there is none, the first fan header that spins, marked as an estimate.
- GPU: AMD first, then Intel, then NVIDIA (NVIDIA is usually already filled by NVML in Priority 1).
- Total power: a monitored PSU (for example Corsair over USB). If there is none, CPU package power plus the power of every GPU, marked as an estimate.

## ✅ Verification

- Linux (unit): fallback order, breaker transitions with a fake clock, providers not called while their indicators are off, interval limits, unit conversion (mW→W, kHz→MHz).
- Protocol: offsets and sizes locked with `const assert`; golden vectors for the frame and the control messages; seqlock with fake writers (stable, changing in the middle of a copy, writing all the time); stale heartbeat; wrong version and magic; unknown ids and NaN dropped.
- Windows CI: opening and closing PDH 1000× with a stable `GetProcessHandleCount`; missing NVML yields `Unavailable`; SHM + pipe roundtrip with a fake helper in Rust.
- Helper: xUnit for the golden vectors, the encoder, the control messages and the sensor mapping rules (`dotnet test helper/SerenityDock.HwHelper.Tests`), run in Windows CI.
- Manual: `sd-probe` prints every indicator with its source on the user's PC.
- A panic on the sensor thread is caught and its provider disabled; the app's panic hook recognises the `sd-sensors` thread and does not restore the taskbar for such a panic.
