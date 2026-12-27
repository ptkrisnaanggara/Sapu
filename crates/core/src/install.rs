//! Installs Sparkle updates. An update is accepted only if all of these hold:
//! it was fetched over HTTPS, its Ed25519 signature matches the key inside the installed app,
//! it contains the same app in the announced version, and (checked by macOS) it is validly
//! signed by the same developer team. The old version goes to the Trash.

use crate::lang::t;
use crate::tf;
use crate::apps::{App, Update, read_app};
use crate::fsutil::{children, ext, name};
use crate::performance::{require_mac, run};
use crate::{Env, Progress, clean, monitor};
use base64::Engine;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Archives are held in memory while verifying.
const MAX_ARCHIVE: u64 = 3_000_000_000;

pub fn install(env: &Env, u: &Update, p: &Progress) -> Result<String, String> {
    require_mac(env)?;
    let app = &u.app;
    if let Some(why) = &u.blocked {
        return Err(why.clone());
    }
    if monitor::is_app_running(app) {
        return Err(tf!("tutup {} terlebih dahulu", "quit {} first", app.name));
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let archive = tmp.path().join("pembaruan");
    p.set_stage(&tf!("Mengunduh {}", "Downloading {}", app.name));
    download(&u.url, &archive, p)?;

    p.set_stage(&tf!("Memeriksa {}", "Checking {}", app.name));
    verify_archive(app.key.as_deref().unwrap_or_default(), &u.signature, &archive)?;
    let unpacked = tmp.path().join("isi");
    fs::create_dir(&unpacked).map_err(|e| e.to_string())?;
    unpack(&archive, &archive_kind(&u.url), &unpacked, tmp.path())?;
    let new = find_app(&unpacked, app, &u.build)?;
    verify_developer(&app.path, &new)?;
    if p.cancelled() {
        return Err(t("dibatalkan", "cancelled").into());
    }

    p.set_stage(&tf!("Memasang {}", "Installing {}", app.name));
    swap(env, app, &new)?;
    Ok(tf!("{} diperbarui ke {}. Versi lama ada di Tempat Sampah.", "{} was updated to {}. The old version is in the Trash.", app.name, u.latest))
}

/// Runs curl while watching for cancellation; `tick`s show that it is alive.
pub(crate) fn download(url: &str, to: &Path, p: &Progress) -> Result<(), String> {
    let mut child = Command::new("/usr/bin/curl")
        .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "60"])
        .args(["--max-filesize", &MAX_ARCHIVE.to_string(), "-o"]).arg(to).arg("--").arg(url)
        .spawn().map_err(|e| e.to_string())?;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return if status.success() { Ok(()) } else { Err(t("unduhan gagal", "download failed").into()) };
        }
        if p.cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(t("dibatalkan", "cancelled").into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Checks the archive against the app's `SUPublicEDKey`; both values are base64.
pub fn verify_archive(key: &str, signature: &str, archive: &Path) -> Result<(), String> {
    let decode = |s: &str| base64::engine::general_purpose::STANDARD.decode(s.trim()).ok();
    let bad = || t("tanda tangan pembaruan tidak sah; pembaruan ditolak", "the update's signature is not valid; update refused").to_owned();
    let key: [u8; 32] = decode(key).and_then(|v| v.try_into().ok()).ok_or_else(bad)?;
    let sig: [u8; 64] = decode(signature).and_then(|v| v.try_into().ok()).ok_or_else(bad)?;
    let key = ed25519_dalek::VerifyingKey::from_bytes(&key).map_err(|_| bad())?;
    if fs::metadata(archive).map_err(|e| e.to_string())?.len() > MAX_ARCHIVE {
        return Err(t("berkas pembaruan terlalu besar", "the update file is too large").into());
    }
    let data = fs::read(archive).map_err(|e| e.to_string())?;
    key.verify_strict(&data, &ed25519_dalek::Signature::from_bytes(&sig)).map_err(|_| bad())
}

/// Lower-case extension of the URL's path, ignoring any query.
pub fn archive_kind(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    ext(Path::new(path.rsplit('/').next().unwrap_or_default()))
}

pub(crate) fn unpack(archive: &Path, kind: &str, to: &Path, tmp: &Path) -> Result<(), String> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    match kind {
        "zip" => run("/usr/bin/ditto", &["-x", "-k", &s(archive), &s(to)]).map(|_| ()),
        "dmg" => {
            let mount = tmp.join("dmg");
            fs::create_dir(&mount).map_err(|e| e.to_string())?;
            run("/usr/bin/hdiutil", &["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", &s(&mount), &s(archive)])?;
            let copied = children(&mount).iter().filter(|c| ext(c) == "app" && !c.is_symlink())
                .try_for_each(|c| run("/usr/bin/ditto", &[&s(c), &s(&to.join(name(c)))]).map(|_| ()));
            let _ = run("/usr/bin/hdiutil", &["detach", "-force", &s(&mount)]);
            copied
        }
        _ => Err(t("format pembaruan ini belum didukung", "this update format is not supported yet").into()),
    }
}

/// The unpacked bundle, provided it is the same app in exactly the announced build.
pub fn find_app(dir: &Path, old: &App, build: &str) -> Result<PathBuf, String> {
    let mut found: Vec<App> = children(dir).into_iter()
        .flat_map(|c| if ext(&c) == "app" { vec![c] } else if c.is_dir() && !c.is_symlink() { children(&c) } else { vec![] })
        .filter(|c| ext(c) == "app" && !c.is_symlink()).filter_map(|c| read_app(&c)).filter(|a| a.id == old.id).collect();
    match (found.pop(), found.is_empty()) {
        (Some(a), true) if a.build == build => Ok(a.path),
        (Some(_), true) => Err(t("versi di dalam pembaruan tidak sesuai dengan yang diumumkan", "the version inside the update is not the one announced").into()),
        _ => Err(t("aplikasi yang sesuai tidak ditemukan di dalam pembaruan", "the update does not contain the matching app").into()),
    }
}

/// `TeamIdentifier=ABC` from `codesign -dv`; ad-hoc signatures say `not set`.
pub fn parse_team(out: &str) -> Option<&str> {
    out.lines().find_map(|l| l.strip_prefix("TeamIdentifier=")).filter(|t| !t.is_empty() && *t != "not set")
}

fn verify_developer(old: &Path, new: &Path) -> Result<(), String> {
    let team = |p: &Path| -> Option<String> {
        // codesign prints details on stderr.
        let out = Command::new("/usr/bin/codesign").arg("-dv").arg(p).output().ok()?;
        parse_team(&String::from_utf8_lossy(&out.stderr)).map(str::to_owned)
    };
    let path = new.to_string_lossy();
    run("/usr/bin/codesign", &["--verify", "--deep", "--strict", &path]).map_err(|_| t("tanda tangan aplikasi baru rusak", "the new app's signature is broken"))?;
    run("/usr/sbin/spctl", &["--assess", "--type", "execute", &path]).map_err(|_| t("aplikasi baru ditolak oleh Gatekeeper", "Gatekeeper refused the new app"))?;
    match (team(old), team(new)) {
        (Some(a), Some(b)) if a == b => Ok(()),
        _ => Err(t("pembuat aplikasi baru berbeda dengan yang terpasang", "the new app comes from a different developer than the installed one").into()),
    }
}

/// Puts `new` where the app is. The old bundle is only set aside until the new one is in place,
/// so a failure at any point leaves a working app.
pub fn swap(env: &Env, app: &App, new: &Path) -> Result<(), String> {
    let dir = app.path.parent().ok_or(t("lokasi aplikasi tidak valid", "the app's location is not valid"))?;
    let hint = |e: std::io::Error| tf!("{e}. Izinkan Sapu di System Settings › Privacy & Security › App Management, atau perbarui dari dalam aplikasinya", "{e}. Allow Sapu in System Settings › Privacy & Security › App Management, or update from within the app");
    // Copy first: the download may sit on another volume, and renames there would fail.
    let staging = tempfile::Builder::new().prefix(".sapu-").tempdir_in(dir).map_err(hint)?;
    let ready = staging.path().join(name(&app.path));
    copy_bundle(new, &ready)?;
    let aside = dir.join(format!("{} (versi lama {}).app", app.name, app.version.replace('/', "-")));
    if aside.symlink_metadata().is_ok() {
        return Err(tf!("{} sudah ada; pindahkan dahulu", "{} already exists; move it away first", name(&aside)));
    }
    fs::rename(&app.path, &aside).map_err(hint)?;
    if let Err(e) = fs::rename(&ready, &app.path) {
        return Err(match fs::rename(&aside, &app.path) {
            Ok(()) => hint(e),
            Err(_) => tf!("gagal memasang; versi lama tersimpan sebagai {}", "installation failed; the old version was kept as {}", aside.display()),
        });
    }
    clean::trash(env, &aside).map(|_| ()).map_err(|e| tf!("pembaruan terpasang, tetapi versi lama masih ada di {}: {e}", "the update is installed, but the old version is still at {}: {e}", aside.display()))
}

fn copy_bundle(from: &Path, to: &Path) -> Result<(), String> {
    // `cp -R` elsewhere keeps the swap testable; ditto preserves everything a Mac bundle needs.
    let (cmd, flag): (&str, &[&str]) = if cfg!(target_os = "macos") { ("/usr/bin/ditto", &[]) } else { ("/bin/cp", &["-R"]) };
    let (from, to) = (from.to_string_lossy(), to.to_string_lossy());
    run(cmd, &[flag, &[&from, &to]].concat()).map(|_| ())
}
