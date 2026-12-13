<div align="center">

<img src="docs/assets/logo.svg" width="112" alt="Logo Serenity Dock">

# Serenity Dock

Notch dinamis dan taskbar untuk Windows 10 dan 11.<br>
Ditulis dalam Rust dan berjalan native, tanpa WebView.

[![CI](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml/badge.svg)](https://github.com/serenityecosystem/serenitydock/actions/workflows/ci.yml)
[![Lisensi](https://img.shields.io/badge/lisensi-Apache--2.0-3b82f6)](LICENSE)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9)](#persyaratan)
[![Arsitektur](https://img.shields.io/badge/arsitektur-x64%20%7C%20ARM64-6366f1)](#persyaratan)
[![Rust](https://img.shields.io/badge/Rust-1.97-e45c2b)](rust-toolchain.toml)

[Instalasi](#instalasi) · [Pemakaian](#pemakaian) · [Pengaturan](#pengaturan) · [Roadmap](docs/ROADMAP.md) · [Pengujian](docs/TESTING.md)

</div>

> [!NOTE]
> Serenity Dock masih dalam pengembangan. Fase 3 dari 7 sudah selesai: bar sudah bisa menggantikan taskbar Windows. Indikator perangkat keras menyusul di Fase 4. Rincian setiap fase ada di [Roadmap](docs/ROADMAP.md).

<br>

## Sekilas

Serenity Dock terdiri dari dua bagian. **Bar** di tepi bawah atau atas layar berisi aplikasi yang disematkan dan jendela yang sedang terbuka. **Notch** di tengah atas layar menampilkan jam dan melebar saat disentuh atau disorot kursor.

Keduanya memakai backdrop kaca (Mica, Acrylic, atau Glass dengan blur yang bisa diatur), sudut membulat, dan warna yang mengikuti tema Windows. Saat tidak ada animasi, aplikasi tidur di message loop dan tidak memakai CPU.

| Fitur | Status |
|---|---|
| Bar dengan aplikasi tersemat dan jendela aktif | Tersedia |
| Reservasi area layar lewat AppBar, jendela maximize berhenti di atas bar | Tersedia |
| Taskbar Windows: berdampingan, auto-hide, atau disembunyikan | Tersedia |
| Pemulihan taskbar Windows saat keluar, crash, logoff, atau Explorer restart | Tersedia |
| Notch dengan jam, tanggal, dan animasi pegas | Tersedia |
| Backdrop Mica, Acrylic, Glass, Solid dengan opasitas dan blur | Tersedia |
| Ukuran sentuh (`touch.mode`) | Tersedia |
| Indikator CPU, GPU, RAM, jaringan, dan daya | Fase 4 |
| Panel indikator di notch | Fase 5 |
| Jendela pengaturan, ikon tray, Start with Windows, multi-monitor | Fase 6 |

## Persyaratan

- Windows 10 versi 1803 atau lebih baru, atau Windows 11.
- Prosesor x64 atau ARM64.
- Efek Mica dan Glass hanya tersedia di Windows 11. Di Windows 10 keduanya otomatis memakai acrylic bawaan DWM.

## Instalasi

Rilis siap pakai akan tersedia di halaman [Releases](https://github.com/serenityecosystem/serenitydock/releases). Sampai saat itu, build dari kode sumber.

**Yang dibutuhkan**
- [Rust](https://rustup.rs) dengan toolchain MSVC. Versinya dipasang otomatis sesuai `rust-toolchain.toml`.
- Visual Studio Build Tools 2022 dengan workload *Desktop development with C++*. Untuk ARM64, tambahkan komponen *MSVC ARM64 build tools*.

**Build**

```powershell
git clone https://github.com/serenityecosystem/serenitydock.git
cd serenitydock
cargo build --release
```

Hasilnya ada di `target\release\serenitydock.exe`. Untuk ARM64:

```powershell
rustup target add aarch64-pc-windows-msvc
cargo build --release --target aarch64-pc-windows-msvc
```

> [!TIP]
> Muncul error `dlltool.exe: program not found`? Toolchain Rust Anda memakai varian GNU. Jalankan `rustup set default-host x86_64-pc-windows-msvc`, lalu `cargo clean` dan build ulang.

## Pemakaian

| Aksi | Hasil |
|---|---|
| Klik ikon aplikasi | Membuka aplikasi, atau membawa jendelanya ke depan |
| Klik ikon aplikasi yang sedang aktif | Meminimalkan jendela; dengan beberapa jendela, beralih ke jendela berikutnya |
| Klik tombol titik-titik di ujung kiri | Membuka menu Start |
| Klik kanan ikon aplikasi | Jendela baru, sematkan atau lepas, tutup jendela |
| Klik kanan area kosong bar atau notch | Buka pengaturan, keluar. Warna menu mengikuti tema |
| Sorot atau sentuh notch | Notch melebar dan menampilkan jam besar serta tanggal |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>R</kbd> | Keluar darurat dan mengembalikan taskbar Windows |

Bar dan notch otomatis bersembunyi saat ada aplikasi layar penuh, misalnya game atau video.

**Opsi baris perintah**

| Perintah | Fungsi |
|---|---|
| `serenitydock` | Menjalankan aplikasi |
| `serenitydock --restore-taskbar` | Mengembalikan taskbar Windows bila proses sebelumnya dihentikan paksa |
| `serenitydock --check-config` | Memeriksa `config.toml` dan menampilkan nilai yang dikoreksi |
| `serenitydock --paths` | Menampilkan lokasi file pengaturan, log, dan state |
| `serenitydock --headless` | Menguji start-up tanpa membuka jendela |
| `serenitydock --version` | Menampilkan versi |

## Pengaturan

Pengaturan tersimpan di `%APPDATA%\SerenityDock\config.toml`. File ini boleh diedit dengan editor teks apa pun, dan perubahannya diterapkan ke aplikasi yang sedang berjalan dalam sekitar satu detik. Klik kanan pada bar lalu pilih **Buka pengaturan** untuk membukanya.

| Kunci | Nilai | Bawaan | Keterangan |
|---|---|---|---|
| `appearance.backdrop` | `mica`, `acrylic`, `glass`, `solid` | `acrylic` | Jenis latar. `solid` tanpa blur |
| `appearance.opacity` | `0.0` sampai `1.0` | `0.45` | Ketebalan lapisan warna. Makin kecil, makin terlihat kacanya |
| `appearance.blur` | `0` sampai `100` | `40` | Kekuatan blur, khusus `glass` |
| `appearance.corner_radius` | `0` sampai `24` | `12` | Radius sudut dalam piksel logis |
| `appearance.theme` | `system`, `light`, `dark` | `system` | Tema warna |
| `taskbar.native_taskbar` | `coexist`, `auto_hide`, `hidden` | `coexist` | Perlakuan terhadap taskbar Windows |
| `taskbar.reserve_space` | `true`, `false` | `true` | Jendela maximize berhenti di atas bar |
| `taskbar.edge` | `bottom`, `top` | `bottom` | Posisi bar |
| `taskbar.alignment` | `center`, `start` | `center` | Posisi ikon di bar |
| `taskbar.height` | `32` sampai `96` | `48` | Tinggi bar |
| `notch.expand_on_hover` | `true`, `false` | `true` | Notch melebar saat disorot |
| `touch.mode` | `auto`, `always`, `never` | `auto` | Ukuran elemen untuk layar sentuh |
| `sensors.interval_ms` | `500` sampai `5000` | `1000` | Jeda pembacaan sensor (Fase 4) |

Nilai di luar batas dikoreksi saat dimuat. File yang rusak dipindahkan ke `config.corrupt-<waktu>.toml`, lalu aplikasi memakai nilai bawaan.

> [!IMPORTANT]
> Dengan `native_taskbar = "hidden"`, ikon tray, jam sistem, dan pusat notifikasi milik Windows ikut tersembunyi sampai Serenity Dock ditutup. Area tray di bar sendiri direncanakan di Fase 6.

**Log dan mode portabel.** Log tersimpan di `%LOCALAPPDATA%\SerenityDock\logs\`, maksimal 2 MB per file dengan tiga salinan rotasi. Level log diatur lewat `general.log_level` atau variabel lingkungan `SERENITY_DOCK_LOG`. Untuk mode portabel, buat file kosong `serenitydock.portable` di sebelah `serenitydock.exe`; semua data akan disimpan di folder `data\` di sebelahnya.

## Roadmap

| Fase | Isi | Status |
|:--:|---|:--:|
| 0 | Bedah referensi dan rancangan arsitektur | Selesai |
| 1 | Fondasi: workspace, pengaturan, logging, CI | Selesai |
| 2 | Jendela dan render: backdrop, sudut, animasi | Selesai |
| 3 | Taskbar: AppBar, taskbar Windows, aplikasi dan jendela | Selesai |
| 4a | Sensor Prioritas 1: sysinfo, NVML, PDH, baterai | Berikutnya |
| 4b | Sensor Prioritas 2: helper LibreHardwareMonitor | Direncanakan |
| 5 | Panel indikator di notch | Direncanakan |
| 6 | Pengaturan, tray, autostart, multi-monitor | Direncanakan |
| 7 | Uji ketahanan, installer, rilis 1.0 | Direncanakan |

Isi lengkap dan syarat selesai setiap fase ada di [docs/ROADMAP.md](docs/ROADMAP.md).

## Pengembangan

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

| Folder | Isi |
|---|---|
| `crates/sd-core` | Logika tanpa Windows API: pengaturan, geometri, animasi, aturan taskbar |
| `crates/sd-log` | Logging ke file berotasi |
| `crates/sd-win` | Jendela, composition, DWM, AppBar, shell, info OS. Satu-satunya crate dengan `unsafe` |
| `crates/sd-app` | Executable `serenitydock` |
| `docs/` | [Arsitektur](docs/ARCHITECTURE.md), [desain sensor](docs/SENSORS.md), [roadmap](docs/ROADMAP.md), [pengujian](docs/TESTING.md) |

`unwrap`, `expect`, dan `panic!` ditolak lint di luar test, dan setiap blok `unsafe` wajib diberi komentar `// SAFETY:`. CI menjalankan semua pemeriksaan di Windows x64, Windows ARM64, dan Linux.

Rilis dibuat dengan push tag `vX.Y.Z`. Workflow **Release** mem-build kedua arsitektur, mengemas zip portabel beserta file SHA-256, lalu membuat draft release.

## Lisensi

Dirilis di bawah [Apache License 2.0](LICENSE). Lihat juga [NOTICE](NOTICE).

Nectar, Lucent, dan Windhawk dipelajari sebagai referensi teknis tentang API Windows. Tidak ada kode atau desain antarmuka yang diambil dari ketiganya.
