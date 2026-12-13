# Modul sensor

Status: Prioritas 1 selesai di Fase 4a (`crates/sd-sensors`, `crates/sd-win/src/sensors.rs`). Prioritas 2 dikerjakan di Fase 4b.

## Prinsip

- Setiap indikator bisa dinyalakan atau dimatikan sendiri-sendiri (`[sensors.indicators]` di `config.toml`). Sensor yang mati tidak dibaca sama sekali.
- Nilai yang tidak tersedia adalah `None`. Tidak ada nilai tebakan yang ditampilkan sebagai angka nyata.
- Kegagalan satu sumber tidak boleh mengganggu sumber lain, apalagi aplikasi.
- Tidak memakai WMI.

## Indikator dan urutan sumber

| Indikator | Prioritas 1 (native, dalam proses) | Prioritas 2 (helper LHM) | Terakhir |
|---|---|---|---|
| CPU load | sysinfo → PDH `% Processor Utility` | | `None` |
| CPU clock | PDH `% Processor Performance` × `Processor Frequency` | LHM | `None` |
| CPU temp | | LHM (package/Tctl) | PDH Thermal Zone (sumber "ACPI zone", ditandai estimasi) → `None` |
| CPU fan | | LHM (motherboard Super I/O) | `None` |
| GPU temp / load / clock / fan | NVML (NVIDIA) | LHM (AMD, Intel) | PDH GPU Engine untuk load → `None` |
| RAM load | sysinfo | | |
| Net up/down | sysinfo `Networks` | | |
| Daya total | baterai saat discharge (laptop) | LHM: CPU package + GPU board (estimasi) | `None` |

sysinfo hanya dipakai untuk `refresh_cpu_usage`, `refresh_memory`, dan `Networks::refresh`. `Components` tidak dipakai karena di Windows ia membaca lewat WMI.

NVML dimuat saat runtime (`nvml.dll` dari driver) dan membaca GPU pertama. Kalau driver hanya melaporkan kecepatan kipas dalam persen, RPM tetap `None`; persentase tidak dikonversi ke RPM karangan.

## Model data

```rust
pub struct Reading { value: Option<f32>, source: SourceId, quality: Quality } // Measured | Estimated
pub struct Snapshot { seq: u64, at_ms: u64, readings: [Reading; SensorId::COUNT] } // Copy, tanpa heap

pub trait Provider: Send {
    fn covers(&self) -> SensorSet;
    fn sample(&mut self, wanted: SensorSet, out: &mut Snapshot) -> Result<(), ProviderError>;
}
```

`SensorId` dan `SensorSet` sudah ada di `sd-core::sensor`.

## Resolver dan ketahanan

- Per indikator: sumber pertama dalam urutan yang mengisi `Some` yang dipakai, dan namanya dicatat di `Reading::source`.
- Provider yang tidak menutupi satu pun indikator aktif tidak dipanggil. Setelah 60 detik menganggur, resource-nya dilepas (`nvmlShutdown`, `PdhCloseQuery`).
- `ProviderError::Unavailable`: provider dikeluarkan dari rantai sampai aplikasi dimulai ulang.
- `ProviderError::Transient`: setelah 3 kegagalan beruntun, provider diberi jeda 5 s, lalu berlipat dua sampai maksimal 5 menit. Satu keberhasilan mereset hitungan.
- `sample()` dibungkus `catch_unwind`. Panic membuat provider dimatikan untuk sesi tersebut dan dicatat ke log.

Urutan rantai di kode: NVML, sysinfo, baterai, helper LHM, performance counter, zona termal ACPI.

## Thread dan channel

- Interval default 1000 ms, dibatasi 500 sampai 5000 ms.
- **Ke UI:** `sync_channel(1)` + `try_send`. Kalau UI belum mengambil snapshot sebelumnya, snapshot baru dibuang; setelah terkirim, satu `PostMessageW` membangunkan thread UI.
- **Dari UI:** channel `bounded(8)` untuk `SetEnabled(SensorSet)`, `SetInterval`, `Pause`, `Resume`, dan `Shutdown`.
- Thread mulai dalam keadaan jeda. Di Fase 4a polling hanya berjalan selama notch terbuka; saat jeda, semua provider melepas resource-nya.
- Riwayat untuk sparkline: ring buffer 120 sampel per indikator di sisi UI, ukurannya tetap.

## Prioritas 2: helper LibreHardwareMonitor

Proses .NET terpisah (`helper/`) yang memakai LibreHardwareMonitorLib (MPL-2.0).

**Data: shared memory**
- Nama `Local\SerenityDock.Hw.v1`, ukuran tetap 4096 byte.
- Header: `magic` (`"SDHW"`), `version: u16`, `seq: u32` (seqlock; ganjil berarti sedang ditulis), `heartbeat_ms: u64`, `count: u16`.
- Setelah header: maksimal 64 entri `{ sensor_id: u16, unit: u8, flags: u8, value: f32 }`.
- Pembaca: baca `seq` → salin isi → baca `seq` lagi. Kalau berbeda atau ganjil, coba ulang maksimal 3 kali, lalu lewati tick ini.
- Heartbeat yang lebih tua dari 3× interval: semua nilai helper dianggap `None`.
- Aplikasi membuka mapping dengan `FILE_MAP_READ` saja. Hanya helper yang bisa menulis.

**Kontrol: named pipe**
- Nama `\\.\pipe\SerenityDock.HwHelper`. Pesan berukuran tetap dengan prefiks panjang, maksimal 256 byte: `Hello{version}`, `SetInterval(ms)`, `SetWanted(SensorSet)`, `Bye`.
- `PIPE_REJECT_REMOTE_CLIENTS` dan DACL khusus user yang sedang login. Helper memeriksa path executable klien lewat `GetNamedPipeClientProcessId`.

**Siklus hidup**
- Didaftarkan sekali sebagai Scheduled Task "run with highest privileges", dengan persetujuan admin satu kali. Pembacaan sensor motherboard dan CPU oleh LHM butuh hak admin dan driver milik LHM sendiri.
- Helper keluar sendiri kalau pipe putus dan tidak ada sambungan ulang dalam 30 detik.
- Tanpa helper, aplikasi tetap berjalan penuh dengan data Prioritas 1.

**Sisi Rust (`LhmBridge`)**: mapping dan pipe dibungkus RAII (`UnmapViewOfFile`, `CloseHandle` di `Drop`). Kalau helper tidak ada, bridge mencoba menyambung ulang setiap 5 s, lalu melambat ke setiap 30 s.

## Verifikasi

- Linux (unit): urutan fallback, transisi breaker dengan jam palsu, provider tidak dipanggil saat indikatornya mati, batas interval, konversi satuan (mW→W, kHz→MHz).
- Protokol SHM: offset dan ukuran dikunci dengan `const assert`, torn write, heartbeat basi, versi tidak cocok.
- Windows CI: buka-tutup PDH 1000× dengan `GetProcessHandleCount` stabil; NVML tidak ada menghasilkan `Unavailable`; roundtrip SHM + pipe dengan helper palsu di Rust.
- Helper: `dotnet build` dan xUnit untuk writer seqlock.
- Manual: `sd-probe` mencetak setiap indikator beserta sumbernya di PC pengguna.
- Panic di thread sensor ditangkap dan provider-nya dimatikan; panic hook aplikasi mengenali thread `sd-sensors` dan tidak memulihkan taskbar untuk panic semacam itu.
