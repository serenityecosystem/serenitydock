# Roadmap

[English](ROADMAP.md) · **Bahasa Indonesia**

| Status | Arti |
|---|---|
| ✅ **Selesai** | Sudah masuk `main`, CI hijau, checklist manual lolos |
| 🚧 **Dikerjakan** | Sedang dibangun; langkah-langkahnya diuji satu per satu sebelum pull request |
| ⏳ **Direncanakan** | Belum dimulai |

Status sebuah fase diubah di dalam PR fase itu sendiri, dan PR baru di-merge setelah CI dan [checklist manual](TESTING.id.md) lolos. Jadi isi roadmap di `main` selalu sesuai dengan kode di `main`.

| Fase | Isi | Status |
|:--:|---|:--:|
| 0 | 🧱 Arsitektur | ✅ Selesai |
| 1 | 🧰 Fondasi | ✅ Selesai |
| 2 | 🎨 Jendela dan render | ✅ Selesai |
| 3 | 🧭 Taskbar | ✅ Selesai |
| 4a | 🌡️ Sensor bawaan | ✅ Selesai |
| 4b | 🔌 Helper LibreHardwareMonitor | ✅ Selesai |
| 5 | 📊 Panel indikator di notch | ✅ Selesai |
| 6a | ⚙️ Pengaturan, area tray, mini mode, maskot, animasi, multi-monitor | 🚧 Dikerjakan |
| 7 | 🛡️ Uji ketahanan dan rilis 1.0 | ⏳ Direncanakan |

## 🧱 0. Arsitektur: ✅ Selesai

Stack Rust native, pembagian crate, dan model thread di [ARCHITECTURE.id.md](ARCHITECTURE.id.md); desain sensor di [SENSORS.id.md](SENSORS.id.md).

## 🧰 1. Fondasi: ✅ Selesai

- Workspace Cargo dengan aturan lint bersama.
- `config.toml` dengan versi skema, migrasi, koreksi nilai, simpan atomik, dan karantina file rusak.
- Log berotasi dengan batas ukuran.
- CI di Windows x64, Windows ARM64, dan Linux; workflow rilis.

## 🎨 2. Jendela dan render: ✅ Selesai

- Bar dan notch digambar dengan Windows.UI.Composition dan Direct2D.
- Backdrop Mica, Acrylic, Glass, dan Solid; opasitas, blur, dan radius sudut bisa diatur.
- Animasi pegas pada notch; jam dan tanggal sesuai locale.
- `config.toml` dimuat ulang saat aplikasi berjalan.

## 🧭 3. Taskbar: ✅ Selesai

- Aplikasi tersemat dan jendela terbuka, dikelompokkan per aplikasi; pin Windows disalin saat pertama kali dijalankan.
- Klik untuk membuka, membawa ke depan, meminimalkan, atau beralih jendela; menu klik kanan.
- Registrasi AppBar agar jendela maximize berhenti di atas bar.
- Taskbar Windows berdampingan, auto-hide, atau disembunyikan, dipulihkan saat keluar, crash, logoff, Explorer restart, hotkey darurat, dan `--restore-taskbar`.
- Bar dan notch bersembunyi di belakang aplikasi layar penuh.
- Hanya monitor utama; multi-monitor ada di langkah 6a.5.

## 🌡️ 4a. Sensor bawaan: ✅ Selesai

- `sd-sensors`: rantai provider, circuit breaker, thread polling, channel berkapasitas tetap.
- sysinfo (beban CPU, RAM, jaringan), NVML (suhu, beban, clock, RPM kipas GPU NVIDIA), performance counter (clock CPU, beban GPU lain), zona termal ACPI (cadangan suhu CPU), baterai (daya saat tidak dicolok).
- Sakelar per indikator; polling hanya saat notch terbuka.
- Alat diagnosis `sd-probe`.

## 🔌 4b. Helper LibreHardwareMonitor: ✅ Selesai

- Helper .NET 8 berbasis LibreHardwareMonitorLib 0.9.6: suhu CPU, kipas CPU, GPU AMD dan Intel, daya total (dari PSU kalau termonitor, selain itu CPU ditambah GPU sebagai estimasi).
- Aplikasi memiliki shared memory (seqlock) dan pipe kontrol; helper tersambung, memastikan pipe itu milik `serenitydock.exe` di sebelahnya, dan keluar saat aplikasi ditutup. Tanpa WMI di jalur ini.
- `--install-helper` mendaftarkan scheduled task dengan persetujuan administrator satu kali; aplikasi menjalankannya saat dibutuhkan.
- Butuh driver PawnIO untuk sensor CPU dan motherboard.

## 📊 5. Panel indikator di notch: ✅ Selesai

- Tiga tingkat: pil (jam), ringkas (jam, tanggal, baris ringkasan), panel (semua indikator).
- Panel mengelompokkan kotak per CPU, GPU, memori dan jaringan, serta daya. Setiap kotak berisi nilai, grafik satu menit, dan sakelar.
- Menyentuh kotak menyalakan atau mematikan indikator itu; perubahan langsung berlaku dan tersimpan ke `config.toml` sesaat kemudian.
- Nilai estimasi ditandai ≈.

## ⚙️ 6a. Pengaturan, area tray, mini mode, maskot, animasi, multi-monitor: 🚧 Dikerjakan

Dibangun dalam enam langkah. Setiap langkah diuji di PC sungguhan sebelum langkah berikutnya dimulai; pull request dibuat setelah langkah terakhir.

| Langkah | Isi | Status |
|:--:|---|:--:|
| 6a.1 | Jendela pengaturan, ikon tray, mulai bersama Windows, tombol Start di tengah, logo baru, RAM dalam GB, daya GPU NVIDIA, pembersihan kode yang tidak terpakai dan ukuran sentuh (satu ukuran untuk semua) | ✅ Dibangun |
| 6a.2 | 🔔 Area tray: ikon tray di bar saat taskbar Windows disembunyikan, panah untuk ikon tersembunyi; penerima tray milik sendiri yang meneruskan semuanya ke Windows. Dock menempati ruang taskbar Windows, menu dan panel acrylic, pengaturan ringkas dengan slider | ✅ Dibangun |
| 6a.3 | 🪶 Mini mode: jendela kecil mengambang berisi CPU, GPU, RAM, jaringan, dan daya; bisa digeser, opsional selalu di atas | ✅ Dibangun |
| 6a.4 | 🙂 Maskot: mata dan mulut di notch, delapan ekspresi mengikuti bacaan sensor, sakelar on/off | ⏳ |
| 6a.5 | 🌊 Animasi taskbar: hover memudar, pantulan saat membuka aplikasi, indikator aktif yang meluncur; diam saat tidak ada yang bergerak | ⏳ |
| 6a.6 | 🖥️ Multi-monitor: pilih di layar mana bar dan notch muncul, satu AppBar per monitor | ⏳ |

## 🛡️ 7. Uji ketahanan dan rilis 1.0: ⏳ Direncanakan

Soak test 24 jam dengan memori, handle, dan objek GDI yang datar; uji kegagalan; installer MSI dan zip portabel.
