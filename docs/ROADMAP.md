# Roadmap

## Cara membaca status

| Status | Arti |
|---|---|
| **Selesai** | Kode fase ini sudah ada di `main`, CI hijau, dan checklist manualnya lolos |
| **Berikutnya** | Fase yang akan dikerjakan setelah ini |
| **Direncanakan** | Belum dimulai |

Status sebuah fase diubah di dalam PR fase itu sendiri. PR baru di-merge setelah CI hijau dan checklist di [TESTING.md](TESTING.md) lolos di PC sungguhan. Kalau uji manual menemukan masalah, perbaikannya masuk ke PR yang sama sebelum merge. Dengan begitu, isi roadmap di `main` selalu sama dengan kondisi kode di `main`.

## Ringkasan

| Fase | Isi | Status |
|:--:|---|:--:|
| 0 | Bedah referensi dan rancangan arsitektur | Selesai |
| 1 | Fondasi | Selesai |
| 2 | Jendela dan render | Selesai |
| 3 | Taskbar | Selesai |
| 4a | Sensor Prioritas 1 | Berikutnya |
| 4b | Sensor Prioritas 2 | Direncanakan |
| 5 | Panel indikator di notch | Direncanakan |
| 6 | Pengaturan, tray, autostart, multi-monitor | Direncanakan |
| 7 | Uji ketahanan dan rilis 1.0 | Direncanakan |

---

### Fase 0. Bedah referensi dan arsitektur

**Selesai.** Nectar, Lucent, dan Windhawk dipelajari sebagai referensi teknis. Hasilnya: stack Rust native penuh, pembagian crate, model thread, dan desain modul sensor ([SENSORS.md](SENSORS.md)).

### Fase 1. Fondasi

**Selesai.**
- Workspace Cargo dengan aturan lint bersama.
- `config.toml`: skema, migrasi, koreksi nilai, simpan atomik, karantina file rusak.
- Log berotasi dengan batas ukuran.
- CI untuk Windows x64, Windows ARM64, dan Linux; workflow rilis.

**Syarat selesai:** test skema, migrasi, penyimpanan, dan rotasi log; smoke test binary.

### Fase 2. Jendela dan render

**Selesai.**
- Bar dan notch sebagai jendela composition: Windows.UI.Composition dan Direct2D.
- Backdrop Mica, Acrylic, Glass, Solid; opasitas, blur, dan radius sudut yang bisa diatur.
- Animasi pegas pada notch; jam dan tanggal sesuai locale.
- Muat ulang `config.toml` saat file berubah.

**Syarat selesai:** test geometri, pegas, dan resolusi backdrop; test runtime kebocoran handle dan GDI; checklist manual Fase 2.

### Fase 3. Taskbar

**Selesai.**
- Aplikasi tersemat dan jendela yang sedang terbuka, dikelompokkan per aplikasi.
- Pin bawaan Windows disalin saat pertama kali dijalankan.
- Klik untuk membuka, membawa ke depan, meminimalkan, atau beralih jendela.
- Menu klik kanan: jendela baru, sematkan atau lepas, tutup, pengaturan, keluar.
- AppBar: jendela maximize berhenti di atas bar.
- Taskbar Windows: berdampingan, auto-hide, atau disembunyikan, dengan pemulihan saat keluar, crash, logoff, Explorer restart, hotkey darurat, dan `--restore-taskbar`.
- Bar dan notch bersembunyi saat ada aplikasi layar penuh.

**Batasan:** hanya monitor utama; multi-monitor dipindah ke Fase 6.

**Syarat selesai:** test aturan jendela, pengelompokan, tata letak tombol, aksi klik, band AppBar, dan backup taskbar; checklist manual Fase 3.

### Fase 4a. Sensor Prioritas 1

**Berikutnya.**
- Crate `sd-sensors`: trait provider, resolver, circuit breaker, thread polling, channel berkapasitas tetap.
- Provider native: sysinfo (CPU load, RAM, jaringan), NVML (GPU NVIDIA), PDH (clock CPU, load GPU lain), baterai (daya saat discharge).
- Sakelar per indikator dari `[sensors.indicators]`.
- Alat diagnosis `sd-probe`.

**Syarat selesai:** test dengan provider tiruan (urutan fallback, breaker, batas interval); jumlah handle stabil setelah 1000 siklus di Windows; laporan `sd-probe` dari PC pengguna.

### Fase 4b. Sensor Prioritas 2

**Direncanakan.**
- Helper .NET berbasis LibreHardwareMonitor untuk suhu dan kipas CPU, kipas motherboard, daya CPU, dan GPU AMD atau Intel.
- Data lewat shared memory dengan seqlock; kontrol lewat named pipe. Tanpa WMI.
- Pemasangan helper sebagai Scheduled Task dengan izin admin satu kali.

**Syarat selesai:** test protokol dengan writer tiruan; heartbeat basi menghasilkan nilai kosong; test helper dengan xUnit.

### Fase 5. Panel indikator di notch

**Direncanakan.** Notch menampilkan indikator yang dikelompokkan per kategori (CPU, GPU, memori dan jaringan, daya), dengan grafik kecil dari riwayat singkat.

### Fase 6. Pengaturan, tray, autostart, multi-monitor

**Direncanakan.**
- Jendela pengaturan dengan sakelar dan slider.
- Ikon di system tray dan opsi Start with Windows.
- Area tray dan jam di bar untuk mode `hidden`.
- Bar di setiap monitor.
- Deteksi otomatis input sentuh.

### Fase 7. Uji ketahanan dan rilis 1.0

**Direncanakan.** Soak test 24 jam (memori, handle, objek GDI harus datar), uji kegagalan, installer MSI dan zip portabel, rilis 1.0.
