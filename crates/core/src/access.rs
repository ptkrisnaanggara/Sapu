//! Whether macOS lets this process read protected folders ("Full Disk Access").

use crate::Env;
use crate::performance::{require_mac, run};
use std::io::ErrorKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Granted,
    Missing,
    /// The probe file does not exist, so nothing can be said.
    Unknown,
}

/// macOS offers no query for this; opening a file that needs the permission is the usual test.
/// The attempt also makes the app show up in the System Settings list.
pub fn full_disk(env: &Env) -> Access {
    match std::fs::File::open(env.lib("Application Support/com.apple.TCC/TCC.db")) {
        Ok(_) => Access::Granted,
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Access::Missing,
        Err(_) => Access::Unknown,
    }
}

pub fn open_settings(env: &Env) -> Result<String, String> {
    require_mac(env)?;
    run("/usr/bin/open", &["x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"])
}
