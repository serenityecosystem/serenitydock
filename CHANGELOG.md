# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/), versions follow [SemVer](https://semver.org/).

## [Unreleased]

### Changed
- Pemegang hak cipta di LICENSE, NOTICE, README, dan helper: © 2026 Serenity Creative Labs, part of Serenity Ecosystem.

### Added (Fase 5)
- Notch tiga tingkat: pil, ringkas, dan panel indikator (`sd-core::notch`, dengan uji tata letak dan hit test).
- Panel: kotak per kategori dengan nilai, grafik satu menit, dan sakelar. Ketuk kotak untuk menyalakan atau mematikan indikator; disimpan otomatis.
- Nilai estimasi ditandai ≈ di panel.
- `gfx::graph` dan `gfx::stroke_rounded`; teks rata kanan.

### Added (Fase 4b)
- Helper perangkat keras .NET 8 (`helper/`) berbasis LibreHardwareMonitorLib 0.9.6: suhu CPU, kipas CPU, GPU AMD dan Intel, daya total.
- Protokol app-helper di `sd-sensors::helper`: shared memory dengan seqlock, pipe kontrol, vektor emas yang diuji di Rust dan C#.
- `HelperBridge` di rantai sensor; helper dijalankan lewat Task Scheduler saat dibutuhkan dan diam saat notch tertutup.
- `serenitydock --install-helper` dan `--uninstall-helper`; `scripts/build-helper.ps1`.
- CI membangun dan menguji helper; rilis menyertakannya di folder `hwhelper`.
- `sd-probe` menampilkan status helper perangkat keras.

### Added (Fase 4a)
- Crate `sd-sensors`: rantai provider, circuit breaker, thread polling dengan channel berkapasitas tetap, riwayat berukuran tetap, format nilai.
- Provider sysinfo (beban CPU, RAM, jaringan), NVML (GPU NVIDIA), performance counter (clock CPU, beban GPU lain), zona termal ACPI, baterai.
- Notch yang terbuka menampilkan indikator yang aktif; polling hanya saat notch terbuka.
- Alat `sd-probe`.

### Changed
- README dan roadmap dalam bahasa Inggris (`README.md`, `docs/ROADMAP.md`) dan Indonesia (`README.id.md`, `docs/ROADMAP.id.md`).
- Logo baru; owner dan author `serenityecosystem`.

### Added (Fase 3)
- Bar berisi aplikasi tersemat dan jendela yang terbuka, dikelompokkan per aplikasi, dengan ikon dari shell Windows.
- Pin taskbar Windows disalin saat pertama kali dijalankan.
- Klik untuk membuka, membawa ke depan, meminimalkan, atau beralih jendela; tombol menu Start.
- Menu klik kanan menggantikan klik kanan yang langsung keluar.
- AppBar: jendela maximize berhenti di atas bar (`taskbar.reserve_space`).
- Mode taskbar Windows `auto_hide` dan `hidden`, dengan pemulihan di semua jalur keluar dan `--restore-taskbar`.
- Hotkey darurat Ctrl+Alt+Shift+R.
- Bar dan notch bersembunyi saat ada aplikasi layar penuh.
- `taskbar.alignment`, `taskbar.pins_imported`.

### Changed
- README dan roadmap ditata ulang; status fase kini diperbarui di dalam PR fase itu sendiri.
- Opasitas bawaan turun dari 0.72 ke 0.45 agar efek kaca terlihat tanpa harus mengubah pengaturan.
- Menu klik kanan mengikuti tema terang atau gelap.

### Added (Fase 2)
- Bar dan notch sebagai jendela popup non-aktif dengan pohon visual Windows.UI.Composition.
- Backdrop Mica, Acrylic, Glass (blur Gaussian yang bisa diatur) dan Solid; fallback acrylic DWM di Windows 10 dan solid saat efek transparansi dimatikan.
- Sudut membulat anti-aliased, garis tepi 1 px, warna mengikuti tema terang/gelap.
- Notch melebar saat hover/tap dengan animasi spring; jam dan tanggal sesuai locale pengguna.
- Muat ulang otomatis `config.toml` saat file berubah.
- Ukuran untuk mode sentuh (`touch.mode`).
- Manifest aplikasi: per-monitor DPI v2, Windows 10/11, UTF-8, asInvoker.
- Satu instance per sesi; `--headless`; dialog error saat start-up gagal.
- Test runtime Windows untuk kebocoran handle/GDI (`cargo test -p sd-win --test surfaces -- --ignored`).

### Added
- Cargo workspace with shared lint rules (`sd-core`, `sd-log`, `sd-app`).
- Settings file `config.toml`: schema v1, migration runner, value clamping, atomic save, corrupt-file quarantine, read-only mode for files from newer versions.
- Save debouncer for settings changes.
- Size-capped rotating log file (2 MB × 4 at most).
- `serenitydock --check-config`, `--paths`, `--version`.
- Portable mode via `serenitydock.portable` next to the executable.
- CI for Windows x64, Windows ARM64 and Linux (core crates); tag-triggered release workflow.
