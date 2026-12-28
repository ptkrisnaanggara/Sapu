//! Frees space taken by files that are safely in iCloud: the copy on this Mac goes, the file stays. macOS does
//! the work and refuses when something was not uploaded yet, but that is checked here as well.

use crate::fsutil::{allocated, days, is_package, is_placeholder, name, user_files};
use crate::lang::t;
use crate::{Env, Group, Progress, Removal, Safety};
use std::path::{Path, PathBuf};

const DRIVE: &str = "Mobile Documents/com~apple~CloudDocs";
/// Smaller files are not worth waiting for later.
const WORTH: u64 = 1_000_000;
const IDLE_DAYS: u64 = 90;

/// iCloud Drive, and the two folders it can take over.
fn roots(env: &Env) -> Vec<PathBuf> {
    vec![env.lib(DRIVE), env.home.join("Desktop"), env.home.join("Documents")]
}

/// Files that could be fetched again at any time. Nothing is preselected: opening them later needs the internet.
pub fn scan(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Mencari berkas yang sudah ada di iCloud", "Looking for files that are already in iCloud"));
    let mut old = Group::new(t("Tidak diubah tiga bulan lebih", "Unchanged for over three months"), t("Biasanya paling jarang dibutuhkan.", "Usually the ones you need least."), Safety::Review);
    let mut rest = Group::new(t("Diubah belum lama ini", "Changed recently"), t("Mungkin masih Anda kerjakan.", "You may still be working on these."), Safety::Review);
    let mut seen = std::collections::HashSet::new();
    for root in roots(env) {
        // iCloud Drive holds links to Desktop and Documents, which are not followed.
        let Ok(root) = root.canonicalize() else { continue };
        if !in_cloud(env, &root) {
            continue;
        }
        user_files(&root, p, &mut |path, m| {
            if allocated(&m) >= WORTH && uploaded(env, &path).is_ok() && seen.insert(path.clone()) {
                // When it was last opened would say more, but backups and virus scanners open files too.
                let g = if days(&m) >= IDLE_DAYS { &mut old } else { &mut rest };
                // The folder has a name nobody knows; the Finder calls it iCloud Drive.
                let place = path.strip_prefix(&root).ok().and_then(Path::parent).filter(|_| root.ends_with("com~apple~CloudDocs"))
                    .map(|d| Path::new("iCloud Drive").join(d).display().to_string().trim_end_matches('/').to_owned()).unwrap_or_default();
                g.push(path, allocated(&m), place);
            }
        });
    }
    let mut out = vec![old, rest];
    for g in &mut out {
        g.removal = Removal::Offload;
        g.items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    }
    env.rules.filter(env, &mut out);
    out.retain(|g| !g.items.is_empty());
    out
}

/// Removes the local copy of one file. The file itself stays where it is, and macOS fetches it when opened.
pub fn evict(env: &Env, path: &Path) -> Result<(), String> {
    let real = check(env, path)?;
    uploaded(env, &real)?;
    let m = real.symlink_metadata().map_err(|e| e.to_string())?;
    if is_placeholder(&m) {
        return Err(t("berkas ini memang hanya ada di iCloud", "this file is only in iCloud already").into());
    }
    #[cfg(target_os = "macos")]
    if env.is_real() {
        let url = crate::clean::address(&real)?;
        return objc2_foundation::NSFileManager::defaultManager().evictUbiquitousItemAtURL_error(&url).map_err(|e| e.localizedDescription().to_string());
    }
    if env.is_real() {
        return Err(t("hanya tersedia di macOS", "only available on macOS").into());
    }
    // Test or demo root: the same size without contents, which is what such a file looks like.
    let f = std::fs::File::options().write(true).open(&real).map_err(|e| e.to_string())?;
    f.set_len(0).and_then(|_| f.set_len(m.len())).map_err(|e| e.to_string())
}

/// Takes files that left off the lists. The rest stays, also what was chosen but not reached before a cancel.
pub fn forget(groups: &mut Vec<Group>, left: &[PathBuf]) {
    let left: std::collections::HashSet<&PathBuf> = left.iter().collect();
    groups.iter_mut().for_each(|g| g.items.retain(|i| !left.contains(&i.path)));
    groups.retain(|g| !g.items.is_empty());
}

/// Only plain files inside the iCloud folders, and nothing the user asked to leave alone.
fn check(env: &Env, path: &Path) -> Result<PathBuf, String> {
    let (Some(dir), Some(file)) = (path.parent(), path.file_name()) else { return Err(t("jalur tidak valid", "invalid path").into()) };
    let real = dir.canonicalize().map_err(|e| e.to_string())?.join(file);
    let outside = || t("bukan berkas di iCloud Drive", "not a file in iCloud Drive").to_owned();
    if !roots(env).iter().filter_map(|r| r.canonicalize().ok()).any(|r| real.starts_with(r)) || real.ancestors().any(is_package) || name(&real).starts_with('.') {
        return Err(outside());
    }
    if env.rules.keeps(env, &real) {
        return Err(crate::safety::Refusal::Excluded.to_string());
    }
    if real.symlink_metadata().is_ok_and(|m| m.is_file()) { Ok(real) } else { Err(outside()) }
}

#[cfg(target_os = "macos")]
fn flag(url: &objc2_foundation::NSURL, key: &objc2_foundation::NSURLResourceKey) -> Option<bool> {
    let mut v = None;
    // SAFETY: these keys all give a boolean number, and the type is checked before use.
    unsafe { url.getResourceValue_forKey_error(&mut v, key) }.ok()?;
    v?.downcast::<objc2_foundation::NSNumber>().ok().map(|n| n.boolValue())
}

fn in_cloud(env: &Env, path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    if env.is_real() {
        return path == env.lib(DRIVE) || crate::clean::address(path).is_ok_and(|u| flag(&u, unsafe { objc2_foundation::NSURLIsUbiquitousItemKey }) == Some(true));
    }
    path.starts_with(env.lib("Mobile Documents"))
}

/// Whether everything in the file has reached iCloud. No answer from macOS counts as no.
fn uploaded(env: &Env, path: &Path) -> Result<(), String> {
    if !in_cloud(env, path) {
        return Err(t("bukan berkas di iCloud Drive", "not a file in iCloud Drive").into());
    }
    #[cfg(target_os = "macos")]
    if env.is_real() {
        use objc2_foundation::*;
        let url = crate::clean::address(path)?;
        let (done, busy, conflict) = unsafe {
            (flag(&url, NSURLUbiquitousItemIsUploadedKey), flag(&url, NSURLUbiquitousItemIsUploadingKey), flag(&url, NSURLUbiquitousItemHasUnresolvedConflictsKey))
        };
        if done != Some(true) || busy == Some(true) || conflict == Some(true) {
            return Err(t("belum selesai diunggah ke iCloud", "not fully uploaded to iCloud yet").into());
        }
    }
    Ok(())
}
