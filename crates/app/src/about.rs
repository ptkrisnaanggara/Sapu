//! Who made Sapu, the terms, privacy and licences. The website shows the same words; a test compares them.

pub const REPO: &str = "https://github.com/ptkrisnaanggara/Sapu";
pub const ISSUES: &str = "https://github.com/ptkrisnaanggara/Sapu/issues";
pub const MAKER: &str = "https://github.com/ptkrisnaanggara";
pub const SITE: &str = "https://ptkrisnaanggara.github.io/Sapu/";
pub const NOTICES: &str = "https://github.com/ptkrisnaanggara/Sapu/blob/main/PIHAK-KETIGA.txt";
pub const LICENSE: &str = include_str!("../../../LICENSE");
/// One library per line: name and version, a tab, licence. Written by `scripts/lisensi.py`.
pub const LIBRARIES: &str = include_str!("../assets/pustaka.txt");

/// Heading and text, each in Indonesian and English.
pub type Part = [(&'static str, &'static str); 2];

pub const SINCE: (&str, &str) = ("Berlaku sejak 27 Desember 2026.", "In effect since 27 December 2026.");

pub const TERMS: &[Part] = &[
    [("Persetujuan", "Agreement"),
     ("Dengan memakai Sapu, Anda menyetujui ketentuan ini. Kalau tidak setuju, jangan pakai aplikasinya.",
      "By using Sapu, you agree to these terms. If you do not agree, do not use the app.")],
    [("Gratis dan sumber terbuka", "Free and open source"),
     ("Sapu berlisensi MIT. Anda boleh memakai, menyalin, mengubah, dan menyebarkannya, termasuk untuk keperluan komersial, asalkan pemberitahuan hak cipta dan lisensinya ikut disertakan. Ketentuan ini tidak mengurangi hak dari lisensi tersebut.",
      "Sapu is under the MIT license. You may use, copy, change, and share it, including commercially, as long as the copyright and license notice stays with it. These terms do not take away any right that license gives you.")],
    [("Tanggung jawab Anda", "Your responsibility"),
     ("Pakai Sapu hanya di Mac milik Anda, atau yang Anda berwenang mengelolanya. Tinjau daftar berkas sebelum membuang, dan simpan cadangan data penting.",
      "Use Sapu only on a Mac that is yours or that you are allowed to manage. Review the files before removing them, and keep a backup of important data.")],
    [("Penghapusan", "Removal"),
     ("Berkas yang dibuang masuk Tempat Sampah dan bisa dikembalikan dari sana. Isi Tempat Sampah dan cache sistem yang Anda pilih dihapus permanen dan tidak bisa dikembalikan. Berkas iCloud yang Anda lepas hanya hilang dari Mac ini dan tetap ada di iCloud.",
      "Removed files go to the Trash, where you can put them back. The contents of the Trash and the system caches you pick are deleted permanently and cannot be restored. iCloud files you take off the Mac only leave this Mac and stay in iCloud.")],
    [("Bukan antivirus", "Not an antivirus"),
     ("Perlindungan mencari pola yang mencurigakan. Hasilnya bisa keliru atau terlewat, dan tidak menggantikan antivirus.",
      "Protection looks for suspicious patterns. It can be wrong or miss things, and it does not replace an antivirus.")],
    [("Pembaruan aplikasi lain", "Updates for other apps"),
     ("Pembaruan yang dipasang lewat Sapu berasal dari pengembang aplikasi tersebut dan tunduk pada ketentuan mereka.",
      "Updates installed through Sapu come from the developer of each app and are covered by their terms.")],
    [("Tanpa jaminan", "No warranty"),
     ("Sapu disediakan apa adanya, tanpa jaminan apa pun. Sejauh diizinkan hukum, pembuatnya tidak bertanggung jawab atas kehilangan data atau kerugian lain akibat pemakaian Sapu.",
      "Sapu is provided as is, without warranty of any kind. As far as the law allows, its maker is not liable for lost data or any other damage from using Sapu.")],
    [("Merek dagang", "Trademarks"),
     ("Mac dan macOS adalah merek dagang Apple Inc. CleanMyMac adalah merek dagang MacPaw. Sapu proyek mandiri yang tidak berafiliasi dengan keduanya.",
      "Mac and macOS are trademarks of Apple Inc. CleanMyMac is a trademark of MacPaw. Sapu is an independent project, not affiliated with either.")],
    [("Perubahan ketentuan", "Changes to these terms"),
     ("Ketentuan ini bisa berubah di versi berikutnya. Riwayat perubahannya terbuka di GitHub.",
      "These terms may change in a later version. Every change can be seen on GitHub.")],
];

pub const PRIVACY: &[Part] = &[
    [("Tidak ada yang dikirim ke pembuat Sapu", "Nothing is sent to the maker of Sapu"),
     ("Tidak ada akun, iklan, analitik, atau laporan otomatis. Pemindaian berjalan sepenuhnya di Mac Anda.",
      "There are no accounts, ads, analytics, or automatic reports. Scans run entirely on your Mac.")],
    [("Kapan Sapu memakai internet", "When Sapu goes online"),
     ("Sekali sehari Sapu bertanya ke GitHub apakah ada versi baru; matikan di Pengaturan. Bila Anda memilih memperbarui Sapu, versi barunya diunduh dari GitHub. Selebihnya hanya saat Anda memintanya. Pemeriksaan dan pemasangan pembaruan menghubungi server pengembang aplikasinya, dan server Homebrew bila Anda memakainya. Uji kecepatan memakai alat bawaan macOS yang bertukar data dengan server Apple. Server itu bisa melihat alamat IP Anda seperti saat membuka situs web.",
      "Once a day, Sapu asks GitHub whether there is a new version; turn this off in Settings. If you choose to update Sapu, the new version is downloaded from GitHub. Otherwise only when you ask it to. Checking for and installing updates contacts the servers of those apps' developers, and those of Homebrew if you use it. The speed test uses a tool built into macOS that exchanges data with Apple's servers. Those servers can see your IP address, as when you visit a website.")],
    [("Yang disimpan di Mac Anda", "What is kept on your Mac"),
     ("Pilihan Anda, daftar pengecualian, serta riwayat ruang disk dan ukuran folder di ~/Library/Application Support/Sapu, dan catatan berkas yang dibuang di ~/Library/Logs/Sapu/history.log. Anda boleh menghapusnya kapan saja. Tanpa catatan itu, Sapu tidak bisa lagi mengembalikan berkas.",
      "Your choices, your list of exceptions, and the history of disk space and folder sizes in ~/Library/Application Support/Sapu, and a record of removed files in ~/Library/Logs/Sapu/history.log. You can delete them at any time. Without that record, Sapu can no longer put files back.")],
    [("Izin Full Disk Access", "Full Disk Access"),
     ("Tidak wajib. Izin ini dipakai untuk memeriksa folder yang dilindungi macOS, dan bisa dicabut lewat System Settings.",
      "Optional. It lets Sapu check folders that macOS protects, and you can withdraw it in System Settings.")],
    [("Situs dan unduhan", "Website and downloads"),
     ("Situs dan berkas unduhan Sapu disimpan di GitHub, yang bisa mencatat alamat IP pengunjung sesuai kebijakan privasinya. Situsnya sendiri hanya menyimpan pilihan bahasa di browser Anda.",
      "GitHub hosts the Sapu website and downloads, and may log visitors' IP addresses under its own privacy policy. The site itself only stores your language choice in your browser.")],
];

pub const LICENSES: Part = [
    ("Karya pihak ketiga", "Third-party work"),
    ("Sapu dibangun dengan karya sumber terbuka berikut. Teks lengkap setiap lisensinya ada di berkas PIHAK-KETIGA.txt, yang juga disertakan di dalam Sapu.app.",
     "Sapu is built with the open source work below. The full text of each license is in PIHAK-KETIGA.txt, which also comes inside Sapu.app."),
];

/// Opens one of the addresses above in the browser.
pub fn open(url: &'static str) {
    let program = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
    let _ = std::process::Command::new(program).arg(url).spawn().map(|mut c| std::thread::spawn(move || c.wait()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn website_shows_the_same_terms() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let read = |f: &str| std::fs::read_to_string(docs.join(f)).unwrap();
        let (id, en) = (read("tentang/index.html"), read("en/about/index.html"));
        let texts = TERMS.iter().chain(PRIVACY).chain([&LICENSES]).flatten().chain([&SINCE]);
        for (a, b) in texts {
            assert!(id.contains(a), "docs/tentang/index.html lacks: {a}");
            assert!(en.contains(b), "docs/en/about/index.html lacks: {b}");
        }
    }

    #[test]
    fn every_library_names_a_licence() {
        assert!(LIBRARIES.lines().count() > 100);
        assert!(LIBRARIES.lines().all(|l| l.split_once('\t').is_some_and(|(n, l)| !n.is_empty() && !l.is_empty())));
    }
}
