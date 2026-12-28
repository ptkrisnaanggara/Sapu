use crate::lang::t;
use crate::tf;
use crate::{Env, Group, Progress, Removal, fsutil, history, offload, safety, settings};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default, Debug, Serialize)]
pub struct Report {
    pub removed: usize,
    pub bytes: u64,
    /// True if items went to the Trash, i.e. space is not free until it is emptied.
    pub trashed: bool,
    pub failed: Vec<(PathBuf, String)>,
    /// Files whose copy on this Mac is gone, while the file itself stays in iCloud.
    pub offloaded: Vec<PathBuf>,
}

/// Removes the selected items. Failures are collected; one bad item never stops the rest.
pub fn clean(env: &Env, groups: &[Group], p: &Progress) -> Report {
    let mut report = Report::default();
    let mut admin = vec![];
    // One time for everything, which is how the history knows what belongs together.
    let now = settings::now();
    for g in groups {
        let failed_before = report.failed.len();
        let chosen: Vec<_> = g.items.iter().filter(|i| i.selected).collect();
        if chosen.is_empty() {
            continue;
        }
        let blocked = if g.removal == Removal::ReadOnly {
            Some(t("hanya informasi, tidak dapat dihapus dari sini", "for information only, cannot be removed from here").to_owned())
        } else if g.keep_one && chosen.len() == g.items.len() {
            Some(t("semua salinan dipilih; sisakan minimal satu", "every copy is selected; keep at least one").to_owned())
        } else {
            g.requires_closed
                .filter(|n| env.is_real() && crate::monitor::is_running(n))
                .map(|n| tf!("tutup {n} terlebih dahulu", "quit {n} first"))
        };
        if let Some(why) = blocked {
            report.failed.extend(chosen.iter().map(|i| (i.path.clone(), why.clone())));
            continue;
        }
        if g.removal == Removal::Admin {
            admin.extend(chosen);
            continue;
        }
        // The scan may be old, so a copy meant to stay could be gone by now. Only true copies are compared:
        // elsewhere the items left alone can be huge and have nothing to do with the chosen ones.
        let mut kept = g.items.iter().filter(|i| !i.selected);
        let survivor = if g.identical { kept.find_map(|i| fsutil::hash(&i.path).ok()) } else { None };
        if g.keep_one && !g.identical && !kept.any(|i| i.path.exists()) {
            let why = t("salinan yang disisakan sudah tidak ada", "the copy meant to stay is gone");
            report.failed.extend(chosen.iter().map(|i| (i.path.clone(), why.to_owned())));
            continue;
        }
        for item in chosen {
            if p.cancelled() {
                return report;
            }
            p.set_stage(&item.label);
            // Make sure a true copy still exists before removing this one.
            if g.identical && (survivor.is_none() || fsutil::hash(&item.path).ok() != survivor) {
                report.failed.push((item.path.clone(), t("isi berubah sejak pemindaian", "contents changed since the scan").into()));
                continue;
            }
            if g.manual && let Err(e) = safety::check_manual(env, &item.path) {
                report.failed.push((item.path.clone(), e.to_string()));
                continue;
            }
            let done = match g.removal {
                Removal::Permanent => delete_from_trash(env, &item.path).map(|_| None),
                Removal::Offload => offload::evict(env, &item.path).map(|_| None),
                Removal::Trash => trash(env, &item.path).map(Some),
                Removal::Admin | Removal::ReadOnly => Err(t("tidak dapat dihapus", "could not be removed").into()),
            };
            match done {
                Ok(to) => {
                    report.removed += 1;
                    report.bytes += item.size;
                    report.trashed |= to.is_some();
                    // Nothing is gone when a file leaves for iCloud, so there is nothing to record.
                    if g.removal == Removal::Offload {
                        report.offloaded.push(item.path.clone());
                    } else {
                        history::note(env, now, g.removal, &item.path, item.size, to.as_deref());
                    }
                }
                Err(e) => report.failed.push((item.path.clone(), e)),
            }
        }
        if g.leads && report.failed.len() > failed_before {
            break;
        }
    }
    if !admin.is_empty() && !p.cancelled() {
        clean_admin(env, &admin, p, now, &mut report);
    }
    report
}

/// Deletes everything that needs admin rights in one go, so the password is asked for once.
fn clean_admin(env: &Env, items: &[&crate::Item], p: &Progress, now: u64, report: &mut Report) {
    p.set_stage(t("Menunggu kata sandi admin", "Waiting for the admin password"));
    let mut ok = vec![];
    for i in items {
        match safety::check_system(env, &i.path) {
            Ok(real) => ok.push((*i, real)),
            Err(e) => report.failed.push((i.path.clone(), e.to_string())),
        }
    }
    let mut error = None;
    // Command lines have a length limit; this many paths always fit.
    for batch in ok.chunks(500) {
        let paths: Vec<&Path> = batch.iter().map(|b| b.1.as_path()).collect();
        if let Err(e) = remove_as_admin(env, &paths) {
            error = Some(e);
            break;
        }
    }
    for (i, real) in ok {
        // Trust the disk rather than the exit code: some entries may have been removed.
        if real.symlink_metadata().is_err() {
            report.removed += 1;
            report.bytes += i.size;
            history::note(env, now, Removal::Admin, &real, i.size, None);
        } else {
            report.failed.push((real, error.clone().unwrap_or_else(|| t("tidak dapat dihapus", "could not be removed").into())));
        }
    }
}

fn remove_as_admin(env: &Env, paths: &[&Path]) -> Result<(), String> {
    if !env.is_real() {
        // Test or demo root: plain deletion, no privileges involved.
        for p in paths {
            let is_dir = p.symlink_metadata().is_ok_and(|m| m.is_dir());
            if is_dir { fs::remove_dir_all(p) } else { fs::remove_file(p) }.map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    crate::performance::require_mac(env)?;
    // Paths travel as arguments and are quoted by AppleScript itself, never pasted into the script.
    let mut args = vec![
        "-e", "on run argv", "-e", "set c to \"/bin/rm -rf --\"",
        "-e", "repeat with p in argv", "-e", "set c to c & \" \" & quoted form of (p as text)", "-e", "end repeat",
        "-e", "do shell script c with administrator privileges", "-e", "end run", "--",
    ];
    args.extend(paths.iter().filter_map(|p| p.to_str()));
    ask_admin(&args)
}

/// Runs an AppleScript that shows the system password dialog.
fn ask_admin(args: &[&str]) -> Result<(), String> {
    crate::performance::run("/usr/bin/osascript", args).map(|_| ())
        .map_err(|e| if e.contains("-128") { t("dibatalkan di dialog kata sandi", "cancelled in the password dialog").into() } else { e })
}

/// Apps from the App Store and from installer packages belong to the system, so only an admin can move them.
/// They become the user's own in the Trash, or emptying it would fail.
#[cfg(target_os = "macos")]
fn trash_as_admin(env: &Env, app: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::MetadataExt;
    let owner = fs::metadata(&env.home).map_err(|e| e.to_string())?.uid().to_string();
    let bin = env.home.join(".Trash");
    let mut target = bin.join(fsutil::name(app));
    // Without Full Disk Access the Trash cannot be looked into, so only a clear "not found" counts as free.
    if !target.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        target = bin.join(format!("{} {}.app", app.file_stem().unwrap_or_default().to_string_lossy(), settings::now()));
    }
    let (Some(from), Some(to)) = (app.to_str(), target.to_str()) else {
        return Err(t("jalur tidak valid", "invalid path").into());
    };
    ask_admin(&[
        "-e", "on run argv", "-e", "set {a, b, u} to {quoted form of item 1 of argv, quoted form of item 2 of argv, quoted form of item 3 of argv}",
        "-e", "do shell script \"/bin/mv -n \" & a & \" \" & b & \" && /usr/sbin/chown -Rh \" & u & \" \" & b with administrator privileges",
        "-e", "end run", "--", from, to, &owner,
    ])?;
    // `mv -n` says nothing when it leaves a file where it is.
    if app.symlink_metadata().is_ok() { Err(t("tidak dapat dihapus", "could not be removed").into()) } else { Ok(target) }
}

#[cfg(target_os = "macos")]
fn owned_by_another(env: &Env, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(&env.home).is_ok_and(|h| path.symlink_metadata().is_ok_and(|m| m.uid() != h.uid()))
}

/// The path in the form macOS functions take.
#[cfg(target_os = "macos")]
pub(crate) fn address(path: &Path) -> Result<objc2::rc::Retained<objc2_foundation::NSURL>, String> {
    use objc2_foundation::{NSString, NSURL};
    use std::os::unix::fs::MetadataExt;
    let refused = || t("jalur tidak valid", "invalid path").to_owned();
    let text = path.to_str().ok_or_else(refused)?;
    let is_dir = path.symlink_metadata().is_ok_and(|m| m.is_dir());
    let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(text), is_dir);
    // The address must name the very file that passed the safety check. macOS may spell it differently, since it
    // stores accented letters in another form, so the files are compared and not their names.
    let file = |p: &Path| p.symlink_metadata().map(|m| (m.dev(), m.ino())).ok();
    if file(path).is_none() || url.path().and_then(|p| file(Path::new(&p.to_string()))) != file(path) {
        return Err(refused());
    }
    Ok(url)
}

/// Returns where macOS put it, since clashing names are changed. The Finder's own way would ask for automation
/// access and is much slower.
#[cfg(target_os = "macos")]
fn trash_item(path: &Path) -> Result<PathBuf, String> {
    use objc2_foundation::NSFileManager;
    let url = address(path)?;
    let mut to = None;
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, Some(&mut to)).map_err(|e| e.localizedDescription().to_string())?;
    Ok(to.and_then(|u| u.path()).map(|p| p.to_string().into()).unwrap_or_default())
}

/// Moves one path to the Trash after the safety check, and returns its place there.
pub fn trash(env: &Env, path: &Path) -> Result<PathBuf, String> {
    let path = safety::check(env, path).map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    if env.is_real() {
        return match trash_item(&path) {
            // Outside home the safety check lets nothing but apps through.
            Err(_) if !path.starts_with(&env.home) && owned_by_another(env, &path) => trash_as_admin(env, &path),
            done => done,
        };
    }
    let dir = env.home.join(".Trash");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = fsutil::name(&path);
    let target = (1..)
        .map(|n| dir.join(if n == 1 { name.clone() } else { format!("{name} {n}") }))
        .find(|t| t.symlink_metadata().is_err())
        .unwrap();
    fs::rename(&path, &target).map_err(|e| e.to_string())?;
    Ok(target)
}

fn delete_from_trash(env: &Env, path: &Path) -> Result<(), String> {
    let path = safety::check_permanent(env, path).map_err(|e| e.to_string())?;
    let is_dir = path.symlink_metadata().is_ok_and(|m| m.is_dir());
    // Neither call follows symlinks.
    if is_dir { fs::remove_dir_all(&path) } else { fs::remove_file(&path) }.map_err(|e| e.to_string())
}
