//! The last gate before anything is removed. Independent of what scanners claim.

use crate::Env;
use crate::lang::t;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Malformed,
    Missing,
    Outside,
    Protected,
    InTrash,
    IsApp,
    AppData,
    Excluded,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Refusal::Malformed => t("jalur tidak valid", "invalid path"),
            Refusal::Missing => t("berkas sudah tidak ada", "the file no longer exists"),
            Refusal::Outside => t("di luar lokasi yang boleh dibersihkan", "outside the places that may be cleaned"),
            Refusal::Protected => t("folder penting yang dilindungi", "protected essential folder"),
            Refusal::InTrash => t("sudah di Tempat Sampah; kosongkan lewat halaman Pembersihan", "already in the Trash; empty it on the Cleanup page"),
            Refusal::IsApp => t("hapus lewat halaman Aplikasi agar sisanya ikut terhapus", "remove it on the Applications page so its leftovers go too"),
            Refusal::AppData => t("data milik aplikasi atau macOS; gunakan halaman Pembersihan atau Aplikasi", "belongs to an app or macOS; use the Cleanup or Applications page"),
            Refusal::Excluded => t("ada di daftar pengecualian Anda", "on your list of exceptions"),
        })
    }
}

impl std::error::Error for Refusal {}

/// Folders which must survive themselves, though their contents may be cleaned.
const KEEP: &[&str] = &[
    "Applications", "Desktop", "Documents", "Downloads", "Library", "Movies", "Music", "Pictures",
    "Public", ".Trash", ".cache", ".config", ".local", ".npm", ".cargo", ".gradle", ".ollama", ".lmstudio",
    "Library/Application Scripts", "Library/Application Support", "Library/Application Support/Google",
    "Library/Application Support/Google/Chrome", "Library/Application Support/Microsoft Edge",
    "Library/Application Support/BraveSoftware/Brave-Browser", "Library/Application Support/Arc/User Data",
    "Library/Application Support/Firefox",
    "Library/Application Support/Firefox/Profiles", "Library/Application Support/MobileSync",
    "Library/Application Support/MobileSync/Backup", "Library/Caches", "Library/Containers",
    "Library/Developer", "Library/Developer/Xcode", "Library/Group Containers", "Library/HTTPStorages",
    "Library/LaunchAgents", "Library/Logs", "Library/Preferences", "Library/Safari",
    "Library/Saved Application State", "Library/WebKit",
];

/// Folders whose contents are off limits too.
const SEALED: &[&str] = &[
    ".ssh", ".gnupg", ".aws", ".kube", ".password-store", "Library/Keychains", "Library/Mobile Documents",
    "Library/CloudStorage", "Library/Accounts", "Library/Calendars", "Library/Messages", "Library/Mail",
    "Library/Application Support/AddressBook", "Library/Application Support/com.apple.TCC",
];

/// Returns the resolved path if it may be removed. Parents are resolved so that a
/// symlinked folder cannot smuggle a path elsewhere; the final component is not,
/// so removing a link removes the link.
pub fn check(env: &Env, path: &Path) -> Result<PathBuf, Refusal> {
    let normal = |c: Component| matches!(c, Component::RootDir | Component::Normal(_));
    if !path.is_absolute() || !path.components().all(normal) {
        return Err(Refusal::Malformed);
    }
    let (Some(parent), Some(file)) = (path.parent(), path.file_name()) else {
        return Err(Refusal::Malformed);
    };
    let real = parent.canonicalize().map_err(|_| Refusal::Missing)?.join(file);
    if real.symlink_metadata().is_err() {
        return Err(Refusal::Missing);
    }
    if env.rules.keeps(env, &real) {
        return Err(Refusal::Excluded);
    }

    let home = env.home.canonicalize().map_err(|_| Refusal::Outside)?;
    let Ok(rel) = real.strip_prefix(&home) else {
        // Outside home only whole application bundles qualify, in /Applications or one folder deeper as in
        // /Applications/Utilities.
        let apps = env.sys("/Applications").canonicalize().map_err(|_| Refusal::Outside)?;
        let is_app = crate::fsutil::ext(&real) == "app"
            && real.parent().is_some_and(|p| p == apps || p.parent() == Some(&apps) && !crate::fsutil::is_package(p));
        return if is_app { Ok(real) } else { Err(Refusal::Outside) };
    };
    if rel.as_os_str().is_empty() {
        return Err(Refusal::Protected);
    }

    // The default macOS volume ignores case, so compare without it.
    let rel = PathBuf::from(rel.to_string_lossy().to_lowercase());
    let hits = |list: &[&str], f: &dyn Fn(&Path) -> bool| list.iter().any(|k| f(Path::new(&k.to_lowercase())));
    let is_or_contains = |k: &Path| k.starts_with(&rel);
    if hits(KEEP, &is_or_contains) || hits(SEALED, &is_or_contains) || hits(SEALED, &|k| rel.starts_with(k)) {
        return Err(Refusal::Protected);
    }
    // Never reach into a photo or media library, or an app bundle.
    if real.parent().is_some_and(|p| p.ancestors().any(crate::fsutil::is_package)) {
        return Err(Refusal::Protected);
    }
    Ok(real)
}

/// Rules for things picked by hand in the disk map. Scanners know what they found;
/// a person browsing sizes may not, so settings and application data are off limits.
pub fn check_manual(env: &Env, path: &Path) -> Result<PathBuf, Refusal> {
    const LIBRARY_OK: &[&str] = &["library/caches", "library/logs", "library/developer"];
    const HIDDEN_OK: &[&str] = &[".cache", ".npm", ".gradle", ".ollama", ".lmstudio"];
    let real = check(env, path)?;
    if crate::fsutil::ext(&real) == "app" {
        return Err(Refusal::IsApp);
    }
    let home = env.home.canonicalize().map_err(|_| Refusal::Outside)?;
    let rel = PathBuf::from(real.strip_prefix(&home).map_err(|_| Refusal::Outside)?.to_string_lossy().to_lowercase());
    let within = |list: &[&str]| list.iter().any(|k| rel.starts_with(k));
    if rel.starts_with(".trash") {
        return Err(Refusal::InTrash);
    }
    if rel.starts_with("library") {
        let apple = rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with("com.apple."));
        return if within(LIBRARY_OK) && !apple { Ok(real) } else { Err(Refusal::AppData) };
    }
    if rel.to_string_lossy().starts_with('.') && !within(HIDDEN_OK) {
        return Err(Refusal::AppData);
    }
    Ok(real)
}

/// Folders whose direct children may be deleted with admin rights.
pub const SYSTEM_DIRS: &[&str] = &["/Library/Caches", "/Library/Logs"];

/// Gate for deletion as root: only third-party entries directly inside [`SYSTEM_DIRS`].
pub fn check_system(env: &Env, path: &Path) -> Result<PathBuf, Refusal> {
    let normal = |c: Component| matches!(c, Component::RootDir | Component::Normal(_));
    // Names must survive the trip through AppleScript unchanged.
    let clean = path.to_str().is_some_and(|s| !s.chars().any(char::is_control));
    if !path.is_absolute() || !path.components().all(normal) || !clean {
        return Err(Refusal::Malformed);
    }
    let (Some(parent), Some(file)) = (path.parent(), path.file_name()) else { return Err(Refusal::Malformed) };
    let real = parent.canonicalize().map_err(|_| Refusal::Missing)?;
    if !SYSTEM_DIRS.iter().any(|d| env.sys(d).canonicalize().is_ok_and(|d| d == real)) {
        return Err(Refusal::Outside);
    }
    if is_system_entry(&file.to_string_lossy()) {
        return Err(Refusal::Protected);
    }
    let real = real.join(file);
    if env.rules.keeps(env, &real) {
        return Err(Refusal::Excluded);
    }
    if real.symlink_metadata().is_err() { Err(Refusal::Missing) } else { Ok(real) }
}

/// Entries macOS itself owns in the shared cache and log folders.
pub fn is_system_entry(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with('.') || n.starts_with("com.apple.") || n.starts_with("apple")
        || ["diagnosticreports", "crashreporter", "coreduet", "coredumps", "desktop pictures", "colorsync"].contains(&n.as_str())
}

/// Permanent deletion is allowed only for direct children of the user's Trash.
pub fn check_permanent(env: &Env, path: &Path) -> Result<PathBuf, Refusal> {
    let real = check(env, path)?;
    let trash = env.home.join(".Trash").canonicalize().map_err(|_| Refusal::Outside)?;
    if real.parent() == Some(&trash) { Ok(real) } else { Err(Refusal::Outside) }
}
