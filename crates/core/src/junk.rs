use crate::lang::t;
use crate::fsutil::{children, days, ext, name, size_of};
use crate::{Env, Group, Progress, Removal, Safety};
use rayon::prelude::*;
use std::fs;
use std::path::PathBuf;

fn fill(g: &mut Group, paths: Vec<PathBuf>, p: &Progress) {
    let mut sized: Vec<_> = paths.into_par_iter().map(|x| (size_of(&x, p), x)).filter(|(s, _)| *s > 0).collect();
    sized.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (size, path) in sized {
        g.push(path, size, "");
    }
}

/// Existing paths out of a list of home-relative ones.
fn existing(env: &Env, rel: &[&str]) -> Vec<PathBuf> {
    rel.iter().map(|r| env.home.join(r)).filter(|p| p.exists()).collect()
}

/// Children of a folder, without Apple's own entries: many are system-protected.
fn third_party(env: &Env, rel: &str) -> Vec<PathBuf> {
    children(&env.home.join(rel))
        .into_iter()
        .filter(|p| {
            let n = name(p).to_lowercase();
            !(n.starts_with("com.apple.") || n.starts_with('.') || n.contains("sapu"))
        })
        .collect()
}

/// JetBrains IDEs and Android Studio keep undo history of the user's own code among their caches, up to two
/// folders down. Everything around it is offered instead of the folder as a whole.
fn sparing_history(dir: PathBuf, depth: u32) -> Vec<PathBuf> {
    const HISTORY: &str = "LocalHistory";
    fn holds(dir: &std::path::Path, depth: u32) -> bool {
        depth > 0 && children(dir).iter().any(|c| name(c) == HISTORY || holds(c, depth - 1))
    }
    if name(&dir) == HISTORY {
        vec![]
    } else if holds(&dir, depth) {
        children(&dir).into_iter().flat_map(|c| sparing_history(c, depth - 1)).collect()
    } else {
        vec![dir]
    }
}

pub fn scan(env: &Env, p: &Progress) -> Vec<Group> {
    use Safety::*;
    let mut out = vec![];
    let mut add = |title: &str, detail: &str, safety, paths: Vec<PathBuf>| {
        if p.cancelled() {
            return;
        }
        p.set_stage(title);
        let mut g = Group::new(title, detail, safety);
        fill(&mut g, paths, p);
        out.push(g);
    };

    // AI and Homebrew caches have their own groups below.
    let caches = third_party(env, "Library/Caches").into_iter()
        .flat_map(|c| if ["JetBrains", "Google"].contains(&name(&c).as_str()) { sparing_history(c, 2) } else { vec![c] });
    let (brew, caches): (Vec<_>, Vec<_>) = caches.partition(|c| {
        ["homebrew", "pip", "yarn", "go-build", "cocoapods", "org.swift.swiftpm"].contains(&name(c).to_lowercase().as_str())
    });
    add(t("Cache aplikasi", "App caches"), t("Dibuat ulang otomatis oleh aplikasi saat diperlukan.", "Recreated by the apps when needed."), Safe, caches);
    add(t("Log pengguna", "User logs"), t("Catatan aktivitas dan laporan crash.", "Activity records and crash reports."), Safe, third_party(env, "Library/Logs"));

    let mut dev = brew;
    dev.extend(existing(env, &[".npm/_cacache", ".cargo/registry/cache", ".gradle/caches"]));
    add(t("Cache alat developer", "Developer tool caches"), t("Paket unduhan npm, Cargo, Gradle, Homebrew, dan pip. Akan diunduh lagi bila perlu.", "Downloaded npm, Cargo, Gradle, Homebrew and pip packages. Fetched again when needed."), Safe, dev);

    add(t("Sampah Xcode", "Xcode junk"), t("DerivedData dan cache simulator; dibangun ulang oleh Xcode.", "DerivedData and simulator caches; rebuilt by Xcode."), Safe, {
        let mut v = children(&env.lib("Developer/Xcode/DerivedData"));
        v.extend(existing(env, &["Library/Developer/CoreSimulator/Caches"]));
        v
    });
    add(t("Arsip Xcode & simbol perangkat", "Xcode archives & device symbols"), t("Arsip diperlukan untuk membaca crash dari versi yang sudah dirilis.", "Archives are needed to read crashes of released versions."), Review, {
        let mut v = children(&env.lib("Developer/Xcode/Archives"));
        v.extend(children(&env.lib("Developer/Xcode/iOS DeviceSupport")));
        v
    });
    add(t("Firmware iOS lama", "Old iOS firmware"), t("Berkas pembaruan iPhone/iPad (.ipsw) yang sudah diunduh.", "Downloaded iPhone/iPad update files (.ipsw)."), Safe,
        ["iPhone", "iPad"].iter().flat_map(|d| children(&env.lib(&format!("iTunes/{d} Software Updates")))).collect());
    add(t("Cadangan perangkat iOS", "iOS device backups"), t("Cadangan lokal iPhone/iPad. Bisa jadi satu-satunya cadangan Anda.", "Local iPhone/iPad backups. May be the only backup you have."), Review,
        children(&env.lib("Application Support/MobileSync/Backup")));

    let stale = |days_old: u64, exts: &[&str]| -> Vec<PathBuf> {
        children(&env.home.join("Downloads"))
            .into_iter()
            .filter(|f| exts.contains(&ext(f).as_str()) && fs::symlink_metadata(f).is_ok_and(|m| days(&m) >= days_old))
            .collect()
    };
    add(t("Unduhan rusak", "Broken downloads"), t("Unduhan yang terhenti lebih dari sehari lalu.", "Downloads that stopped more than a day ago."), Review, stale(1, &["crdownload", "part", "download", "partial"]));
    add(t("Preferensi rusak", "Broken preferences"), t("Berkas .plist yang tidak dapat dibaca.", ".plist files that cannot be read."), Review,
        third_party(env, "Library/Preferences").into_iter()
            .filter(|f| ext(f) == "plist" && fs::read(f).is_ok_and(|b| plist::from_bytes::<plist::Value>(&b).is_err()))
            .collect());
    add(t("Item login rusak", "Broken login items"), t("Launch agent yang programnya sudah tidak ada.", "Launch agents whose program no longer exists."), Review,
        crate::performance::agents(env).into_iter()
            .filter(|a| a.user_owned && a.program_missing)
            .map(|a| a.path).collect());
    out.retain(|g| !g.items.is_empty());
    out
}

pub fn ai(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Sampah AI", "AI junk"));
    let mut cache = Group::new(t("Cache & log alat AI", "AI tool caches & logs"), t("Dibuat ulang otomatis. Riwayat percakapan tidak disentuh.", "Recreated automatically. Conversation history is not touched."), Safety::Safe);
    fill(&mut cache, existing(env, &[
        "Library/Application Support/Claude/Cache", "Library/Application Support/Claude/Code Cache",
        "Library/Application Support/Cursor/Cache", "Library/Application Support/Cursor/CachedData",
        ".ollama/logs", ".cache/lm-studio/logs",
    ]), p);
    let mut models = Group::new(t("Model lokal", "Local models"), t("Bobot model berukuran besar. Harus diunduh ulang bila dibutuhkan lagi.", "Large model weights. Must be downloaded again if needed later."), Safety::Review);
    let mut paths = existing(env, &[".ollama/models", ".cache/whisper", ".cache/torch"]);
    paths.extend(children(&env.home.join(".lmstudio/models")));
    paths.extend(children(&env.home.join(".cache/huggingface/hub")).into_iter().filter(|x| name(x).contains("--")));
    fill(&mut models, paths, p);
    [cache, models].into_iter().filter(|g| !g.items.is_empty()).collect()
}

pub fn mail(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Lampiran email", "Mail attachments"));
    let mut g = Group::new(t("Lampiran Mail", "Mail attachments"), t("Salinan lampiran yang pernah dibuka. Pesan tetap utuh di server.", "Copies of attachments you opened. Messages stay intact on the server."), Safety::Review);
    fill(&mut g, children(&env.lib("Containers/com.apple.mail/Data/Library/Mail Downloads")), p);
    if g.items.is_empty() { vec![] } else { vec![g] }
}

/// Shared caches and logs in `/Library`. Services may be using them, so nothing is preselected.
pub fn system(env: &Env, p: &Progress) -> Vec<Group> {
    let texts = [
        (t("Cache sistem", "System caches"), t("Dipakai bersama semua pengguna. Tutup aplikasi terkait dahulu. Dihapus PERMANEN dan perlu kata sandi admin.", "Shared by all users. Quit the related apps first. Removed PERMANENTLY; needs the admin password.")),
        (t("Log sistem", "System logs"), t("Catatan layanan pihak ketiga. Dihapus PERMANEN dan perlu kata sandi admin.", "Records of third-party services. Removed PERMANENTLY; needs the admin password.")),
    ];
    let mut out = vec![];
    for (dir, (title, detail)) in crate::safety::SYSTEM_DIRS.iter().zip(texts) {
        p.set_stage(title);
        let mut g = Group::new(title, detail, Safety::Review);
        g.removal = Removal::Admin;
        fill(&mut g, children(&env.sys(dir)).into_iter().filter(|f| crate::safety::check_system(env, f).is_ok()).collect(), p);
        out.push(g);
    }
    out.retain(|g| !g.items.is_empty());
    out
}

pub fn trash_bin(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Tempat sampah", "Trash"));
    let mut g = Group::new(t("Tempat Sampah", "Trash"), t("Dihapus PERMANEN dan tidak bisa dikembalikan.", "Removed PERMANENTLY and cannot be restored."), Safety::Review);
    g.removal = Removal::Permanent;
    // Finder's own notes are not something the user threw away; empty files and folders are.
    for path in children(&env.home.join(".Trash")).into_iter().filter(|f| name(f) != ".DS_Store") {
        let size = size_of(&path, p);
        g.push(path, size, "");
    }
    g.items.sort_by_key(|i| std::cmp::Reverse(i.size));
    if g.items.is_empty() { vec![] } else { vec![g] }
}
