use crate::lang::t;
use crate::fsutil::{children, ext, name};
use crate::Env;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A launchd job that starts by itself.
#[derive(Clone, Debug, Serialize)]
pub struct Agent {
    pub label: String,
    pub path: PathBuf,
    pub args: Vec<String>,
    /// In the user's own LaunchAgents, so it can be managed without admin rights.
    pub user_owned: bool,
    pub daemon: bool,
    pub program_missing: bool,
    pub enabled: bool,
}

pub fn agents(env: &Env) -> Vec<Agent> {
    let disabled = disabled_labels(env);
    let dirs = [
        (env.lib("LaunchAgents"), true, false),
        (env.sys("/Library/LaunchAgents"), false, false),
        (env.sys("/Library/LaunchDaemons"), false, true),
    ];
    let mut out = vec![];
    for (dir, user_owned, daemon) in dirs {
        for path in children(&dir).into_iter().filter(|f| ext(f) == "plist") {
            let Ok(v) = plist::Value::from_file(&path) else { continue };
            let Some(d) = v.as_dictionary() else { continue };
            let text = |k: &str| d.get(k).and_then(|v| v.as_string()).map(str::to_owned);
            let mut args: Vec<String> = d.get("ProgramArguments").and_then(|v| v.as_array()).into_iter().flatten()
                .filter_map(|v| v.as_string().map(str::to_owned)).collect();
            if let Some(prog) = text("Program") {
                if args.is_empty() { args.push(prog) } else { args[0] = prog }
            }
            let label = text("Label").unwrap_or_else(|| name(&path).trim_end_matches(".plist").to_owned());
            let program_missing = args.first().is_some_and(|a| a.starts_with('/') && !exists(env, a));
            let enabled = !disabled.contains(&label) && !d.get("Disabled").and_then(|v| v.as_boolean()).unwrap_or(false);
            out.push(Agent { label, path, args, user_owned, daemon, program_missing, enabled });
        }
    }
    out
}

/// Unreadable or unmounted locations count as existing: only a definite absence is "missing".
fn exists(env: &Env, program: &str) -> bool {
    if program.starts_with("/Volumes/") {
        return true;
    }
    let p = if Path::new(program).starts_with(&env.root) { PathBuf::from(program) } else { env.sys(program) };
    p.try_exists().unwrap_or(true)
}

fn uid() -> Option<u32> {
    let out = Command::new("/usr/bin/id").arg("-u").output().ok()?;
    String::from_utf8(out.stdout).ok()?.trim().parse().ok()
}

/// Labels from `launchctl print-disabled`, whose lines look like `"label" => disabled` (or `true`).
pub fn parse_disabled(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|l| l.split_once("=>"))
        .filter(|(_, v)| ["disabled", "true"].contains(&v.trim()))
        .map(|(k, _)| k.trim().trim_matches('"').to_owned())
        .collect()
}

fn disabled_labels(env: &Env) -> Vec<String> {
    if !(cfg!(target_os = "macos") && env.is_real()) {
        return vec![];
    }
    let Some(uid) = uid() else { return vec![] };
    Command::new("/bin/launchctl").args(["print-disabled", &format!("gui/{uid}")]).output()
        .map(|o| parse_disabled(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

/// Turns one of the user's own launch agents on or off, now and at next login.
pub fn set_enabled(env: &Env, a: &Agent, on: bool) -> Result<(), String> {
    require_mac(env)?;
    if !a.user_owned {
        return Err(t("item sistem: kelola lewat System Settings", "system item: manage it in System Settings").into());
    }
    let domain = format!("gui/{}", uid().ok_or(t("uid tidak diketahui", "uid is unknown"))?);
    let target = format!("{domain}/{}", a.label);
    run("/bin/launchctl", &[if on { "enable" } else { "disable" }, &target])?;
    // Fails harmlessly when the job is already in the desired state.
    let _ = if on {
        run("/bin/launchctl", &["bootstrap", &domain, &a.path.to_string_lossy()])
    } else {
        run("/bin/launchctl", &["bootout", &target])
    };
    Ok(())
}

pub fn open_login_settings(env: &Env) -> Result<String, String> {
    require_mac(env)?;
    run("/usr/bin/open", &["x-apple.systempreferences:com.apple.LoginItems-Settings.extension"])
}

pub struct Task {
    pub id: &'static str,
    /// Indonesian and English.
    title: [&'static str; 2],
    detail: [&'static str; 2],
    pub admin: bool,
    /// Shell command. Constant on purpose: no outside text is ever part of it.
    command: &'static str,
}

impl Task {
    pub fn title(&self) -> &'static str {
        t(self.title[0], self.title[1])
    }
    pub fn detail(&self) -> &'static str {
        t(self.detail[0], self.detail[1])
    }
}

pub const TASKS: &[Task] = &[
    Task { id: "dns", title: ["Bersihkan cache DNS", "Flush DNS cache"], detail: ["Membantu bila situs tertentu gagal dibuka.", "Helps when certain websites do not open."], admin: true,
        command: "/usr/bin/dscacheutil -flushcache; /usr/bin/killall -HUP mDNSResponder" },
    Task { id: "ram", title: ["Bebaskan RAM", "Free up RAM"], detail: ["Mengosongkan cache disk. macOS biasanya sudah mengaturnya sendiri.", "Empties the disk cache. macOS usually handles this by itself."], admin: true,
        command: "/usr/sbin/purge" },
    Task { id: "spotlight", title: ["Indeks ulang Spotlight", "Reindex Spotlight"], detail: ["Memperbaiki pencarian. Mac bisa terasa lambat selama proses.", "Repairs search. The Mac may feel slow meanwhile."], admin: true,
        command: "/usr/bin/mdutil -E /" },
    Task { id: "snapshots", title: ["Rampingkan snapshot Time Machine", "Thin Time Machine snapshots"], detail: ["Menghapus snapshot lokal terlama. Cadangan di disk eksternal tidak tersentuh.", "Deletes the oldest local snapshots. Backups on external disks are not touched."], admin: true,
        command: "/usr/bin/tmutil thinlocalsnapshots / 20000000000 4" },
    Task { id: "disk", title: ["Verifikasi disk", "Verify disk"], detail: ["Memeriksa struktur disk tanpa mengubahnya.", "Checks the disk structure without changing it."], admin: false,
        command: "/usr/sbin/diskutil verifyVolume /" },
    Task { id: "permissions", title: ["Perbaiki izin folder pengguna", "Repair home folder permissions"], detail: ["Mengembalikan izin standar pada folder home.", "Restores the default permissions of the home folder."], admin: false,
        command: "/usr/sbin/diskutil resetUserPermissions / $(/usr/bin/id -u)" },
    Task { id: "periodic", title: ["Skrip berkala", "Periodic scripts"], detail: ["Rotasi log sistem. Tidak tersedia di macOS terbaru.", "Rotates system logs. Not available on recent macOS versions."], admin: true,
        command: "if [ -x /usr/sbin/periodic ]; then /usr/sbin/periodic daily weekly monthly; else echo 'Tidak tersedia di versi macOS ini / Not available on this macOS version'; fi" },
];

pub fn run_task(env: &Env, t: &Task) -> Result<String, String> {
    require_mac(env)?;
    if t.admin {
        // Shows the system password dialog; Sapu never sees the password.
        run("/usr/bin/osascript", &["-e", &format!("do shell script \"{}\" with administrator privileges", t.command)])
    } else {
        run("/bin/sh", &["-c", t.command])
    }
}

pub(crate) fn require_mac(env: &Env) -> Result<(), String> {
    if cfg!(target_os = "macos") && env.is_real() { Ok(()) } else { Err(t("hanya tersedia di macOS", "only available on macOS").into()) }
}

pub(crate) fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cmd).args(args).output().map_err(|e| e.to_string())?;
    let pick = if out.status.success() { &out.stdout } else { &out.stderr };
    let text = String::from_utf8_lossy(pick).trim().to_owned();
    if out.status.success() { Ok(text) } else { Err(if text.is_empty() { out.status.to_string() } else { text }) }
}
