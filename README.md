<img src="docs/img/ikon.png" width="112" alt="Ikon Sapu">

# Sapu

Pembersih dan perawat Mac, ditulis dengan Rust. Terinspirasi dari kategori fitur CleanMyMac,
tetapi proyek ini mandiri dan tidak berafiliasi dengan MacPaw.

**[Situs Sapu](https://ptkrisnaanggara.github.io/Sapu/)** · Antarmuka bahasa Indonesia dan Inggris

![Halaman Perawatan Cerdas dengan objek sapu 3D](docs/img/0.2.0/mulai.jpg)

| Hasil pemeriksaan | Peta Disk |
|---|---|
| ![Hasil pemeriksaan](docs/img/0.2.0/perawatan.jpg) | ![Peta Disk dengan gelembung 3D](docs/img/0.2.0/peta.jpg) |
| **Pembersihan** | **Kondisi Mac** |
| ![Pembersihan](docs/img/0.2.0/pembersihan.jpg) | ![Kondisi Mac](docs/img/0.2.0/kondisi-mac.jpg) |
| **Performa** | **Duplikat** |
| ![Performa](docs/img/0.2.0/performa.jpg) | ![Duplikat](docs/img/0.2.0/duplikat.jpg) |
| **Aplikasi** | **Perlindungan** |
| ![Aplikasi](docs/img/0.2.0/aplikasi.jpg) | ![Perlindungan](docs/img/0.2.0/perlindungan.jpg) |
| **Riwayat dan pengembalian** | **Proyek lama** |
| ![Riwayat](docs/img/0.2.0/riwayat.jpg) | ![Proyek lama](docs/img/0.2.0/proyek.jpg) |
| **Riwayat ruang** | **Berkas iCloud** |
| ![Riwayat ruang](docs/img/0.3.0/riwayat-ruang.jpg) | ![Berkas iCloud yang bisa dilepas](docs/img/0.3.0/cloud.jpg) |

![Panel menu bar dengan rincian memori](docs/img/0.2.0/menu.jpg)

Panel ini muncul saat ikon Sapu di menu bar diklik. Klik salah satu ubinnya untuk melihat rinciannya.

Gambar memakai data contoh.

Objek 3D digambar langsung di GPU dan mengikuti kursor. Animasi berhenti saat Sapu didiamkan 10 detik, saat
jendelanya di belakang, atau saat Reduce Motion aktif di macOS.

Bahasa dan efek suara diatur di kiri bawah jendela. Awalnya Sapu mengikuti bahasa Mac; `SAPU_LANG=id` atau
`SAPU_LANG=en` memaksakan salah satunya, juga untuk baris perintah.

## Mengunduh

**[Unduh Sapu untuk Mac](https://github.com/ptkrisnaanggara/Sapu/releases/latest/download/Sapu-macos.pkg)** (macOS 11 atau lebih baru, Apple Silicon dan Intel)

1. Buka `Sapu-macos.pkg`. macOS akan memblokirnya karena belum dinotarisasi Apple.
2. Buka System Settings › Privacy & Security, lalu klik **Open Anyway**.
3. Ikuti pemasangnya. Sapu masuk ke folder Applications dan langsung terbuka.

Sapu terbuka setiap kali Anda login, hanya sebagai ikon di menu bar. Untuk mematikannya, buka panel Sapu, klik ikon
roda gigi, lalu matikan **Buka saat login**.

Tanpa pemasang, `Sapu.app` juga tersedia dalam `Sapu-macos.zip`.

Sejak versi 0.3.0, Sapu bisa memperbarui dirinya di Pengaturan. Unduhannya hanya dipasang bila tanda tangan Ed25519-nya
cocok dengan kunci di dalam aplikasi. Izin Full Disk Access perlu diberikan ulang setelahnya.

Versi lain dan checksum SHA-256 ada di [halaman Releases](https://github.com/ptkrisnaanggara/Sapu/releases).

## Menjalankan dari kode sumber

```sh
cargo run --release              # membuka aplikasi
./scripts/bundle-macos.sh        # membuat dist/Sapu.app
./scripts/pkg-macos.sh           # membuat pemasangnya, dist/Sapu-macos.pkg
```

Beri izin **Full Disk Access** di System Settings › Privacy & Security agar Mail, Safari,
Tempat Sampah, dan daftar izin aplikasi bisa dibaca.

Sapu.app ditandatangani secara lokal, jadi izin itu mungkin perlu diberikan ulang setelah membangun ulang.

Menutup jendela hanya menyembunyikannya; Sapu tetap ada di menu bar. Klik ikonnya untuk membuka panel, lalu pilih
**Keluar dari Sapu** di bagian pengaturannya (ikon roda gigi) untuk berhenti. Klik kanan juga menampilkan **Keluar**.

## Mencoba tanpa risiko

Membuat Mac tiruan berisi berkas contoh. Sapu tidak menyentuh berkas asli selama `SAPU_ROOT` terpasang.

```sh
cargo run -p sapu-core --example fake_mac -- /tmp/fake
SAPU_ROOT=/tmp/fake cargo run
```

## Baris perintah

```sh
sapu scan junk                   # hanya membaca; tambahkan --json untuk skrip
sapu clean junk                  # menampilkan rencana
sapu clean junk --yes            # memindahkan item aman ke Tempat Sampah
sapu uninstall "Nama Aplikasi"
sapu update "Nama Aplikasi"
sapu lens ~/Library
sapu history                     # yang pernah dibuang
sapu restore --yes               # mengembalikan pembersihan terakhir dari Tempat Sampah
sapu exclude add ~/Proyek        # tidak akan pernah disentuh Sapu
sapu growth                      # folder yang membesar dalam seminggu
sapu offload                     # berkas iCloud yang bisa dilepas dari Mac ini
sapu self-update --yes           # memasang versi baru Sapu
sapu status
sapu maintain dns
```

Modul: `junk ai mail system trash threats privacy leftovers large duplicates similar downloads projects`

## Pengaman

- Pemindai hanya membaca. Berkas dihapus lewat satu pintu (`clean.rs`), dan tiap jalur diperiksa ulang oleh `safety.rs`.
- Semua masuk Tempat Sampah. Penghapusan permanen hanya berlaku untuk isi Tempat Sampah dan cache/log sistem yang Anda pilih sendiri.
- Pembaruan ditolak bila tanda tangan, pembuat, atau versinya tidak cocok dengan aplikasi yang terpasang.
- Keychain, `.ssh`, folder cloud, pustaka Foto, dan data Mail/Messages tidak bisa disentuh.
- Hanya cache, log, dan sejenisnya yang dipilih otomatis.
- Duplikat: minimal satu salinan selalu tersisa, dan isinya dibandingkan ulang tepat sebelum dibuang.
- Peta Disk memakai aturan lebih ketat: pengaturan dan data aplikasi tidak bisa dipilih.
- Berkas, folder, dan aplikasi di daftar pengecualian tidak pernah dibuang.
- Riwayat penghapusan dicatat di `~/Library/Logs/Sapu/history.log`, dan item yang masih di Tempat Sampah bisa dikembalikan ke tempat asalnya.
- Pemindaian terjadwal hanya memberi tahu; tidak ada yang dihapus otomatis.
- Berkas iCloud hanya dilepas dari Mac bila macOS menyatakan unggahannya selesai. Tidak ada yang dipilih otomatis.

## Dibandingkan CleanMyMac

| Fitur | Sapu |
|---|---|
| Cache dan log sistem (`/Library`) | Ada; perlu kata sandi admin |
| Smart Care, System Junk, AI Clutter, Mail Attachments, Trash | Ada |
| Large & Old, Duplicates, Similar Images, Downloads | Ada; HEIC dibaca lewat `sips` bawaan macOS |
| Space Lens | Ada, berupa gelembung; bisa memilih dan membuang |
| Uninstaller, Leftovers | Ada |
| Updater | Sebagian: memeriksa dan memasang pembaruan Sparkle (zip/dmg bertanda tangan Ed25519) dan Homebrew |
| Privacy, Application Permissions | Ada untuk Chrome, Edge, Brave, Arc, Firefox, dan Safari; riwayat Firefox dan Wi-Fi tidak disentuh |
| Ignore List | Ada, di Pengaturan › Pengecualian |
| Sampah proyek developer (`node_modules`, `target`, `build`) | Ada, untuk proyek yang sebulan lebih tidak diubah |
| Riwayat dan pengembalian berkas | Ada, di Pengaturan › Riwayat |
| Pemindaian terjadwal | Ada; mati sejak awal |
| Login/Background Items, Maintenance | Ada; Login Items dibuka lewat System Settings |
| Malware | Sebagian: pemeriksaan pola, bukan antivirus |
| Cloud Cleanup | Sebagian: berkas iCloud Drive bisa dilepas dari Mac; layanan lain hanya ditampilkan ukurannya |
| Riwayat ruang disk | Ada: ruang kosong per hari dan folder yang membesar; pengukuran folder harian bisa dimatikan |
| Menu | Ada: panel kesehatan Mac dengan rincian perlindungan, disk, memori, baterai, CPU, jaringan (termasuk uji kecepatan), dan perangkat terhubung, ditambah rekomendasi harian. Tanpa pemantauan malware terus-menerus |
| Screen Cleaning Mode | Ada, lewat ikon kuas di panel menu bar |
| Email Cleanup, Browser Care | Belum |
| Language Files, Universal Binaries | Sengaja tidak dibuat: mengubah isi aplikasi merusak tanda tangannya |

## Struktur

- `crates/core`: mesin pemindaian dan pembersihan, tanpa UI
- `crates/app`: aplikasi egui dan baris perintah
- `docs`: situs GitHub Pages

Uji: `cargo test`

## Lisensi

[MIT](LICENSE), © 2026 Krisna Anggara. [Ketentuan pemakaian](https://ptkrisnaanggara.github.io/Sapu/tentang/#ketentuan) dan [privasi](https://ptkrisnaanggara.github.io/Sapu/tentang/#privasi) ada di situs dan di halaman Tentang Sapu di aplikasi.

Teks lisensi semua pustaka yang dipakai ada di [PIHAK-KETIGA.txt](PIHAK-KETIGA.txt); perbarui dengan `python3 scripts/lisensi.py` setelah mengubah dependensi. Font [Inter](https://rsms.me/inter/) disertakan dengan lisensi SIL OFL 1.1 (`crates/app/assets/Inter-LICENSE.txt`).
