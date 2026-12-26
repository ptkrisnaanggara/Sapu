use crate::lang::t;
use crate::fsutil::{children, name, size_of};
use crate::{Env, Group, Progress, Safety, tf};
use std::path::{Path, PathBuf};

/// A SQLite file with its sidecars, which must go together or the database is corrupted.
fn database(dir: &Path, file: &str) -> Vec<PathBuf> {
    ["", "-journal", "-wal", "-shm"].iter().map(|s| dir.join(format!("{file}{s}"))).filter(|p| p.exists()).collect()
}

pub fn scan(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Jejak privasi", "Privacy traces"));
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

    let from = |dirs: &[PathBuf], files: &[&str]| -> Vec<PathBuf> {
        dirs.iter().flat_map(|d| files.iter().flat_map(|f| database(d, f))).collect()
    };
    let signout = t("Menghapus ini membuat Anda keluar dari semua situs.", "Removing this signs you out of every website.");
    // These all build on Chromium and share its layout.
    for (browser, dir, process) in [
        ("Chrome", "Google/Chrome", "Google Chrome"), ("Edge", "Microsoft Edge", "Microsoft Edge"),
        ("Brave", "BraveSoftware/Brave-Browser", "Brave Browser"), ("Arc", "Arc/User Data", "Arc"),
    ] {
        let profiles: Vec<PathBuf> = children(&env.lib("Application Support").join(dir)).into_iter()
            .filter(|d| name(d) == "Default" || name(d).starts_with("Profile ")).collect();
        add(&tf!("Riwayat {browser}", "{browser} history"), t("Riwayat jelajah dan situs teratas. Bookmark dan kata sandi tidak disentuh.", "Browsing history and top sites. Bookmarks and passwords are not touched."), Some(process),
            from(&profiles, &["History", "Top Sites", "Visited Links"]));
        add(&tf!("Cookie {browser}", "{browser} cookies"), signout, Some(process),
            profiles.iter().flat_map(|d| [d.clone(), d.join("Network")]).flat_map(|d| database(&d, "Cookies")).collect());
    }

    // Firefox keeps history and bookmarks in the same file, so history is left alone.
    let fox = children(&env.lib("Application Support/Firefox/Profiles"));
    add(t("Cookie & isian formulir Firefox", "Firefox cookies & form entries"), t("Riwayat tidak dihapus karena Firefox menyimpannya bersama bookmark.", "History is kept because Firefox stores it together with bookmarks."), Some("firefox"),
        from(&fox, &["cookies.sqlite", "formhistory.sqlite"]));

    add(t("Riwayat Safari", "Safari history"), t("Bookmark tidak disentuh. Dengan iCloud aktif, riwayat bisa tersinkron kembali.", "Bookmarks are not touched. With iCloud on, history may sync back."), Some("Safari"),
        database(&env.lib("Safari"), "History.db"));
    add(t("Daftar item terbaru", "Recent items"), t("Dokumen dan aplikasi yang baru dibuka.", "Recently opened documents and apps."), None,
        children(&env.lib("Application Support/com.apple.sharedfilelist")).into_iter()
            .filter(|f| name(f).contains("Recent")).collect());
    out
}
