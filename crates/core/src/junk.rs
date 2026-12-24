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
    let caches = third_party(env, "Library/Caches");
    let (brew, caches): (Vec<_>, Vec<_>) = caches.into_iter().partition(|c| {
        ["homebrew", "pip", "yarn", "go-build", "cocoapods", "org.swift.swiftpm"].contains(&name(c).to_lowercase().as_str())
    });
    add("Cache aplikasi", "Dibuat ulang otomatis oleh aplikasi saat diperlukan.", Safe, caches);
    add("Log pengguna", "Catatan aktivitas dan laporan crash.", Safe, third_party(env, "Library/Logs"));

    let mut dev = brew;
    dev.extend(existing(env, &[".npm/_cacache", ".cargo/registry/cache", ".gradle/caches"]));
    add("Cache alat developer", "Paket unduhan npm, Cargo, Gradle, Homebrew, dan pip. Akan diunduh lagi bila perlu.", Safe, dev);

    add("Sampah Xcode", "DerivedData dan cache simulator; dibangun ulang oleh Xcode.", Safe, {
        let mut v = children(&env.lib("Developer/Xcode/DerivedData"));
        v.extend(existing(env, &["Library/Developer/CoreSimulator/Caches"]));
        v
    });
    add("Arsip Xcode & simbol perangkat", "Arsip diperlukan untuk membaca crash dari versi yang sudah dirilis.", Review, {
        let mut v = children(&env.lib("Developer/Xcode/Archives"));
        v.extend(children(&env.lib("Developer/Xcode/iOS DeviceSupport")));
        v
    });
    add("Firmware iOS lama", "Berkas pembaruan iPhone/iPad (.ipsw) yang sudah diunduh.", Safe,
        ["iPhone", "iPad"].iter().flat_map(|d| children(&env.lib(&format!("iTunes/{d} Software Updates")))).collect());
    add("Cadangan perangkat iOS", "Cadangan lokal iPhone/iPad. Bisa jadi satu-satunya cadangan Anda.", Review,
        children(&env.lib("Application Support/MobileSync/Backup")));

    let stale = |days_old: u64, exts: &[&str]| -> Vec<PathBuf> {
        children(&env.home.join("Downloads"))
            .into_iter()
            .filter(|f| exts.contains(&ext(f).as_str()) && fs::symlink_metadata(f).is_ok_and(|m| days(&m) >= days_old))
            .collect()
    };
    add("Unduhan rusak", "Unduhan yang terhenti lebih dari sehari lalu.", Review, stale(1, &["crdownload", "part", "download", "partial"]));
    add("Preferensi rusak", "Berkas .plist yang tidak dapat dibaca.", Review,
        third_party(env, "Library/Preferences").into_iter()
            .filter(|f| ext(f) == "plist" && fs::read(f).is_ok_and(|b| plist::from_bytes::<plist::Value>(&b).is_err()))
            .collect());
    add("Item login rusak", "Launch agent yang programnya sudah tidak ada.", Review,
        crate::performance::agents(env).into_iter()
            .filter(|a| a.user_owned && a.program_missing)
            .map(|a| a.path).collect());
    out.retain(|g| !g.items.is_empty());
    out
}

pub fn ai(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage("Sampah AI");
    let mut cache = Group::new("Cache & log alat AI", "Dibuat ulang otomatis. Riwayat percakapan tidak disentuh.", Safety::Safe);
    fill(&mut cache, existing(env, &[
        "Library/Application Support/Claude/Cache", "Library/Application Support/Claude/Code Cache",
        "Library/Application Support/Cursor/Cache", "Library/Application Support/Cursor/CachedData",
        ".ollama/logs", ".cache/lm-studio/logs",
    ]), p);
    let mut models = Group::new("Model lokal", "Bobot model berukuran besar. Harus diunduh ulang bila dibutuhkan lagi.", Safety::Review);
    let mut paths = existing(env, &[".ollama/models", ".cache/whisper", ".cache/torch"]);
    paths.extend(children(&env.home.join(".lmstudio/models")));
    paths.extend(children(&env.home.join(".cache/huggingface/hub")).into_iter().filter(|x| name(x).contains("--")));
    fill(&mut models, paths, p);
    [cache, models].into_iter().filter(|g| !g.items.is_empty()).collect()
}

pub fn mail(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage("Lampiran email");
    let mut g = Group::new("Lampiran Mail", "Salinan lampiran yang pernah dibuka. Pesan tetap utuh di server.", Safety::Review);
    fill(&mut g, children(&env.lib("Containers/com.apple.mail/Data/Library/Mail Downloads")), p);
    if g.items.is_empty() { vec![] } else { vec![g] }
}

/// Shared caches and logs in `/Library`. Services may be using them, so nothing is preselected.
pub fn system(env: &Env, p: &Progress) -> Vec<Group> {
    let texts = [
        ("Cache sistem", "Dipakai bersama semua pengguna. Tutup aplikasi terkait dahulu. Dihapus PERMANEN dan perlu kata sandi admin."),
        ("Log sistem", "Catatan layanan pihak ketiga. Dihapus PERMANEN dan perlu kata sandi admin."),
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
    p.set_stage("Tempat sampah");
    let mut g = Group::new("Tempat Sampah", "Dihapus PERMANEN dan tidak bisa dikembalikan.", Safety::Review);
    g.removal = Removal::Permanent;
    fill(&mut g, children(&env.home.join(".Trash")), p);
    if g.items.is_empty() { vec![] } else { vec![g] }
}
