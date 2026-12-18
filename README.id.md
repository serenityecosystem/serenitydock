<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo.png">
  <img src="docs/assets/logo-light.png" width="120" alt="Logo Serenity Dock">
</picture>

# Serenity Dock

Notch dinamis dan taskbar untuk Windows 10 dan 11, ditulis dalam Rust native.

[![CI](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml/badge.svg)](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml)
[![Lisensi](https://img.shields.io/badge/lisensi-Apache--2.0-3b82f6)](LICENSE)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9)](#-kebutuhan)
[![Arsitektur](https://img.shields.io/badge/arsitektur-x64%20%7C%20ARM64-6366f1)](#-kebutuhan)

[English](README.md) · **Bahasa Indonesia**

[Pemasangan](#-pemasangan) · [Cara pakai](#%EF%B8%8F-cara-pakai) · [Pengaturan](#%EF%B8%8F-pengaturan) · [Roadmap](docs/ROADMAP.id.md)

</div>

> [!NOTE]
> 🚧 Masih dalam pengembangan: Fase 6a dikerjakan dalam enam langkah; langkah 6a.1 sampai 6a.3 sudah selesai. Lihat [roadmap](docs/ROADMAP.id.md).

## ✨ Fitur

| | Fitur | Status |
|:--:|---|:--:|
| 🧭 | Bar berisi aplikasi tersemat dan jendela yang terbuka, tombol Start ikut di tengah; ikon bisa diseret untuk diurutkan, file bisa dijatuhkan ke ikon untuk dibuka | ✅ |
| 📐 | Menempati tempat taskbar Windows: jendela maximize, Start, dan Quick Settings berhenti tepat di garis dock; ukurannya mengikuti setelan taskbar Windows (termasuk tombol kecil) | ✅ |
| 🪟 | Taskbar Windows disembunyikan selama dock tampil, selalu dipulihkan saat keluar | ✅ |
| 🫧 | Notch dengan jam, tanggal, dan animasi pegas | ✅ |
| 🎨 | Latar Mica, Acrylic, Glass, atau Solid dengan opasitas dan blur yang bisa diatur | ✅ |
| 🌡️ | Bacaan CPU, GPU, RAM (GB dan %), jaringan, dan daya, tanpa WMI | ✅ |
| 📊 | Panel indikator di notch dengan grafik satu menit (bawaannya mati, `notch.indicators`) | ✅ |
| ⚙️ | Jendela pengaturan ringkas dengan slider, ikon tray, mulai bersama Windows | ✅ |
| 🫥 | Kaca buram buatan sendiri di pengaturan, panel tray, dan menu klik kanan, seperti menu Windows 11 | ✅ |
| 🔔 | Ikon tray, jaringan, volume, dan baterai di bar, lengkap dengan panah untuk ikon tersembunyi | ✅ |
| 🪶 | Mode mini: tabel kecil bacaan sensor dengan warna peringatan, bisa digeser ke monitor mana pun, opsional selalu di atas | ✅ |
| 🌐 | Bahasa Indonesia atau English untuk semua teks Serenity Dock, diganti langsung dari pengaturan; tooltip di ikon tray | ✅ |
| 🙂 | Maskot di notch yang ekspresinya mengikuti bacaan sensor | 🔜 6a.4 |
| 🌊 | Animasi hover, pantulan, dan indikator yang meluncur di taskbar | 🔜 6a.5 |
| 🖥️ | Bar dan notch di monitor yang kamu pilih | 🔜 6a.6 |

## 💻 Kebutuhan

- Windows 10 1803 atau lebih baru, atau Windows 11; x64 atau ARM64.
- Mica dan Glass butuh Windows 11. Di Windows 10 keduanya diganti acrylic.

## 📦 Pemasangan

Build siap pakai akan tersedia di [Releases](https://github.com/serenityecosystem/serenitydock/releases). Sementara itu, build dari kode sumber dengan [Rust](https://rustup.rs) (toolchain MSVC) dan Visual Studio Build Tools 2022 dengan *Desktop development with C++*:

```powershell
git clone https://github.com/serenityecosystem/serenitydock.git
cd serenitydock
cargo build --release --workspace
```

Untuk memperbarui clone dari `serenitydock*.zip` yang diunduh, jalankan `powershell -ExecutionPolicy Bypass -File scripts\update-from-zip.ps1`: skrip mencari zip terbaru di Downloads dan berhenti di masalah pertama.

Aplikasinya ada di `target\release\serenitydock.exe`. Untuk ARM64, tambahkan *MSVC ARM64 build tools* lalu jalankan `cargo build --release --workspace --target aarch64-pc-windows-msvc`.

### 🌡️ Helper perangkat keras (opsional)

Suhu CPU, kecepatan kipas, GPU AMD dan Intel, serta daya PC desktop dibaca oleh helper kecil berbasis [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor). Helper berjalan dengan hak administrator lewat Task Scheduler, jadi Serenity Dock sendiri tidak pernah memerlukannya.

```powershell
winget install Microsoft.DotNet.SDK.8     # sekali, untuk mem-build helper
winget install PawnIO                     # sekali, driver untuk sensor CPU dan motherboard
powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1
target\release\serenitydock.exe --install-helper
```

`--install-helper` meminta persetujuan administrator satu kali. Setelah itu aplikasi menjalankan helper saat butuh bacaan dan menghentikannya saat aplikasi ditutup. Build rilis sudah menyertakan helper di folder `hwhelper`.

> [!TIP]
> 💡 Error `dlltool.exe: program not found` berarti Rust memakai toolchain GNU. Jalankan `rustup set default-host x86_64-pc-windows-msvc`, lalu `cargo clean` dan build ulang.

## 🖱️ Cara pakai

| Aksi | Hasil |
|---|---|
| Klik aplikasi | Membuka aplikasi, atau membawa jendelanya ke depan |
| Klik aplikasi yang aktif | Meminimalkan; kalau jendelanya lebih dari satu, pindah ke jendela berikutnya |
| Klik tombol titik-titik (tombol pertama) | Membuka menu Start |
| Klik kanan aplikasi | Jendela baru, sematkan atau lepas, tutup |
| Klik kanan area kosong atau notch | Pengaturan, keluar |
| Klik ikon tray | Membuka pengaturan |
| Klik kanan ikon tray | Pengaturan, mulai bersama Windows, keluar |
| Klik atau klik kanan ikon di area tray bar | Sama seperti di taskbar Windows |
| Klik panah | Menampilkan ikon tray yang disembunyikan Windows |
| Klik ikon jaringan, volume, dan baterai | Membuka Quick Settings Windows |
| Sorot atau sentuh notch | Jam, tanggal, dan ringkasan bacaan |
| Klik atau sentuh notch yang terbuka | Membuka panel indikator |
| Sentuh kotak di panel | Menyalakan atau mematikan indikator itu (tersimpan otomatis) |
| Klik baris atas panel, atau jauhkan kursor | Menutup panel |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | Keluar dan memulihkan taskbar Windows |

Bar dan notch menyingkir saat ada aplikasi layar penuh.

| Perintah | Fungsi |
|---|---|
| `serenitydock --restore-taskbar` | Memulihkan taskbar Windows setelah aplikasi dimatikan paksa |
| `serenitydock --install-helper` | Memasang helper perangkat keras (persetujuan administrator satu kali) |
| `serenitydock --uninstall-helper` | Menghapus helper perangkat keras |
| `serenitydock --check-config` | Memeriksa `config.toml` |
| `serenitydock --paths` | Menampilkan lokasi pengaturan, log, dan state |
| `sd-probe` | Menampilkan semua bacaan perangkat keras di PC ini beserta sumbernya |

## ⚙️ Pengaturan

Klik ikon Serenity Dock di area tray, atau klik kanan ikon itu lalu pilih **Pengaturan**. Keluar ada di menu yang sama: **Keluar dari Serenity Dock**. Bahasa dipilih di Umum › **Bahasa**; bawaannya Bahasa Indonesia. Setiap perubahan langsung berlaku dan tersimpan otomatis ke `%APPDATA%\SerenityDock\config.toml`. File itu juga bisa diedit manual dan diterapkan dalam satu detik setelah disimpan; beberapa opsi lanjutan, seperti aplikasi tersemat, hanya ada di sana.

| Kunci | Nilai | Bawaan |
|---|---|---|
| `appearance.backdrop` | `mica`, `acrylic`, `glass`, `solid` | `acrylic` |
| `appearance.opacity` | `0.0` sampai `1.0` | `0.45` |
| `appearance.blur` | `0` sampai `100` (khusus Glass) | `40` |
| `appearance.corner_radius` | `0` sampai `24` | `12` |
| `appearance.theme` | `system`, `light`, `dark` | `system` |
| `taskbar.edge` | `bottom`, `top` | `bottom` |
| `taskbar.alignment` | `center`, `start` | `center` |
| `general.language` | `id` (Bahasa Indonesia), `en` (English) | `id` |
| `general.start_with_windows` | `true`, `false` | `false` |
| `sensors.interval_ms` | `500` sampai `5000` | `1000` |
| `sensors.indicators.*` | `true`, `false` per indikator (14 indikator) | semua `true` |
| `sensors.use_hardware_helper` | `true`, `false` | `true` |
| `notch.indicators` | `true`, `false` (baris sensor di notch) | `false` |
| `mini.enabled` | `true`, `false` | `false` |
| `mini.always_on_top` | `true`, `false` | `true` |
| `mini.position` | `[x, y]` dalam piksel layar, diisi saat digeser | kanan atas |

> [!IMPORTANT]
> 🔔 Selama bar tampil, Serenity Dock adalah taskbar-nya. Di tepi bawah, dock menempati ruang milik taskbar Windows sendiri, jadi Windows menjaga jendela maximize, Start, dan panel-panelnya tepat di atas dock. Ikon tray diterima Serenity Dock lalu setiap pesannya diteruskan ke Windows, jadi tray Windows tetap lengkap; tidak ada bagian Windows yang diganti atau diubah. Matikan **Tampilkan bar** atau keluar, dan taskbar Windows kembali seperti semula. Jam ada di notch.

📁 Log: `%LOCALAPPDATA%\SerenityDock\logs\`. Mode portabel: taruh file kosong bernama `serenitydock.portable` di sebelah executable.

## 🗺️ Roadmap

| Fase | Cakupan | Status |
|:--:|---|:--:|
| 0–3 | Arsitektur, fondasi, rendering, taskbar | ✅ Selesai |
| 4a | Sensor bawaan | ✅ Selesai |
| 4b | Helper LibreHardwareMonitor | ✅ Selesai |
| 5 | Panel indikator di notch | ✅ Selesai |
| 6a | Pengaturan, area tray, mini mode, maskot, animasi, multi-monitor | 🚧 Dikerjakan |
| 7 | Uji ketahanan dan rilis 1.0 | ⏳ Direncanakan |

Detail: [docs/ROADMAP.id.md](docs/ROADMAP.id.md).

## 🛠️ Pengembangan

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

| Folder | Isi |
|---|---|
| `crates/sd-core` | Logika tanpa Windows API: pengaturan, tata letak, animasi |
| `crates/sd-sensors` | Rantai sensor dan protokol helper |
| `crates/sd-win` | Semua panggilan Windows API; satu-satunya crate dengan `unsafe` |
| `crates/sd-app` | Executable-nya |
| `helper/` | Helper perangkat keras .NET (`dotnet test helper/SerenityDock.HwHelper.Tests`) |

Lebih lanjut di [arsitektur](docs/ARCHITECTURE.id.md), [sensor](docs/SENSORS.id.md), dan [pengujian](docs/TESTING.id.md).

## 📄 Lisensi

© 2026 Serenity Creative Labs, part of Serenity Ecosystem.

[Apache License 2.0](LICENSE). Serenity Dock adalah proyek independen milik [serenityecosystem](https://github.com/serenityecosystem), ditulis dari nol. Helper perangkat keras memakai LibreHardwareMonitorLib dengan lisensi MPL-2.0; lihat [NOTICE](NOTICE).
