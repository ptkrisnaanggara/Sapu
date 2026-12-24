use crate::fsutil::{children, name, size_of};
use crate::{Env, Group, Progress, Safety};
use std::path::{Path, PathBuf};

/// A SQLite file with its sidecars, which must go together or the database is corrupted.
fn database(dir: &Path, file: &str) -> Vec<PathBuf> {
    ["", "-journal", "-wal", "-shm"].iter().map(|s| dir.join(format!("{file}{s}"))).filter(|p| p.exists()).collect()
}

pub fn scan(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage("Jejak privasi");
    let mut out = vec![];
    let mut add = |title: &str, detail: &str, process, files: Vec<PathBuf>| {
        let mut g = Group::new(title, detail, Safety::Review);
        g.requires_closed = process;
        for f in files {
            let (size, folder) = (size_of(&f, p), env.pretty(f.parent().unwrap_or(&f)));
            g.push(f, size, folder);
        }
        if !g.items.is_empty() {
            out.push(g);
        }
    };

    let profiles: Vec<PathBuf> = children(&env.lib("Application Support/Google/Chrome")).into_iter()
        .filter(|d| name(d) == "Default" || name(d).starts_with("Profile ")).collect();
    let from = |dirs: &[PathBuf], files: &[&str]| -> Vec<PathBuf> {
        dirs.iter().flat_map(|d| files.iter().flat_map(|f| database(d, f))).collect()
    };
    let signout = "Menghapus ini membuat Anda keluar dari semua situs.";
    add("Riwayat Chrome", "Riwayat jelajah dan situs teratas. Bookmark dan kata sandi tidak disentuh.", Some("Google Chrome"),
        from(&profiles, &["History", "Top Sites", "Visited Links"]));
    add("Cookie Chrome", signout, Some("Google Chrome"),
        profiles.iter().flat_map(|d| [d.clone(), d.join("Network")]).flat_map(|d| database(&d, "Cookies")).collect());

    // Firefox keeps history and bookmarks in the same file, so history is left alone.
    let fox = children(&env.lib("Application Support/Firefox/Profiles"));
    add("Cookie & isian formulir Firefox", "Riwayat tidak dihapus karena Firefox menyimpannya bersama bookmark.", Some("firefox"),
        from(&fox, &["cookies.sqlite", "formhistory.sqlite"]));

    add("Riwayat Safari", "Bookmark tidak disentuh. Dengan iCloud aktif, riwayat bisa tersinkron kembali.", Some("Safari"),
        database(&env.lib("Safari"), "History.db"));
    add("Daftar item terbaru", "Dokumen dan aplikasi yang baru dibuka.", None,
        children(&env.lib("Application Support/com.apple.sharedfilelist")).into_iter()
            .filter(|f| name(f).contains("Recent")).collect());
    out
}
