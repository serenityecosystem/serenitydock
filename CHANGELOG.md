# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/), versions follow [SemVer](https://semver.org/).

## [Unreleased]

### Added (bahasa dan tooltip)
- Pilihan bahasa di Pengaturan › Umum: Bahasa Indonesia (`id`) atau English (`en`), disimpan sebagai `general.language`. Berlaku langsung untuk semua teks Serenity Dock: pengaturan, menu dock dan tray, mode mini, notch, dan tooltip. Tanggal di notch tetap mengikuti bahasa Windows. Teks dua bahasa ada di `sd-core::i18n`.
- Tooltip untuk ikon tray (di bar dan di panel), panah ikon tersembunyi, dan tombol jaringan/volume/baterai. Muncul setelah kursor diam 500 ms, letaknya selalu di dalam layar (`sd-core::tooltip`), ukurannya diukur dengan DirectWrite.
- Versi bahasa Inggris `docs/ARCHITECTURE.md`, `docs/SENSORS.md`, dan `docs/TESTING.md`. Versi Indonesia pindah ke `*.id.md`, mengikuti pola README dan ROADMAP.

### Fixed (dokumentasi)
- ARCHITECTURE: band dock diukur dari work area, bukan `ABM_GETTASKBARPOS`; daftar isi crate diperbarui (tray, autostart, i18n sudah ada). SENSORS: polling dan helper berjalan selama notch dengan indikator terbuka atau mode mini aktif.

### Added (Fase 6a)
- Area tray di bar saat taskbar Windows disembunyikan: ikon yang dipilih Windows untuk tampil ada di bar, sisanya di panel panah ⌃. Klik kiri, klik ganda, dan klik kanan diteruskan ke aplikasinya sesuai versi protokol tray-nya.
- Ikon jaringan, volume, dan baterai di ujung kanan bar (dibaca sendiri karena di Windows 11 bukan ikon tray); klik membuka Quick Settings.
- Taskbar Windows dijaga tetap tersembunyi: saat Explorer memunculkannya (tombol Windows, tombol Start), langsung disembunyikan lagi.
- Penerima tray milik sendiri (`sd-win::trayhost`) dengan parser dan model murni (`sd-core::tray`, 10 unit test termasuk input acak). Semua pesan diteruskan ke Explorer; tidak ada yang diganti atau disuntikkan.
- Jendela pengaturan (`sd-core::settings_ui` untuk halaman, kontrol, tata letak, dan hit test; diuji tanpa jendela).
- Ikon tray dengan menu, dipasang ulang saat Explorer dimulai ulang.
- Mulai bersama Windows lewat `HKCU\...\Run`, diselaraskan dengan `general.start_with_windows`.
- Indikator baru `ram_used` (RAM terpakai dalam GB, contoh 5.5 GB) dan `gpu_power` (daya GPU NVIDIA lewat NVML). Ringkasan notch menampilkan "RAM 5.5 GB (62%)".

### Changed (Fase 6a, perbaikan kedua)
- Dock menempati ruang taskbar Windows (taskbar disembunyikan tanpa sembunyi otomatis), sehingga Windows sendiri menjaga area kerja: jendela maximize langsung berhenti di garis dock sejak percobaan pertama, dan Start, Quick Settings, serta Notification Center muncul tepat di atas dock. Tinggi dock mengikuti tinggi taskbar Windows dan diperiksa ulang tiap 2 detik. Di posisi Atas, dock tetap memesan ruangnya sendiri.
- Serenity Dock selalu menjadi taskbar utama selama bar tampil; mematikan Tampilkan bar memulihkan taskbar Windows.
- Menu klik kanan dock, notch, dan ikon tray kini menu buatan sendiri dengan blur acrylic, menggantikan menu Win32. Menu dock dan notch: Task Manager, Tampilkan desktop, Pengaturan. Keluar hanya ada di menu ikon tray.
- Jendela pengaturan dan panel tray memakai blur acrylic dengan warna dasar yang cukup pekat agar tulisan tetap terbaca.
- Jendela pengaturan lebih ringkas (660 × 440); Opasitas, Blur, dan Sudut kini slider yang bisa digeser bebas.
- Panel tray: klik kiri ikon membiarkan panel tetap terbuka, klik kanan menutupnya; panel tertutup seketika saat kursor keluar atau saat dock diklik.

### Changed (Fase 6a, perbaikan ketiga)
- Kaca buram buatan sendiri untuk menu, panel tray, dan jendela pengaturan: backdrop di belakang jendela diburamkan (Gaussian 30) lalu warnanya diangkat dengan color matrix, seperti menu Windows 11. Dirangkai langsung dari efek Direct2D di `sd-win::effect`; kalau sebuah build Windows menolaknya, otomatis kembali ke blur biasa.
- Dock di posisi bawah kini selebar layar dengan sudut siku, dan garis atasnya diambil dari batas work area, sehingga bertemu tepat dengan garis bawah jendela yang dimaksimalkan.
- Menu klik kanan dock hanya berisi Task Manager dan Tampilkan desktop. Pengaturan dan Keluar hanya ada di menu ikon tray Serenity Dock. Klik kanan notch tidak lagi membuka menu (sebelumnya bertumpuk dengan menu desktop).
- Panel tray: ikon 16 px seperti Windows, grid hampir persegi dengan jarak rapat. Ikon volume, jaringan, daya, jam, dan pusat notifikasi milik Windows tidak ditampilkan dua kali; indikator sistem lain (seperti mikrofon yang sedang dipakai) selalu tampil di bar. Setiap ikon baru dicatat di log beserta GUID dan nama programnya.

- Ukuran dock dan panel tray mengikuti setelan taskbar Windows: "Show smaller taskbar buttons" (Always, Never, When taskbar is full) dari `IconSizePreference`, dan ukuran Small/Medium/Large dari `TaskbarSi` di build lama. Tinggi dock dan batas jendela selalu mengikuti ruang yang dipesan Windows. Diperiksa ulang tiap 2 detik dan saat setelan Windows berubah.

- Tombol Start dan ikon aplikasi kini pas di tengah seluruh lebar dock (sebelumnya di tengah ruang tersisa sebelum tray, sehingga bergeser ke kiri). Kelompok hanya bergeser ke kiri bila akan menabrak tray.
- Ikon aplikasi bisa diseret untuk mengubah urutan (tombol Start tetap). Urutan berlaku untuk semua ikon, tersemat maupun tidak; urutan aplikasi tersemat disimpan. Aplikasi yang baru dibuka selalu muncul paling kanan dan kelompok menyesuaikan agar tetap di tengah.

### Fixed (audit tray, taskbar, fokus, admin)
- Ikon aplikasi berubah menjadi huruf saat ukuran ikon diganti atau saat aplikasi baru dibuka. Penyebab: kegagalan mengambil ikon disimpan di cache untuk selamanya, dan pengganti berupa huruf dari font berukuran tetap. Kini kegagalan dicoba ulang (6 kali, jeda 0,5 s menggandakan), ikon jendela yang sedang berjalan dipakai bila shell tidak punya ikon untuk programnya, dan pengganti sementara berupa bentuk jendela tanpa teks.
- Ikon tray yang ada di taskbar Windows tidak muncul di SerenityDock. Penyebab: permintaan daftar ulang ikon (`TaskbarCreated`) hanya dikirim ke jendela biasa, padahal banyak aplikasi memakai jendela khusus pesan (*message-only*); dan ikon yang ditambahkan saat taskbar Explorer sesaat berada di depan penerima kita hanya sampai ke Explorer. Kini jendela khusus pesan ikut dihubungi, dan saat penerima kita ternyata tertinggal, aplikasi diminta mendaftar ulang (paling sering sekali per 30 detik).
- Urutan ikon tray acak. Kini urut menurut waktu proses pemiliknya dimulai (paling awal di kiri, paling baru di kanan), dengan kunci ikon sebagai pemutus seri, sehingga tidak berubah saat refresh, daftar ulang, atau ganti ukuran.
- Start tidak terbuka dari tombol dock (dan Tampilkan desktop tidak bekerja) saat jendela aplikasi *Run as administrator* aktif. Penyebab: tombol Windows tiruan (`SendInput`) dibuang diam-diam oleh UIPI saat jendela di depan punya tingkat integritas lebih tinggi. Kini dalam keadaan itu Explorer diminta langsung lewat pesan jendela (`SC_TASKLIST` untuk Start, perintah Show desktop), dan aktivasi jendela memakai `SwitchToThisWindow` alih-alih ketukan Alt yang juga akan dibuang.
- Klik kanan dock saat Start terbuka: menu tertutup Start. Kini Start ditutup dulu, lalu menu muncul sesaat kemudian.
- Taskbar Windows kadang muncul lagi (setelah kunci layar, ganti monitor, sesi remote). Selain menyembunyikannya saat muncul, kini diperiksa setiap 2 detik dan disembunyikan bila terlihat.

- Dari rekaman layar: panel tray tertutup saat ikon Serenity Dock sendiri diklik kanan (menu kita selalu menutup panel lebih dulu), dan saat menu aplikasi yang menumpuk di atas panel (Medal, Cryptomator) membuat kursor "keluar lalu kembali" ke panel. Kini setelah klik kanan panel tetap terbuka sampai ada klik di tempat lain, apa pun gerak kursornya, dan menu dari ikon tray tidak menutup panel.
- Pendeteksi klik di luar popup hanya menyimpan satu daftar area, sehingga panel dan menu yang terbuka bersamaan saling menimpa. Kini setiap popup punya areanya sendiri dan masing-masing hanya tertutup oleh klik di luar dirinya.
- Permintaan daftar ulang ikon tray tidak lagi dijalankan saat panel terbuka (ikon di panel sempat hilang-muncul), dan paling sering sekali per 2 menit.

- Jendela aplikasi *Run as administrator* yang di-minimize tidak muncul saat ikonnya di dock diklik (harus Alt+Tab). Penyebab: pemulihan (`ShowWindow`) dibuang diam-diam oleh UIPI, sedangkan `SetForegroundWindow` tetap berhasil, sehingga jendela aktif tetapi tetap ter-minimize dan jalur cadangan tidak pernah dicoba. Kini jendela admin dipulihkan dan diaktifkan lewat `SwitchToThisWindow` (jalur yang dipakai Alt+Tab), dan jendela apa pun yang masih ter-minimize setelah diaktifkan ikut dipulihkan dengan cara itu. Menu Pulihkan memakai jalur yang sama untuk jendela admin.

### Changed (audit tray, taskbar, fokus, admin)
- Menu klik kanan ikon aplikasi menyerupai taskbar Windows: daftar jendela (bila lebih dari satu), nama aplikasi untuk membuka jendela baru, Sematkan/Lepas dari taskbar, Pulihkan/Minimalkan/Maksimalkan (satu jendela), Tutup jendela atau Tutup semua jendela.

### Added (Fase 6a.3, lanjutan)
- File bisa diseret ke dock seperti ke taskbar Windows: menahan file di atas ikon aplikasi yang terbuka membawa jendelanya ke depan, menjatuhkannya ke ikon membuka file dengan aplikasi itu (`sd-win::dnd`, drop target OLE yang dicabut saat keluar).
- `scripts/update-from-zip.ps1`: memperbarui repo dari zip terbaru di Downloads, berhenti di masalah pertama, dan ikut menghapus file yang sudah tidak ada di proyek.
- Setelan `notch.indicators` (Pengaturan › Notch › Indikator di notch).

### Changed (Fase 6a.3)
- Mode mini kini tabel rapi: judul kolom, kolom sama lebar, garis pemisah antar kolom dan antar blok. Nilai beban dan suhu berwarna sesuai tingkat: hijau sampai 60, menguning menuju 70, oranye menuju 75–80, merah dari 80.
- Mode mini bisa dipindah ke monitor mana pun; ukurannya dan teksnya mengikuti skala monitor tempat ia dilepas.
- Indikator sensor di notch dimatikan secara bawaan (bacaan kini di mode mini); notch terbuka hanya menampilkan jam dan tanggal.

### Fixed (Fase 6a.3)
- Mode mini selalu terseret kembali ke monitor utama saat dilepas: posisinya dijaga di dalam monitor utama saja. Kini di dalam monitor tempat ia dilepas.
- Langkah pasang gagal saat zip tersimpan dengan nama lain (misalnya `serenitydock (1).zip`): ekstraksi gagal tetapi perintah berikutnya tetap jalan, sehingga repo berisi campuran versi lama dan baru. Diatasi dengan skrip pembaruan di atas.

### Added (Fase 6a.3)
- Mode mini: jendela kecil mengambang berkaca buram berisi CPU, GPU, RAM, jaringan, dan daya. Bisa digeser ke mana saja (posisi diingat di `mini.position` dan selalu dijaga di dalam layar), tidak pernah mengambil fokus, opsional selalu di atas. Dinyalakan dari menu ikon tray, Pengaturan › Sensor, atau `[mini]` di `config.toml`; menu klik kanannya berisi Selalu di atas dan Tutup mode mini. Sensor hanya membaca saat notch terbuka atau mode mini tampil.

### Changed
- Pemegang hak cipta di LICENSE, NOTICE, README, dan helper: © 2026 Serenity Creative Labs, part of Serenity Ecosystem.

### Changed (Fase 6a)
- Bawaan `taskbar.native_taskbar` sekarang `hidden`: Serenity Dock langsung menggantikan taskbar Windows.
- Panah ikon tersembunyi diganti chevron vektor tipis.
- Logo baru di semua tempat: README (versi terang dan gelap otomatis mengikuti tema GitHub), ikon tray, ikon jendela pengaturan, dan sidebar pengaturan. Ikon kecil tanpa bingkai, putih di taskbar gelap dan gelap di taskbar terang, berganti otomatis mengikuti tema. Semua aset dibuat dari `docs/assets/logo-source.png` oleh `scripts/make-icons.py`.
- Tombol Start ikut berada di tengah bersama ikon aplikasi saat perataan "Tengah".
- Bar dan notch menempel rapat ke tepi layar tanpa celah; sudut di sisi tepi layar dibuat siku, sehingga kursor yang didorong ke tepi langsung mengenai bar atau notch.
- Jendela pengaturan selalu berukuran sama dan memakai blur kuat agar isi di belakangnya tidak mengganggu.
- Notch ringkas sedikit lebih lebar agar baris GPU dan RAM yang lebih panjang tetap muat.
- README, ROADMAP, dan dokumen lain dirapikan dengan emoji yang kalem; rencana Fase 6a dibagi menjadi lima langkah.

### Fixed (Fase 6a)
- Klik ikon tray (misalnya Windows Security) kini membuka menu atau jendelanya: versi protokol ikon tidak lagi hilang saat urutan pesan berubah, aplikasi versi 4 dikenali dari `NIF_SHOWTIP`, dan pesan klik dikirim seperti Explorer (`SendNotifyMessage`).
- Panel ikon tersembunyi menutup saat klik di mana pun di luar panel.
- Ikon jaringan tidak lagi selalu "terputus": status internet dari Network List Manager, jenis koneksi dari adapter (dengan gateway).
- Klik aplikasi di dock saat Start terbuka: Start ditutup dan aplikasinya benar-benar pindah ke depan.
- Dock tidak lagi hilang saat jendela dimaksimalkan atau saat Start, Search, dan Task View terbuka; bar dan notch kembali ke lapisan teratas setiap kali daftar jendela berubah.
- Jendela pengaturan punya tombol minimize dan tombol di dock untuk membukanya lagi.

### Fixed (Fase 6a, perbaikan kedua)
- Jeda menutup panel tray saat klik desktop kosong: event dari hook dan pesan antar-proses kini langsung membangunkan loop pesan, tidak lagi menunggu gerakan kursor.
- Klik ikon tray aplikasi seperti Cryptomator kini membawa jendelanya ke depan (izin foreground diberikan juga untuk proses pembantu aplikasi).

- Test helper (`hwhelper::tests`) gagal saat Serenity Dock atau helper-nya masih berjalan: test kini memakai nama shared memory dan pipe sendiri, bukan nama aplikasi asli.

- Garis dock dan batas jendela maximize tidak sejajar (celah 12 px di ukuran default, tumpang tindih 4 px di tombol kecil). Penyebab: dock hanya memakai ruang taskbar Windows kalau `ABM_GETTASKBARPOS` cocok persis dengan tepi monitor, dan untuk taskbar yang disembunyikan pengecekan itu gagal, sehingga dock jatuh ke tinggi tetap. Kini posisi dock diambil hanya dari work area (tempat Windows menghentikan jendela maximize), diikuti seketika saat Windows mengumumkan perubahan work area, dan dock tidak pernah lagi memesan AppBar kedua di bawah ruang taskbar Windows. Posisi dock dicatat di log (`dock placed`).

- Menu dock dan panel tray tampil hitam pekat, bukan kaca buram. Diukur dari screenshot: isi panel satu warna rata (12, 12, 14) di atas wallpaper yang beragam, artinya backdrop tidak menerima gambar sama sekali. Penyebab: host backdrop composition kosong untuk jendela yang tidak pernah aktif. Kini blur digambar oleh DWM (acrylic accent, bekerja untuk jendela tidak aktif) dengan sudut membulat dari DWM; rantai efek buatan sebelumnya dihapus.
- Panel tray tertutup saat ikon di dalamnya diklik kanan (tergantung aplikasi): gerakan kecil kursor sebelum menu yang lambat muncul menghapus tanda "menu terbuka". Kini setelah klik kanan panel selalu tetap terbuka, ada menu atau tidak; panel baru tertutup oleh klik di tempat lain, atau saat kursor kembali ke panel lalu keluar lagi.
- Ikon mikrofon (indikator sistem) di bar digambar seukuran ikon jaringan dan volume, tidak lagi seukuran ikon aplikasi.

### Removed (Fase 6a)
- Kunci `taskbar.native_taskbar` dan `taskbar.reserve_space` beserta pilihan Taskbar Windows, Sisakan ruang, dan Tinggi di jendela pengaturan. Kunci lama di `config.toml` diabaikan.
- Modul menu Win32 (`sd-win::menu`), digantikan menu buatan sendiri.
- Ukuran khusus layar sentuh (`touch.mode` dan pilihan Mode sentuh): bar, notch, dan panel kini satu ukuran di semua PC. Kunci `touch` di `config.toml` lama diabaikan.
- Kode yang tidak terpakai: modul `debounce`, `SensorCategory`, `Chain::coverage`, `History::max`, `SensorSet::intersects`, `Surface::set_visible`, `autostart::is_enabled`, dan konstanta flag helper yang tidak dibaca.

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
