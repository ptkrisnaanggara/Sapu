**Unduh `Sapu-macos.pkg`** di bawah, lalu buka. Pemasangnya menaruh Sapu di folder Applications. Berjalan di Apple Silicon dan Intel, macOS 11 atau lebih baru.

**Saat pertama dibuka, macOS akan memblokir pemasangnya** karena belum dinotarisasi Apple. Buka System Settings › Privacy & Security, lalu klik **Open Anyway**.

Ini versi awal. Tinjau daftar berkas sebelum membuang, dan pastikan Anda punya cadangan. Temukan masalah? [Laporkan di sini](https://github.com/ptkrisnaanggara/Sapu/issues).

**Yang baru di 0.2.0**
- **Riwayat dan kembalikan:** lihat semua yang pernah dibuang, lalu kembalikan dengan satu klik selama masih ada di Tempat Sampah.
- **Pengecualian:** daftarkan berkas, folder, atau aplikasi yang tidak boleh disentuh Sapu.
- **Proyek lama:** temukan `node_modules`, `target`, `build`, dan sejenisnya di proyek yang sudah sebulan lebih tidak diubah.
- **Pemindaian terjadwal:** harian, mingguan, atau bulanan. Sapu hanya memberi tahu, tidak menghapus. Nyalakan di Pengaturan.
- **Versi baru:** Sapu memberi tahu bila ada versi yang lebih baru. Ini bertanya ke GitHub sekali sehari dan bisa dimatikan di Pengaturan.
- **Bebaskan RAM:** panel menu bar menampilkan tahap, lama proses, dan RAM kosong yang bertambah.
- Pembaruan lewat Homebrew, serta jejak privasi Edge, Brave, dan Arc.

**Diperbaiki**
- Bila aplikasi gagal dihapus, pengaturan dan datanya sekarang tetap di tempatnya. Sebelumnya berkas itu tetap ikut masuk Tempat Sampah.
- Aplikasi milik sistem, seperti yang dipasang lewat pemasang `.pkg`, kini dapat dihapus. macOS akan meminta kata sandi admin.
- Kecepatan jaringan tidak lagi terhitung dua kali saat memakai VPN.

---
**Download `Sapu-macos.pkg`** below and open it. The installer puts Sapu in your Applications folder. Runs on Apple Silicon and Intel, macOS 11 or later.

**macOS blocks the installer the first time** because it is not notarized by Apple. Open System Settings › Privacy & Security and click **Open Anyway**.

This is an early version. Review the files before removing anything, and keep a backup.

**New in 0.2.0**
- **History and put back:** see everything that was removed, and restore it with one click while it is still in the Trash.
- **Exceptions:** list the files, folders, or apps Sapu must never touch.
- **Old projects:** find `node_modules`, `target`, `build`, and the like in projects unchanged for over a month.
- **Scheduled scan:** daily, weekly, or monthly. Sapu only tells you, it removes nothing. Turn it on in Settings.
- **New versions:** Sapu tells you when there is a newer one. This asks GitHub once a day, and you can turn it off in Settings.
- **Free up RAM:** the menu bar panel shows the stage, the time taken, and how much more RAM is free.
- Updates through Homebrew, and privacy traces of Edge, Brave, and Arc.

**Fixed**
- If an app cannot be uninstalled, its settings and data now stay where they are. Before, those files went to the Trash anyway.
- Apps that belong to the system, such as those installed from a `.pkg`, can now be uninstalled. macOS asks for the admin password.
- Network speed is no longer counted twice while using a VPN.
