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
