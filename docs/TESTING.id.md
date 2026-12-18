# 🧪 Pengujian

[English](TESTING.md) · **Bahasa Indonesia**

## 🤖 Otomatis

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

## ✅ Checklist manual Fase 6a

Kotak yang dicentang sudah dipastikan berhasil di PC pengujian (dari laporan dan screenshot). Yang belum dicentang menunggu diuji.

### 6a.1 · Indikator baru dan logo

- [ ] `sd-probe` menampilkan 14 indikator, termasuk "RAM used" (contoh: 5.5 GB) dan "GPU power" (NVIDIA, contoh: 85 W).
- [x] Tampilan ringkas notch: baris RAM berbentuk "RAM 5.5 GB (62%)". (Sejak 6a.3 hanya dengan **Indikator di notch** menyala.)
- [ ] Panel notch: baris Memori dan jaringan berisi RAM terpakai, Beban RAM, Unduh, Unggah; baris Daya berisi Total dan GPU.
- [ ] Matikan "RAM terpakai" di panel: baris ringkas berubah menjadi "RAM 62%".
- [x] Ikon tray tanpa bingkai, putih di taskbar gelap dan gelap di taskbar terang; berganti saat tema Windows diganti.
- [ ] Jendela pengaturan: blurnya kuat, logo ada di atas nomor versi, tidak ada pilihan Mode sentuh lagi.
- [x] Ikon aplikasi di bar tetap gambar aslinya setelah mengganti pengaturan apa pun. Kalau masih ada huruf, log berisi baris `no icon for app` dengan nama aplikasinya.
- [x] Tombol Start berada di tengah bersama ikon aplikasi (perataan Tengah) dan di kiri (perataan Kiri).
- [x] Notch menempel ke tepi atas layar dan bar ke tepi bawah, tanpa celah. Dorong kursor mentok ke atas di tengah layar: notch terbuka. Dorong mentok ke bawah: kursor berada di atas bar.
- [ ] Posisi bar Atas: bar menempel ke tepi atas, notch menggantung tepat di bawahnya.

### 6a.2 · Area tray

- [x] Ikon tray muncul di ujung kanan bar; yang di Windows di-set "tampil di taskbar" ada di bar, sisanya di balik panah ⌃.
- [x] Klik panah: panel ikon tersembunyi terbuka di atas panah; klik lagi atau jauhkan kursor: panel tertutup.
- [ ] Klik kiri ikon (misalnya Discord, Steam): aplikasinya terbuka seperti dari taskbar Windows. Klik ganda juga bekerja.
- [ ] Klik kanan ikon: menu aplikasinya muncul dan bisa dipilih.
- [x] Ikon Serenity Dock sendiri ada di area tray dan menu klik kanannya bekerja.
- [ ] Tutup sebuah aplikasi tray (Keluar dari menunya): ikonnya hilang dari bar dalam beberapa detik.
- [ ] Matikan **Tampilkan bar**: area tray hilang bersama bar dan tray Windows lengkap seperti biasa.
- [ ] Keluar dari Serenity Dock: taskbar Windows kembali dengan semua ikon tray-nya.
- [ ] Restart Explorer (Task Manager › Windows Explorer › Restart): dalam beberapa detik ikon tray muncul lagi di bar.
- [ ] Task Manager: memori dan jumlah handle `serenitydock.exe` stabil setelah membuka dan menutup panel tray 20 kali.
- [ ] Ikon tray yang sama dengan yang ada di taskbar Windows muncul semua (bandingkan setelah mematikan Tampilkan bar).
- [ ] Ikon jaringan, volume, dan baterai (kalau ada) di ujung kanan bar; klik membuka Quick Settings. Ubah volume: ikonnya ikut berubah dalam dua detik.
- [ ] Tekan tombol Windows dan klik tombol Start di bar berkali-kali: taskbar Windows tidak muncul (paling lama berkedip sekejap).
- [x] Panah ikon tersembunyi berupa chevron tipis, menghadap ke atas saat tertutup dan ke bawah saat panel terbuka.

### 6a.2 · Perbaikan setelah uji pertama

- [ ] Klik kiri ikon Windows Security: aplikasinya terbuka. Klik kanan: menunya muncul.
- [ ] Buka panel panah lalu klik di desktop atau jendela lain: panel menutup.
- [ ] Ikon jaringan menunjukkan Wi-Fi atau kabel saat online, dan berubah saat kabel dicabut atau Wi-Fi dimatikan (dalam 2 detik).
- [ ] Buka Start, lalu klik aplikasi yang sedang berjalan di dock: Start menutup dan aplikasinya ada di depan dengan fokus.
- [ ] Maksimalkan beberapa jendela; semuanya berhenti tepat di tepi atas dock.
- [ ] Buka Start, Search (Win+S), Task View (Win+Tab), dan Win+D: dock tetap ada.
- [ ] Jendela pengaturan: tombol minimize bekerja, tombolnya ada di dock, dan klik di dock membukanya lagi.

### 6a.2 · Perbaikan kedua: blur, panel tray, area layar, pengaturan

**Panel tray**
- [ ] Buka panel panah ⌃, klik kiri sebuah ikon di dalamnya: aplikasinya bereaksi dan panel **tetap terbuka**.
- [ ] Klik kanan ikon di dalam panel: menu aplikasinya muncul dan panel **tetap terbuka** di bawahnya, juga saat kursor pindah ke menu. Pilih item menu atau klik di luar: menu dan panel tertutup.
- [ ] Klik kanan ikon yang menunya lambat muncul (Medal, aplikasi Electron) dan yang tidak punya menu sama sekali: panel tetap terbuka. Kembali ke panel lalu keluar lagi: panel tertutup.
- [ ] Gerakkan kursor keluar dari panel: panel langsung tertutup, tanpa jeda.
- [ ] Panel terbuka, lalu klik kiri atau kanan di mana saja pada dock: panel langsung tertutup.
- [ ] Panel terbuka, lalu klik kiri atau kanan di desktop kosong: panel tertutup seketika (tidak lagi menunggu kursor digerakkan).
- [ ] Klik kiri ikon Cryptomator (dan aplikasi Java lain): jendelanya muncul ke depan.

**Blur**
- [ ] Jendela pengaturan, panel tray, dan menu klik kanan memakai blur; tulisan tetap jelas dibaca di atas wallpaper ramai maupun jendela putih. (Diperkuat di perbaikan ketiga.)

**Menu klik kanan**
- [x] Klik kanan area kosong dock: menu muncul tanpa Keluar. (Isinya diubah lagi di perbaikan ketiga.)
- [ ] Klik kanan ikon aplikasi: Buka jendela baru, Sematkan atau Lepas, Tutup jendela. Tidak ada Keluar.
- [ ] Klik kanan ikon Serenity Dock di area tray: Pengaturan, Mulai bersama Windows, Keluar dari Serenity Dock. Ini satu-satunya tempat keluar.
- [ ] Menu tertutup saat memilih item, saat klik di luar menu, dan saat kursor keluar dari menu.

**Area layar dan Start**
- [ ] Maximize jendela yang belum pernah di-maximize: tepi bawahnya langsung tepat di garis atas dock, tanpa ruang kosong.
- [ ] Restore lalu maximize lagi beberapa kali: tidak pernah masuk ke belakang dock.
- [ ] Tekan tombol Windows atau klik tombol Start di dock: menu Start muncul tepat di atas garis dock.
- [ ] Quick Settings (klik ikon jaringan) dan Notification Center juga muncul di atas garis dock.
- [ ] Tinggi dock sama dengan tinggi taskbar Windows sebelumnya (48 px pada skala 100%).
- [ ] Posisi bar Atas: taskbar Windows tetap tersembunyi, jendela maximize berhenti di bawah dock atas.
- [ ] Matikan "Tampilkan bar": taskbar Windows muncul lagi dengan setelan aslinya.
- [ ] Keluar dari menu tray: taskbar Windows kembali seperti semula, termasuk setelan sembunyi otomatis kalau tadinya aktif.

**Pengaturan**
- [ ] Jendela lebih ringkas (sekitar 660 × 440 pada skala 100%).
- [ ] Opasitas, Blur, dan Sudut berupa slider: klik di mana saja pada garisnya melompat ke situ, geser kiri-kanan mengubah nilai dan bar langsung ikut berubah.
- [ ] Geser slider sampai keluar jendela: nilai berhenti di batas 0 atau maksimal, tidak macet.
- [ ] Halaman Taskbar hanya berisi Tampilkan bar, Posisi, dan Perataan ikon.
- [ ] Task Manager: memori dan handle `serenitydock.exe` stabil setelah membuka dan menutup menu klik kanan 20 kali.

### 6a.2 · Perbaikan ketiga: kaca buram, ikon sistem, garis dock

**Kaca buram (frosted glass) buatan sendiri**
- [ ] Menu klik kanan dock dan panel tray terlihat seperti menu klik kanan desktop Windows 11: warna wallpaper dan jendela di belakangnya tembus dan buram (bukan hitam pekat), sudut membulat, tulisan tetap jelas.
- [ ] Jendela pengaturan memakai kaca yang sama, sedikit lebih pekat agar tulisan kecil tetap terbaca.
- [ ] Transparency effects Windows dimatikan: menu dan panel menjadi solid, tidak error.

**Menu**
- [ ] Klik kanan area kosong dock: hanya Task Manager dan Tampilkan desktop.
- [ ] Klik kanan notch: tidak terjadi apa-apa, dan menu klik kanan desktop tidak lagi tertimpa menu Serenity Dock.
- [ ] Pengaturan dan Keluar hanya ada di menu ikon Serenity Dock di area tray.

**Panel tray**
- [ ] Ikon volume Windows tidak ada lagi di panel (sudah ada di ujung kanan bar).
- [ ] Saat mikrofon dipakai (misalnya rekam suara), ikon mikrofon muncul di bar, di luar panel, seukuran ikon jaringan dan volume di sebelahnya, dan hilang saat mikrofon berhenti dipakai.
- [ ] Ikon di panel berukuran 16 px seperti Windows, tersusun dalam grid hampir persegi (contoh: 13 ikon menjadi 4 kolom), rapat dan sejajar.
- [ ] Kalau ada ikon sistem lain yang masih salah tempat: log berisi baris `tray icon added` dengan `id` dan `exe` ikon itu.

**Garis dock**
- [ ] Dock selebar layar dengan sudut siku, seperti taskbar Windows.
- [ ] Maximize jendela: garis bawah jendela dan garis atas dock bertemu tepat, tanpa celah dan tanpa saling menimpa (perbesar screenshot untuk memastikan).
- [ ] Ganti skala tampilan (100% ke 125%) lalu maximize lagi: tetap tepat.
- [ ] Ganti "Show smaller taskbar buttons" antara Always dan Never sambil ada jendela maximize: jendela dan dock pindah bersama, garisnya tetap bertemu tepat di kedua mode.
- [ ] Log berisi baris `dock placed`; nilai `dock` dimulai tepat di bawah `work_area` (y dock = y + tinggi work area).

**Posisi dan urutan ikon dock**
- [ ] Tombol Start dan ikon aplikasi pas di tengah layar (dihitung dari seluruh lebar dock, tidak terpengaruh lebar area tray).
- [ ] Buka aplikasi baru: ikonnya muncul paling kanan, dan seluruh kelompok bergeser sedikit agar tetap pas di tengah. Tutup aplikasi: kelompok kembali ke tengah.
- [ ] Seret ikon aplikasi ke kiri atau kanan: ikon lain bergeser memberi tempat; lepaskan, urutan baru tetap. Klik biasa tanpa menyeret tetap membuka/mengaktifkan aplikasi.
- [ ] Tombol Start tidak bisa diseret dan selalu paling kiri dalam kelompok.
- [ ] Urutan aplikasi tersemat yang diseret tersimpan di `config.toml` dan tetap sama setelah Serenity Dock dijalankan ulang.
- [ ] Banyak aplikasi terbuka sampai hampir menyentuh tray: kelompok bergeser ke kiri secukupnya, tidak menimpa tray.

**Ukuran mengikuti Windows** (Settings › Personalization › Taskbar › Taskbar behaviors › Show smaller taskbar buttons)
- [ ] **Never**: ikon aplikasi di dock 24 px dalam tombol 40 px; sel panel tray 32 px.
- [ ] **Always**: dalam 2 detik ikon aplikasi mengecil (16 px dalam tombol 32 px), sel bar dan panel tray ikut lebih rapat. Tinggi dock dan batas jendela maximize tetap sama, seperti taskbar Windows 11.
- [ ] **When taskbar is full**: ikon normal; buka banyak aplikasi sampai dock penuh, ikon otomatis mengecil, lalu kembali normal setelah beberapa ditutup.
- [ ] Windows versi lama dengan setelan Small/Medium/Large (`TaskbarSi`): dock dan batas jendela maximize ikut 32, 48, atau 72 px.

### Audit tray, taskbar, fokus, dan admin

Siapkan satu aplikasi biasa (misalnya Notepad) dan satu aplikasi **Run as administrator** (misalnya Command Prompt: klik kanan › Run as administrator). Log ada di `%LOCALAPPDATA%\SerenityDock\logs\`.

**Aplikasi admin dan Start**
- [x] Klik jendela Command Prompt admin sampai aktif, lalu klik tombol Start di dock: Start terbuka.
- [x] Masih dengan admin aktif, tekan tombol Windows di keyboard: Start terbuka. (Kalau tidak, catat; tombol fisik ditangani Windows sendiri, bukan oleh SerenityDock.)
- [ ] Admin aktif, klik ikon Notepad di dock: Notepad maju ke depan dengan fokus.
- [ ] Minimize Command Prompt admin, lalu klik ikonnya di dock: jendelanya muncul kembali dan aktif (tanpa Alt+Tab).
- [ ] Minimize Command Prompt admin, lalu klik kanan ikonnya › Pulihkan: jendelanya muncul kembali.
- [ ] Admin aktif, klik kanan area kosong dock › Tampilkan desktop: desktop tampil.
- [ ] Setelah semua langkah di atas, tombol Windows dan Alt tidak terasa tertahan (ketik biasa di Notepad).

**Start terbuka lalu klik kanan dock**
- [ ] Buka Start (tombol Windows), lalu klik kanan area kosong dock: Start menutup dan menu dock muncul, tidak tertutup Start.
- [ ] Buka Start, lalu klik kanan ikon aplikasi di dock: Start menutup dan menu aplikasinya muncul.

**Menu klik kanan ikon aplikasi (seperti taskbar Windows)**
- [ ] Aplikasi dengan satu jendela: nama aplikasi, Sematkan/Lepas dari taskbar, Pulihkan/Minimalkan/Maksimalkan (yang tidak berlaku tampil pudar), Tutup jendela.
- [ ] Aplikasi dengan beberapa jendela (misalnya dua jendela Notepad): daftar judul jendela di atas; memilih salah satu membawa jendela itu ke depan; ada Tutup semua jendela.
- [ ] Klik nama aplikasi di menu: jendela baru aplikasi itu terbuka.

**Ikon saat ukuran berubah**
- [ ] Ganti "Show smaller taskbar buttons" Always ↔ Never lima kali berturut-turut: semua ikon tetap gambar aslinya, tidak ada huruf atau karakter aneh.
- [ ] Ganti skala tampilan 100% ↔ 125%: ikon tetap benar.
- [ ] Buka aplikasi berat (misalnya Photoshop atau game launcher): kalau ikonnya belum siap, dock menampilkan bentuk jendela polos sebentar, lalu berganti ke ikon asli dalam beberapa detik.

**Panel tray dari rekaman layar**
- [ ] Buka panel, klik kanan ikon Serenity Dock di dalamnya: menu Serenity Dock muncul dan panel tetap terbuka. Pilih satu item: item itu dijalankan.
- [ ] Klik kanan Medal, lalu gerakkan kursor bolak-balik antara panel dan menunya (menu menumpuk di atas panel): panel tetap terbuka sampai kamu klik di tempat lain.
- [ ] Hal yang sama untuk Cryptomator (menu Java di bawah kursor) dan Claude.
- [ ] Setelah menu aplikasi ditutup dengan Esc, panel masih terbuka; klik di desktop menutupnya.
- [ ] Panel terbuka beberapa menit tanpa disentuh: ikon di dalamnya tidak hilang-muncul.

**Tray**
- [ ] Bandingkan ikon tray dengan taskbar Windows (matikan Tampilkan bar sebentar): semua aplikasi yang ada di sana juga ada di SerenityDock, termasuk aplikasi yang sudah berjalan sebelum SerenityDock dibuka.
- [ ] Urutan ikon di bar dan panel: aplikasi yang dibuka paling awal di kiri, yang paling baru di kanan. Buka dan tutup panel, ganti ukuran ikon, restart Explorer: urutan tetap sama.
- [ ] Tekan tombol Windows beberapa kali, lalu buka aplikasi tray baru (misalnya Discord): ikonnya tetap muncul di SerenityDock (paling lambat sekitar 2 detik).
- [ ] Hentikan paksa aplikasi tray lewat Task Manager: ikonnya hilang dalam sekitar 2 detik.

**Taskbar Windows tetap tersembunyi**
- [x] Kunci layar (Win+L) lalu masuk lagi: taskbar Windows tidak muncul (paling lama sekejap).
- [ ] Cabut lalu pasang monitor kedua, atau ganti resolusi: taskbar Windows tidak muncul; kalau sempat muncul, log berisi `Windows taskbar was visible again; hidden` dan hilang dalam 2 detik.
- [x] Restart Explorer: taskbar Windows tetap tersembunyi, dock dan tray pulih.

**Memori**
- [ ] Task Manager › Details › kolom GDI objects dan Handles untuk `serenitydock.exe`: catat, lalu ganti ukuran ikon 20 kali dan buka-tutup panel tray 20 kali. Angkanya kembali ke kisaran awal, tidak terus naik.

### Pembaruan dari zip

- [ ] `powershell -ExecutionPolicy Bypass -File scripts\update-from-zip.ps1` menulis nama zip yang dipakai dan "Updated". Kalau zip tidak ada, skrip berhenti dengan pesan jelas tanpa mengubah repo.

### Notch tanpa indikator (bawaan)

- [ ] Sorot notch: terbuka kecil berisi jam besar dan tanggal saja, tanpa baris sensor.
- [ ] Klik notch: tidak membuka panel indikator.
- [ ] Pengaturan › Notch › **Indikator di notch** dinyalakan: baris sensor dan panel kembali seperti sebelumnya.

### Drag file ke dock

- [ ] Seret file dari File Explorer ke ikon aplikasi yang sedang terbuka dan tahan sebentar: jendela aplikasinya maju ke depan, lalu file bisa dijatuhkan ke dalamnya.
- [ ] Jatuhkan file ke ikon aplikasi tersemat (misalnya Notepad, VS Code, Photoshop): file terbuka di aplikasi itu. Beberapa file sekaligus juga bekerja.
- [ ] Saat menyeret di atas ikon, kursor menunjukkan tanda salin; di atas area kosong dock atau ikon aplikasi Store, tanda tidak boleh.
- [ ] Task Manager: memori dan handle stabil setelah 20 kali menyeret file ke dock.

### 6a.3 · Mode mini

- [ ] Klik kanan ikon Serenity Dock di tray › **Mode mini**: tabel kecil muncul di kanan atas layar, berlatar kaca buram.
- [ ] Tata letak: baris judul kolom (BEBAN, SUHU, CLOCK, KIPAS, DAYA) di atas baris CPU dan GPU; garis pemisah; lalu judul RAM, BEBAN RAM, UNDUH, UNGGAH, DAYA TOTAL di atas baris SISTEM. Semua kolom sama lebar, angka tepat di tengah kolomnya, garis tipis di antara kolom.
- [ ] Warna beban dan suhu: hijau sampai 60, mulai menguning menuju 70, oranye menuju 75–80, merah dari 80 ke atas. Clock, kipas, jaringan, dan daya berwarna teks biasa.
- [ ] Nilai diperbarui setiap interval sensor, juga saat notch tertutup.
- [ ] Seret jendela mini ke monitor kedua (dan ketiga, kalau ada) lalu lepaskan: jendela pindah dan tetap di sana. Jalankan ulang: muncul di monitor itu.
- [ ] Monitor dengan skala berbeda (misalnya 100% dan 150%): setelah dilepas di sana, ukuran dan teks mengikuti skala monitor itu dan tetap tajam.
- [ ] Seret jendela mini ke tempat lain dan lepaskan; jalankan ulang Serenity Dock: jendela muncul di tempat terakhir.
- [ ] Seret sampai sebagian keluar layar lalu lepaskan: jendela kembali masuk penuh ke layar.
- [ ] Klik jendela mini atau jendela lain: fokus tidak berpindah ke jendela mini.
- [ ] Klik kanan jendela mini: menu **Selalu di atas** dan **Tutup mode mini**. Matikan Selalu di atas: jendela lain bisa menutupinya. Nyalakan lagi: kembali di atas.
- [ ] Pengaturan › Sensor: toggle **Mode mini** dan **Mode mini selalu di atas** bekerja dan tersimpan di `config.toml` (`[mini]`).
- [ ] Mode mini mati dan notch tertutup: CPU `serenitydock.exe` kembali 0% (sensor berhenti membaca).
- [ ] Ganti skala tampilan: jendela mini ikut menyesuaikan ukuran dan tetap tajam.
- [ ] Task Manager: memori dan handle stabil setelah menyalakan dan mematikan mode mini 20 kali.

### Bahasa dan tooltip

**Bahasa**
- [ ] Pengaturan › Umum › **Bahasa** › English: judul jendela, nama halaman, label, keterangan, dan pilihan langsung berbahasa Inggris tanpa memulai ulang.
- [ ] Setelah ganti ke English: menu klik kanan dock, menu ikon aplikasi, menu ikon tray Serenity Dock, menu mode mini, judul kolom mode mini (LOAD, TEMP, FAN, POWER, RAM LOAD, DOWN, UP, TOTAL POWER, SYSTEM), dan notch (panel, "Reading sensors…", "Off") semuanya berbahasa Inggris.
- [ ] Tanggal di notch tetap mengikuti bahasa Windows.
- [ ] `config.toml` berisi `language = "en"` di `[general]`; setelah Serenity Dock dijalankan ulang, bahasanya tetap English. Kembali ke Indonesia: `language = "id"`.
- [ ] Isi `language` dengan nilai tak dikenal: aplikasi tetap jalan dan log mencatat "config change ignored".

**Tooltip**
- [ ] Diamkan kursor sekitar setengah detik di atas ikon tray aplikasi di bar: tooltip kaca buram muncul di atas ikon, berisi teks dari aplikasi itu (misalnya nama dan status Discord). Aplikasi tanpa teks: nama programnya.
- [ ] Hal yang sama untuk ikon di dalam panel panah ⌃.
- [ ] Panah ⌃: "Tampilkan ikon tersembunyi" saat panel tertutup, "Sembunyikan ikon" saat terbuka.
- [ ] Tombol jaringan/volume/baterai: satu baris per item, misalnya "Jaringan: Terhubung lewat Wi-Fi", "Volume: 40%" atau "Senyap", "Baterai: 80% (mengisi daya)".
- [ ] Setelah ganti bahasa ke English, tooltip panah dan sistem ikut berbahasa Inggris.
- [ ] Tooltip hilang saat kursor pindah, saat klik kiri atau kanan, dan saat panel ditutup. Di dekat tepi layar, tooltip tidak terpotong.
- [ ] Posisi bar Atas: tooltip muncul di bawah ikon.
- [ ] Task Manager: memori, handle, dan GDI objects `serenitydock.exe` stabil setelah memunculkan tooltip 50 kali.

### 6a.1 · Pengaturan, tray, autostart

Jalankan `cargo run --release`.

**Ikon tray**
- [x] Logo Serenity Dock muncul di area tray (mungkin di dalam panah ^).
- [ ] Klik ikon: jendela pengaturan terbuka di tengah layar dan aktif.
- [ ] Klik kanan ikon: menu Pengaturan, Mulai bersama Windows, Keluar dari Serenity Dock.
- [ ] Restart Explorer (Task Manager › Windows Explorer › Restart): ikon tray muncul lagi.

**Jendela pengaturan**
- [ ] Lima halaman di kiri; halaman aktif bergaris biru. (Sejak pengaturan bahasa, halaman Umum berisi Bahasa, Mulai bersama Windows, dan File pengaturan.)
- [ ] Jendela bisa digeser dari baris judul; tombol ✕ dan Esc menutupnya; Alt+F4 hanya menutup jendela ini, aplikasi tetap jalan.
- [ ] Tampilan: ganti Tema, Latar, Opasitas, Sudut; bar dan notch langsung berubah.
- [ ] Taskbar: Posisi Atas lalu Bawah; bar ikut berpindah.
- [ ] Notch: matikan "Buka saat disorot"; notch hanya terbuka dengan klik.
- [ ] Sensor: ganti Interval ke 2 dtk; grafik di panel bergerak lebih lambat.
- [ ] Umum: "Buka" membuka `config.toml`.
- [ ] Satu detik setelah perubahan, `config.toml` berisi nilai baru.

**Mulai bersama Windows**
- [ ] Nyalakan dari jendela pengaturan atau menu tray.
- [ ] `reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v SerenityDock` menampilkan path `serenitydock.exe`.
- [ ] Matikan lagi: perintah yang sama menulis "unable to find".

## ✅ Checklist manual Fase 5

Jalankan `cargo run --release`.

**Tiga tingkat**
- [x] Notch tertutup berbentuk pil berisi jam.
- [x] Sorot notch: terbuka ke tampilan ringkas (jam, tanggal, baris CPU, GPU, RAM).
- [x] Klik notch yang terbuka: melebar menjadi panel dengan empat baris (CPU, GPU, Memori dan jaringan, Daya).
- [x] Animasi ringkas ke panel mulus, tulisan tidak saling tumpuk.
- [x] Klik baris atas panel (jam): kembali ke tampilan ringkas.
- [x] Jauhkan kursor dari notch: kembali menjadi pil.

**Isi panel**
- [x] Setiap kotak berisi nama, nilai, dan sakelar; nilai sama dengan `sd-probe`.
- [x] Grafik di tiap kotak bertambah panjang setiap detik selama notch terbuka.
- [x] Kipas CPU dan Daya diawali tanda ≈ (estimasi).
- [x] Kotak yang disorot berubah warna.

**Sakelar**
- [x] Klik kotak "Suhu" di baris CPU: sakelar mati, nilai menjadi "Mati", grafik hilang. Baris CPU di tampilan ringkas tidak lagi menampilkan suhu.
- [x] Sekitar satu detik kemudian `config.toml` berisi `cpu_temp = false`.
- [x] Klik lagi: menyala, nilai kembali.
- [x] Matikan semua indikator: tampilan ringkas menulis "Semua indikator dimatikan. Klik untuk menyalakan."
- [x] Keluar dari aplikasi tepat setelah menekan sakelar, lalu jalankan lagi: perubahan tetap tersimpan.

## ✅ Checklist manual Fase 4b

Persiapan, sekali saja:

```powershell
winget install Microsoft.DotNet.SDK.8
winget install PawnIO
powershell -ExecutionPolicy Bypass -File scripts\build-helper.ps1
cargo build --release --workspace
target\release\serenitydock.exe --install-helper
```

**Pemasangan**
- [x] `dotnet test helper/SerenityDock.HwHelper.Tests` lulus.
- [x] `--install-helper` memunculkan satu prompt UAC lalu menulis "Done".
- [x] Task Scheduler › Task Scheduler Library › SerenityDock menampilkan task `HwHelper`.

**Bacaan**
- [x] `target\release\sd-probe.exe --samples 8`: suhu CPU kini bersumber `LibreHardwareMonitor`, bukan `ACPI zone`. (Helper butuh beberapa detik untuk menyala, karena itu 8 sampel.)
- [x] Jalankan `target\release\serenitydock.exe` dan buka notch. Dalam sekitar 5 detik baris CPU menampilkan suhu CPU sungguhan; kipas CPU dan daya muncul kalau motherboard melaporkannya.
- [x] Task Manager › Details: `SerenityDock.HwHelper.exe` berjalan saat notch dibuka.
- [x] Tutup notch selama satu menit: CPU helper turun ke 0%.
- [x] Keluar dari Serenity Dock: `SerenityDock.HwHelper.exe` ikut hilang dari Task Manager dalam beberapa detik.

**Kegagalan yang aman**
- [x] `sensors.use_hardware_helper = false`, lalu restart aplikasi: helper tidak dijalankan, indikator Fase 4a tetap tampil.
- [x] `--uninstall-helper`, lalu jalankan aplikasi dan buka notch: tidak ada error di layar; log mencatat sekali "hardware helper not installed".
- [x] Hentikan paksa `SerenityDock.HwHelper.exe` lewat Task Manager saat notch terbuka: nilai dari helper hilang dalam beberapa detik, aplikasi tetap jalan, lalu helper dijalankan ulang otomatis.

## ✅ Checklist manual Fase 4a

**sd-probe**
- [x] `cargo run --release -p sd-probe` menampilkan tabel semua indikator. Kirim hasilnya: dari tabel itu terlihat sumber mana yang bekerja di PC Anda.
- [x] Beban CPU, RAM, upload, dan download terisi (sumber sysinfo).
- [x] Clock CPU terisi (sumber PDH).
- [x] Dengan GPU NVIDIA: suhu, beban, dan clock GPU terisi (sumber NVML). RPM kipas terisi kalau driver 535 atau lebih baru dan kipasnya sedang berputar.
- [ ] Tanpa GPU NVIDIA: beban GPU tetap terisi (sumber PDH); suhu, clock, dan kipas GPU kosong.
- [ ] Laptop tanpa charger: Power terisi (sumber battery). Dengan charger: kosong.

**Notch**
- [x] Buka notch: setelah sekitar satu detik, dua baris indikator muncul di bawah tanggal dan diperbarui tiap detik.
- [x] `[sensors.indicators]` dengan `cpu_load = false`: nilai CPU hilang dari notch.
- [x] Semua indikator `false`: notch menulis "Semua indikator dimatikan".
- [x] `sensors.interval_ms = 3000`: nilai berubah tiap tiga detik.
- [x] Notch tertutup: Task Manager menunjukkan CPU `serenitydock.exe` kembali 0%.

## ✅ Checklist manual Fase 3

Jalankan `cargo run --release`. Sebelum mulai, catat posisi ikon desktop dan setelan taskbar Windows Anda (Settings › Personalization › Taskbar).

**Isi bar**
- [x] Saat pertama kali dijalankan, aplikasi yang disematkan di taskbar Windows muncul di bar.
- [x] Jendela yang sedang terbuka muncul dengan ikonnya; aplikasi yang sama dengan beberapa jendela hanya punya satu tombol.
- [x] Aplikasi yang aktif punya latar sedikit lebih terang dan garis indikator yang lebih panjang.
- [x] Membuka dan menutup aplikasi membuat tombol muncul dan hilang dalam waktu kurang dari setengah detik.
- [x] Aplikasi UWP atau Store (Kalkulator, Pengaturan, Terminal) tampil dengan ikon yang benar.

**Klik**
- [x] Klik aplikasi tersemat yang belum terbuka: aplikasinya terbuka.
- [x] Klik aplikasi yang terbuka di belakang: jendelanya maju ke depan.
- [x] Klik aplikasi yang sedang aktif: jendelanya diminimalkan. Klik lagi: muncul kembali.
- [x] Aplikasi dengan dua jendela: klik berulang berpindah di antara keduanya.
- [x] Klik tombol Start: menu Start terbuka. (Sejak 6a tombolnya di tengah bersama ikon aplikasi.)
- [x] Klik kanan ikon: menu muncul. Coba "Sematkan ke bar", lalu "Lepas dari bar"; perubahan tersimpan di `config.toml`.
- [x] Klik kanan area kosong bar: menu muncul; tidak ada yang langsung keluar. (Sejak 6a klik kanan notch tidak membuka menu.)

**Area layar**
- [x] Maximize sebuah jendela: tepi bawahnya berhenti di atas bar, tidak tertutup.

**Taskbar Windows** (sejak 6a.2 selalu disembunyikan selama bar tampil)
- [x] Pilih Keluar dari menu ikon tray: taskbar Windows kembali seperti semula.
- [x] Tekan Ctrl+Alt+Shift+R: aplikasi keluar dan taskbar kembali.
- [x] Hentikan paksa lewat Task Manager. Taskbar tetap tersembunyi. Jalankan `serenitydock --restore-taskbar`: taskbar kembali. Ulangi, lalu jalankan `serenitydock` biasa: taskbar juga dipulihkan saat start.
- [x] Restart Explorer (Task Manager › Windows Explorer › Restart): bar tetap di tempatnya dan mode taskbar dipasang ulang.

**Layar penuh**
- [x] Video YouTube layar penuh (F11 atau tombol fullscreen) atau game: bar dan notch hilang, lalu muncul lagi saat keluar dari layar penuh.

**Efisiensi**
- [x] Saat diam, CPU `serenitydock.exe` tetap 0% di Task Manager.

## ✅ Checklist manual Fase 2

Jalankan `cargo run --release`, lalu periksa satu per satu. Hal yang tidak sesuai harap dicatat beserta screenshot dan isi log (`serenitydock --paths` menunjukkan lokasinya).

**Tampilan dasar**
- [x] Bar muncul di bawah dengan sudut membulat. (Sejak 6a bar menggantikan taskbar Windows.)
- [x] Notch berbentuk pil muncul di tengah atas layar dan menampilkan jam.
- [x] Klik pada bar atau notch tidak mencuri fokus dari jendela yang sedang aktif.

**Notch**
- [x] Saat kursor diarahkan ke notch, notch melebar dengan sedikit pantulan dan menampilkan jam besar serta tanggal.
- [x] Saat kursor keluar, notch kembali ke bentuk pil.
- [ ] Di layar sentuh, tap membuka notch. (PC pengujian tidak punya layar sentuh.)
- [x] Jam berganti tepat di pergantian menit.

**Pengaturan langsung** (edit `config.toml` lalu simpan; perubahan diterapkan dalam ±1 detik)
- [x] `backdrop = "mica"`, `"acrylic"`, `"glass"`, `"solid"`: masing-masing terlihat berbeda.
- [x] `opacity = 0.2` lalu `1.0`: lapisan warna menipis lalu menebal.
- [x] `backdrop = "glass"` dengan `blur = 0` lalu `blur = 100`: kekuatan blur berubah (khusus Windows 11).
- [x] `corner_radius = 0` lalu `24`: sudut bar berubah.
- [x] `theme = "light"` lalu `"dark"`.
- [x] `[taskbar] edge = "top"`: bar pindah ke atas dan notch turun di bawahnya.
- [x] Isi file dengan teks rusak: aplikasi tetap jalan dengan tampilan terakhir, dan log mencatat "config change ignored".

**Sistem**
- [x] Settings › Personalization › Colors › Transparency effects dimatikan: bar menjadi solid. Dinyalakan lagi: blur kembali.
- [x] Mode Windows terang/gelap diganti (dengan `theme = "system"`): warna ikut berubah.
- [x] Skala tampilan diubah dari 100% ke 150%: bar dan notch menyesuaikan ukuran dan tetap tajam.
- [x] Menjalankan `serenitydock.exe` kedua kalinya: instance kedua langsung keluar.
- Diganti di Fase 3 dan 6a: klik kanan bar membuka menu; keluar hanya dari menu ikon tray.

**Efisiensi**
- [x] Saat diam (tidak ada hover), Task Manager menunjukkan CPU 0% untuk `serenitydock.exe`.
- [x] Catat angka "Memory" di Task Manager saat diam.

**Windows 10** (kalau tersedia)
- [ ] Mode Mica/Acrylic/Glass jatuh ke acrylic DWM. Sudut tetap membulat walau tepinya tidak sehalus di Windows 11; ini memang batasan di Windows 10.
