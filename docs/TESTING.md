# Pengujian

## Otomatis

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI menjalankan perintah yang sama di Windows x64, Windows ARM64, dan Linux (crate inti).

Ada juga beberapa test yang butuh desktop Windows sungguhan (DWM dan GPU), jadi tidak bisa jalan di CI. Jalankan di PC pengembang:

```powershell
cargo test -p sd-win --test surfaces -- --ignored --test-threads=1
```

| Test | Yang diperiksa |
|---|---|
| `every_backdrop_mode_applies_and_draws` | keempat backdrop bisa dipasang dan teks bisa digambar tanpa error |
| `surfaces_do_not_leak_handles_or_gdi_objects` | 25 siklus buat-pakai-hapus jendela + surface; jumlah handle kernel, objek GDI, dan objek USER harus tetap datar |

Test sensor yang memeriksa kebocoran handle (`counters_open_and_close_without_leaking_handles`, 1000 siklus query PDH) berjalan otomatis di CI Windows.

## Checklist manual Fase 5

Jalankan `cargo run --release`. Untuk mode sentuh, set `touch.mode = "always"` di `config.toml`.

**Tiga tingkat**
- [ ] Notch tertutup berbentuk pil berisi jam.
- [ ] Sorot notch: terbuka ke tampilan ringkas (jam, tanggal, baris CPU, GPU, RAM).
- [ ] Klik notch yang terbuka: melebar menjadi panel dengan empat baris (CPU, GPU, Memori dan jaringan, Daya).
- [ ] Animasi ringkas ke panel mulus, tulisan tidak saling tumpuk.
- [ ] Klik baris atas panel (jam): kembali ke tampilan ringkas.
- [ ] Jauhkan kursor dari notch: kembali menjadi pil.

**Isi panel**
- [ ] Setiap kotak berisi nama, nilai, dan sakelar; nilai sama dengan `sd-probe`.
- [ ] Grafik di tiap kotak bertambah panjang setiap detik selama notch terbuka.
- [ ] Kipas CPU dan Daya diawali tanda ≈ (estimasi).
- [ ] Kotak yang disorot berubah warna.

**Sakelar**
- [ ] Klik kotak "Suhu" di baris CPU: sakelar mati, nilai menjadi "Mati", grafik hilang. Baris CPU di tampilan ringkas tidak lagi menampilkan suhu.
- [ ] Sekitar satu detik kemudian `config.toml` berisi `cpu_temp = false`.
- [ ] Klik lagi: menyala, nilai kembali.
- [ ] Matikan semua indikator: tampilan ringkas menulis "Semua indikator dimatikan. Klik untuk menyalakan."
- [ ] Keluar dari aplikasi tepat setelah menekan sakelar, lalu jalankan lagi: perubahan tetap tersimpan.

**Sentuh** (`touch.mode = "always"`)
- [ ] Ketuk pil: ringkas. Ketuk lagi: panel. Ketuk baris atas: kembali ke ringkas (atau langsung menutup kalau `notch.expand_on_hover = false`).
- [ ] Kotak cukup besar untuk jari.



Persiapan, sekali saja:

```powershell
winget install Microsoft.DotNet.SDK.8
winget install PawnIO
powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1
cargo build --release --workspace
target\release\serenitydock.exe --install-helper
```

**Pemasangan**
- [ ] `dotnet test helper/SerenityDock.HwHelper.Tests` lulus.
- [ ] `--install-helper` memunculkan satu prompt UAC lalu menulis "Done".
- [ ] Task Scheduler › Task Scheduler Library › SerenityDock menampilkan task `HwHelper`.

**Bacaan**
- [ ] `target\release\sd-probe.exe --samples 8`: suhu CPU kini bersumber `LibreHardwareMonitor`, bukan `ACPI zone`. (Helper butuh beberapa detik untuk menyala, karena itu 8 sampel.)
- [ ] Jalankan `target\release\serenitydock.exe` dan buka notch. Dalam sekitar 5 detik baris CPU menampilkan suhu CPU sungguhan; kipas CPU dan daya muncul kalau motherboard melaporkannya.
- [ ] Task Manager › Details: `SerenityDock.HwHelper.exe` berjalan saat notch dibuka.
- [ ] Tutup notch selama satu menit: CPU helper turun ke 0%.
- [ ] Keluar dari Serenity Dock: `SerenityDock.HwHelper.exe` ikut hilang dari Task Manager dalam beberapa detik.

**Kegagalan yang aman**
- [ ] `sensors.use_hardware_helper = false`, lalu restart aplikasi: helper tidak dijalankan, indikator Fase 4a tetap tampil.
- [ ] `--uninstall-helper`, lalu jalankan aplikasi dan buka notch: tidak ada error di layar; log mencatat sekali "hardware helper not installed".
- [ ] Hentikan paksa `SerenityDock.HwHelper.exe` lewat Task Manager saat notch terbuka: nilai dari helper hilang dalam beberapa detik, aplikasi tetap jalan, lalu helper dijalankan ulang otomatis.

## Checklist manual Fase 4a

**sd-probe**
- [ ] `cargo run --release -p sd-probe` menampilkan tabel 12 indikator. Kirim hasilnya: dari tabel itu terlihat sumber mana yang bekerja di PC Anda.
- [ ] Beban CPU, RAM, upload, dan download terisi (sumber sysinfo).
- [ ] Clock CPU terisi (sumber PDH).
- [ ] Dengan GPU NVIDIA: suhu, beban, dan clock GPU terisi (sumber NVML). RPM kipas terisi kalau driver 535 atau lebih baru dan kipasnya sedang berputar.
- [ ] Tanpa GPU NVIDIA: beban GPU tetap terisi (sumber PDH); suhu, clock, dan kipas GPU kosong.
- [ ] Laptop tanpa charger: Power terisi (sumber battery). Dengan charger: kosong.

**Notch**
- [ ] Buka notch: setelah sekitar satu detik, dua baris indikator muncul di bawah tanggal dan diperbarui tiap detik.
- [ ] `[sensors.indicators]` dengan `cpu_load = false`: nilai CPU hilang dari notch.
- [ ] Semua indikator `false`: notch menulis "Semua indikator dimatikan".
- [ ] `sensors.interval_ms = 3000`: nilai berubah tiap tiga detik.
- [ ] Notch tertutup: Task Manager menunjukkan CPU `serenitydock.exe` kembali 0%.

## Checklist manual Fase 3

Jalankan `cargo run --release`. Sebelum mulai, catat posisi ikon desktop dan setelan taskbar Windows Anda (Settings › Personalization › Taskbar).

**Isi bar**
- [ ] Saat pertama kali dijalankan, aplikasi yang disematkan di taskbar Windows muncul di bar.
- [ ] Jendela yang sedang terbuka muncul dengan ikonnya; aplikasi yang sama dengan beberapa jendela hanya punya satu tombol.
- [ ] Aplikasi yang aktif punya latar sedikit lebih terang dan garis indikator yang lebih panjang.
- [ ] Membuka dan menutup aplikasi membuat tombol muncul dan hilang dalam waktu kurang dari setengah detik.
- [ ] Aplikasi UWP atau Store (Kalkulator, Pengaturan, Terminal) tampil dengan ikon yang benar.

**Klik**
- [ ] Klik aplikasi tersemat yang belum terbuka: aplikasinya terbuka.
- [ ] Klik aplikasi yang terbuka di belakang: jendelanya maju ke depan.
- [ ] Klik aplikasi yang sedang aktif: jendelanya diminimalkan. Klik lagi: muncul kembali.
- [ ] Aplikasi dengan dua jendela: klik berulang berpindah di antara keduanya.
- [ ] Klik tombol titik-titik di kiri: menu Start terbuka.
- [ ] Klik kanan ikon: menu muncul. Coba "Sematkan ke bar", lalu "Lepas dari bar"; perubahan tersimpan di `config.toml`.
- [ ] Klik kanan area kosong bar dan notch: menu Buka pengaturan dan Keluar muncul; tidak ada lagi yang langsung keluar.

**Area layar** (`reserve_space = true`)
- [ ] Maximize sebuah jendela: tepi bawahnya berhenti di atas bar, tidak tertutup.
- [ ] `reserve_space = false`: jendela maximize kembali memenuhi layar, bar mengambang di atasnya.

**Taskbar Windows**
- [ ] `native_taskbar = "auto_hide"`: taskbar Windows tersembunyi dan muncul saat kursor ke tepi bawah.
- [ ] `native_taskbar = "hidden"`: taskbar Windows hilang sepenuhnya; bar turun ke tepi layar.
- [ ] Kembali ke `"coexist"`: taskbar Windows muncul lagi dengan setelan aslinya.
- [ ] Dalam mode `hidden`, pilih Keluar dari menu: taskbar Windows kembali seperti semula.
- [ ] Dalam mode `hidden`, tekan Ctrl+Alt+Shift+R: aplikasi keluar dan taskbar kembali.
- [ ] Dalam mode `hidden`, hentikan paksa lewat Task Manager. Taskbar tetap tersembunyi. Jalankan `serenitydock --restore-taskbar`: taskbar kembali. Ulangi, lalu jalankan `serenitydock` biasa: taskbar juga dipulihkan saat start.
- [ ] Restart Explorer (Task Manager › Windows Explorer › Restart): bar tetap di tempatnya dan mode taskbar dipasang ulang.

**Layar penuh**
- [ ] Video YouTube layar penuh (F11 atau tombol fullscreen) atau game: bar dan notch hilang, lalu muncul lagi saat keluar dari layar penuh.

**Efisiensi**
- [ ] Saat diam, CPU `serenitydock.exe` tetap 0% di Task Manager.

## Checklist manual Fase 2

Jalankan `cargo run --release`, lalu periksa satu per satu. Hal yang tidak sesuai harap dicatat beserta screenshot dan isi log (`serenitydock --paths` menunjukkan lokasinya).

**Tampilan dasar**
- [ ] Bar muncul di bawah, mengambang di atas taskbar Windows, dengan sudut membulat.
- [ ] Notch berbentuk pil muncul di tengah atas layar dan menampilkan jam.
- [ ] Klik pada bar atau notch tidak mencuri fokus dari jendela yang sedang aktif.

**Notch**
- [ ] Saat kursor diarahkan ke notch, notch melebar dengan sedikit pantulan dan menampilkan jam besar serta tanggal.
- [ ] Saat kursor keluar, notch kembali ke bentuk pil.
- [ ] Di layar sentuh, tap membuka notch.
- [ ] Jam berganti tepat di pergantian menit.

**Pengaturan langsung** (edit `config.toml` lalu simpan; perubahan diterapkan dalam ±1 detik)
- [ ] `backdrop = "mica"`, `"acrylic"`, `"glass"`, `"solid"`: masing-masing terlihat berbeda.
- [ ] `opacity = 0.2` lalu `1.0`: lapisan warna menipis lalu menebal.
- [ ] `backdrop = "glass"` dengan `blur = 0` lalu `blur = 100`: kekuatan blur berubah (khusus Windows 11).
- [ ] `corner_radius = 0` lalu `24`: sudut bar berubah.
- [ ] `theme = "light"` lalu `"dark"`.
- [ ] `[taskbar] edge = "top"`: bar pindah ke atas dan notch turun di bawahnya.
- [ ] `[touch] mode = "always"`: bar, notch, dan teks membesar.
- [ ] Isi file dengan teks rusak: aplikasi tetap jalan dengan tampilan terakhir, dan log mencatat "config change ignored".

**Sistem**
- [ ] Settings › Personalization › Colors › Transparency effects dimatikan: bar menjadi solid. Dinyalakan lagi: blur kembali.
- [ ] Mode Windows terang/gelap diganti (dengan `theme = "system"`): warna ikut berubah.
- [ ] Skala tampilan diubah dari 100% ke 150%: bar dan notch menyesuaikan ukuran dan tetap tajam.
- [ ] Menjalankan `serenitydock.exe` kedua kalinya: instance kedua langsung keluar.
- [ ] Klik kanan pada bar: aplikasi keluar dan log mencatat "shell stopped".

**Efisiensi**
- [ ] Saat diam (tidak ada hover), Task Manager menunjukkan CPU 0% untuk `serenitydock.exe`.
- [ ] Catat angka "Memory" di Task Manager saat diam.

**Windows 10** (kalau tersedia)
- [ ] Mode Mica/Acrylic/Glass jatuh ke acrylic DWM. Sudut tetap membulat walau tepinya tidak sehalus di Windows 11; ini memang batasan di Windows 10.
