//! Whether there is a newer Sapu, and replacing this one with it. Sapu has no Apple developer certificate to
//! compare, so what makes a download trustworthy is an Ed25519 signature made while publishing. The version
//! inside must be the one asked for, or an old release could be passed off as a new one.

use crate::apps::{App, newer, read_app};
use crate::lang::t;
use crate::performance::{require_mac, run};
use crate::{Env, Progress, install, tf};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Public half of the key that `.github/workflows/macos.yml` signs releases with.
pub const KEY: &str = "zzIrGMYIKS5iO/vPFTChosZJeqUHCvM7RAj0IaWoH60=";
const ID: &str = "id.sapu.app";
const DOWNLOADS: &str = "https://github.com/ptkrisnaanggara/Sapu/releases/download";

pub const LATEST: &str = "https://github.com/ptkrisnaanggara/Sapu/releases/latest";

/// The newest published version, such as "0.2.0". GitHub answers with a redirect to it.
pub fn latest() -> Result<String, String> {
    let out = Command::new("/usr/bin/curl")
        .args(["-sS", "-o", "/dev/null", "-w", "%{redirect_url}", "--proto", "=https", "--max-time", "15", "--", LATEST])
        .output().map_err(|e| e.to_string())?;
    parse(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| t("GitHub tidak menjawab. Periksa sambungan internet Anda.", "GitHub did not answer. Check your internet connection.").into())
}

pub fn parse(address: &str) -> Option<String> {
    let v = address.trim().split_once("/releases/tag/v")?.1;
    (v.starts_with(|c: char| c.is_ascii_digit()) && v.len() < 20 && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| v.to_owned())
}

/// The bundle this program runs from, if it can be replaced where it is.
pub fn own_app(exe: &Path) -> Result<App, String> {
    let app = exe.ancestors().nth(3).and_then(read_app).filter(|a| a.id == ID && a.path.extension().is_some_and(|e| e == "app"))
        .ok_or_else(|| t("Sapu tidak dijalankan dari Sapu.app", "Sapu is not running from Sapu.app").to_owned())?;
    // Where macOS runs apps opened straight from the Downloads folder: a read-only copy.
    if app.path.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err(t("pindahkan Sapu ke folder Applications terlebih dahulu", "move Sapu to the Applications folder first").into());
    }
    Ok(app)
}

/// Downloads `version`, checks it and puts it in place of the running app. Returns where it is; the old one
/// keeps running from the Trash until it quits.
pub fn upgrade(env: &Env, version: &str, p: &Progress) -> Result<PathBuf, String> {
    require_mac(env)?;
    let app = own_app(&std::env::current_exe().map_err(|e| e.to_string())?)?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (archive, signature) = (tmp.path().join("Sapu.zip"), tmp.path().join("Sapu.zip.sig"));
    p.set_stage(&tf!("Mengunduh Sapu {version}", "Downloading Sapu {version}"));
    let url = format!("{DOWNLOADS}/v{version}/Sapu-macos.zip");
    install::download(&format!("{url}.sig"), &signature, p)?;
    install::download(&url, &archive, p)?;
    let signature = std::fs::read_to_string(signature).map_err(|e| e.to_string())?;
    replace(env, &app, version, &archive, &signature, KEY, p)
}

/// The part of [`upgrade`] after the download.
pub fn replace(env: &Env, app: &App, version: &str, archive: &Path, signature: &str, key: &str, p: &Progress) -> Result<PathBuf, String> {
    p.set_stage(t("Memeriksa tanda tangan", "Checking the signature"));
    install::verify_archive(key, signature, archive)?;
    if !newer(version, &app.version) {
        return Err(t("versi ini tidak lebih baru", "this version is not newer").into());
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let unpacked = tmp.path().join("isi");
    std::fs::create_dir(&unpacked).map_err(|e| e.to_string())?;
    install::unpack(archive, "zip", &unpacked, tmp.path())?;
    let new = install::find_app(&unpacked, app, version)?;
    run("/usr/bin/codesign", &["--verify", "--deep", "--strict", &new.to_string_lossy()])
        .map_err(|_| t("tanda tangan aplikasi baru rusak", "the new app's signature is broken"))?;
    if p.cancelled() {
        return Err(t("dibatalkan", "cancelled").into());
    }
    p.set_stage(t("Memasang", "Installing"));
    match install::swap(env, app, &new) {
        // Only the old version could not be thrown away, which is no reason to keep running it.
        Err(_) if read_app(&app.path).is_some_and(|a| a.build == version) => Ok(app.path.clone()),
        r => r.map(|_| app.path.clone()),
    }
}

/// Opens `app` as soon as this process is gone.
pub fn reopen_after_quit(app: &Path) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    // The path is an argument, never part of the script.
    Command::new("/bin/sh").args(["-c", "while /bin/kill -0 \"$1\" 2>/dev/null; do /bin/sleep 0.2; done; exec /usr/bin/open \"$2\"", "sapu", &std::process::id().to_string()])
        .arg(app).process_group(0).spawn().map(|_| ()).map_err(|e| e.to_string())
}
