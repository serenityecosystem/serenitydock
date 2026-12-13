# Serenity Dock

Dynamic Notch dan taskbar modern untuk Windows 10 dan 11, ditulis dalam Rust native tanpa WebView. Satu aplikasi ringan yang menampilkan aplikasi tersemat dan jendela yang sedang berjalan, memantau suhu, beban, clock, kipas, dan daya perangkat keras secara langsung, dan tetap enak dipakai dengan mouse maupun layar sentuh.

> **Status: pengembangan awal (Fase 2 dari 7).** Bar dan notch sudah tampil dengan backdrop Mica/Acrylic/Glass, opasitas, blur, dan sudut membulat yang bisa diatur, plus animasi notch dan jam. Bar belum berisi aplikasi (Fase 3), dan sensor belum ada (Fase 4). Lihat [Roadmap](#roadmap).

## Rencana fitur

- **Taskbar** dengan aplikasi tersemat dan jendela aktif. Area kerja layar didaftarkan lewat Windows AppBar API, jadi jendela yang dimaksimalkan berhenti tepat di atas bar. Taskbar bawaan Windows bisa dibiarkan berdampingan, diset auto-hide, atau disembunyikan, dan selalu dipulihkan saat aplikasi keluar atau crash.
- **Dynamic Notch** di tepi atas layar: pil kecil yang melebar menjadi panel indikator saat disentuh atau di-hover.
- **Pemantauan perangkat keras** per indikator, masing-masing bisa dinyalakan atau dimatikan:
  - CPU: suhu, load, clock, RPM kipas
  - GPU: suhu, load, clock, RPM kipas
  - RAM dan jaringan (upload/download)
  - Daya total sistem (W)
- **Tampilan:** sudut membulat, backdrop Mica, Acrylic, atau Glass, dengan opasitas dan kekuatan blur yang bisa diatur.
- **Mode sentuh otomatis:** ikon dan area sentuh membesar saat input sentuh terdeteksi.
- **Ikon system tray** dan opsi "Start with Windows".

## Persyaratan

- Windows 10 versi 1903 atau lebih baru, atau Windows 11; x64 atau ARM64.
- Untuk build dari sumber: [Rust](https://rustup.rs) toolchain MSVC dan Visual Studio Build Tools dengan workload "Desktop development with C++". Untuk ARM64, tambahkan komponen "MSVC ARM64 build tools".

Versi Rust dipatok di `rust-toolchain.toml`, jadi `rustup` akan memasang versi yang sama secara otomatis.

## Build dari sumber

```powershell
git clone https://github.com/serenityecosystem/serenitydock.git
cd serenitydock

cargo build --release                                   # x64
rustup target add aarch64-pc-windows-msvc
cargo build --release --target aarch64-pc-windows-msvc  # ARM64
```

> **Error `dlltool.exe: program not found`?** Rust Anda memakai toolchain GNU (`x86_64-pc-windows-gnu`). Proyek ini butuh MSVC:
> `rustup set default-host x86_64-pc-windows-msvc`, lalu `cargo clean` dan build ulang. Pastikan Visual Studio Build Tools dengan workload C++ sudah terpasang.

Hasilnya ada di `target\release\serenitydock.exe` (atau `target\aarch64-pc-windows-msvc\release\`).

## Menjalankan dan opsi baris perintah

```text
serenitydock                  jalankan aplikasi
serenitydock --headless       uji start-up (pengaturan + log) tanpa membuka jendela
serenitydock --check-config   periksa config.toml dan tampilkan nilai yang dikoreksi
serenitydock --paths          tampilkan lokasi file pengaturan dan log
serenitydock --version
```

Untuk sementara (sampai ikon tray hadir di Fase 6), **klik kanan pada bar atau notch** untuk menutup aplikasi.

## Pengaturan

Semua pengaturan disimpan otomatis di `%APPDATA%\SerenityDock\config.toml`. File ini boleh diedit manual, dan perubahannya langsung diterapkan ke aplikasi yang sedang berjalan dalam Â±1 detik.

- Nilai di luar batas dikoreksi saat dimuat, misalnya `opacity = 7` menjadi `1.0`.
- File yang rusak dipindahkan ke `config.corrupt-<waktu>.toml` (tiga salinan terakhir disimpan), lalu aplikasi memakai nilai default.
- File dari versi yang lebih baru dibaca tanpa pernah ditimpa.

Penyimpanan bersifat atomik: data ditulis ke file sementara, di-flush ke disk, lalu di-rename.

Cuplikan:

```toml
[appearance]
backdrop = "glass"      # mica | acrylic | glass | solid
opacity = 0.72          # 0.0 â€“ 1.0
blur = 40.0             # 0 â€“ 100, hanya untuk "glass"
corner_radius = 12.0

[taskbar]
native_taskbar = "coexist"   # coexist | auto_hide | hidden
reserve_space = true

[sensors]
interval_ms = 1000           # 500 â€“ 5000

[sensors.indicators]
cpu_temp = true
gpu_fan = false
```

Log disimpan di `%LOCALAPPDATA%\SerenityDock\logs\`, maksimal 2 MB per file dengan 3 salinan rotasi. Level log bisa diubah lewat `general.log_level` atau variabel lingkungan `SERENITY_DOCK_LOG` (contoh: `SERENITY_DOCK_LOG=debug`).

### Mode portabel

Buat file kosong bernama `serenitydock.portable` di folder yang sama dengan `serenitydock.exe`. Pengaturan dan log akan disimpan di subfolder `data\` di sebelahnya, bukan di profil pengguna.

## Struktur repositori

```text
crates/
  sd-core/    logika bebas platform: skema pengaturan, migrasi, penyimpanan, ID sensor
  sd-log/     logging tracing ke file berotasi dengan batas ukuran
  sd-win/     Win32/WinRT: jendela, composition, DWM, teks, info OS (satu-satunya tempat unsafe)
  sd-app/     executable serenitydock: start-up dan shell (bar + notch)
docs/
  ARCHITECTURE.md   lapisan, thread, aturan kode, rencana fase
  SENSORS.md        desain modul sensor (Prioritas 1 native, Prioritas 2 helper LHM)
  TESTING.md        test otomatis, test runtime Windows, checklist uji manual per fase
```

Crate `sd-sensors` ditambahkan di Fase 4.

## Pengembangan

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Aturan kode ditegakkan oleh lint workspace:
- `unwrap`, `expect`, dan `panic!` dilarang di luar test.
- Setiap blok `unsafe` wajib punya komentar `// SAFETY:`.
- `sd-core` dan `sd-log` melarang `unsafe` sama sekali.

Test yang butuh desktop Windows sungguhan dan checklist uji manual ada di [docs/TESTING.md](docs/TESTING.md).

CI menjalankan semuanya di Windows x64, Windows ARM64, dan Linux (khusus crate inti).

## Rilis

Push tag `vX.Y.Z` memicu workflow **Release**. Workflow ini mem-build x64 dan ARM64, mengemas zip portabel beserta file `.sha256`, lalu membuat draft release di GitHub. Untuk memverifikasi unduhan:

```powershell
Get-FileHash .\SerenityDock-*-x64.zip -Algorithm SHA256
```

## Roadmap

| Fase | Isi | Status |
|---|---|---|
| 0 | Bedah referensi, arsitektur | selesai |
| 1 | Fondasi: workspace, pengaturan, logging, CI | selesai |
| 2 | Jendela dan render: Windows.UI.Composition + Direct2D, backdrop, sudut membulat, animasi | uji manual |
| 3 | Taskbar: AppBar multi-monitor, mode taskbar bawaan, jendela aktif, aplikasi tersemat | berikutnya |
| 4a | Sensor Prioritas 1: sysinfo, NVML, PDH, baterai | |
| 4b | Sensor Prioritas 2: helper LibreHardwareMonitor lewat shared memory + named pipe | |
| 5 | Dynamic Notch | |
| 6 | Jendela pengaturan, tray, autostart, mode sentuh | |
| 7 | Hardening, soak test, installer, rilis 1.0 | |

## Lisensi

[Apache License 2.0](LICENSE). Lihat juga [NOTICE](NOTICE).

Nectar, Lucent, dan Windhawk dipelajari sebagai referensi teknis tentang API Windows. Tidak ada kode maupun desain antarmuka yang diambil dari ketiganya.
