use crate::Progress;
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Bytes actually allocated on disk, so sparse files are not overstated.
pub fn allocated(m: &Metadata) -> u64 {
    m.blocks() * 512
}

/// A cloud file whose contents are not on this disk. Reading it would trigger a download.
pub fn is_placeholder(m: &Metadata) -> bool {
    m.len() > 0 && m.blocks() == 0
}

/// A folder whose listing is not on this disk either. Looking inside would make macOS fetch it.
#[cfg(target_os = "macos")]
pub fn is_remote_dir(m: &Metadata) -> bool {
    const SF_DATALESS: u32 = 0x4000_0000;
    m.is_dir() && std::os::macos::fs::MetadataExt::st_flags(m) & SF_DATALESS != 0
}
#[cfg(not(target_os = "macos"))]
pub fn is_remote_dir(_: &Metadata) -> bool {
    false
}

pub fn age(m: &Metadata) -> Duration {
    m.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or_default()
}

pub fn days(m: &Metadata) -> u64 {
    age(m).as_secs() / 86_400
}

/// Entries of a directory, sorted; empty when unreadable.
pub fn children(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

pub fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn ext(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// Directories macOS presents as a single document. Their insides are never picked apart.
pub fn is_package(p: &Path) -> bool {
    const PACKAGES: &[&str] = &[
        "app", "bundle", "framework", "photoslibrary", "photolibrary", "musiclibrary", "tvlibrary",
        "imovielibrary", "fcpbundle", "logicx", "band", "sparsebundle", "xcodeproj", "xcworkspace",
        "xcarchive", "rtfd", "pages", "numbers", "key", "plugin", "kext", "aplibrary", "lrdata", "lrlibrary",
    ];
    PACKAGES.contains(&ext(p).as_str())
}

/// Total size of a file or directory. Does not follow symlinks or leave the volume,
/// and counts hard-linked files once.
pub fn size_of(path: &Path, p: &Progress) -> u64 {
    let Ok(root) = fs::symlink_metadata(path) else { return 0 };
    if !root.is_dir() {
        return allocated(&root);
    }
    let (dev, mut total, mut seen) = (root.dev(), 0, HashSet::new());
    let mut stack = vec![path.to_owned()];
    while let Some(dir) = stack.pop() {
        if p.cancelled() {
            break;
        }
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            p.tick();
            if m.is_dir() {
                if m.dev() == dev && !is_remote_dir(&m) {
                    stack.push(e.path());
                }
            } else if m.nlink() == 1 || seen.insert(m.ino()) {
                total += allocated(&m);
            }
        }
    }
    total
}

/// Visits the user's own files below `dir`: skips hidden entries, packages,
/// dependency folders, symlinks and files that live only in the cloud.
pub fn user_files(dir: &Path, p: &Progress, f: &mut dyn FnMut(PathBuf, Metadata)) {
    let Ok(root) = fs::symlink_metadata(dir) else { return };
    if !root.is_dir() {
        return;
    }
    let mut stack = vec![dir.to_owned()];
    while let Some(dir) = stack.pop() {
        for path in children(&dir) {
            if p.cancelled() {
                return;
            }
            let n = name(&path);
            if n.starts_with('.') || n == "node_modules" || is_package(&path) {
                continue;
            }
            let Ok(m) = fs::symlink_metadata(&path) else { continue };
            if m.is_dir() {
                if m.dev() == root.dev() && !is_remote_dir(&m) {
                    stack.push(path);
                }
            } else if m.is_file() && !is_placeholder(&m) {
                p.tick();
                f(path, m);
            }
        }
    }
}

pub fn hash(path: &Path) -> std::io::Result<blake3::Hash> {
    let mut h = blake3::Hasher::new();
    std::io::copy(&mut fs::File::open(path)?, &mut h)?;
    Ok(h.finalize())
}
