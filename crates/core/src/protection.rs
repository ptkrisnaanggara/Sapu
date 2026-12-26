//! Heuristic audit of the places Mac malware uses to persist. Not an antivirus.

use crate::lang::t;
use crate::tf;
use crate::fsutil::{size_of, user_files};
use crate::performance::{Agent, agents, require_mac, run};
use crate::{Env, Group, Progress, Removal, Safety};
use serde::Serialize;

/// Name fragments of widespread, publicly documented macOS adware families.
const FAMILIES: &[&str] = &["pirrit", "genieo", "vsearch", "shlayer", "bundlore", "adload", "searchmine", "crossrider", "silversparrow"];

/// Harmless string every scanner is expected to detect. Split so this source is not itself flagged.
const EICAR: &str = concat!("X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-", "STANDARD-ANTIVIRUS-TEST-FILE!$H+H*");

fn reasons(a: &Agent) -> Vec<&'static str> {
    let cmd = a.args.join(" ").to_lowercase();
    let hay = format!("{} {cmd}", a.label.to_lowercase());
    let prog = a.args.first().map(|s| s.to_lowercase()).unwrap_or_default();
    let mut r = vec![];
    if FAMILIES.iter().any(|f| hay.contains(f)) {
        r.push(t("nama cocok dengan adware yang dikenal", "name matches known adware"));
    }
    if ["/tmp/", "/private/tmp/", "/var/tmp/", "/users/shared/"].iter().any(|d| prog.starts_with(d)) {
        r.push(t("berjalan dari folder sementara/bersama", "runs from a temporary/shared folder"));
    }
    let fetches = cmd.contains("curl ") || cmd.contains("wget ");
    let executes = ["| sh", "|sh", "| bash", "|bash", "eval", "python", "osascript"].iter().any(|x| cmd.contains(x));
    if fetches && executes {
        r.push(t("mengunduh lalu menjalankan skrip", "downloads and then runs a script"));
    }
    if cmd.contains("base64 -d") || cmd.contains("base64 --decode") {
        r.push(t("menjalankan perintah tersamar (base64)", "runs a disguised command (base64)"));
    }
    if a.label.to_lowercase().starts_with("com.apple.") {
        // Apple's own jobs live under /System/Library, which is not scanned.
        r.push(t("mengaku sebagai komponen Apple", "claims to be an Apple component"));
    }
    r
}

/// Outcome of the quick check behind the menu bar panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Startup {
    pub checked: usize,
    /// Label and reason.
    pub suspicious: Vec<(String, String)>,
}

/// Looks only at items that start automatically: quick, and needs no permission.
pub fn startup(env: &Env) -> Startup {
    let all = agents(env);
    let suspicious = all.iter().map(|a| (a.label.clone(), reasons(a).join("; "))).filter(|x| !x.1.is_empty()).collect();
    Startup { checked: all.len(), suspicious }
}

pub fn scan(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage(t("Memeriksa item yang berjalan otomatis", "Checking items that start automatically"));
    let mut mine = Group::new(t("Item mencurigakan", "Suspicious items"), t("Cocok dengan pola malware, tetapi belum tentu berbahaya. Periksa alasannya.", "Matches malware patterns, but is not necessarily harmful. Check the reason."), Safety::Review);
    let mut system = Group::new(t("Item sistem mencurigakan", "Suspicious system items"), t("Perlu hak admin; tinjau secara manual.", "Needs admin rights; review manually."), Safety::Review);
    system.removal = Removal::ReadOnly;
    for a in agents(env) {
        let why = reasons(&a);
        if !why.is_empty() {
            let size = size_of(&a.path, p);
            let g = if a.user_owned { &mut mine } else { &mut system };
            g.push(a.path, size, why.join("; "));
        }
    }

    p.set_stage(t("Memeriksa unduhan", "Checking downloads"));
    let mut files = Group::new(t("Berkas terdeteksi", "Detected files"), t("Berisi tanda tangan yang dikenal.", "Contains a known signature."), Safety::Review);
    user_files(&env.home.join("Downloads"), p, &mut |path, m| {
        if m.len() < 1024 && std::fs::read(&path).is_ok_and(|b| b.starts_with(EICAR.as_bytes())) {
            files.push(path, m.len(), t("berkas uji EICAR (tidak berbahaya)", "EICAR test file (harmless)"));
        }
    });
    [mine, system, files].into_iter().filter(|g| !g.items.is_empty()).collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct Permission {
    pub service: String,
    pub client: String,
    pub allowed: bool,
}

pub fn service_title(s: &str) -> &str {
    match s {
        "Camera" => t("Kamera", "Camera"),
        "Microphone" => t("Mikrofon", "Microphone"),
        "AddressBook" => t("Kontak", "Contacts"),
        "Calendar" => t("Kalender", "Calendar"),
        "Reminders" => t("Pengingat", "Reminders"),
        "Photos" => t("Foto", "Photos"),
        "AppleEvents" => t("Otomatisasi", "Automation"),
        "SystemPolicyDesktopFolder" => t("Folder Desktop", "Desktop folder"),
        "SystemPolicyDocumentsFolder" => t("Folder Documents", "Documents folder"),
        "SystemPolicyDownloadsFolder" => t("Folder Downloads", "Downloads folder"),
        "SystemPolicyNetworkVolumes" => t("Volume jaringan", "Network volumes"),
        "SystemPolicyRemovableVolumes" => t("Volume eksternal", "External volumes"),
        "BluetoothAlways" => "Bluetooth",
        "Ubiquity" => "iCloud",
        "MediaLibrary" => t("Pustaka media", "Media library"),
        other => other,
    }
}

pub fn parse_permissions(out: &str) -> Vec<Permission> {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split('|');
            Some(Permission {
                service: f.next()?.trim_start_matches("kTCCService").to_owned(),
                client: f.next()?.to_owned(),
                allowed: f.next()? == "2",
            })
        })
        .collect()
}

/// Per-user privacy grants. Reading them needs Full Disk Access.
pub fn permissions(env: &Env) -> Result<Vec<Permission>, String> {
    require_mac(env)?;
    let db = env.lib("Application Support/com.apple.TCC/TCC.db");
    run("/usr/bin/sqlite3", &["-readonly", &db.to_string_lossy(), "SELECT service, client, auth_value FROM access ORDER BY client, service"])
        .map(|o| parse_permissions(&o))
        .map_err(|e| tf!("Beri Sapu izin Full Disk Access di System Settings › Privacy & Security. ({e})", "Give Sapu Full Disk Access in System Settings › Privacy & Security. ({e})"))
}

/// Forgets a grant; the app has to ask again.
pub fn reset_permission(env: &Env, x: &Permission) -> Result<(), String> {
    require_mac(env)?;
    run("/usr/bin/tccutil", &["reset", &x.service, &x.client]).map(|_| ())
}
