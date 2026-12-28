**Unduh `Sapu-macos.pkg`** di bawah, lalu buka. Pemasangnya menaruh Sapu di folder Applications. Berjalan di Apple Silicon dan Intel, macOS 11 atau lebih baru.

**Saat pertama dibuka, macOS akan memblokir pemasangnya** karena belum dinotarisasi Apple. Buka System Settings › Privacy & Security, lalu klik **Open Anyway**.

Ini versi awal. Tinjau daftar berkas sebelum membuang, dan pastikan Anda punya cadangan. Temukan masalah? [Laporkan di sini](https://github.com/ptkrisnaanggara/Sapu/issues).

**Yang diperbaiki di 0.3.1**
- **Lepas berkas iCloud:** bila dibatalkan di tengah jalan, berkas yang belum sempat dilepas tidak lagi hilang dari daftar. Tidak ada berkas yang terhapus karena masalah ini.
- **Peta Disk:** pemindaian yang dibatalkan setelah mengklik Lihat isinya tidak lagi membuat pemindaian berikutnya terbuka di folder yang salah.

Dari 0.3.0, versi ini bisa dipasang lewat Pengaturan di Sapu. Dari versi yang lebih lama, pakai pemasang ini.

**Perlu diketahui**
- Setelah memperbarui, izin Full Disk Access perlu diberikan lagi: hapus Sapu dari daftarnya, lalu tambahkan kembali.
- Pelepasan berkas iCloud belum diuji dengan akun iCloud sungguhan. Coba dulu dengan satu berkas.

---
**Download `Sapu-macos.pkg`** below and open it. The installer puts Sapu in your Applications folder. Runs on Apple Silicon and Intel, macOS 11 or later.

**macOS blocks the installer the first time** because it is not notarized by Apple. Open System Settings › Privacy & Security and click **Open Anyway**.

This is an early version. Review the files before removing anything, and keep a backup.

**Fixed in 0.3.1**
- **Take iCloud files off your Mac:** after cancelling halfway, files that were not reached yet no longer vanish from the list. No files were deleted because of this.
- **Disk Map:** cancelling a scan started with Look inside no longer makes the next scan open in the wrong folder.

From 0.3.0, this version can be installed in Sapu's Settings. From older versions, use this installer.

**Good to know**
- After an update, Full Disk Access has to be given again: take Sapu off the list, then add it back.
- Taking iCloud files off the Mac has not been tested with a real iCloud account yet. Try it with a single file first.
