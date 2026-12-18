# 🧱 Arsitektur Serenity Dock

[English](ARCHITECTURE.md) · **Bahasa Indonesia**

## 🎯 Tujuan teknis

- Rust native penuh: `windows` crate untuk Win32/WinRT, Windows.UI.Composition + Direct2D + DirectWrite untuk render, tanpa WebView.
- Target memori saat diam 25 sampai 40 MB dan CPU mendekati nol. Frame hanya dirender saat ada animasi atau data yang berubah.
- Satu kode untuk x64 dan ARM64.
- Tidak pernah meninggalkan sistem dalam keadaan rusak: taskbar bawaan dan AppBar selalu dipulihkan, termasuk setelah crash atau kill paksa.

## 🎨 Render

Setiap permukaan (bar, notch) adalah jendela popup `WS_EX_NOREDIRECTIONBITMAP` yang isinya berasal dari pohon visual Windows.UI.Composition:

```text
root (container, clip rounded-rect anti-aliased)
├── backdrop  wallpaper blur (Mica) / host backdrop (Acrylic) / host backdrop + Gaussian blur (Glass)
├── tint      warna tema dengan opasitas pengguna
├── content   drawing surface Direct2D (teks, ikon)
└── outline   garis 1 px di tepi
```

Alasan memilih Windows.UI.Composition dibanding DirectComposition murni:
- Ia menyediakan *host backdrop brush* dan *blurred wallpaper brush*, bahan yang sama yang dipakai Windows 11 untuk Acrylic dan Mica, jadi efeknya bisa dipadukan dengan sudut membulat buatan sendiri dan blur yang bisa diatur.
- Komposisi berjalan di thread DWM, sehingga saat tidak ada perubahan proses kita tidak memakai CPU sama sekali.

Tabel kemampuan per versi Windows ada di `sd-core::backdrop`. Ringkasnya, Windows 10 tidak mengizinkan brush itu untuk jendela desktop, jadi di sana dipakai acrylic DWM (blur tetap) dengan sudut dari window region.

Animasi: spring di `sd-core::spring` dihitung di thread UI hanya selama ada gerakan. Selama itu loop dipacu oleh `DwmFlush` (satu langkah per vblank); setelah spring diam, loop kembali tidur di `GetMessage`.

## 🧭 Taskbar

- **Daftar jendela.** WinEvent hook out-of-context (buat, hapus, tampil, sembunyi, judul, minimize, cloak, foreground) hanya menandai bahwa ada perubahan. Daftar jendela dipindai ulang sekali setelah 60 ms tanpa event baru, jadi rentetan event dari browser yang mengganti judul tab tidak memicu puluhan pemindaian.
- **Identitas aplikasi.** AppUserModelID jendela bila ada (aplikasi Store, Chrome, Terminal), selain itu path executable. Hasilnya di-cache per HWND dan dibuang begitu jendelanya hilang.
- **AppBar.** Jendela bar sendiri didaftarkan sebagai AppBar. `ABM_SETPOS` hanya dikirim saat band berubah, karena setiap panggilan memaksa Windows mengatur ulang semua jendela maximize. Handle-nya dicatat di `state\appbar.toml` agar start berikutnya bisa membersihkan band yang tertinggal setelah kill paksa.
- **Taskbar Windows.** Selama bar tampil di bawah, taskbar Windows disembunyikan tanpa sembunyi otomatis sehingga ruangnya (band) tetap dipesan Windows; dock menempati band itu dan tidak mendaftarkan AppBar kedua. Band diukur dari work area (`sd-core::taskbar::band_from_work_area`): itulah tepat batas tempat Windows menghentikan jendela maximize, di semua ukuran taskbar dan skala. Di posisi Atas, taskbar disembunyikan otomatis dan dock memesan AppBar sendiri. State asli dibaca sekali dan ditulis ke `state\taskbar-backup.toml` sebelum perubahan pertama. Pemulihan berjalan tanpa lock dan aman dipanggil berkali-kali: dari menu Keluar, panic hook, `WM_ENDSESSION`, hotkey darurat, start berikutnya, dan `--restore-taskbar`.

## 🔔 Area tray

Saat taskbar Windows disembunyikan, `sd-win::trayhost` membuat jendela tersembunyi berkelas `Shell_TrayWnd` di proses kita sendiri, sehingga pesan `Shell_NotifyIcon` dari aplikasi lain sampai ke kita. Setiap `WM_COPYDATA` diteruskan apa adanya ke taskbar Explorer (dengan `SendMessageTimeout`), jadi tray Windows dan jawaban AppBar tetap sama seperti tanpa kita. Isi pesan diurai oleh `sd-core::tray` (logika murni, diuji dengan byte buffer, input rusak menjadi error). Ikon pengirim langsung disalin (`CopyIcon`) ke nilai yang menghancurkannya sendiri, antrean dibatasi 512 pesan, dan model dibatasi 128 ikon. Saat host berhenti atau aplikasi crash, jendela kita hilang dan Windows kembali memakai milik Explorer; aplikasi diminta mendaftarkan ulang ikonnya lewat `TaskbarCreated`.

## 🌐 Bahasa dan tooltip

- Semua teks milik Serenity Dock (pengaturan, menu dock dan tray, mode mini, notch, tooltip) ada di `sd-core::i18n` sebagai pasangan `Tr { id, en }`. Setiap tempat menggambar teks memilih bahasanya dengan `Tr::get(general.language)`, jadi mengganti bahasa langsung berlaku di gambar berikutnya tanpa memulai ulang. Tanggal di notch tetap mengikuti bahasa Windows.
- Tooltip area tray muncul setelah kursor diam 500 ms di atas ikon aplikasi, panah ⌃, atau tombol sistem, di bar maupun di panel. Letaknya dihitung oleh `sd-core::tooltip::place` (di tengah ikon, di sisi yang menjauhi tepi dock, selalu di dalam layar) dan ukurannya diukur dengan DirectWrite (`sd-win::text::Text::measure`). Isinya teks tooltip dari aplikasi itu sendiri (bahasanya tetap bahasa aplikasi), atau nama programnya kalau aplikasi tidak memberi teks. Tooltip adalah jendela kaca buram yang tidak mengambil fokus dan hilang bersama nilainya saat kursor pergi, saat klik, saat menu atau panel dibuka atau ditutup, dan saat pengaturan berubah.

## 🧩 Lapisan crate

```text
sd-app ──► sd-win ──► windows crate
   │          │
   ├──► sd-sensors
   ├──► sd-log
   ▼          ▼
        sd-core  (tanpa unsafe, tanpa Win32)
```

| Crate | Isi | `unsafe` |
|---|---|---|
| `sd-core` | skema pengaturan, migrasi, penyimpanan atomik, debounce, ID sensor, geometri murni, teks dua bahasa (`i18n`), tata letak pengaturan, notch, mode mini, dan tooltip, parser dan model tray | dilarang |
| `sd-log` | subscriber `tracing`, file log berotasi | dilarang |
| `sd-sensors` | model bacaan, trait provider, rantai dan circuit breaker, thread polling, provider sysinfo dan NVML, protokol helper | dilarang |
| `helper/` (.NET 8) | helper perangkat keras berbasis LibreHardwareMonitor, dijalankan terpisah dengan hak admin | C# `unsafe` hanya untuk pointer shared memory |
| `sd-win` | jendela, composition, teks, DWM, info OS, AppBar, taskbar Windows, pelacak jendela, ikon, click watch, drop target (file yang diseret ke dock), host tray, status sistem (jaringan, volume, baterai), autostart; provider PDH dan baterai, jembatan helper (shared memory, pipe), pemasangan task | boleh, wajib `// SAFETY:` |
| `sd-app` | message loop, wiring thread, CLI | hanya lewat crate di atas |

Arah dependensi selalu ke dalam: `sd-core` tidak tahu apa-apa tentang Windows, jadi semua logika yang bisa diuji tanpa OS diletakkan di sana.

## 🧵 Thread

| Thread | Tugas |
|---|---|
| UI | jendela taskbar, notch, pengaturan, mode mini, menu, dan tooltip, input, render. Tidur saat tidak ada perubahan. |
| Shell | jendela tersembunyi dengan message loop sendiri: AppBar, `TaskbarCreated`, `WM_ENDSESSION`, WinEvent hook, hotkey darurat. Tetap responsif walau UI sibuk. |
| Sensor | polling 500 sampai 5000 ms, hanya untuk indikator aktif. Lihat [SENSORS.id.md](SENSORS.id.md). |
| Penyimpan | menulis `config.toml` setelah debounce (300 ms diam, paling lama 2 s). |

Komunikasi antar-thread memakai channel berkapasitas tetap ditambah `PostMessageW` untuk membangunkan thread UI. Tidak ada antrean tanpa batas.

## 📏 Aturan kode

- `unwrap`, `expect`, `panic!`, `todo!`, dan `dbg!` ditolak clippy di luar test.
- Setiap blok `unsafe` diberi komentar `// SAFETY:` (`clippy::undocumented_unsafe_blocks = deny`).
- Setiap resource Windows dibungkus tipe RAII yang melepasnya di `Drop`: handle, HICON, objek GDI, query PDH, hook, mapping SHM, pipe, dan inisialisasi COM per thread.
- Kesalahan dari OS menjadi `Result` dengan konteks. Di batas thread, error dicatat ke log dan komponen yang gagal dinonaktifkan; aplikasi tidak ikut mati.
- Profil rilis memakai `panic = "unwind"` agar panic hook sempat memulihkan taskbar.

## ✅ Fase dan gerbang verifikasi

Daftar fase, isi, status, dan syarat selesainya ada di [ROADMAP.id.md](ROADMAP.id.md). Checklist uji manual per fase ada di [TESTING.id.md](TESTING.id.md).

Gerbang yang berlaku untuk setiap fase:

1. `cargo fmt --check`, `cargo clippy -D warnings`, dan `cargo test` hijau di CI untuk Windows x64, Windows ARM64, dan Linux.
2. Unit test untuk logika inti fase tersebut.
3. Uji jalur error: input rusak, resource tidak ada, kegagalan di tengah operasi.
4. Checklist manual di PC Windows sungguhan.
