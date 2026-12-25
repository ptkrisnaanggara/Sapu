<img src="docs/img/ikon.png" width="112" alt="Ikon Sapu">

# Sapu

Pembersih dan perawat Mac, ditulis dengan Rust. Terinspirasi dari kategori fitur CleanMyMac,
tetapi proyek ini mandiri dan tidak berafiliasi dengan MacPaw.

**[Situs Sapu](https://ptkrisnaanggara.github.io/Sapu/)** · Antarmuka bahasa Indonesia dan Inggris

![Halaman Perawatan Cerdas dengan objek sapu 3D](docs/img/layar-mulai.jpg)

| Hasil pemeriksaan | Peta Disk |
|---|---|
| ![Hasil pemeriksaan](docs/img/layar-perawatan.jpg) | ![Peta Disk dengan gelembung 3D](docs/img/layar-peta.jpg) |
| **Pembersihan** | **Kondisi Mac** |
| ![Pembersihan](docs/img/layar-pembersihan.jpg) | ![Kondisi Mac](docs/img/layar-kondisi.jpg) |
| **Performa** | **Duplikat** |
| ![Performa](docs/img/layar-performa.jpg) | ![Duplikat](docs/img/layar-duplikat.jpg) |
| **Aplikasi** | **Perlindungan** |
| ![Aplikasi](docs/img/layar-aplikasi.jpg) | ![Perlindungan](docs/img/layar-perlindungan.jpg) |

Gambar memakai data contoh.

Objek 3D digambar langsung di GPU dan mengikuti kursor. Animasi berhenti saat Sapu didiamkan 10 detik, saat
jendelanya di belakang, atau saat Reduce Motion aktif di macOS.

Bahasa dan efek suara diatur di kiri bawah jendela. Awalnya Sapu mengikuti bahasa Mac; `SAPU_LANG=id` atau
`SAPU_LANG=en` memaksakan salah satunya, juga untuk baris perintah.

## Menjalankan di Mac

```sh
cargo run --release              # membuka aplikasi
./scripts/bundle-macos.sh        # membuat dist/Sapu.app
```

Beri izin **Full Disk Access** di System Settings › Privacy & Security agar Mail, Safari,
Tempat Sampah, dan daftar izin aplikasi bisa dibaca.

Sapu.app ditandatangani secara lokal, jadi izin itu mungkin perlu diberikan ulang setelah membangun ulang.

Menutup jendela hanya menyembunyikannya; Sapu tetap ada di menu bar. Pilih **Keluar** di sana untuk berhenti.

### Mengunduh hasil build

Setiap push diuji dan dibangun di macOS lewat GitHub Actions. Buka tab **Actions**, pilih build terakhir,
lalu unduh `Sapu-macos`. Aplikasinya belum dinotarisasi Apple, jadi macOS akan memblokirnya saat pertama dibuka.
Izinkan lewat System Settings › Privacy & Security › **Open Anyway**.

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
sapu status
sapu maintain dns
```

Modul: `junk ai mail system trash threats privacy leftovers large duplicates similar downloads`

## Pengaman

- Pemindai hanya membaca. Berkas dihapus lewat satu pintu (`clean.rs`), dan tiap jalur diperiksa ulang oleh `safety.rs`.
- Semua masuk Tempat Sampah. Penghapusan permanen hanya berlaku untuk isi Tempat Sampah dan cache/log sistem yang Anda pilih sendiri.
- Pembaruan ditolak bila tanda tangan, pembuat, atau versinya tidak cocok dengan aplikasi yang terpasang.
- Keychain, `.ssh`, folder cloud, pustaka Foto, dan data Mail/Messages tidak bisa disentuh.
- Hanya cache, log, dan sejenisnya yang dipilih otomatis.
- Duplikat: minimal satu salinan selalu tersisa, dan isinya dibandingkan ulang tepat sebelum dibuang.
- Peta Disk memakai aturan lebih ketat: pengaturan dan data aplikasi tidak bisa dipilih.
- Riwayat penghapusan dicatat di `~/Library/Logs/Sapu/history.log`.

## Dibandingkan CleanMyMac

| Fitur | Sapu |
|---|---|
| Cache dan log sistem (`/Library`) | Ada; perlu kata sandi admin |
| Smart Care, System Junk, AI Clutter, Mail Attachments, Trash | Ada |
| Large & Old, Duplicates, Similar Images, Downloads | Ada; HEIC dibaca lewat `sips` bawaan macOS |
| Space Lens | Ada, berupa gelembung; bisa memilih dan membuang |
| Uninstaller, Leftovers | Ada |
| Updater | Sebagian: memeriksa dan memasang pembaruan Sparkle (zip/dmg bertanda tangan Ed25519) |
| Privacy, Application Permissions | Ada; riwayat Firefox dan Wi-Fi tidak disentuh |
| Login/Background Items, Maintenance | Ada; Login Items dibuka lewat System Settings |
| Malware | Sebagian: pemeriksaan pola, bukan antivirus |
| Cloud Cleanup | Sebagian: hanya menampilkan ukuran lokal |
| Menu bar | Ada: CPU, RAM, disk, baterai/jaringan, dan notifikasi disk, RAM, serta baterai |
| Email Cleanup, Browser Care, Screen Cleaning Mode | Belum |
| Language Files, Universal Binaries | Sengaja tidak dibuat: mengubah isi aplikasi merusak tanda tangannya |

## Struktur

- `crates/core`: mesin pemindaian dan pembersihan, tanpa UI
- `crates/app`: aplikasi egui dan baris perintah
- `docs`: situs GitHub Pages

Uji: `cargo test`

## Lisensi

[MIT](LICENSE). Font [Inter](https://rsms.me/inter/) disertakan dengan lisensi SIL OFL 1.1 (`crates/app/assets/Inter-LICENSE.txt`).
