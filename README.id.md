<div align="center">

<img src="docs/assets/logo.png" width="120" alt="Logo Serenity Dock">

# Serenity Dock (PENDING/ON HOLD)

Notch dinamis dan taskbar untuk Windows 10 dan 11, ditulis dalam Rust native.

[![CI](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml/badge.svg)](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml)
[![Lisensi](https://img.shields.io/badge/lisensi-Apache--2.0-3b82f6)](LICENSE)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9)](#persyaratan)
[![Arsitektur](https://img.shields.io/badge/arsitektur-x64%20%7C%20ARM64-6366f1)](#persyaratan)

[English](README.md) · **Bahasa Indonesia**

[Instalasi](#instalasi) · [Pemakaian](#pemakaian) · [Pengaturan](#pengaturan) · [Roadmap](docs/ROADMAP.id.md)

</div>

> [!NOTE]
> Masih dalam pengembangan: Fase 5 dari 7 sudah selesai. Lihat [roadmap](docs/ROADMAP.id.md).

## Fitur

| Fitur | Status |
|---|---|
| Bar dengan aplikasi tersemat dan jendela terbuka | Tersedia |
| Area layar dicadangkan, jendela maximize berhenti di atas bar | Tersedia |
| Taskbar Windows: berdampingan, auto-hide, atau disembunyikan, selalu dipulihkan saat keluar | Tersedia |
| Notch dengan jam, tanggal, dan animasi pegas | Tersedia |
| Backdrop Mica, Acrylic, Glass, atau Solid dengan opasitas dan blur yang bisa diatur | Tersedia |
| Ukuran untuk layar sentuh | Tersedia |
| Beban dan clock CPU, GPU (NVIDIA), RAM, jaringan, daya baterai | Tersedia |
| Suhu dan kipas CPU, GPU AMD dan Intel, daya PC desktop (helper perangkat keras) | Tersedia |
| Panel indikator di notch: kotak per kategori, grafik satu menit, ketuk untuk menyalakan atau mematikan tiap indikator | Tersedia |
| Jendela pengaturan, ikon tray, start with Windows, multi-monitor | Fase 6 |

## Persyaratan

- Windows 10 1803 atau lebih baru, atau Windows 11; x64 atau ARM64.
- Mica dan Glass butuh Windows 11. Di Windows 10 keduanya memakai acrylic DWM.

## Instalasi

Build siap pakai akan tersedia di [Releases](https://github.com/serenityecosystem/serenitydock/releases). Untuk sekarang, build dari kode sumber dengan [Rust](https://rustup.rs) (toolchain MSVC) dan Visual Studio Build Tools 2022 dengan workload *Desktop development with C++*:

```powershell
git clone https://github.com/serenityecosystem/serenitydock.git
cd serenitydock
cargo build --release --workspace
```

Hasilnya `target\release\serenitydock.exe`. Untuk ARM64, tambahkan *MSVC ARM64 build tools* lalu jalankan `cargo build --release --workspace --target aarch64-pc-windows-msvc`.

### Helper perangkat keras (opsional)

Suhu CPU, kecepatan kipas, GPU AMD dan Intel, serta daya PC desktop dibaca oleh helper kecil berbasis [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor). Helper berjalan dengan hak administrator lewat Task Scheduler, jadi Serenity Dock sendiri tidak pernah memerlukannya.

```powershell
winget install Microsoft.DotNet.SDK.8     # sekali, untuk mem-build helper
winget install PawnIO                     # sekali, driver untuk sensor CPU dan motherboard
powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1
target\release\serenitydock.exe --install-helper
```

`--install-helper` meminta persetujuan administrator satu kali. Setelah itu aplikasi menjalankan helper saat notch dibuka dan menghentikannya saat aplikasi ditutup. Build rilis sudah menyertakan helper di folder `hwhelper`.

> [!TIP]
> Error `dlltool.exe: program not found` berarti Rust memakai toolchain GNU. Jalankan `rustup set default-host x86_64-pc-windows-msvc`, lalu `cargo clean` dan build ulang.

## Pemakaian

| Aksi | Hasil |
|---|---|
| Klik aplikasi | Membuka aplikasi, atau membawa jendelanya ke depan |
| Klik aplikasi yang aktif | Meminimalkan; dengan beberapa jendela, beralih ke jendela berikutnya |
| Klik tombol titik-titik di kiri | Membuka menu Start |
| Klik kanan aplikasi | Jendela baru, sematkan atau lepas, tutup |
| Klik kanan area kosong atau notch | Buka pengaturan, keluar |
| Sorot atau sentuh notch | Menampilkan jam, tanggal, dan ringkasan bacaan |
| Klik atau sentuh notch yang terbuka | Membuka panel indikator |
| Sentuh kotak di panel | Menyalakan atau mematikan indikator itu (tersimpan otomatis) |
| Klik baris atas panel, atau jauhkan kursor | Menutup panel |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | Keluar dan mengembalikan taskbar Windows |

Bar dan notch bersembunyi saat ada aplikasi layar penuh.

| Perintah | Fungsi |
|---|---|
| `serenitydock --restore-taskbar` | Mengembalikan taskbar Windows setelah aplikasi dihentikan paksa |
| `serenitydock --install-helper` | Memasang helper perangkat keras (minta persetujuan administrator satu kali) |
| `serenitydock --uninstall-helper` | Menghapus helper perangkat keras |
| `serenitydock --check-config` | Memeriksa `config.toml` |
| `serenitydock --paths` | Menampilkan lokasi pengaturan, log, dan state |
| `sd-probe` | Menampilkan semua bacaan perangkat keras di PC ini beserta sumbernya |

## Pengaturan

Pengaturan ada di `%APPDATA%\SerenityDock\config.toml` dan diterapkan dalam satu detik setelah disimpan. Klik kanan bar lalu pilih **Buka pengaturan**.

| Kunci | Nilai | Bawaan |
|---|---|---|
| `appearance.backdrop` | `mica`, `acrylic`, `glass`, `solid` | `acrylic` |
| `appearance.opacity` | `0.0` sampai `1.0` | `0.45` |
| `appearance.blur` | `0` sampai `100` (khusus Glass) | `40` |
| `appearance.corner_radius` | `0` sampai `24` | `12` |
| `appearance.theme` | `system`, `light`, `dark` | `system` |
| `taskbar.native_taskbar` | `coexist`, `auto_hide`, `hidden` | `coexist` |
| `taskbar.reserve_space` | `true`, `false` | `true` |
| `taskbar.edge` | `bottom`, `top` | `bottom` |
| `taskbar.alignment` | `center`, `start` | `center` |
| `touch.mode` | `auto`, `always`, `never` | `auto` |
| `sensors.interval_ms` | `500` sampai `5000` | `1000` |
| `sensors.indicators.*` | `true`, `false` per indikator | semua `true` |
| `sensors.use_hardware_helper` | `true`, `false` | `true` |

> [!IMPORTANT]
> Dengan `native_taskbar = "hidden"`, ikon tray dan jam Windows ikut tersembunyi. Area tray di bar direncanakan di Fase 6.

Log: `%LOCALAPPDATA%\SerenityDock\logs\`. Mode portabel: buat file kosong `serenitydock.portable` di sebelah file exe.

## Roadmap

| Fase | Isi | Status |
|:--:|---|:--:|
| 0–3 | Arsitektur, fondasi, render, taskbar | Selesai |
| 4a | Sensor bawaan | Selesai |
| 4b | Helper LibreHardwareMonitor | Selesai |
| 5 | Panel indikator di notch | Selesai |
| 6 | Pengaturan, tray, autostart, multi-monitor | Berikutnya |
| 7 | Uji ketahanan dan rilis 1.0 | Direncanakan |

Rincian: [docs/ROADMAP.id.md](docs/ROADMAP.id.md).

## Pengembangan

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`crates/sd-core` berisi logika tanpa Windows API, `crates/sd-sensors` rantai sensor dan protokol helper, `crates/sd-win` semua kode Windows API (satu-satunya crate dengan `unsafe`), `crates/sd-app` executable-nya, dan `helper/` helper perangkat keras .NET (`dotnet test helper/SerenityDock.HwHelper.Tests`). Lihat [arsitektur](docs/ARCHITECTURE.md), [sensor](docs/SENSORS.md), dan [pengujian](docs/TESTING.md).

## Lisensi

© 2026 Serenity Creative Labs, part of Serenity Ecosystem.

[Apache License 2.0](LICENSE). Serenity Dock adalah proyek independen milik [serenityecosystem](https://github.com/serenityecosystem), ditulis dari nol. Helper perangkat keras memakai LibreHardwareMonitorLib dengan lisensi MPL-2.0; lihat [NOTICE](NOTICE).
