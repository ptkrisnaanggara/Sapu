//! Heuristic audit of the places Mac malware uses to persist. Not an antivirus.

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
        r.push("nama cocok dengan adware yang dikenal");
    }
    if ["/tmp/", "/private/tmp/", "/var/tmp/", "/users/shared/"].iter().any(|d| prog.starts_with(d)) {
        r.push("berjalan dari folder sementara/bersama");
    }
    let fetches = cmd.contains("curl ") || cmd.contains("wget ");
    let executes = ["| sh", "|sh", "| bash", "|bash", "eval", "python", "osascript"].iter().any(|x| cmd.contains(x));
    if fetches && executes {
        r.push("mengunduh lalu menjalankan skrip");
    }
    if cmd.contains("base64 -d") || cmd.contains("base64 --decode") {
        r.push("menjalankan perintah tersamar (base64)");
    }
    if a.label.to_lowercase().starts_with("com.apple.") {
        // Apple's own jobs live under /System/Library, which is not scanned.
        r.push("mengaku sebagai komponen Apple");
    }
    r
}

pub fn scan(env: &Env, p: &Progress) -> Vec<Group> {
    p.set_stage("Memeriksa item yang berjalan otomatis");
    let mut mine = Group::new("Item mencurigakan", "Cocok dengan pola malware, tetapi belum tentu berbahaya. Periksa alasannya.", Safety::Review);
    let mut system = Group::new("Item sistem mencurigakan", "Perlu hak admin; tinjau secara manual.", Safety::Review);
    system.removal = Removal::ReadOnly;
    for a in agents(env) {
        let why = reasons(&a);
        if !why.is_empty() {
            let size = size_of(&a.path, p);
            let g = if a.user_owned { &mut mine } else { &mut system };
            g.push(a.path, size, why.join("; "));
        }
    }

    p.set_stage("Memeriksa unduhan");
    let mut files = Group::new("Berkas terdeteksi", "Berisi tanda tangan yang dikenal.", Safety::Review);
    user_files(&env.home.join("Downloads"), p, &mut |path, m| {
        if m.len() < 1024 && std::fs::read(&path).is_ok_and(|b| b.starts_with(EICAR.as_bytes())) {
            files.push(path, m.len(), "berkas uji EICAR (tidak berbahaya)");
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
        "Camera" => "Kamera",
        "Microphone" => "Mikrofon",
        "AddressBook" => "Kontak",
        "Calendar" => "Kalender",
        "Reminders" => "Pengingat",
        "Photos" => "Foto",
        "AppleEvents" => "Otomatisasi",
        "SystemPolicyDesktopFolder" => "Folder Desktop",
        "SystemPolicyDocumentsFolder" => "Folder Documents",
        "SystemPolicyDownloadsFolder" => "Folder Downloads",
        "SystemPolicyNetworkVolumes" => "Volume jaringan",
        "SystemPolicyRemovableVolumes" => "Volume eksternal",
        "BluetoothAlways" => "Bluetooth",
        "Ubiquity" => "iCloud",
        "MediaLibrary" => "Pustaka media",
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
        .map_err(|e| format!("Beri Sapu izin Full Disk Access di System Settings › Privacy & Security. ({e})"))
}

/// Forgets a grant; the app has to ask again.
pub fn reset_permission(env: &Env, x: &Permission) -> Result<(), String> {
    require_mac(env)?;
    run("/usr/bin/tccutil", &["reset", &x.service, &x.client]).map(|_| ())
}
