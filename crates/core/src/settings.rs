//! Choices that are not worth a file each.

use crate::Env;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "Application Support/Sapu/setelan.json";
const DAY: u64 = 86_400;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Days between scans that Sapu starts by itself; 0 is never.
    pub scan_every: u64,
    /// Seconds since 1970, as are the other times.
    pub last_scan: u64,
    /// Ask GitHub once a day whether there is a newer Sapu.
    pub check_updates: bool,
    pub last_check: u64,
    /// Newest version the user was notified of.
    pub announced: String,
    /// Measure the largest folders once a day, to tell later which ones grew.
    pub measure: bool,
    pub last_measure: u64,
    /// The Sapu that ran last, to notice an update.
    pub version: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { scan_every: 0, last_scan: 0, check_updates: true, last_check: 0, announced: String::new(), measure: true, last_measure: 0, version: String::new() }
    }
}

impl Settings {
    pub fn load(env: &Env) -> Settings {
        std::fs::read(env.lib(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, env: &Env) -> Result<(), String> {
        write(&env.lib(FILE), &serde_json::to_string_pretty(self).map_err(|e| e.to_string())?)
    }

    pub fn scan_due(&self, now: u64) -> bool {
        self.scan_every > 0 && overdue(self.last_scan, self.scan_every * DAY, now)
    }

    pub fn measure_due(&self, now: u64) -> bool {
        self.measure && overdue(self.last_measure, DAY, now)
    }

    pub fn check_due(&self, now: u64) -> bool {
        self.check_updates && overdue(self.last_check, DAY, now)
    }
}

/// A time in the future means the clock was changed; waiting for it could take years.
fn overdue(last: u64, every: u64, now: u64) -> bool {
    last > now || now - last >= every
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Replaces a file in one step, so a crash cannot leave half of it.
pub(crate) fn write(file: &Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let dir = file.parent().unwrap();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    tmp.persist(file).map(|_| ()).map_err(|e| e.to_string())
}
