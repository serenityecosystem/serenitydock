# 🌡️ Modul sensor

[English](SENSORS.md) · **Bahasa Indonesia**

Status: Prioritas 1 selesai di Fase 4a (`crates/sd-sensors`, `crates/sd-win/src/sensors.rs`). Prioritas 2 selesai di Fase 4b (`crates/sd-sensors/src/helper.rs`, `crates/sd-win/src/hwhelper.rs`, `helper/`).

## 🧭 Prinsip

- Setiap indikator bisa dinyalakan atau dimatikan sendiri-sendiri (`[sensors.indicators]` di `config.toml`). Sensor yang mati tidak dibaca sama sekali.
- Nilai yang tidak tersedia adalah `None`. Tidak ada nilai tebakan yang ditampilkan sebagai angka nyata.
- Kegagalan satu sumber tidak boleh mengganggu sumber lain, apalagi aplikasi.
- Tidak memakai WMI.

## 📋 Indikator dan urutan sumber

| Indikator | Prioritas 1 (native, dalam proses) | Prioritas 2 (helper LHM) | Terakhir |
|---|---|---|---|
| CPU load | sysinfo → PDH `% Processor Utility` | | `None` |
| CPU clock | PDH `% Processor Performance` × `Processor Frequency` | LHM | `None` |
| CPU temp | | LHM (package/Tctl) | PDH Thermal Zone (sumber "ACPI zone", ditandai estimasi) → `None` |
| CPU fan | | LHM (motherboard Super I/O) | `None` |
| GPU temp / load / clock / fan | NVML (NVIDIA) | LHM (AMD, Intel) | PDH GPU Engine untuk load → `None` |
| Daya GPU | NVML `power_usage` (NVIDIA) | | `None` |
| RAM load (%) dan RAM terpakai (GB) | sysinfo | | |
| Net up/down | sysinfo `Networks` | | |
| Daya total | baterai saat discharge (laptop) | LHM: CPU package + GPU board (estimasi) | `None` |

sysinfo hanya dipakai untuk `refresh_cpu_usage`, `refresh_memory`, dan `Networks::refresh`. `Components` tidak dipakai karena di Windows ia membaca lewat WMI.

NVML dimuat saat runtime (`nvml.dll` dari driver) dan membaca GPU pertama. Kalau driver hanya melaporkan kecepatan kipas dalam persen, RPM tetap `None`; persentase tidak dikonversi ke RPM karangan.

## 🧩 Model data

```rust
pub struct Reading { value: Option<f32>, source: SourceId, quality: Quality } // Measured | Estimated
pub struct Snapshot { seq: u64, at_ms: u64, readings: [Reading; SensorId::COUNT] } // Copy, tanpa heap

pub trait Provider: Send {
    fn covers(&self) -> SensorSet;
    fn sample(&mut self, wanted: SensorSet, out: &mut Snapshot) -> Result<(), ProviderError>;
}
```

`SensorId` dan `SensorSet` sudah ada di `sd-core::sensor`.

## 🛟 Resolver dan ketahanan

- Per indikator: sumber pertama dalam urutan yang mengisi `Some` yang dipakai, dan namanya dicatat di `Reading::source`.
- Provider yang tidak menutupi satu pun indikator aktif tidak dipanggil. Setelah 60 detik menganggur, resource-nya dilepas (`nvmlShutdown`, `PdhCloseQuery`).
- `ProviderError::Unavailable`: provider dikeluarkan dari rantai sampai aplikasi dimulai ulang.
- `ProviderError::Transient`: setelah 3 kegagalan beruntun, provider diberi jeda 5 s, lalu berlipat dua sampai maksimal 5 menit. Satu keberhasilan mereset hitungan.
- `sample()` dibungkus `catch_unwind`. Panic membuat provider dimatikan untuk sesi tersebut dan dicatat ke log.

Urutan rantai di kode: NVML, sysinfo, baterai, helper LHM, performance counter, zona termal ACPI.

## 🧵 Thread dan channel

- Interval default 1000 ms, dibatasi 500 sampai 5000 ms.
- **Ke UI:** `sync_channel(1)` + `try_send`. Kalau UI belum mengambil snapshot sebelumnya, snapshot baru dibuang; setelah terkirim, satu `PostMessageW` membangunkan thread UI.
- **Dari UI:** channel `bounded(8)` untuk `SetEnabled(SensorSet)`, `SetInterval`, `Pause`, `Resume`, dan `Shutdown`.
- Thread mulai dalam keadaan jeda. Polling hanya berjalan selama ada yang menampilkan nilainya: notch terbuka dengan **Indikator di notch** menyala, atau mode mini aktif. Saat jeda, semua provider melepas resource-nya.
- Riwayat untuk sparkline: ring buffer 120 sampel per indikator di sisi UI, ukurannya tetap.

## 🔌 Prioritas 2: helper LibreHardwareMonitor

Proses .NET 8 terpisah (`helper/`) yang memakai LibreHardwareMonitorLib 0.9.6 (MPL-2.0). Sensor CPU dan motherboard butuh driver PawnIO (`winget install PawnIO`).

**Siapa memiliki apa.** Aplikasi (tanpa hak admin) membuat shared memory dan pipe; helper (dengan hak admin) tersambung ke keduanya. Dengan begitu objek-objek ini memakai keamanan bawaan milik pengguna, dan helper yang dijalankan sebagai pengguna yang sama tetap boleh membukanya. Tidak perlu SDDL atau label integritas khusus.

**Data: shared memory**
- Nama `Local\SerenityDock.Hw.v1`, 4096 byte, ditulis helper dan dibaca aplikasi.
- Header 32 byte: `magic` (`"SDHW"`), `version`, `count`, `seq` (seqlock; ganjil saat ditulis), `helper_pid`, `heartbeat_ms` (`GetTickCount64`), `flags`. Lalu maksimal 64 entri `{ sensor_id: u16, quality: u8, _: u8, value: f32 }`.
- Penulis: `seq` dinaikkan secara atomik (menjadi ganjil), isi ditulis, lalu `seq` dinaikkan lagi (menjadi genap).
- Pembaca: baca `seq`, salin isi, baca `seq` lagi. Kalau berbeda atau ganjil, coba ulang maksimal 3 kali, lalu lewati tick ini.
- Heartbeat yang lebih tua dari 3× interval + 1 detik: nilai helper dianggap kosong.
- Vektor byte emas di `helper.rs` dan `ProtocolTests.cs` memastikan kedua sisi memakai tata letak yang sama.

**Kontrol: named pipe** `\\.\pipe\SerenityDock.HwHelper.<session>`
- Satu arah, aplikasi ke helper. Pesan 16 byte: `Config { interval_ms, wanted }` atau `Bye`.
- `FILE_FLAG_FIRST_PIPE_INSTANCE` dan `PIPE_REJECT_REMOTE_CLIENTS`: tidak ada proses lain yang bisa menyerobot nama pipe, dan koneksi dari jaringan ditolak.
- Helper memeriksa lewat `GetNamedPipeServerProcessId` bahwa pemilik pipe adalah `serenitydock.exe` (atau `sd-probe.exe` untuk diagnosis) di folder induk helper. Kalau bukan, helper keluar.

**Siklus hidup**
- `serenitydock --install-helper` mendaftarkan task `SerenityDock\HwHelper` (run level tertinggi, tanpa batas waktu, tetap jalan saat memakai baterai) dengan satu kali persetujuan UAC.
- Saat polling berjalan (lihat di atas) dan ada indikator yang hanya bisa diisi helper, aplikasi menjalankan `schtasks /Run`. Kalau task belum terpasang, aplikasi mencatat sekali di log lalu mencoba lagi dengan jeda yang memanjang (30 detik sampai 10 menit).
- Saat polling dijeda, aplikasi mengirim `Config` dengan set kosong: helper berhenti membaca perangkat keras tapi tetap tersambung, sehingga nilai langsung muncul lagi saat polling berjalan kembali.
- Saat aplikasi keluar, aplikasi mengirim `Bye` dan pipe ditutup; helper keluar.

**Pemetaan di helper (`SensorMap.cs`)**
- Suhu CPU: `CPU Package` (Intel), `Core (Tctl/Tdie)` (AMD), lalu `Core Max` atau `Core Average`.
- Kipas CPU: header bernama "CPU". Kalau tidak ada, header kipas pertama yang berputar, ditandai estimasi.
- GPU: AMD lebih dulu, lalu Intel, lalu NVIDIA (NVIDIA biasanya sudah terisi oleh NVML di Prioritas 1).
- Daya total: PSU yang termonitor (misalnya Corsair dengan koneksi USB). Kalau tidak ada, daya package CPU ditambah daya setiap GPU, ditandai estimasi.

## ✅ Verifikasi

- Linux (unit): urutan fallback, transisi breaker dengan jam palsu, provider tidak dipanggil saat indikatornya mati, batas interval, konversi satuan (mW→W, kHz→MHz).
- Protokol: offset dan ukuran dikunci dengan `const assert`; vektor emas frame dan pesan kontrol; seqlock dengan penulis palsu (stabil, berpindah di tengah salinan, terus menulis); heartbeat basi; versi dan magic salah; id tak dikenal dan NaN dibuang.
- Windows CI: buka-tutup PDH 1000× dengan `GetProcessHandleCount` stabil; NVML tidak ada menghasilkan `Unavailable`; roundtrip SHM + pipe dengan helper palsu di Rust.
- Helper: xUnit untuk vektor emas, encoder, pesan kontrol, dan aturan pemetaan sensor (`dotnet test helper/SerenityDock.HwHelper.Tests`), dijalankan di CI Windows.
- Manual: `sd-probe` mencetak setiap indikator beserta sumbernya di PC pengguna.
- Panic di thread sensor ditangkap dan provider-nya dimatikan; panic hook aplikasi mengenali thread `sd-sensors` dan tidak memulihkan taskbar untuk panic semacam itu.
