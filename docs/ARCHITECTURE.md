# Arsitektur Serenity Dock

## Tujuan teknis

- Rust native penuh: `windows` crate untuk Win32/WinRT, Windows.UI.Composition + Direct2D + DirectWrite untuk render, tanpa WebView.
- Target memori saat diam 25–40 MB dan CPU mendekati nol. Frame hanya dirender saat ada animasi atau data yang berubah.
- Satu kode untuk x64 dan ARM64.
- Tidak pernah meninggalkan sistem dalam keadaan rusak: taskbar bawaan dan AppBar selalu dipulihkan, termasuk setelah crash atau kill paksa.

## Render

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

## Lapisan crate

```text
sd-app ──► sd-win ──► windows crate
   │          │
   ├──► sd-sensors (Fase 4)
   ├──► sd-log
   ▼          ▼
        sd-core  (tanpa unsafe, tanpa Win32)
```

| Crate | Isi | `unsafe` |
|---|---|---|
| `sd-core` | skema pengaturan, migrasi, penyimpanan atomik, debounce, ID sensor, geometri murni | dilarang |
| `sd-log` | subscriber `tracing`, file log berotasi | dilarang |
| `sd-sensors` (4a) | trait provider, resolver, circuit breaker, scheduler | dilarang |
| `sd-win` (2–4) | jendela, composition, teks, DWM, info OS; nanti AppBar, taskbar, pelacak jendela, ikon, PDH, NVML, SHM, tray, autostart | boleh, wajib `// SAFETY:` |
| `sd-app` | message loop, wiring thread, CLI | hanya lewat crate di atas |

Arah dependensi selalu ke dalam: `sd-core` tidak tahu apa-apa tentang Windows, jadi semua logika yang bisa diuji tanpa OS diletakkan di sana.

## Thread

| Thread | Tugas |
|---|---|
| UI | jendela taskbar dan notch, input, render. Tidur saat tidak ada perubahan. |
| Shell | jendela tersembunyi dengan message loop sendiri: AppBar, `TaskbarCreated`, `WM_ENDSESSION`, WinEvent hook, hotkey darurat. Tetap responsif walau UI sibuk. |
| Sensor | polling 500–5000 ms, hanya untuk indikator aktif. Lihat [SENSORS.md](SENSORS.md). |
| Penyimpan | menulis `config.toml` setelah debounce (300 ms diam, paling lama 2 s). |

Komunikasi antar-thread memakai channel berkapasitas tetap ditambah `PostMessageW` untuk membangunkan thread UI. Tidak ada antrean tanpa batas.

## Aturan kode

- `unwrap`, `expect`, `panic!`, `todo!`, dan `dbg!` ditolak clippy di luar test.
- Setiap blok `unsafe` diberi komentar `// SAFETY:` (`clippy::undocumented_unsafe_blocks = deny`).
- Setiap resource Windows dibungkus tipe RAII yang melepasnya di `Drop`: handle, HICON, objek GDI, query PDH, hook, mapping SHM, pipe, dan inisialisasi COM per thread.
- Kesalahan dari OS menjadi `Result` dengan konteks. Di batas thread, error dicatat ke log dan komponen yang gagal dinonaktifkan; aplikasi tidak ikut mati.
- Profil rilis memakai `panic = "unwind"` agar panic hook sempat memulihkan taskbar.

## Fase dan gerbang verifikasi

Sebuah fase hanya dianggap selesai jika semua gerbang ini lolos:

1. `cargo fmt --check`, `cargo clippy -D warnings`, dan `cargo test` hijau di CI untuk Windows x64, Windows ARM64, dan Linux (crate inti).
2. Unit test untuk logika inti fase tersebut.
3. Uji jalur error: input rusak, resource tidak ada, dan kegagalan di tengah operasi.
4. Checklist uji manual di Windows untuk perilaku yang tidak bisa diotomatisasi (posisi jendela, efek DWM, sentuh).

| Fase | Isi | Verifikasi khusus |
|---|---|---|
| 1 | Workspace, pengaturan, logging, CI | test skema, migrasi, simpan atomik, karantina file rusak, rotasi log, smoke test binary |
| 2 | Jendela + render, backdrop, sudut, animasi | test geometri, spring, resolusi backdrop, antrean event; test runtime `surfaces` (handle/GDI datar); checklist di TESTING.md |
| 3 | Taskbar dan AppBar | test perhitungan band dan filter jendela; uji kill paksa → taskbar pulih saat start berikutnya |
| 4a | Sensor Prioritas 1 | provider mock, circuit breaker, jumlah handle stabil setelah 1000 siklus |
| 4b | Sensor Prioritas 2 | writer SHM palsu, seqlock, heartbeat basi, xUnit untuk helper |
| 5 | Dynamic Notch | test state machine pil/ringkas/panel |
| 6 | Settings, tray, autostart, sentuh | test kunci registry Run, deteksi mode sentuh |
| 7 | Hardening dan rilis | soak 24 jam: memori privat, handle, dan objek GDI datar |
